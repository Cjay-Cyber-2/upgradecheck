# Wave issues

Planned work, each sized to fit one Wave. Complexity maps to Drips Wave points:
Trivial 100, Medium 150, High 200. `scripts/create-issues.sh` turns each section
below into a GitHub issue. Pull requests say `Closes #<number>`.

---

## feat(storage): find stored types from storage call sites

- Complexity: High
- Type: feature

### Summary

Upgradecheck selects stored types from `upgradecheck.toml` and name endings. A `syn` pass
over `env.storage().<kind>().set(..)`, `get`, `has` and `remove` calls can find
the key types, value types and storage kinds that a contract really uses, and
detect a move between storage kinds without configuration.

Affected files: `src/source.rs`, `src/storage.rs`, `src/lib.rs`.

### Acceptance Criteria

- [ ] For `examples/counter-upgrade/v1/src`, `DataKey` is found in instance and persistent storage and `CounterConfig` in instance storage, with `heuristics = false` and no `[[storage]]` entries
- [ ] A key moved from instance to persistent storage is reported as `storage-kind-changed`
- [ ] Calls whose types cannot be resolved produce an `unverified` line
- [ ] Unit tests on source snippets; no network

### Tech Stack

Rust, `syn` 2. Test with `cargo test`.

---

## feat(cli): check whether affected entries exist on chain

- Complexity: High
- Type: feature

### Summary

A finding says a type is affected, not whether the deployed contract holds such
entries. Given a contract ID, read the instance storage and any keys listed in
`upgradecheck.toml` with `getLedgerEntries`, decode them and report how many match
each affected type.

Affected files: `src/fetch.rs`, `src/storage.rs`, `src/report.rs`, `src/main.rs`.

### Acceptance Criteria

- [ ] Instance storage entries of a `DataKey` are listed in the report
- [ ] Persistent keys given in configuration are looked up and reported as present or absent
- [ ] The report states that unlisted persistent keys cannot be enumerated
- [ ] Tests serve recorded ledger entries from a local server, as `tests/cli.rs` does

### Tech Stack

Rust, `stellar-xdr`, Stellar RPC `getLedgerEntries`. Test with `cargo test`.

---

## feat(diff): compare contract events

- Complexity: Medium
- Type: feature

### Summary

`ScSpecEntry::EventV0` entries are currently skipped. Indexers and clients
depend on event topics and data, so removed or changed events should appear in
`diff-interface`.

Affected files: `src/spec.rs`, `src/diff.rs`, `tests/common/mod.rs`.

### Acceptance Criteria

- [ ] A removed event, a changed topic and a changed data field are each `breaking`
- [ ] A new event is `safe`
- [ ] Fixture cases and a golden report cover them
- [ ] `docs/reference/findings.md` lists the new codes

### Tech Stack

Rust, `stellar-xdr`. Test with `cargo test`.

---

## feat(migrate): convert tuple structs and integer enums

- Complexity: Medium
- Type: feature

### Summary

`upgradecheck migrate` writes field by field conversions for structs and unions. For
tuple structs and `#[repr(u32)]` enums it writes a single `todo!()`. Derive the
unchanged elements and cases there too.

Affected files: `src/migrate.rs`, `tests/source_and_migrate.rs`.

### Acceptance Criteria

- [ ] Unchanged tuple elements are copied, new or changed ones are `todo!()`
- [ ] Enum cases with the same value are mapped, removed values are `todo!()`
- [ ] The generated code compiles in a soroban-sdk contract

### Tech Stack

Rust. Test with `cargo test`.

---

## ci(action): publish a composite GitHub Action

- Complexity: Medium
- Type: ci

### Summary

Projects currently write their own workflow steps. An `action.yml` with inputs
for the old and new Wasm, source paths and `fail-on` can install Upgradecheck, run
`upgradecheck ci` and write the Markdown report to the job summary.

Affected files: `action.yml`, `.github/workflows/ci.yml`, `docs/guides/ci.md`.

### Acceptance Criteria

- [ ] Inputs reach the shell through environment variables, not string interpolation
- [ ] The report appears in the job summary
- [ ] A CI job runs the action on the counter example and expects `migration-required`
- [ ] `docs/guides/ci.md` shows its use

### Tech Stack

GitHub Actions, Bash. Test by running the workflow.

---

## feat(cli): run as a Stellar CLI plugin

- Complexity: Medium
- Type: feature

### Summary

The Stellar CLI runs an executable named `stellar-<name>` on `PATH` as
`stellar <name>`. Ship a `stellar-upgradecheck` binary so that `stellar upgradecheck check`
works.

Affected files: `Cargo.toml`, `src/main.rs`, `README.md`.

### Acceptance Criteria

- [ ] `cargo install` places `upgradecheck` and `stellar-upgradecheck` on `PATH`
- [ ] `stellar upgradecheck --help` prints the Upgradecheck help
- [ ] A test runs the `stellar-upgradecheck` binary and checks its exit codes
- [ ] README documents the plugin form

### Tech Stack

Rust, clap, Stellar CLI. Test with `cargo test`.

---

## build(examples): move the example contracts to soroban-sdk 30

- Complexity: Medium
- Type: ci

### Summary

The example contracts use soroban-sdk 29.0.1. soroban-sdk 30 needs Stellar CLI
30 or newer to build. Upgrade both, rebuild the Wasm fixtures and confirm that
the upgrade behaviour documented in `docs/concepts.md` still holds.

Affected files: `examples/counter-upgrade/`, `tests/fixtures/wasm/`,
`.github/workflows/ci.yml`, `scripts/build-fixtures.sh`, `README.md`.

### Acceptance Criteria

- [ ] Fixtures are rebuilt with Stellar CLI 30 or newer and the CI version matches
- [ ] Host upgrade tests and `tests/cli.rs` pass
- [ ] `scripts/testnet-upgrade.sh` completes and the README records the date
- [ ] Version numbers in the README and developer guide are updated

### Tech Stack

Rust, soroban-sdk, Stellar CLI. Test with `cargo test`.

---

## feat(cli): accept a Wasm hash as input

- Complexity: Trivial
- Type: feature

### Summary

`fetch::fetch_wasm_by_hash` exists, but `--old` and `--new` take only files and
contract IDs. An uploaded Wasm that is not deployed yet is known by its hash.
Accept a 64 character hex string when `--rpc-url` is set.

Affected files: `src/main.rs`, `src/fetch.rs`, `tests/cli.rs`.

### Acceptance Criteria

- [ ] A hex hash is fetched through RPC; an existing file of the same name takes precedence
- [ ] A hash that is not found gives a clear error and exit code 3
- [ ] CLI test with a local RPC server

### Tech Stack

Rust. Test with `cargo test --test cli`.

---

## feat(report): fold long unverified lists in Markdown

- Complexity: Trivial
- Type: feature

### Summary

In pull request comments, many `unverified` lines push the findings out of view.
Put them inside a `<details>` block when there are more than three.

Affected files: `src/report.rs`, `tests/golden.rs`.

### Acceptance Criteria

- [ ] More than three lines are folded with a count in the summary
- [ ] Three or fewer render as today
- [ ] Golden files cover both

### Tech Stack

Rust, Markdown. Test with `cargo test --test golden`.
