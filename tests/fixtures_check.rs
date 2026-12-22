//! Integration tests over synthetic Wasm pairs (one change class each).

mod common;

use upgradecheck::diff::Severity;
use upgradecheck::report::Verdict;
use upgradecheck::spec::read_spec;
use upgradecheck::storage::{Config, StorageEntry, StorageKind};
use upgradecheck::{Options, check, check_interface};

fn specs(
    case: &str,
) -> (
    upgradecheck::spec::ContractSpec,
    upgradecheck::spec::ContractSpec,
) {
    let old = read_spec(&common::v1().to_wasm()).expect("v1 wasm");
    let (_, model) = common::cases()
        .into_iter()
        .find(|(n, _)| *n == case)
        .unwrap_or_else(|| panic!("unknown case {case}"));
    let new = read_spec(&model.to_wasm()).expect("v2 wasm");
    (old, new)
}

fn storage_check(case: &str) -> upgradecheck::report::Report {
    let (old, new) = specs(case);
    check(&old, &new, &Config::default(), Options::default())
}

fn codes(report: &upgradecheck::report::Report) -> Vec<&str> {
    report.findings.iter().map(|f| f.code).collect()
}

#[test]
fn every_case_builds_readable_wasm() {
    let v1 = common::v1().to_wasm();
    assert!(read_spec(&v1).is_ok());
    for (name, model) in common::cases() {
        read_spec(&model.to_wasm()).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn identical_is_compatible() {
    let r = storage_check("identical");
    assert_eq!(r.verdict, Verdict::Compatible);
    assert!(r.findings.is_empty());
    assert!(r.storage_types.iter().any(|t| t.name == "DataKey"));
    assert!(r.storage_types.iter().any(|t| t.name == "Config"));
    assert!(r.storage_types.iter().any(|t| t.name == "Position"));
}

#[test]
fn variant_added_is_safe() {
    let r = storage_check("variant_added");
    assert_eq!(r.verdict, Verdict::Compatible);
    assert!(codes(&r).contains(&"variant-added"));
    assert!(r.findings.iter().all(|f| f.severity == Severity::Safe));
}

#[test]
fn variant_renamed_is_breaking() {
    let r = storage_check("variant_renamed");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"variant-removed"));
    assert!(codes(&r).contains(&"variant-added"));
}

#[test]
fn variant_removed_is_breaking() {
    let r = storage_check("variant_removed");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"variant-removed"));
}

#[test]
fn variant_arity_is_breaking() {
    let r = storage_check("variant_arity");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"variant-arity-changed"));
}

#[test]
fn field_added_needs_migration_under_strict_sdk() {
    let r = storage_check("field_added");
    assert_eq!(r.verdict, Verdict::MigrationRequired);
    assert!(codes(&r).contains(&"field-added"));
}

#[test]
fn field_removed_is_breaking_under_strict_sdk() {
    let r = storage_check("field_removed");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"field-removed"));
}

#[test]
fn field_renamed_is_breaking() {
    let r = storage_check("field_renamed");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(
        codes(&r).contains(&"field-renamed") || codes(&r).contains(&"field-removed"),
        "{:?}",
        codes(&r)
    );
}

#[test]
fn field_widened_is_breaking() {
    let r = storage_check("field_widened");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"field-type-changed"));
}

#[test]
fn referenced_type_change_is_breaking() {
    let r = storage_check("referenced_type_changed");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(
        r.findings.iter().any(|f| f.subject == "Position"),
        "{:?}",
        r.findings
    );
}

#[test]
fn type_removed_is_breaking() {
    let r = storage_check("type_removed");
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"type-removed"));
}

#[test]
fn storage_kind_change_from_config_is_breaking() {
    let (old, new) = specs("identical");
    let cfg = Config {
        storage: vec![StorageEntry {
            type_name: "Config".into(),
            old_name: None,
            role: None,
            kind: Some(StorageKind::Persistent),
            old_kind: Some(StorageKind::Instance),
        }],
        ..Config::default()
    };
    let r = check(&old, &new, &cfg, Options::default());
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"storage-kind-changed"));
}

#[test]
fn interface_diff_catches_removed_function() {
    let (old, new) = specs("function_removed");
    let r = check_interface(&old, &new);
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"function-removed"));
}

#[test]
fn interface_diff_allows_added_function() {
    let (old, new) = specs("function_added");
    let r = check_interface(&old, &new);
    assert_eq!(r.verdict, Verdict::Compatible);
    assert!(codes(&r).contains(&"function-added"));
}

#[test]
fn include_interface_raises_verdict() {
    let (old, new) = specs("function_removed");
    let storage_only = check(&old, &new, &Config::default(), Options::default());
    assert_eq!(storage_only.verdict, Verdict::Compatible);

    let with_iface = check(
        &old,
        &new,
        &Config::default(),
        Options {
            include_interface: true,
            ..Options::default()
        },
    );
    assert_eq!(with_iface.verdict, Verdict::Breaking);
}

#[test]
fn error_code_change_is_breaking_on_interface() {
    let (old, new) = specs("error_code_changed");
    let r = check_interface(&old, &new);
    assert_eq!(r.verdict, Verdict::Breaking);
    assert!(codes(&r).contains(&"error-code-changed"));
}

#[test]
fn enum_value_removed_marks_unknown_stored_type_inconclusive() {
    // Status does not match heuristics; an unsafe change that is not listed as
    // stored must not silently claim compatible.
    let r = storage_check("enum_value_removed");
    assert_eq!(r.verdict, Verdict::Inconclusive);
    assert!(!r.unverified.is_empty());
}

#[test]
fn exit_codes_match_verdicts() {
    assert_eq!(Verdict::Compatible.exit_code(), 0);
    assert_eq!(Verdict::MigrationRequired.exit_code(), 1);
    assert_eq!(Verdict::Breaking.exit_code(), 2);
    assert_eq!(Verdict::Inconclusive.exit_code(), 4);
}
