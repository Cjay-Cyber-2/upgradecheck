# Upgradecheck

[![ci](https://github.com/Cjay-Cyber-2/upgradecheck/actions/workflows/ci.yml/badge.svg)](https://github.com/Cjay-Cyber-2/upgradecheck/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

Checks that a new Soroban contract Wasm can still read the storage of the
deployed version, and writes a migration skeleton when it cannot.

## Why this matters on Stellar

A Soroban contract is upgraded in place: `update_current_contract` replaces
the code and keeps the storage. Keys and values are encoded from
`#[contracttype]` definitions, by field and variant **name**. Renaming a variant,
widening a `u32` to `u64` or adding a required field changes how existing ledger
entries are read. Upgradecheck compares the two versions before you upgrade.

## Install

```bash
cargo install --locked --git https://github.com/Cjay-Cyber-2/upgradecheck
```

Needs Rust 1.88 or newer.

## Quick start

From a clone of this repository:

```bash
cargo run -- check \
  --old tests/fixtures/wasm/upgradecheck_counter_v1.wasm \
  --new tests/fixtures/wasm/upgradecheck_counter_v2.wasm \
  --old-source examples/counter-upgrade/v1/src \
  --new-source examples/counter-upgrade/v2/src \
  --config examples/counter-upgrade/upgradecheck.toml
```

```text
verdict: migration-required
struct decoding of new version: tolerant
storage types: CounterConfig (value, config), DataKey (key, config)
[migration-required] storage/field-added: field `limit: u32` added to `CounterConfig`
    hint: Old entries lack this field and fail to decode. Migrate them, or make the field an Option.
[safe] storage/variant-added: variant `DataKey::Paused` added
```

The exit code is 1. Against a deployed contract, pass its ID as `--old`:

```bash
upgradecheck check --old C... --rpc-url https://soroban-testnet.stellar.org --new new.wasm
```

## Commands

| Command | Purpose |
|---|---|
| `upgradecheck check` | Compare stored types |
| `upgradecheck diff-interface` | Compare public functions, their types and error enums |
| `upgradecheck migrate` | Write a Rust migration skeleton |
| `upgradecheck ci` | `check`, failing only for the verdicts in `--fail-on` |

| Exit code | Meaning |
|---|---|
| 0 | `compatible` |
| 1 | `migration-required` |
| 2 | `breaking` |
| 3 | Usage, input or RPC error |
| 4 | `inconclusive`: nothing unsafe seen, but not everything could be compared |

All flags: [command line reference](docs/reference/cli.md).

## Configuration

`upgradecheck.toml` is optional. It lists stored types that names alone do not reveal.

```toml
[[storage]]
type = "Position"
role = "value"
kind = "persistent"
```

| Setting | Description |
|---|---|
| `upgradecheck.toml` | [Configuration reference](docs/reference/configuration.md) |
| `UPGRADECHECK_RPC_URL` | Stellar RPC URL, used when an input is a contract ID |

## How it works

```
old Wasm (file or contract ID) ─┐                      ┌─ report: text, JSON, Markdown
                                ├─ contract spec ─ diff ┼─ exit code
new Wasm ───────────────────────┘        ▲             └─ migration skeleton
                         Rust source, upgradecheck.toml
```

soroban-sdk 28 and newer keep only interface and event types in the spec, so
pass `--old-source` and `--new-source` to compare storage-only types such as
`DataKey`.

## Examples

`examples/counter-upgrade` holds three contracts and a classification check:

- `v1`: the deployed version
- `v2`: adds a required `limit` field and a `migrate` function
- `v2-breaking`: renames a key variant and widens `step` to `u64`
- `host-check`: 23 tests that write data with an old `#[contracttype]`, read it
  back with the new one on the Soroban host, and assert that Upgradecheck reports the
  matching severity for the same pair of definitions

`cargo test` in that folder runs the upgrades on the Soroban host.
`./scripts/testnet-upgrade.sh` runs the v2 upgrade on testnet.

## Documentation

The full documentation is in [docs/](docs/README.md): concepts with worked
examples, guides for contract developers, CI maintainers and reviewers,
reference and developer guide.

## Compatibility

| | |
|---|---|
| Input | Soroban contract Wasm with a `contractspecv0` section |
| XDR | `stellar-xdr` 30.0.0 |
| Example contracts | `soroban-sdk` 29.0.1, built with Stellar CLI 27.1.0 |

## What has been verified

Run on 2026-12-16:

- Format, Clippy with warnings denied, tests and the release build of the CLI.
- The minimum Rust version, 1.88, with `cargo check`.
- The upgrade tests of the example contracts and the 23 `host-check`
  classification tests on the Soroban host (Windows, MSVC toolchain).
- `scripts/testnet-upgrade.sh` on testnet: deploy v1, check v2 against the deployed
  contract ID (`migration-required`), upgrade, see `step()` fail, migrate and read
  `step = 5`, `count = 10`.

The GitHub Actions workflow runs these checks on Linux, apart from the testnet script.

## Current limitations

- Stored types are chosen from `upgradecheck.toml`, name endings and type references.
  Storage calls in the source are not scanned yet.
- A move between storage kinds is reported only when `upgradecheck.toml` sets
  `old_kind` and `kind`.
- Upgradecheck does not list or read the entries that exist on chain.
- Contract events are not compared.
- `migrate` writes conversions for structs with named fields and for unions.
  Other shapes get a `todo!()`, and you write the function that reads and writes
  the entries.

## Related tools

- `stellar contract info interface` in the Stellar CLI prints the spec of one contract.
- [soroban-upgrades](https://github.com/bielcarpi/soroban-upgrades) checks upgrades against storage schema files and their history.
- [sorob-inspect](https://github.com/bomniop/sorob-inspect) inspects Wasm files and diffs their structure and spec.

## Security

No private keys are needed. See [SECURITY.md](SECURITY.md).

## Maintainer

[@Cjay-Cyber-2](https://github.com/Cjay-Cyber-2)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Wave issues](docs/wave-issues.md).

[![Contributors](https://contrib.rocks/image?repo=Cjay-Cyber-2/upgradecheck)](https://github.com/Cjay-Cyber-2/upgradecheck/graphs/contributors)

## License

Apache-2.0, see [LICENSE](LICENSE).
