# For reviewers and auditors

To review an upgrade you need the deployed contract ID, the proposed Wasm and,
for contracts built with soroban-sdk 28 or newer, both source trees.

```bash
upgradecheck check --old C... --rpc-url <rpc> --new proposed.wasm \
  --old-source old/src --new-source new/src --include-interface \
  --format markdown
```

Read the report in this order:

1. **Stored types compared.** Each has a role (`key` or `value`) and an origin
   (`config`, `heuristic` or `referenced`). Check the list against the contract.
2. **Findings**, most severe first. See [Findings](../reference/findings.md).
3. **Unverified lines.** Each names something that was not compared.

Upgradecheck fails if a source definition differs from the same definition in the
Wasm spec. Types that the spec omits cannot be cross-checked this way, so build
both Wasm files from the source you pass in.

Upgradecheck compares type definitions. It does not check how the code uses storage,
authorization, or anything else an audit covers.
