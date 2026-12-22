# Developer guide

## Setup

| Tool | Needed for |
|---|---|
| Rust 1.88 or newer | Building and testing Upgradecheck |
| Current stable Rust, `wasm32v1-none` target | The example contracts (soroban-sdk 29.0.1) |
| Stellar CLI 27.1.0 | Rebuilding the example Wasm, testnet script |

```bash
git clone https://github.com/Cjay-Cyber-2/upgradecheck
cd upgradecheck
cargo test
```

## Environment variables

| Name | Used by | Description |
|---|---|---|
| `UPGRADECHECK_RPC_URL` | CLI, testnet script | Stellar RPC URL used when an input is a contract ID |
| `UPDATE_GOLDEN` | `cargo test --test golden` | Rewrite the expected reports |

See `.env.example`. Upgradecheck does not read `.env` files and needs no keys.

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

## Example contracts

```bash
./scripts/build-fixtures.sh          # rebuild tests/fixtures/wasm
cd examples/counter-upgrade
cargo test                           # upgrade and classification checks on the Soroban host
```

`host-check/tests/classification.rs` pins each storage finding to what the
host does with old data. When you change a rule in `src/diff.rs`, add or update
the matching case there:

```bash
cargo test -p upgradecheck-host-check
```

On Windows with the GNU toolchain, linking these tests fails with `export
ordinal too large`. Use the MSVC toolchain:

```bash
cargo +stable-x86_64-pc-windows-msvc test --target x86_64-pc-windows-msvc
```

## Testnet run

```bash
./scripts/testnet-upgrade.sh
```

It deploys version 1, checks version 2 against the deployed contract ID,
upgrades, migrates and verifies the values. The key is created for the run,
funded by Friendbot and deleted afterwards.

## Layout

| Path | Contents |
|---|---|
| `src/spec.rs` | Read `contractspecv0` |
| `src/source.rs` | Read `#[contracttype]` from Rust source |
| `src/storage.rs` | Select stored types |
| `src/diff.rs` | Classify changes |
| `src/migrate.rs` | Write the migration skeleton |
| `src/fetch.rs` | Fetch Wasm through RPC |
| `src/report.rs` | Verdicts and report formats |
| `tests/` | Synthetic fixtures, golden reports, CLI tests |
| `examples/counter-upgrade/` | Example contracts and the `host-check` classification tests |
