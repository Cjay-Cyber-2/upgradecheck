use upgradecheck::diff::Role;
use upgradecheck::spec::{ContractSpec, TypeDef};
use upgradecheck::storage::{Config, Origin, resolve};

fn specs_with(names: &[&str]) -> (ContractSpec, ContractSpec) {
    let mut spec = ContractSpec::default();
    for name in names {
        spec.types.insert(
            (*name).into(),
            TypeDef::Enum {
                cases: vec![("A".into(), 0)],
            },
        );
    }
    (spec.clone(), spec)
}

#[test]
fn parses_toml_and_rejects_duplicates() {
    let cfg = Config::from_toml(
        r#"
heuristics = false
[[storage]]
type = "DataKey"
role = "key"
"#,
    )
    .unwrap();
    assert!(!cfg.heuristics);
    assert_eq!(cfg.storage.len(), 1);

    let err = Config::from_toml(
        r#"
[[storage]]
type = "DataKey"
[[storage]]
type = "DataKey"
"#,
    )
    .unwrap_err();
    assert!(err.to_string().contains("twice"));
}

#[test]
fn heuristics_pick_datakey_and_config() {
    let (old, new) = specs_with(&["DataKey", "Config", "Helper"]);
    let set = resolve(&old, &new, &Config::default());
    assert!(set.types.contains_key("DataKey"));
    assert_eq!(set.types["DataKey"].role, Role::Key);
    assert_eq!(set.types["DataKey"].origin, Origin::Heuristic);
    assert!(set.types.contains_key("Config"));
    assert_eq!(set.types["Config"].role, Role::Value);
    assert!(!set.types.contains_key("Helper"));
}

#[test]
fn config_overrides_and_ignore() {
    let (old, new) = specs_with(&["DataKey", "Balance"]);
    let cfg = Config::from_toml(
        r#"
heuristics = true
ignore = ["DataKey"]
[[storage]]
type = "Balance"
role = "value"
"#,
    )
    .unwrap();
    let set = resolve(&old, &new, &cfg);
    assert!(!set.types.contains_key("DataKey"));
    assert_eq!(set.types["Balance"].origin, Origin::Config);
    assert_eq!(set.types["Balance"].role, Role::Value);
}
