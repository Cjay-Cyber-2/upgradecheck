# Rust library

The command line is a thin layer over the `upgradecheck` crate.

```rust
use upgradecheck::{Options, check, spec::read_spec, storage::Config};

let old = read_spec(&std::fs::read("old.wasm")?)?;
let new = read_spec(&std::fs::read("new.wasm")?)?;
let report = check(&old, &new, &Config::default(), Options::default());
println!("{}", report.verdict.as_str());
```

| Item | Purpose |
|---|---|
| `spec::read_spec` | Parse the contract spec and SDK version from Wasm bytes |
| `source::read_source`, `source::merge_into` | Add type definitions from Rust source |
| `fetch::fetch_wasm` | Download a deployed contract's Wasm through RPC |
| `storage::Config` | Contents of `upgradecheck.toml` |
| `check`, `check_interface` | Produce a `report::Report` |
| `migrate::generate` | Migration skeleton for a report |

Run `cargo doc --open` for the full API.
