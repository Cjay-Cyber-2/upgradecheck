use upgradecheck::migrate;
use upgradecheck::report::Format;
use upgradecheck::source::{merge_into, parse_sources};
use upgradecheck::spec::{ContractSpec, TypeDef, read_spec};
use upgradecheck::storage::Config;
use upgradecheck::{Options, check};

mod common;

#[test]
fn source_merge_adds_storage_only_type() {
    let src = r#"
use soroban_sdk::contracttype;

#[contracttype]
pub enum DataKey {
    Admin,
    Count,
}

#[contracttype]
pub struct CounterConfig {
    pub step: u32,
}
"#;
    let parsed = parse_sources([("lib.rs", src)]).unwrap();
    assert!(parsed.types.contains_key("DataKey"));
    assert!(parsed.types.contains_key("CounterConfig"));

    let mut spec = ContractSpec::default();
    merge_into(&mut spec, parsed).unwrap();
    assert!(spec.from_source);
    assert!(matches!(spec.types["DataKey"], TypeDef::Union { .. }));
}

#[test]
fn migrate_emits_skeleton_for_field_added() {
    let old = read_spec(&common::v1().to_wasm()).unwrap();
    let (_, model) = common::cases()
        .into_iter()
        .find(|(n, _)| *n == "field_added")
        .unwrap();
    let new = read_spec(&model.to_wasm()).unwrap();
    let report = check(&old, &new, &Config::default(), Options::default());
    let code = migrate::generate(&old, &new, &Config::default(), &report).expect("skeleton");
    assert!(code.contains("ConfigOld"), "{code}");
    assert!(code.contains("convert_config"), "{code}");
    assert!(code.contains("paused"), "{code}");
    assert!(report.render(Format::Json).contains("migration-required"));
}

#[test]
fn fetch_helpers_recognize_contract_ids() {
    assert!(upgradecheck::fetch::looks_like_contract_id(
        "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAHK3M"
    ));
    assert!(!upgradecheck::fetch::looks_like_contract_id("old.wasm"));
    assert!(!upgradecheck::fetch::looks_like_contract_id("GABC"));
}

/// soroban-sdk 28+ can leave a storage-only type out of the new spec. Its
/// absence is reported as unverified, since it does not show a removal.
#[test]
fn type_missing_from_a_trimmed_spec_is_unverified() {
    let old = read_spec(&common::v1().to_wasm()).unwrap();
    let mut model = common::v1();
    model.sdk = Some("30.0.0");
    model.unions.clear();
    let new = read_spec(&model.to_wasm()).unwrap();
    let report = check(&old, &new, &Config::default(), Options::default());
    assert!(report.findings.iter().all(|f| f.code != "type-removed"));
    assert!(report.unverified.iter().any(|u| u.contains("DataKey")));
    assert_eq!(report.verdict.as_str(), "inconclusive");
}
