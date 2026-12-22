# For contract developers

## Before an upgrade

1. Keep the source of the deployed version, for example a git tag, and check it
   out next to your working copy:

   ```bash
   git worktree add ../deployed v1.0.0
   ```

2. Build the new contract with `stellar contract build`.
3. Compare. `--old` takes a `.wasm` file or a deployed contract ID.

   ```bash
   upgradecheck check \
     --old C... --rpc-url https://soroban-testnet.stellar.org \
     --new target/wasm32v1-none/release/my_contract.wasm \
     --old-source ../deployed/contracts/my_contract/src \
     --new-source contracts/my_contract/src
   ```

4. Read the `unverified` lines. Add an `upgradecheck.toml` entry for stored types
   whose names Upgradecheck does not pick up, and `ignore` the ones you never store.

## When a migration is required

```bash
upgradecheck migrate --old old.wasm --new new.wasm \
  --old-source ../deployed/src --new-source src \
  --out src/migrate.rs
```

The file holds a copy of each old definition with an `Old` suffix and a
conversion function for structs and unions. Every value Upgradecheck cannot derive is
a `todo!()`. You write the admin-only `migrate` function that reads each old
entry, converts it and writes it back, because only your contract knows which
keys exist.

Then test on the Soroban host: register the old Wasm, write data, upload the new
Wasm, upgrade, migrate and read the data back.
`examples/counter-upgrade/v2/tests/upgrade.rs` shows the full test.

## Moving data between storage kinds

Upgradecheck learns about storage kinds from `upgradecheck.toml` only. Set both `old_kind`
and `kind` when you move a type, and it is reported as `storage-kind-changed`.
