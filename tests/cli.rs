//! Run the `upgradecheck` binary on the compiled example contracts in
//! `tests/fixtures/wasm`, with the source they were built from.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};

use serde_json::{Value, json};
use stellar_xdr::{
    ContractCodeEntry, ContractCodeEntryExt, ContractDataDurability, ContractDataEntry,
    ContractExecutable, ContractId, ExtensionPoint, Hash, LedgerEntryData, Limits, ScAddress,
    ScContractInstance, ScVal, WriteXdr,
};

const V1: &str = "tests/fixtures/wasm/upgradecheck_counter_v1.wasm";
const V2: &str = "tests/fixtures/wasm/upgradecheck_counter_v2.wasm";
const V2_BREAKING: &str = "tests/fixtures/wasm/upgradecheck_counter_v2_breaking.wasm";

fn upgradecheck(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_upgradecheck"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_remove("UPGRADECHECK_RPC_URL")
        .args(args)
        .output()
        .expect("run upgradecheck")
}

/// `check --format json` of the deployed v1 against `new`.
fn example(new: &str, dir: &str, extra: &[&str]) -> (i32, Value) {
    let source = format!("examples/counter-upgrade/{dir}/src");
    let mut args = vec![
        "check",
        "--old",
        V1,
        "--new",
        new,
        "--old-source",
        "examples/counter-upgrade/v1/src",
        "--new-source",
        &source,
        "--config",
        "examples/counter-upgrade/upgradecheck.toml",
        "--format",
        "json",
    ];
    args.extend(extra);
    let out = upgradecheck(&args);
    let report = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code().unwrap(), report)
}

fn has(report: &Value, code: &str, subject: &str) -> bool {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["code"] == code && f["subject"] == subject)
}

#[test]
fn example_v2_needs_a_migration() {
    let (exit, report) = example(V2, "v2", &[]);
    assert_eq!(exit, 1, "{report:#}");
    assert_eq!(report["verdict"], "migration-required");
    assert_eq!(report["struct_decoding"], "tolerant");
    assert!(has(&report, "field-added", "CounterConfig"));
    assert!(has(&report, "variant-added", "DataKey"));
}

#[test]
fn example_v2_breaking_is_breaking() {
    let (exit, report) = example(V2_BREAKING, "v2-breaking", &[]);
    assert_eq!(exit, 2, "{report:#}");
    assert!(has(&report, "variant-removed", "DataKey"));
    assert!(has(&report, "field-type-changed", "CounterConfig"));
}

#[test]
fn without_source_the_example_is_inconclusive() {
    let out = upgradecheck(&["check", "--old", V1, "--new", V2]);
    assert_eq!(out.status.code(), Some(4));
}

#[test]
fn ci_fails_only_for_the_listed_verdicts() {
    let run = |fail_on: &str| {
        upgradecheck(&["ci", "--old", V1, "--new", V2, "--fail-on", fail_on])
            .status
            .code()
    };
    assert_eq!(run("breaking"), Some(0));
    assert_eq!(run("breaking,inconclusive"), Some(4));
}

#[test]
fn errors_exit_with_3() {
    for args in [
        &["check", "--old", "missing.wasm", "--new", V2][..],
        &["check", "--old", V1][..],
        &["no-such-command"][..],
    ] {
        assert_eq!(upgradecheck(args).status.code(), Some(3), "{args:?}");
    }
    assert_eq!(upgradecheck(&["--help"]).status.code(), Some(0));
}

#[test]
fn migrate_writes_a_skeleton_and_keeps_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("migrate.rs");
    let out = out.to_str().unwrap();
    let args = [
        "migrate",
        "--old",
        V1,
        "--new",
        V2,
        "--old-source",
        "examples/counter-upgrade/v1/src",
        "--new-source",
        "examples/counter-upgrade/v2/src",
        "--out",
        out,
    ];
    assert_eq!(upgradecheck(&args).status.code(), Some(0));
    let code = std::fs::read_to_string(out).unwrap();
    assert!(code.contains("use soroban_sdk::{Symbol, contracttype};"));
    assert!(code.contains("pub struct CounterConfigOld"), "{code}");
    assert!(
        code.contains("todo!(\"initial value for `limit`\")"),
        "{code}"
    );
    assert_eq!(upgradecheck(&args).status.code(), Some(3));
}

/// Answer the two `getLedgerEntries` calls a fetch makes, with XDR built the
/// way Stellar RPC returns it.
fn serve_ledger_entries(wasm: Vec<u8>) -> String {
    let hash = Hash([7; 32]);
    let instance = LedgerEntryData::ContractData(ContractDataEntry {
        ext: ExtensionPoint::V0,
        contract: ScAddress::Contract(ContractId(Hash([1; 32]))),
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
        val: ScVal::ContractInstance(ScContractInstance {
            executable: ContractExecutable::Wasm(hash.clone()),
            storage: None,
        }),
    });
    let code = LedgerEntryData::ContractCode(ContractCodeEntry {
        ext: ContractCodeEntryExt::V0,
        hash,
        code: wasm.try_into().unwrap(),
    });
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for entry in [instance, code] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            // Read until the JSON-RPC body is complete.
            while !request.ends_with(b"}") {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            let body = json!({"jsonrpc": "2.0", "id": 1, "result": {
                "entries": [{"xdr": entry.to_xdr_base64(Limits::none()).unwrap()}]
            }})
            .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    url
}

#[test]
fn old_wasm_is_fetched_by_contract_id() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let url = serve_ledger_entries(std::fs::read(format!("{manifest}/{V1}")).unwrap());
    let id = ScAddress::Contract(ContractId(Hash([1; 32]))).to_string();
    let out = upgradecheck(&[
        "diff-interface",
        "--old",
        &id,
        "--new",
        V1,
        "--rpc-url",
        &url,
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
