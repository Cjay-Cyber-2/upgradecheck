//! Golden-file tests for rendered reports.

mod common;

use std::path::PathBuf;

use upgradecheck::report::Format;
use upgradecheck::spec::read_spec;
use upgradecheck::storage::Config;
use upgradecheck::{Options, check, check_interface};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn assert_golden(name: &str, rendered: &str) {
    let path = golden_dir().join(format!("{name}.txt"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden_dir()).unwrap();
        std::fs::write(&path, rendered).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "missing golden {} ({e}); run with UPDATE_GOLDEN=1",
            path.display()
        )
    });
    assert_eq!(
        expected, rendered,
        "golden mismatch for {name}; re-run with UPDATE_GOLDEN=1 if intentional"
    );
}

fn storage_text(case: &str) -> String {
    let old = read_spec(&common::v1().to_wasm()).unwrap();
    let (_, model) = common::cases()
        .into_iter()
        .find(|(n, _)| *n == case)
        .unwrap();
    let new = read_spec(&model.to_wasm()).unwrap();
    let report = check(&old, &new, &Config::default(), Options::default());
    report.render(Format::Text)
}

#[test]
fn golden_identical_text() {
    assert_golden("identical", &storage_text("identical"));
}

#[test]
fn golden_variant_renamed_text() {
    assert_golden("variant_renamed", &storage_text("variant_renamed"));
}

#[test]
fn golden_field_added_text() {
    assert_golden("field_added", &storage_text("field_added"));
}

#[test]
fn golden_variant_added_markdown() {
    let old = read_spec(&common::v1().to_wasm()).unwrap();
    let (_, model) = common::cases()
        .into_iter()
        .find(|(n, _)| *n == "variant_added")
        .unwrap();
    let new = read_spec(&model.to_wasm()).unwrap();
    let report = check(&old, &new, &Config::default(), Options::default());
    assert_golden("variant_added_md", &report.render(Format::Markdown));
}

#[test]
fn golden_interface_function_removed() {
    let old = read_spec(&common::v1().to_wasm()).unwrap();
    let (_, model) = common::cases()
        .into_iter()
        .find(|(n, _)| *n == "function_removed")
        .unwrap();
    let new = read_spec(&model.to_wasm()).unwrap();
    let report = check_interface(&old, &new);
    assert_golden("interface_function_removed", &report.render(Format::Text));
}
