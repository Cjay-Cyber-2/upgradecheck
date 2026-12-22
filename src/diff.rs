//! Diff two contract specs and classify every change.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::spec::{ContractSpec, Field, Function, TypeDef, UnionCase, idents, referenced_udts};

/// How dangerous a change is. Ordered from least to most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// Backwards compatible.
    Safe,
    /// Old entries lack data the new code expects; a migration must run.
    MigrationRequired,
    /// Old entries or clients stop working.
    Breaking,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Safe => "safe",
            Severity::MigrationRequired => "migration-required",
            Severity::Breaking => "breaking",
        }
    }
}

/// Which part of the contract a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    Storage,
    Interface,
    Error,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Storage => "storage",
            Scope::Interface => "interface",
            Scope::Error => "error",
        }
    }
}

/// A single classified difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub scope: Scope,
    pub severity: Severity,
    /// Stable machine readable identifier, e.g. `field-removed`.
    pub code: &'static str,
    /// The type, function or error enum the finding is about.
    pub subject: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

fn finding(
    scope: Scope,
    severity: Severity,
    code: &'static str,
    subject: &str,
    message: String,
    hint: Option<&str>,
) -> Finding {
    Finding {
        scope,
        severity,
        code,
        subject: subject.to_string(),
        message,
        hint: hint.map(str::to_string),
    }
}

/// How the **new** contract unpacks a stored struct with named fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decoding {
    /// soroban-sdk 27 and older: the stored map must have exactly the struct's
    /// field names.
    Strict,
    /// soroban-sdk 28 and newer: absent keys read as void (`None` for an
    /// `Option`) and unknown keys are ignored.
    Tolerant,
}

impl Decoding {
    /// Pick the behaviour from the SDK version in the Wasm metadata. Unknown
    /// versions are treated as strict, the conservative choice.
    pub fn for_spec(spec: &ContractSpec) -> Decoding {
        match spec.sdk_major() {
            Some(v) if v >= 28 => Decoding::Tolerant,
            _ => Decoding::Strict,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Decoding::Strict => "strict",
            Decoding::Tolerant => "tolerant",
        }
    }
}

/// Whether a stored type is part of a storage key or only of stored values.
///
/// Keys are matched byte for byte, so a change that a value would survive can
/// still make every existing entry unreachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Value,
    Key,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Value => "value",
            Role::Key => "key",
        }
    }
}

/// How the type of one field or payload element changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeChange {
    Same,
    /// `T` became `Option<T>`: stored values still decode.
    MadeOptional,
    /// `Option<T>` became `T`: stored `None` values no longer decode.
    MadeRequired,
    Incompatible,
}

pub(crate) fn type_change(old: &str, new: &str) -> TypeChange {
    let option_of = |outer: &str, inner: &str| {
        outer
            .strip_prefix("Option<")
            .and_then(|s| s.strip_suffix('>'))
            == Some(inner)
    };
    if old == new {
        TypeChange::Same
    } else if option_of(new, old) {
        TypeChange::MadeOptional
    } else if option_of(old, new) {
        TypeChange::MadeRequired
    } else {
        TypeChange::Incompatible
    }
}

/// True when `name` is a field of a tuple struct (`0`, `1`, ...).
fn is_tuple(fields: &[Field]) -> bool {
    !fields.is_empty() && fields.iter().all(|f| f.name.parse::<usize>().is_ok())
}

/// Diff one user-defined type that is stored on-chain.
///
/// `role` says whether the type is part of a key; `decoding` says how the new
/// contract unpacks structs.
pub fn diff_storage_type(
    name: &str,
    old: Option<&TypeDef>,
    new: Option<&TypeDef>,
    role: Role,
    decoding: Decoding,
) -> Vec<Finding> {
    use Scope::Storage as S;
    use Severity::*;
    let mut out = Vec::new();
    match (old, new) {
        (None, None) => {}
        (None, Some(n)) => out.push(finding(
            S,
            Safe,
            "type-added",
            name,
            format!("new stored {} `{name}`", n.kind_name()),
            None,
        )),
        (Some(o), None) => out.push(finding(
            S,
            Breaking,
            "type-removed",
            name,
            format!("stored {} `{name}` is not in the new version", o.kind_name()),
            Some(
                "Existing entries of this type cannot be read. If it was renamed, set `old_name` in upgradecheck.toml; if the new Wasm only omits it from the spec, pass --new-source.",
            ),
        )),
        (Some(o), Some(n)) => match (o, n) {
            (TypeDef::Struct { fields: of }, TypeDef::Struct { fields: nf })
                if is_tuple(of) == is_tuple(nf) =>
            {
                if is_tuple(of) {
                    diff_tuple_struct(name, of, nf, role, &mut out)
                } else {
                    diff_struct(name, of, nf, role, decoding, &mut out)
                }
            }
            (TypeDef::Union { cases: oc }, TypeDef::Union { cases: nc }) => {
                diff_union(name, oc, nc, role, &mut out)
            }
            (TypeDef::Enum { cases: oc }, TypeDef::Enum { cases: nc }) => {
                diff_enum(name, oc, nc, &mut out)
            }
            _ => out.push(finding(
                S,
                Breaking,
                "type-kind-changed",
                name,
                format!(
                    "`{name}` changed between {} and {}; the XDR encoding is different",
                    describe(o),
                    describe(n)
                ),
                None,
            )),
        },
    }
    out
}

fn describe(def: &TypeDef) -> &'static str {
    match def {
        TypeDef::Struct { fields } if is_tuple(fields) => "a tuple struct",
        TypeDef::Struct { .. } => "a struct",
        TypeDef::Union { .. } => "a union",
        TypeDef::Enum { .. } => "an integer enum",
    }
}

fn diff_struct(
    name: &str,
    old: &[Field],
    new: &[Field],
    role: Role,
    decoding: Decoding,
    out: &mut Vec<Finding>,
) {
    use Severity::*;
    let oldm: BTreeMap<&str, &Field> = old.iter().map(|f| (f.name.as_str(), f)).collect();
    let newm: BTreeMap<&str, &Field> = new.iter().map(|f| (f.name.as_str(), f)).collect();
    let removed: Vec<&Field> = old
        .iter()
        .filter(|f| !newm.contains_key(f.name.as_str()))
        .collect();
    let added: Vec<&Field> = new
        .iter()
        .filter(|f| !oldm.contains_key(f.name.as_str()))
        .collect();
    let mut push = |severity, code, message: String, hint: &str| {
        out.push(finding(
            Scope::Storage,
            severity,
            code,
            name,
            message,
            Some(hint),
        ));
    };
    const KEY_HINT: &str = "This struct is part of a storage key. Keys are matched byte for byte, so lookups with the new shape miss every existing entry without any error.";

    for f in &removed {
        let message = format!("field `{}: {}` removed from `{name}`", f.name, f.ty);
        let renamed_to = added.iter().find(|a| {
            matches!(
                type_change(&f.ty, &a.ty),
                TypeChange::Same | TypeChange::MadeOptional
            )
        });
        if role == Role::Key {
            push(Breaking, "key-field-removed", message, KEY_HINT);
        } else if let Some(a) = renamed_to {
            let hint = format!(
                "`{}` looks renamed to `{}`. Fields are encoded by name, so the old value is not carried over; migrate it.",
                f.name, a.name
            );
            push(Breaking, "field-renamed", message, &hint);
        } else if decoding == Decoding::Strict {
            push(
                Breaking,
                "field-removed",
                message,
                "Old entries still contain this key and soroban-sdk 27 and older reject unknown keys.",
            );
        } else {
            push(
                MigrationRequired,
                "field-removed",
                message,
                "Old entries still decode, but the value is dropped the next time the entry is written. Move it first if you need it.",
            );
        }
    }
    for f in &added {
        let message = format!("field `{}: {}` added to `{name}`", f.name, f.ty);
        let accepts_void = f.ty.starts_with("Option<") || f.ty == "val" || f.ty == "void";
        if role == Role::Key {
            push(Breaking, "key-field-added", message, KEY_HINT);
        } else if decoding == Decoding::Tolerant && accepts_void {
            push(
                Safe,
                "optional-field-added",
                message,
                "Old entries read this field as None with soroban-sdk 28 and newer.",
            );
        } else if decoding == Decoding::Tolerant {
            push(
                MigrationRequired,
                "field-added",
                message,
                "Old entries lack this field and fail to decode. Migrate them, or make the field an Option.",
            );
        } else {
            push(
                MigrationRequired,
                "field-added",
                message,
                "Old entries lack this key and soroban-sdk 27 and older fail to decode them, even for an Option field. Migrate them.",
            );
        }
    }
    for (fname, of) in &oldm {
        let Some(nf) = newm.get(fname) else { continue };
        let message = format!(
            "field `{name}.{fname}` changed type `{}` -> `{}`",
            of.ty, nf.ty
        );
        match type_change(&of.ty, &nf.ty) {
            TypeChange::Same => {}
            TypeChange::MadeOptional => push(
                Safe,
                "field-made-optional",
                message,
                "A stored value decodes as Some(value).",
            ),
            TypeChange::MadeRequired if role == Role::Value => push(
                MigrationRequired,
                "field-made-required",
                message,
                "Entries that stored None fail to decode until rewritten.",
            ),
            TypeChange::MadeRequired => push(Breaking, "field-made-required", message, KEY_HINT),
            TypeChange::Incompatible => push(
                Breaking,
                "field-type-changed",
                message,
                type_change_hint(&of.ty, &nf.ty),
            ),
        }
    }
}

fn diff_tuple_struct(name: &str, old: &[Field], new: &[Field], role: Role, out: &mut Vec<Finding>) {
    if old.len() != new.len() {
        out.push(finding(
            Scope::Storage,
            Severity::Breaking,
            "tuple-arity-changed",
            name,
            format!(
                "tuple struct `{name}` changed from {} to {} element(s)",
                old.len(),
                new.len()
            ),
            Some("Tuple structs are encoded as a vector whose length must match."),
        ));
        return;
    }
    let types = |fields: &[Field]| {
        let mut sorted: Vec<&Field> = fields.iter().collect();
        sorted.sort_by_key(|f| f.name.parse::<usize>().unwrap_or(0));
        sorted.iter().map(|f| f.ty.clone()).collect::<Vec<_>>()
    };
    if let Some((severity, message)) = compare_elements(name, &types(old), &types(new), role) {
        out.push(finding(
            Scope::Storage,
            severity,
            "tuple-element-changed",
            name,
            message,
            None,
        ));
    }
}

/// Compare two equally long lists of element types.
fn compare_elements(
    what: &str,
    old: &[String],
    new: &[String],
    role: Role,
) -> Option<(Severity, String)> {
    let severity = old
        .iter()
        .zip(new)
        .filter_map(|(o, n)| match type_change(o, n) {
            TypeChange::Same => None,
            TypeChange::MadeOptional => Some(Severity::Safe),
            TypeChange::MadeRequired if role == Role::Value => Some(Severity::MigrationRequired),
            TypeChange::MadeRequired | TypeChange::Incompatible => Some(Severity::Breaking),
        })
        .max()?;
    Some((
        severity,
        format!(
            "`{what}` element types changed ({}) -> ({})",
            old.join(", "),
            new.join(", ")
        ),
    ))
}

fn type_change_hint(old: &str, new: &str) -> &'static str {
    const INTS: [&str; 6] = ["u32", "i32", "u64", "i64", "u128", "i128"];
    if INTS.contains(&old) && INTS.contains(&new) {
        "Integer widening or narrowing changes the ScVal type (for example U32 vs U64), so old values fail to decode."
    } else {
        "The stored ScVal no longer matches the declared type."
    }
}

/// Pairs of `(old, new)` variant names that look like renames: one variant
/// disappeared and a new one carries the same payload.
pub(crate) fn union_renames<'a>(
    old: &'a [UnionCase],
    new: &'a [UnionCase],
) -> Vec<(&'a UnionCase, &'a UnionCase)> {
    let mut added: Vec<&UnionCase> = new
        .iter()
        .filter(|n| !old.iter().any(|o| o.name == n.name))
        .collect();
    let mut pairs = Vec::new();
    for o in old.iter().filter(|o| !new.iter().any(|n| n.name == o.name)) {
        if let Some(i) = added.iter().position(|a| a.types == o.types) {
            pairs.push((o, added.remove(i)));
        }
    }
    pairs
}

fn diff_union(
    name: &str,
    old: &[UnionCase],
    new: &[UnionCase],
    role: Role,
    out: &mut Vec<Finding>,
) {
    use Severity::*;
    let oldm: BTreeMap<&str, &UnionCase> = old.iter().map(|c| (c.name.as_str(), c)).collect();
    let newm: BTreeMap<&str, &UnionCase> = new.iter().map(|c| (c.name.as_str(), c)).collect();
    let renames = union_renames(old, new);

    for c in old.iter().filter(|c| !newm.contains_key(c.name.as_str())) {
        let hint = match renames.iter().find(|(o, _)| o.name == c.name) {
            Some((_, n)) => format!(
                "`{}` looks renamed to `{}`. Variants are encoded by name, so entries stored under the old variant become unreachable.",
                c.name, n.name
            ),
            None => "Variants are encoded by name; entries keyed or valued by this variant can no longer be read.".into(),
        };
        out.push(finding(
            Scope::Storage,
            Breaking,
            "variant-removed",
            name,
            format!("variant `{name}::{}` removed", c.name),
            Some(&hint),
        ));
    }
    for c in new.iter().filter(|c| !oldm.contains_key(c.name.as_str())) {
        out.push(finding(
            Scope::Storage,
            Safe,
            "variant-added",
            name,
            format!("variant `{name}::{}` added", c.name),
            None,
        ));
    }
    for (cname, oc) in &oldm {
        let Some(nc) = newm.get(cname) else { continue };
        if oc.types.len() != nc.types.len() {
            out.push(finding(
                Scope::Storage,
                Breaking,
                "variant-arity-changed",
                name,
                format!(
                    "variant `{name}::{cname}` payload arity changed {} -> {}",
                    oc.types.len(),
                    nc.types.len()
                ),
                None,
            ));
        } else if let Some((severity, message)) =
            compare_elements(&format!("{name}::{cname}"), &oc.types, &nc.types, role)
        {
            out.push(finding(
                Scope::Storage,
                severity,
                "variant-payload-changed",
                name,
                message,
                None,
            ));
        }
    }
}

fn diff_enum(name: &str, old: &[(String, u32)], new: &[(String, u32)], out: &mut Vec<Finding>) {
    use Severity::*;
    // Integer enums are stored as their u32 value.
    for (oname, oval) in old {
        if let Some((_, moved)) = new.iter().find(|(n, v)| n == oname && v != oval) {
            out.push(finding(
                Scope::Storage,
                Breaking,
                "enum-value-changed",
                name,
                format!("`{name}::{oname}` value changed {oval} -> {moved}"),
                Some("Stored numbers keep their old value and now mean something else."),
            ));
            continue;
        }
        match new.iter().find(|(_, v)| v == oval) {
            None => out.push(finding(
                Scope::Storage,
                Breaking,
                "enum-value-removed",
                name,
                format!("`{name}::{oname} = {oval}` removed; stored value {oval} no longer maps to a case"),
                None,
            )),
            Some((nname, _)) if nname != oname => out.push(finding(
                Scope::Storage,
                Safe,
                "enum-case-renamed",
                name,
                format!("`{name}` value {oval} renamed `{oname}` -> `{nname}` (stored as a number, so data is unaffected)"),
                Some("Check that the value still means the same thing; client code matching on the name needs updating."),
            )),
            _ => {}
        }
    }
    for (nname, nval) in new {
        if !old.iter().any(|(n, v)| v == nval || n == nname) {
            out.push(finding(
                Scope::Storage,
                Safe,
                "enum-case-added",
                name,
                format!("`{name}::{nname} = {nval}` added"),
                None,
            ));
        }
    }
}

/// Types reachable from the function signatures of a spec.
fn interface_types(spec: &ContractSpec) -> BTreeSet<String> {
    let mut queue: Vec<String> = spec
        .functions
        .values()
        .flat_map(|f| f.inputs.iter().map(|a| &a.ty).chain([&f.output]))
        .flat_map(|t| idents(t))
        .map(str::to_string)
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(name) = queue.pop() {
        if let Some(def) = spec.types.get(&name)
            && seen.insert(name)
        {
            queue.extend(referenced_udts(def));
        }
    }
    seen
}

/// Diff public functions, the types in their signatures, and error enums.
pub fn diff_interface(old: &ContractSpec, new: &ContractSpec) -> Vec<Finding> {
    use Scope::*;
    use Severity::*;
    let mut out = Vec::new();

    for (name, of) in &old.functions {
        match new.functions.get(name) {
            None => out.push(finding(
                Interface,
                Breaking,
                "function-removed",
                name,
                format!("function `{name}` removed"),
                Some("Callers and other contracts invoking it will fail."),
            )),
            Some(nf) => diff_function(name, of, nf, &mut out),
        }
    }
    for name in new
        .functions
        .keys()
        .filter(|n| !old.functions.contains_key(*n))
    {
        out.push(finding(
            Interface,
            Safe,
            "function-added",
            name,
            format!("function `{name}` added"),
            None,
        ));
    }

    // Types named in signatures: their name can stay while their shape changes.
    let decoding = Decoding::for_spec(new);
    for name in interface_types(old).intersection(&interface_types(new)) {
        for mut f in diff_storage_type(
            name,
            old.types.get(name),
            new.types.get(name),
            Role::Value,
            decoding,
        ) {
            f.scope = Interface;
            // Clients cannot "migrate": anything not safe breaks them.
            if f.severity == MigrationRequired {
                f.severity = Breaking;
            }
            f.hint = None;
            out.push(f);
        }
    }

    for (name, oc) in &old.errors {
        match new.errors.get(name) {
            None => out.push(finding(
                Error,
                Breaking,
                "error-enum-removed",
                name,
                format!("error enum `{name}` removed"),
                None,
            )),
            Some(nc) => {
                for (cname, code) in oc {
                    match nc.iter().find(|(n, _)| n == cname) {
                        None => out.push(finding(
                            Error,
                            Breaking,
                            "error-case-removed",
                            name,
                            format!("error `{name}::{cname}` (code {code}) removed"),
                            Some("Clients decode failures by code; removing a case changes what they see."),
                        )),
                        Some((_, ncode)) if ncode != code => out.push(finding(
                            Error,
                            Breaking,
                            "error-code-changed",
                            name,
                            format!("error `{name}::{cname}` code changed {code} -> {ncode}"),
                            None,
                        )),
                        _ => {}
                    }
                }
                for (cname, code) in nc.iter().filter(|(n, _)| !oc.iter().any(|(o, _)| o == n)) {
                    out.push(finding(
                        Error,
                        Safe,
                        "error-case-added",
                        name,
                        format!("error `{name}::{cname}` (code {code}) added"),
                        None,
                    ));
                }
            }
        }
    }
    for name in new.errors.keys().filter(|n| !old.errors.contains_key(*n)) {
        out.push(finding(
            Error,
            Safe,
            "error-enum-added",
            name,
            format!("error enum `{name}` added"),
            None,
        ));
    }
    out
}

fn diff_function(name: &str, old: &Function, new: &Function, out: &mut Vec<Finding>) {
    use Scope::Interface;
    use Severity::*;
    if old.inputs.len() != new.inputs.len() {
        out.push(finding(
            Interface,
            Breaking,
            "function-arity-changed",
            name,
            format!(
                "function `{name}` takes {} argument(s), was {}",
                new.inputs.len(),
                old.inputs.len()
            ),
            None,
        ));
    } else {
        for (i, (o, n)) in old.inputs.iter().zip(&new.inputs).enumerate() {
            if o.ty != n.ty {
                out.push(finding(
                    Interface,
                    Breaking,
                    "argument-type-changed",
                    name,
                    format!(
                        "argument {} of `{name}` (`{}`) changed type `{}` -> `{}`",
                        i + 1,
                        o.name,
                        o.ty,
                        n.ty
                    ),
                    None,
                ));
            } else if o.name != n.name {
                out.push(finding(
                    Interface,
                    Safe,
                    "argument-renamed",
                    name,
                    format!(
                        "argument {} of `{name}` renamed `{}` -> `{}`",
                        i + 1,
                        o.name,
                        n.name
                    ),
                    Some(
                        "Arguments are positional on-chain; only generated client bindings change.",
                    ),
                ));
            }
        }
    }
    if old.output != new.output {
        out.push(finding(
            Interface,
            Breaking,
            "return-type-changed",
            name,
            format!(
                "function `{name}` return type changed `{}` -> `{}`",
                old.output, new.output
            ),
            None,
        ));
    }
}
