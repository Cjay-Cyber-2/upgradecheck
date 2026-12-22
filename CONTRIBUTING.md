# Contributing to Upgradecheck

## Prerequisites

- Rust 1.88 or newer
- For the example contracts: the [Stellar CLI](https://developers.stellar.org/docs/tools/cli) and the `wasm32v1-none` target

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

When you change the example contracts:

```bash
./scripts/build-fixtures.sh
cd examples/counter-upgrade && cargo test
```

## Pull requests

1. Keep each pull request to one issue and write `Closes #<number>` in it.
2. Add a case to `tests/common/mod.rs` when you change classification rules.
3. Refresh expected reports with `UPDATE_GOLDEN=1 cargo test --test golden` when the change is intended, and check the diff.
4. Use commit messages like `type(scope): description`.
5. Do not commit keys, seed phrases or `.env` files. Use local Wasm or testnet, never mainnet.

## Issues

Planned work is listed in [docs/wave-issues.md](docs/wave-issues.md). Report security problems as described in [SECURITY.md](SECURITY.md).
