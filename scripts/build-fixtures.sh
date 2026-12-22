#!/usr/bin/env bash
# Build the example contracts with the Stellar CLI and copy the Wasm files used
# by the tests into tests/fixtures/wasm.
set -euo pipefail
cd "$(dirname "$0")/.."
stellar contract build \
  --manifest-path examples/counter-upgrade/Cargo.toml \
  --out-dir tests/fixtures/wasm
