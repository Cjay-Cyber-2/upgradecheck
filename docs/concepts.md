# Concepts

## How stored data is encoded

The examples below use the contract in `examples/counter-upgrade`.

| Rust | Stored as |
|---|---|
| `DataKey::Count(user)` | a vector: the symbol `Count`, then the address |
| `CounterConfig { step: 5, label }` | a map with the symbol keys `label` and `step` |
| `#[repr(u32)]` enum | a `u32` |
| tuple struct | a vector of its elements |

Names matter. Variants and struct fields are stored by name, so reordering them
is harmless and renaming them is not.

## A worked upgrade

Version 1 is deployed with `step = 5`. A user calls `increment` twice. Storage
now holds:

| Key | Value | Storage |
|---|---|---|
| `Settings` | `{ label: "counter", step: u32 5 }` | instance |
| `Count(user)` | `u32 10` | persistent |
| `Admin` | the admin address | instance |

### Version 2: add a required field

```rust
pub struct CounterConfig {
    pub step: u32,
    pub label: Symbol,
    pub limit: u32,   // new
}
```

The stored map has 2 keys and the new type has 3. Calls that read `Settings`
fail until a `migrate` function rewrites it. Upgradecheck reports `field-added` and
the verdict `migration-required`. After `migrate(100)`, `step()` returns 5, the
user's count is still 10 and the next `increment` returns 15.

### Version 2, renamed and widened

```rust
pub enum DataKey { Admin, Settings, Counter(Address) }  // was Count
pub struct CounterConfig { pub step: u64, pub label: Symbol }  // was u32
```

`get(user)` now looks up `Counter(user)`. No such entry exists, so it returns 0
where the user had 10, without an error. With 1,000 users there are 1,000
`Count` entries and all of them are missed in the same way. `step` is stored as
`u32 5`, which is a different value type from `u64 5`, so reading `Settings`
fails. The verdict is `breaking`.

Both cases run on the Soroban host in
`examples/counter-upgrade/v2/tests/upgrade.rs`.

## Which types are stored

The contract spec lists types but does not say which of them are stored.
Upgradecheck selects them from three places:

1. `[[storage]]` entries in `upgradecheck.toml`.
2. Name endings: `Key`, `Storage`, `State`, `Config`, `Data`.
3. Every type that a selected type refers to.

soroban-sdk 28 and newer keep only types reachable from the public interface
and events in the spec. Storage-only types such as `DataKey` then have to come
from source, through `--old-source` and `--new-source`.

When Upgradecheck cannot see a stored type, it says so in an `unverified` line and
the verdict is at best `inconclusive`.

## Struct decoding

How the new contract reads an old struct depends on its soroban-sdk version,
which Upgradecheck takes from the new Wasm.

| New contract built with | Field missing from the stored map | Extra field in the stored map |
|---|---|---|
| soroban-sdk 27 and older (`strict`) | decode fails, also for `Option` | decode fails |
| soroban-sdk 28 and newer (`tolerant`) | reads as void: `None` for `Option`, decode fails for other types | ignored |

Keys are matched byte for byte, so adding or removing any field of a struct
used in a key is `breaking` with either version.
