# Command line

| Command | Purpose |
|---|---|
| `upgradecheck check` | Compare stored types |
| `upgradecheck diff-interface` | Compare public functions, their types and error enums |
| `upgradecheck migrate` | Write a Rust migration skeleton |
| `upgradecheck ci` | `check`, failing only for the verdicts in `--fail-on` |

## Inputs (all commands)

| Flag | Description |
|---|---|
| `--old` | `.wasm` file or contract ID (`C...`) of the deployed version |
| `--new` | `.wasm` file or contract ID of the new version |
| `--rpc-url` | Stellar RPC URL for contract IDs; env `UPGRADECHECK_RPC_URL` |
| `--old-source`, `--new-source` | Rust file or directory the Wasm was built from. `target/` and `tests/` directories are skipped |

## `check`, `ci` and `migrate`

| Flag | Description |
|---|---|
| `--config` | Path to `upgradecheck.toml`; `./upgradecheck.toml` is used when present |
| `--include-interface` | Count interface and error-code findings in the verdict |
| `--struct-decoding strict\|tolerant` | Override the decoding inferred from the new Wasm |

## Output

| Flag | Commands | Description |
|---|---|---|
| `--format text\|json\|markdown` | `check`, `ci`, `diff-interface` | Report format, default `text` |
| `--fail-on <list>` | `ci` | Comma separated verdicts that fail the run |
| `--out <file>` | `migrate` | File to write; standard output when omitted |
| `--force` | `migrate` | Replace an existing `--out` file |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | `compatible`; for `ci`, a verdict not in `--fail-on`; for `migrate`, a skeleton was produced |
| 1 | `migration-required` |
| 2 | `breaking` |
| 3 | Usage, input or RPC error |
| 4 | `inconclusive` |
