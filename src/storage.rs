//! Decide which user-defined types are persisted in contract storage.
//!
//! Neither the contract spec nor the Wasm says which types are stored, so
//! Upgradecheck combines an explicit `upgradecheck.toml`, name heuristics and the
//! transitive closure of the types those roots refer to.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::diff::Role;
use crate::spec::{ContractSpec, referenced_udts};

/// Storage durability of a contract data entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageKind {
    Instance,
    Persistent,
    Temporary,
}

impl StorageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StorageKind::Instance => "instance",
            StorageKind::Persistent => "persistent",
            StorageKind::Temporary => "temporary",
        }
    }
}

/// One `[[storage]]` table in `upgradecheck.toml`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct StorageEntry {
    /// Name of the `#[contracttype]` type that is stored.
    #[serde(rename = "type")]
    pub type_name: String,
    /// Name the type had in the old version, if it was renamed in Rust.
    pub old_name: Option<String>,
    /// Whether the type is a storage key or a value. Guessed from the name when
    /// omitted: names ending in `Key` are keys.
    pub role: Option<Role>,
    /// Storage kind in the new version.
    pub kind: Option<StorageKind>,
    /// Storage kind in the old version; set it only when you moved the data.
    pub old_kind: Option<StorageKind>,
}

/// Contents of `upgradecheck.toml`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Use name heuristics to find storage types (default true).
    #[serde(default = "default_true")]
    pub heuristics: bool,
    /// Extra name suffixes that mark a type as stored, on top of the built-in list.
    #[serde(default)]
    pub extra_suffixes: Vec<String>,
    /// Types that are not stored, even if a heuristic matches.
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub storage: Vec<StorageEntry>,
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            heuristics: true,
            extra_suffixes: vec![],
            ignore: vec![],
            storage: vec![],
        }
    }
}

impl Config {
    pub fn from_toml(s: &str) -> Result<Self> {
        let config: Config = toml::from_str(s).context("invalid upgradecheck.toml")?;
        let mut seen = BTreeSet::new();
        for e in &config.storage {
            if !seen.insert(&e.type_name) {
                bail!("upgradecheck.toml lists type `{}` twice", e.type_name);
            }
            if config.ignore.contains(&e.type_name) {
                bail!("upgradecheck.toml both lists and ignores `{}`", e.type_name);
            }
        }
        Ok(config)
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read config {}", path.display()))?;
        Self::from_toml(&text)
    }
}

/// Built-in name suffixes that suggest a stored type.
pub const HEURISTIC_SUFFIXES: [&str; 5] = ["Key", "Storage", "State", "Config", "Data"];

/// Why a type is considered stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Listed in `upgradecheck.toml`.
    Config,
    /// Matched a name heuristic.
    Heuristic,
    /// Referenced by another stored type.
    Referenced,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Config => "config",
            Origin::Heuristic => "heuristic",
            Origin::Referenced => "referenced",
        }
    }
}

/// Why a type was selected and how it is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Stored {
    pub origin: Origin,
    pub role: Role,
}

/// The set of stored types.
#[derive(Debug, Clone, Default, Serialize)]
pub struct StorageSet {
    pub types: BTreeMap<String, Stored>,
}

fn matches_heuristic(name: &str, cfg: &Config) -> bool {
    HEURISTIC_SUFFIXES
        .iter()
        .copied()
        .chain(cfg.extra_suffixes.iter().map(String::as_str))
        .any(|s| name.ends_with(s))
}

fn guess_role(name: &str) -> Role {
    if name.ends_with("Key") {
        Role::Key
    } else {
        Role::Value
    }
}

/// Compute the stored-type set over both versions of a contract.
///
/// Renames (`old_name`) must already have been applied to `old`.
pub fn resolve(old: &ContractSpec, new: &ContractSpec, cfg: &Config) -> StorageSet {
    let mut set = StorageSet::default();
    let ignored: BTreeSet<&str> = cfg.ignore.iter().map(String::as_str).collect();

    for e in &cfg.storage {
        set.types.insert(
            e.type_name.clone(),
            Stored {
                origin: Origin::Config,
                role: e.role.unwrap_or_else(|| guess_role(&e.type_name)),
            },
        );
    }
    if cfg.heuristics {
        for name in old.types.keys().chain(new.types.keys()) {
            if !ignored.contains(name.as_str()) && matches_heuristic(name, cfg) {
                set.types.entry(name.clone()).or_insert(Stored {
                    origin: Origin::Heuristic,
                    role: guess_role(name),
                });
            }
        }
    }

    // Transitive closure. A type referenced by a key is itself part of the key.
    let mut queue: Vec<String> = set.types.keys().cloned().collect();
    while let Some(name) = queue.pop() {
        let role = set.types[&name].role;
        for spec in [old, new] {
            let Some(def) = spec.types.get(&name) else {
                continue;
            };
            for r in referenced_udts(def) {
                let known = old.types.contains_key(&r) || new.types.contains_key(&r);
                if !known || ignored.contains(r.as_str()) {
                    continue;
                }
                match set.types.get_mut(&r) {
                    None => {
                        set.types.insert(
                            r.clone(),
                            Stored {
                                origin: Origin::Referenced,
                                role,
                            },
                        );
                        queue.push(r);
                    }
                    Some(existing) if role > existing.role => {
                        existing.role = role;
                        queue.push(r);
                    }
                    Some(_) => {}
                }
            }
        }
    }
    set
}
