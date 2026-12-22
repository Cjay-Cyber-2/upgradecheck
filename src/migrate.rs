//! Generate a Rust migration skeleton for a `migration-required` or `breaking`
//! upgrade.
//!
//! The output copies the old definition of every changed stored type (suffixed
//! `Old`), writes a conversion function for structs and unions where each new
//! field or variant can be derived, and leaves `todo!()` where a human has to
//! decide. It never invents values, and it cannot know which keys exist.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::diff::{Severity, TypeChange, type_change, union_renames};
use crate::report::Report;
use crate::spec::{ContractSpec, Field, TypeDef, UnionCase, idents, type_strings};
use crate::storage::Config;

/// Map a rendered spec type back to the Rust type used in soroban contracts.
fn rust_type(rendered: &str) -> String {
    const NAMES: [(&str, &str); 10] = [
        ("address", "Address"),
        ("muxed_address", "MuxedAddress"),
        ("string", "String"),
        ("symbol", "Symbol"),
        ("bytes", "Bytes"),
        ("val", "Val"),
        ("timepoint", "Timepoint"),
        ("duration", "Duration"),
        ("u256", "U256"),
        ("i256", "I256"),
    ];
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        match NAMES.iter().find(|(spec, _)| spec == word) {
            Some((_, rust)) => out.push_str(rust),
            None if word == "void" => out.push_str("()"),
            None => out.push_str(word),
        }
        word.clear();
    };
    for c in rendered.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// The `use soroban_sdk::...` line for the host types in `defs`.
fn imports<'a>(defs: impl Iterator<Item = &'a TypeDef>) -> String {
    const SDK: [&str; 14] = [
        "Address",
        "Bytes",
        "BytesN",
        "Duration",
        "Error",
        "I256",
        "Map",
        "MuxedAddress",
        "String",
        "Symbol",
        "Timepoint",
        "U256",
        "Val",
        "Vec",
    ];
    let used: BTreeSet<String> = defs
        .flat_map(type_strings)
        .flat_map(|t| {
            idents(&rust_type(t))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    let mut names: Vec<&str> = SDK.into_iter().filter(|n| used.contains(*n)).collect();
    names.push("contracttype");
    if let [only] = names.as_slice() {
        format!("use soroban_sdk::{only};\n")
    } else {
        format!("use soroban_sdk::{{{}}};\n", names.join(", "))
    }
}

fn is_tuple(fields: &[Field]) -> bool {
    !fields.is_empty() && fields.iter().all(|f| f.name.parse::<usize>().is_ok())
}

fn definition(name: &str, def: &TypeDef) -> String {
    let mut s = String::from("#[contracttype]\n");
    match def {
        TypeDef::Struct { fields } if is_tuple(fields) => {
            let items: Vec<String> = fields
                .iter()
                .map(|f| format!("pub {}", rust_type(&f.ty)))
                .collect();
            writeln!(s, "pub struct {name}({});", items.join(", ")).unwrap();
        }
        TypeDef::Struct { fields } => {
            writeln!(s, "pub struct {name} {{").unwrap();
            for f in fields {
                writeln!(s, "    pub {}: {},", f.name, rust_type(&f.ty)).unwrap();
            }
            s.push_str("}\n");
        }
        TypeDef::Union { cases } => {
            writeln!(s, "pub enum {name} {{").unwrap();
            for c in cases {
                if c.types.is_empty() {
                    writeln!(s, "    {},", c.name).unwrap();
                } else {
                    let items: Vec<String> = c.types.iter().map(|t| rust_type(t)).collect();
                    writeln!(s, "    {}({}),", c.name, items.join(", ")).unwrap();
                }
            }
            s.push_str("}\n");
        }
        TypeDef::Enum { cases } => {
            s.push_str("#[derive(Clone, Copy)]\n#[repr(u32)]\n");
            writeln!(s, "pub enum {name} {{").unwrap();
            for (case, value) in cases {
                writeln!(s, "    {case} = {value},").unwrap();
            }
            s.push_str("}\n");
        }
    }
    s
}

fn struct_conversion(name: &str, old: &[Field], new: &[Field]) -> String {
    let mut s = format!(
        "pub fn convert_{}(old: {name}Old) -> {name} {{\n    {name} {{\n",
        snake_case(name)
    );
    for f in new {
        let expr = match old.iter().find(|o| o.name == f.name) {
            Some(o) => match type_change(&o.ty, &f.ty) {
                TypeChange::Same => format!("old.{}", f.name),
                TypeChange::MadeOptional => format!("Some(old.{})", f.name),
                TypeChange::MadeRequired => format!(
                    "old.{}.unwrap_or_else(|| todo!(\"value for a stored None\"))",
                    f.name
                ),
                TypeChange::Incompatible => format!(
                    "todo!(\"convert `{}` from {} to {}\")",
                    f.name,
                    rust_type(&o.ty),
                    rust_type(&f.ty)
                ),
            },
            None if f.ty.starts_with("Option<") => "None".into(),
            None => format!("todo!(\"initial value for `{}`\")", f.name),
        };
        writeln!(s, "        {}: {expr},", f.name).unwrap();
    }
    s.push_str("    }\n}\n");
    s
}

fn union_conversion(name: &str, old: &[UnionCase], new: &[UnionCase]) -> String {
    let renames = union_renames(old, new);
    let mut s = format!(
        "pub fn convert_{}(old: {name}Old) -> {name} {{\n    match old {{\n",
        snake_case(name)
    );
    for c in old {
        let bindings: Vec<String> = (0..c.types.len()).map(|i| format!("v{i}")).collect();
        let args = |b: &[String]| {
            if b.is_empty() {
                String::new()
            } else {
                format!("({})", b.join(", "))
            }
        };
        let pattern = format!("{name}Old::{}{}", c.name, args(&bindings));
        let renamed = renames.iter().find(|(o, _)| o.name == c.name);
        let target = new
            .iter()
            .find(|n| n.name == c.name)
            .or(renamed.map(|(_, n)| *n));
        let expr = match target {
            Some(n) if n.types == c.types => format!("{name}::{}{}", n.name, args(&bindings)),
            _ => format!("todo!(\"replacement for `{name}::{}`\")", c.name),
        };
        if renamed.is_some() {
            s.push_str("        // Looks renamed: confirm before using.\n");
        }
        writeln!(s, "        {pattern} => {expr},").unwrap();
    }
    s.push_str("    }\n}\n");
    s
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Generate the skeleton, or `None` when no stored type needs one.
///
/// `report` must come from [`crate::check`] on the same specs and config.
pub fn generate(
    old: &ContractSpec,
    new: &ContractSpec,
    cfg: &Config,
    report: &Report,
) -> Option<String> {
    let old = crate::apply_renames(old, cfg);
    let mut affected: Vec<&str> = report
        .findings
        .iter()
        .filter(|f| f.severity > Severity::Safe)
        .map(|f| f.subject.as_str())
        .filter(|s| old.types.contains_key(*s))
        .collect();
    affected.sort_unstable();
    affected.dedup();
    if affected.is_empty() {
        return None;
    }

    let mut s = String::from(
        "//! Migration skeleton generated by `upgradecheck migrate`. Review every line.\n//!\n//! Replace each `todo!()`, import your own types, and call the conversions\n//! from an admin-only `migrate` function.\n",
    );
    for f in report
        .findings
        .iter()
        .filter(|f| f.severity > Severity::Safe)
    {
        writeln!(s, "//! - [{}] {}", f.severity.as_str(), f.message).unwrap();
    }
    s.push('\n');
    s.push_str(&imports(
        affected
            .iter()
            .flat_map(|n| [old.types.get(*n), new.types.get(*n)])
            .flatten(),
    ));

    for name in &affected {
        let old_def = &old.types[*name];
        writeln!(s, "\n/// `{name}` as the deployed contract stored it.").unwrap();
        s.push_str(&definition(&format!("{name}Old"), old_def));
        let Some(new_def) = new.types.get(*name) else {
            writeln!(
                s,
                "// `{name}` does not exist in the new version: move its data yourself."
            )
            .unwrap();
            continue;
        };
        s.push('\n');
        match (old_def, new_def) {
            (TypeDef::Struct { fields: o }, TypeDef::Struct { fields: n })
                if !is_tuple(o) && !is_tuple(n) =>
            {
                s.push_str(&struct_conversion(name, o, n));
            }
            (TypeDef::Union { cases: o }, TypeDef::Union { cases: n }) => {
                s.push_str(&union_conversion(name, o, n));
            }
            _ => {
                writeln!(
                    s,
                    "pub fn convert_{}(_old: {name}Old) -> {name} {{\n    todo!(\"convert `{name}`\")\n}}",
                    snake_case(name)
                )
                .unwrap();
            }
        }
    }
    s.push_str(
        "\n// Test the migration on the Soroban host before upgrading: register the old\n// Wasm, write data, upload the new Wasm, upgrade, migrate and read it back.\n// examples/counter-upgrade/v2/tests/upgrade.rs in Upgradecheck shows how.\n",
    );
    Some(s)
}
