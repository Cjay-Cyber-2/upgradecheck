//! Upgradecheck: storage-compatibility checker for Soroban contract upgrades.
//!
//! ```no_run
//! use upgradecheck::{Options, check, spec::read_spec, storage::Config};
//! let old = read_spec(&std::fs::read("old.wasm")?)?;
//! let new = read_spec(&std::fs::read("new.wasm")?)?;
//! let report = check(&old, &new, &Config::default(), Options::default());
//! println!("{}", report.verdict.as_str());
//! # Ok::<(), anyhow::Error>(())
//! ```

pub mod diff;
pub mod fetch;
pub mod migrate;
pub mod report;
pub mod source;
pub mod spec;
pub mod storage;

use std::collections::BTreeSet;

use diff::{Decoding, Finding, Role, Scope, Severity, diff_interface, diff_storage_type};
use report::{Report, StoredType};
use spec::{ContractSpec, TypeDef, idents, referenced_udts};
use storage::{Config, resolve};

/// Options for [`check`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Count interface and error-code changes towards the verdict.
    pub include_interface: bool,
    /// Override how the new contract unpacks structs; by default it is read
    /// from the soroban-sdk version in the new Wasm.
    pub decoding: Option<Decoding>,
}

/// Replace whole identifiers in a rendered type according to `renames`.
fn rename_idents(rendered: &str, renames: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = rendered;
    for ident in idents(rendered) {
        let at = rest.find(ident).expect("identifier comes from this string");
        out.push_str(&rest[..at]);
        let new = renames.iter().find(|(o, _)| *o == ident).map(|(_, n)| *n);
        out.push_str(new.unwrap_or(ident));
        rest = &rest[at + ident.len()..];
    }
    out.push_str(rest);
    out
}

/// Apply the `old_name` renames from the config to the old spec.
pub(crate) fn apply_renames(old: &ContractSpec, cfg: &Config) -> ContractSpec {
    let renames: Vec<(&str, &str)> = cfg
        .storage
        .iter()
        .filter_map(|e| Some((e.old_name.as_deref()?, e.type_name.as_str())))
        .collect();
    let mut spec = old.clone();
    if renames.is_empty() {
        return spec;
    }
    spec.types = old
        .types
        .iter()
        .map(|(name, def)| {
            let mut def = def.clone();
            match &mut def {
                TypeDef::Struct { fields } => {
                    for f in fields {
                        f.ty = rename_idents(&f.ty, &renames);
                    }
                }
                TypeDef::Union { cases } => {
                    for t in cases.iter_mut().flat_map(|c| c.types.iter_mut()) {
                        *t = rename_idents(t, &renames);
                    }
                }
                TypeDef::Enum { .. } => {}
            }
            (rename_idents(name, &renames), def)
        })
        .collect();
    spec
}

/// Compare two contract specs and produce a [`Report`].
///
/// Storage findings always count towards the verdict. The verdict is
/// `inconclusive` rather than `compatible` whenever Upgradecheck can see that it may
/// not have compared every stored type.
pub fn check(old: &ContractSpec, new: &ContractSpec, cfg: &Config, options: Options) -> Report {
    let old = &apply_renames(old, cfg);
    let decoding = options.decoding.unwrap_or_else(|| Decoding::for_spec(new));
    let set = resolve(old, new, cfg);
    let mut findings: Vec<Finding> = Vec::new();
    let mut unverified: Vec<String> = Vec::new();

    for (name, stored) in &set.types {
        let (o, n) = (old.types.get(name), new.types.get(name));
        if o.is_none() && n.is_none() {
            unverified.push(format!(
                "stored type `{name}` is in neither version; check the name, or pass --old-source and --new-source"
            ));
            continue;
        }
        if n.is_none() && new.may_omit_types() {
            // Absence from a trimmed spec does not show that the type was removed.
            unverified.push(format!(
                "`{name}` is not in the new Wasm spec, which may omit it; pass --new-source to compare it"
            ));
            continue;
        }
        if o.is_none() && old.may_omit_types() {
            unverified.push(format!(
                "`{name}` is only visible in the new version; the old Wasm may omit it from its spec, so pass --old-source"
            ));
        }
        findings.extend(diff_storage_type(name, o, n, stored.role, decoding));
        for def in [o, n].into_iter().flatten() {
            for r in referenced_udts(def) {
                if !old.types.contains_key(&r)
                    && !new.types.contains_key(&r)
                    && !cfg.ignore.contains(&r)
                {
                    unverified.push(format!(
                        "`{name}` refers to `{r}`, whose definition is not available"
                    ));
                }
            }
        }
    }

    if set.types.is_empty() {
        unverified.push(
            "no stored types found: list them in upgradecheck.toml or name key types like `DataKey`"
                .into(),
        );
    } else if !set
        .types
        .keys()
        .any(|n| old.types.contains_key(n) && new.types.contains_key(n))
    {
        unverified.push("no stored type is visible in both versions".into());
    }

    // A changed type that nothing marked as stored could still be stored.
    let known: BTreeSet<&String> = old.types.keys().collect();
    for name in known.into_iter().filter(|n| !set.types.contains_key(*n)) {
        if cfg.ignore.contains(name) {
            continue;
        }
        let unsafe_change = diff_storage_type(
            name,
            old.types.get(name),
            new.types.get(name),
            Role::Value,
            decoding,
        )
        .iter()
        .any(|f| f.severity > Severity::Safe);
        if unsafe_change {
            unverified.push(format!(
                "`{name}` changed incompatibly but is not known to be stored; add it under [[storage]] or `ignore` in upgradecheck.toml"
            ));
        }
    }

    if cfg.storage.is_empty() && (old.may_omit_types() || new.may_omit_types()) {
        unverified.push(
            "soroban-sdk 28+ keeps only interface and event types in the Wasm spec; pass --old-source and --new-source, or list the stored types in upgradecheck.toml"
                .into(),
        );
    }

    for e in &cfg.storage {
        if let (Some(o), Some(n)) = (e.old_kind, e.kind)
            && o != n
        {
            findings.push(Finding {
                scope: Scope::Storage,
                severity: Severity::Breaking,
                code: "storage-kind-changed",
                subject: e.type_name.clone(),
                message: format!(
                    "`{}` moved from {} to {} storage",
                    e.type_name,
                    o.as_str(),
                    n.as_str()
                ),
                hint: Some(
                    "Entries live in a different storage space after the move; reads of old data return nothing until migrated."
                        .into(),
                ),
            });
        }
    }

    if options.include_interface {
        findings.extend(diff_interface(old, new));
    }

    let types = set
        .types
        .iter()
        .map(|(name, s)| StoredType {
            name: name.clone(),
            origin: s.origin,
            role: s.role,
        })
        .collect();
    Report::new(findings, types, unverified, Some(decoding))
}

/// Compare only the public interface and error enums.
pub fn check_interface(old: &ContractSpec, new: &ContractSpec) -> Report {
    Report::new(diff_interface(old, new), vec![], vec![], None)
}
