# Findings and verdicts

The verdict is the most severe finding. If nothing is unsafe but an
`unverified` line exists, the verdict is `inconclusive`.

## Storage

| Code | Severity |
|---|---|
| `type-added`, `variant-added`, `enum-case-added`, `enum-case-renamed` | safe |
| `field-made-optional` | safe |
| `optional-field-added` (tolerant decoding) | safe |
| `field-added` | migration-required |
| `field-removed` | breaking (strict), migration-required (tolerant) |
| `field-made-required` | migration-required in a value, breaking in a key |
| `tuple-element-changed`, `variant-payload-changed` | safe when only made `Option`, otherwise migration-required or breaking |
| `field-renamed`, `field-type-changed` | breaking |
| `key-field-added`, `key-field-removed` | breaking |
| `variant-removed`, `variant-arity-changed` | breaking |
| `enum-value-removed`, `enum-value-changed` | breaking |
| `type-removed`, `type-kind-changed`, `tuple-arity-changed` | breaking |
| `storage-kind-changed` | breaking |

Each storage row is backed by a test in
`examples/counter-upgrade/host-check/tests/classification.rs` that writes a
value or key with the old definition and reads it with the new one on the
Soroban host (soroban-sdk 29). `strict` rows are checked with the dense host
unpack that soroban-sdk 27 and older use.

## Interface and errors

Reported by `diff-interface`, and by other commands with `--include-interface`.

| Code | Severity |
|---|---|
| `function-added`, `argument-renamed`, `error-case-added`, `error-enum-added` | safe |
| `function-removed`, `function-arity-changed` | breaking |
| `argument-type-changed`, `return-type-changed` | breaking |
| `error-enum-removed`, `error-case-removed`, `error-code-changed` | breaking |

Changes to types used in function signatures use the storage codes with the
scope `interface`, and anything that is not safe is breaking there.

## JSON report

```json
{
  "verdict": "migration-required",
  "struct_decoding": "tolerant",
  "storage_types": [{ "name": "DataKey", "origin": "config", "role": "key" }],
  "findings": [
    {
      "scope": "storage",
      "severity": "migration-required",
      "code": "field-added",
      "subject": "CounterConfig",
      "message": "field `limit: u32` added to `CounterConfig`",
      "hint": "..."
    }
  ],
  "unverified": []
}
```
