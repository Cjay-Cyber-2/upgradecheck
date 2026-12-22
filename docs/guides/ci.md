# For CI maintainers

`upgradecheck ci` runs the same comparison as `check` and returns a non-zero code
only for the verdicts in `--fail-on`. The default is
`breaking,migration-required,inconclusive`.

```yaml
# .github/workflows/upgrade-check.yml
name: upgrade check
on: pull_request
jobs:
  upgradecheck:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: wasm32v1-none
      - uses: stellar/stellar-cli@v27.1.0 # match your soroban-sdk version
      - run: cargo install --locked --git https://github.com/Cjay-Cyber-2/upgradecheck
      - run: stellar contract build
      - run: |
          upgradecheck ci \
            --old deployed/my_contract.wasm \
            --new target/wasm32v1-none/release/my_contract.wasm \
            --old-source deployed/src \
            --new-source src \
            --format markdown >> "$GITHUB_STEP_SUMMARY"
```

This assumes the deployed Wasm and its source are kept under `deployed/`. To
compare against the live contract, pass its ID to `--old` and set
`UPGRADECHECK_RPC_URL` from a repository variable or secret.

Error messages show only the scheme and host of the RPC URL.
