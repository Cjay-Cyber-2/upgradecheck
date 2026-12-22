# Upgradecheck repository notes

Upgradecheck is a Rust CLI and library that checks whether a new Soroban contract Wasm
keeps storage compatible with the deployed one.

- Layout and commands: [docs/developer-guide.md](docs/developer-guide.md)
- Change classification: `src/diff.rs`, documented in [docs/reference/findings.md](docs/reference/findings.md)
- Planned work: [docs/wave-issues.md](docs/wave-issues.md)

Before a pull request, run `cargo fmt --all -- --check`,
`cargo clippy --all-targets -- -D warnings` and `cargo test`.

Keep documentation in step with behaviour. Never commit secrets. Use testnet or
local networks only.
