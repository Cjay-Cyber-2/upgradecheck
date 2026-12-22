# Introduction

Upgradecheck compares two versions of a Soroban contract and tells you whether the
data the old version stored can still be read by the new one.

A Soroban contract is upgraded in place. `update_current_contract` swaps
the code and leaves storage as it is. Stored keys and values are encoded from
`#[contracttype]` definitions, so editing a definition changes how existing
entries are read.

Upgradecheck reads the contract spec inside each Wasm, optionally adds type
definitions from your Rust source, classifies every change and ends with one of
four verdicts and a matching exit code.

| Verdict | Exit code | Meaning |
|---|---|---|
| `compatible` | 0 | No unsafe change among the compared types |
| `migration-required` | 1 | Old entries need to be rewritten |
| `breaking` | 2 | Old entries, or clients, stop working |
| `inconclusive` | 4 | Nothing unsafe was seen, but not everything could be compared |

Exit code 3 means the check did not run: bad arguments, unreadable input or an
RPC error.

Start with [Concepts](concepts.md), then pick a guide.
