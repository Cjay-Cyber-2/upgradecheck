# Configuration

`upgradecheck.toml` is optional. Unknown keys and duplicate types are rejected.

```toml
heuristics = true
extra_suffixes = ["Record"]
ignore = ["ViewData"]

[[storage]]
type = "DataKey"
role = "key"
kind = "persistent"

[[storage]]
type = "Position"
old_name = "Holding"
old_kind = "instance"
kind = "persistent"
```

| Key | Default | Meaning |
|---|---|---|
| `heuristics` | `true` | Select types whose names end in `Key`, `Storage`, `State`, `Config` or `Data` |
| `extra_suffixes` | `[]` | More name endings to select |
| `ignore` | `[]` | Types that are never stored |
| `storage.type` | required | Name of a stored type |
| `storage.role` | from the name | `key` or `value`; names ending in `Key` are keys |
| `storage.kind` | none | `instance`, `persistent` or `temporary` in the new version |
| `storage.old_kind` | none | Kind in the old version; set it when the data moved |
| `storage.old_name` | none | Former name of a renamed Rust type |
