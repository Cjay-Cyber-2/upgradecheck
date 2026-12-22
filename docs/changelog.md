# Changelog

This page mirrors `CHANGELOG.md`.
## [Unreleased]

### Added

- `upgradecheck check` compares the stored types of two Soroban contracts, from local Wasm files or contract IDs, with the verdicts `compatible`, `migration-required`, `breaking` and `inconclusive`.
- `upgradecheck diff-interface` compares public functions, signature types and error enums.
- `upgradecheck migrate` writes a migration skeleton for changed stored types.
- `upgradecheck ci` fails only for the verdicts listed in `--fail-on`.
- Stored type selection through `upgradecheck.toml`, name endings and Rust source (`--old-source`, `--new-source`).
- Fetch of deployed Wasm through Stellar RPC `getLedgerEntries`.
- Text, JSON and Markdown reports.
- Example `counter-upgrade` contracts with upgrade tests on the Soroban host, and a testnet script.
