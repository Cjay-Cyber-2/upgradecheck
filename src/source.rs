//! Read `#[contracttype]` and `#[contracterror]` definitions from Rust source.
//!
//! soroban-sdk 28 and newer only keep types that are reachable from the public
//! interface in the Wasm spec, so storage-only types such as `DataKey` have to
//! come from source. The parsed definitions are rendered exactly like spec
//! types and merged into a [`ContractSpec`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use syn::ext::IdentExt;
use syn::{Attribute, Expr, Fields, GenericArgument, Item, Lit, PathArguments, Type};

use crate::spec::{ContractSpec, Field, TypeDef, UnionCase};

/// Type definitions found in a source tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceTypes {
    pub types: BTreeMap<String, TypeDef>,
    pub errors: BTreeMap<String, Vec<(String, u32)>>,
}

/// Items collected from all files before types are rendered.
#[derive(Default)]
struct Collected {
    items: Vec<Item>,
    aliases: BTreeMap<String, Type>,
    consts: BTreeMap<String, u64>,
}

fn rust_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if path.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    let entries =
        std::fs::read_dir(path).with_context(|| format!("cannot read {}", path.display()))?;
    for entry in entries {
        let entry = entry?;
        let child = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_dir() {
            if !matches!(name.as_str(), "target" | "tests" | ".git") {
                rust_files(&child, out)?;
            }
        } else if name.ends_with(".rs") && !matches!(name.as_str(), "test.rs" | "tests.rs") {
            out.push(child);
        }
    }
    Ok(())
}

fn is_test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && a.parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == "test")
    })
}

fn has_attr(attrs: &[Attribute], name: &str) -> bool {
    attrs
        .iter()
        .any(|a| a.path().segments.last().is_some_and(|s| s.ident == name))
}

fn int_literal(expr: &Expr) -> Option<u64> {
    match expr {
        Expr::Lit(l) => match &l.lit {
            Lit::Int(i) => i.base10_parse().ok(),
            _ => None,
        },
        _ => None,
    }
}

fn collect(items: Vec<Item>, out: &mut Collected) {
    for item in items {
        match item {
            Item::Mod(m) if !is_test_only(&m.attrs) => {
                if let Some((_, inner)) = m.content {
                    collect(inner, out);
                }
            }
            Item::Type(t) => {
                out.aliases.insert(t.ident.unraw().to_string(), *t.ty);
            }
            Item::Const(c) => {
                if let Some(v) = int_literal(&c.expr) {
                    out.consts.insert(c.ident.unraw().to_string(), v);
                }
            }
            Item::Struct(s) if !is_test_only(&s.attrs) => out.items.push(Item::Struct(s)),
            Item::Enum(e) if !is_test_only(&e.attrs) => out.items.push(Item::Enum(e)),
            _ => {}
        }
    }
}

impl Collected {
    /// Render a Rust type the way [`crate::spec::render_type`] renders spec types.
    fn render(&self, ty: &Type, depth: u8) -> Result<String> {
        if depth > 16 {
            bail!("type alias cycle");
        }
        Ok(match ty {
            Type::Paren(p) => self.render(&p.elem, depth)?,
            Type::Group(g) => self.render(&g.elem, depth)?,
            Type::Tuple(t) if t.elems.is_empty() => "void".into(),
            Type::Tuple(t) => {
                let items: Result<Vec<String>> =
                    t.elems.iter().map(|e| self.render(e, depth + 1)).collect();
                format!("({})", items?.join(", "))
            }
            Type::Path(p) => {
                let segment = p.path.segments.last().context("empty type path")?;
                let name = segment.ident.unraw().to_string();
                let args: Vec<&GenericArgument> = match &segment.arguments {
                    PathArguments::AngleBracketed(a) => a.args.iter().collect(),
                    _ => vec![],
                };
                if name == "BytesN" {
                    return Ok(format!("BytesN<{}>", self.length(args.first().copied())?));
                }
                if args.is_empty()
                    && let Some(target) = self.aliases.get(&name)
                {
                    return self.render(target, depth + 1);
                }
                let rendered: Result<Vec<String>> = args
                    .iter()
                    .filter_map(|a| match a {
                        GenericArgument::Type(t) => Some(self.render(t, depth + 1)),
                        _ => None,
                    })
                    .collect();
                let rendered = rendered?;
                match (name.as_str(), rendered.len()) {
                    ("Option" | "Vec", 1) => format!("{name}<{}>", rendered[0]),
                    ("Map" | "Result", 2) => format!("{name}<{}, {}>", rendered[0], rendered[1]),
                    ("Address", 0) => "address".into(),
                    ("MuxedAddress", 0) => "muxed_address".into(),
                    ("String", 0) => "string".into(),
                    ("Symbol", 0) => "symbol".into(),
                    ("Bytes", 0) => "bytes".into(),
                    ("Val", 0) => "val".into(),
                    ("Timepoint", 0) => "timepoint".into(),
                    ("Duration", 0) => "duration".into(),
                    ("U256", 0) => "u256".into(),
                    ("I256", 0) => "i256".into(),
                    (_, 0) => name,
                    _ => bail!("unsupported generic type `{name}`"),
                }
            }
            _ => bail!("unsupported type syntax in a contract type"),
        })
    }

    fn length(&self, arg: Option<&GenericArgument>) -> Result<u64> {
        let value = match arg {
            Some(GenericArgument::Const(e)) => int_literal(e),
            // A named constant parses as a type path.
            Some(GenericArgument::Type(Type::Path(p))) => p
                .path
                .get_ident()
                .and_then(|i| self.consts.get(&i.to_string()).copied()),
            _ => None,
        };
        value.context("BytesN length must be a literal or an integer constant in the same source")
    }

    fn fields(&self, fields: &Fields) -> Result<Vec<Field>> {
        fields
            .iter()
            .enumerate()
            .map(|(i, f)| {
                Ok(Field {
                    name: match &f.ident {
                        Some(ident) => ident.unraw().to_string(),
                        None => i.to_string(),
                    },
                    ty: self.render(&f.ty, 0)?,
                })
            })
            .collect()
    }

    fn union_cases(&self, e: &syn::ItemEnum) -> Result<Vec<UnionCase>> {
        e.variants
            .iter()
            .map(|v| {
                Ok(UnionCase {
                    name: v.ident.unraw().to_string(),
                    types: self
                        .fields(&v.fields)
                        .with_context(|| format!("in enum `{}`", e.ident))?
                        .into_iter()
                        .map(|f| f.ty)
                        .collect(),
                })
            })
            .collect()
    }
}

/// Explicit discriminants of a C-like enum, or `None` when it has none.
fn discriminants(e: &syn::ItemEnum) -> Result<Option<Vec<(String, u32)>>> {
    if e.variants.iter().all(|v| v.discriminant.is_none()) {
        return Ok(None);
    }
    let cases: Result<Vec<_>> = e
        .variants
        .iter()
        .map(|v| {
            let name = v.ident.unraw().to_string();
            let value = v
                .discriminant
                .as_ref()
                .and_then(|(_, expr)| int_literal(expr))
                .and_then(|v| u32::try_from(v).ok())
                .with_context(|| {
                    format!("`{}::{name}` needs a literal u32 discriminant", e.ident)
                })?;
            Ok((name, value))
        })
        .collect();
    cases.map(Some)
}

/// Parse the contract types out of `(file name, source text)` pairs.
pub fn parse_sources<'a>(
    sources: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<SourceTypes> {
    let mut collected = Collected::default();
    for (file, text) in sources {
        let parsed = syn::parse_file(text).with_context(|| format!("cannot parse {file}"))?;
        collect(parsed.items, &mut collected);
    }

    let mut out = SourceTypes::default();
    for item in &collected.items {
        let (name, def) = match item {
            Item::Struct(s) if has_attr(&s.attrs, "contracttype") => (
                s.ident.unraw().to_string(),
                TypeDef::Struct {
                    fields: collected
                        .fields(&s.fields)
                        .with_context(|| format!("in struct `{}`", s.ident))?,
                },
            ),
            Item::Enum(e) if has_attr(&e.attrs, "contracterror") => {
                let name = e.ident.unraw().to_string();
                let cases = discriminants(e)?
                    .with_context(|| format!("error enum `{name}` has no discriminants"))?;
                out.errors.insert(name, cases);
                continue;
            }
            Item::Enum(e) if has_attr(&e.attrs, "contracttype") => {
                let def = match discriminants(e)? {
                    Some(cases) => TypeDef::Enum { cases },
                    None => TypeDef::Union {
                        cases: collected.union_cases(e)?,
                    },
                };
                (e.ident.unraw().to_string(), def)
            }
            _ => continue,
        };
        if out
            .types
            .insert(name.clone(), def.clone())
            .is_some_and(|previous| previous != def)
        {
            bail!(
                "two different contract types are called `{name}`; point the source option at a single contract crate"
            );
        }
    }
    Ok(out)
}

/// Parse every `.rs` file under `path` (a file or a directory).
pub fn read_source(path: &Path) -> Result<SourceTypes> {
    let mut files = Vec::new();
    rust_files(path, &mut files)?;
    files.sort();
    if files.is_empty() {
        bail!("no Rust files under {}", path.display());
    }
    let mut texts = Vec::new();
    for f in files {
        let text =
            std::fs::read_to_string(&f).with_context(|| format!("cannot read {}", f.display()))?;
        texts.push((f.display().to_string(), text));
    }
    parse_sources(texts.iter().map(|(f, t)| (f.as_str(), t.as_str())))
}

/// Struct fields are encoded by name, so their order does not matter.
fn normalized(def: &TypeDef) -> TypeDef {
    let mut def = def.clone();
    if let TypeDef::Struct { fields } = &mut def {
        fields.sort_by(|a, b| a.name.cmp(&b.name));
    }
    def
}

/// Add source definitions to a spec read from Wasm.
///
/// Fails when a type present in both differs: that means the source is not the
/// one the Wasm was built from.
pub fn merge_into(spec: &mut ContractSpec, source: SourceTypes) -> Result<()> {
    for (name, def) in &source.types {
        if let Some(in_wasm) = spec.types.get(name)
            && normalized(in_wasm) != normalized(def)
        {
            bail!("source does not match the Wasm: type `{name}` differs");
        }
    }
    for (name, cases) in &source.errors {
        if spec.errors.get(name).is_some_and(|c| c != cases) {
            bail!("source does not match the Wasm: error enum `{name}` differs");
        }
    }
    spec.types.extend(source.types);
    spec.errors.extend(source.errors);
    spec.from_source = true;
    Ok(())
}
