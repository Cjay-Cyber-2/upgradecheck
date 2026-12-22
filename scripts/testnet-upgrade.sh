#!/usr/bin/env bash
# Run the whole upgrade on Stellar testnet: deploy the example v1 contract,
# check v2 against the deployed contract ID, upgrade it and migrate.
#
# Needs the Stellar CLI. It creates a throwaway key, funds it with Friendbot and
# keeps it in a temporary directory that is removed on exit.
set -euo pipefail
cd "$(dirname "$0")/.."

rpc="${UPGRADECHECK_RPC_URL:-https://soroban-testnet.stellar.org}"
wasm=tests/fixtures/wasm
config=$(mktemp -d)
trap 'rm -rf "$config"' EXIT

stellar_() { stellar --config-dir "$config" "$@"; }
invoke() { stellar_ contract invoke --id "$id" --source upgradecheck-admin --network testnet -- "$@"; }

stellar_ keys generate upgradecheck-admin --network testnet --fund
admin=$(stellar_ keys address upgradecheck-admin)

echo "== deploy version 1"
id=$(stellar_ contract deploy --wasm "$wasm/upgradecheck_counter_v1.wasm" \
  --source upgradecheck-admin --network testnet -- --admin "$admin" --step 5)
echo "contract: $id"
invoke increment --user "$admin"
invoke increment --user "$admin"

echo "== check version 2 against the deployed contract"
status=0
cargo run --quiet -- check \
  --old "$id" --rpc-url "$rpc" \
  --new "$wasm/upgradecheck_counter_v2.wasm" \
  --old-source examples/counter-upgrade/v1/src \
  --new-source examples/counter-upgrade/v2/src \
  --config examples/counter-upgrade/upgradecheck.toml || status=$?
if [ "$status" -ne 1 ]; then
  echo "expected exit code 1 (migration-required), got $status" >&2
  exit 1
fi

echo "== upgrade"
hash=$(stellar_ contract upload --wasm "$wasm/upgradecheck_counter_v2.wasm" \
  --source upgradecheck-admin --network testnet)
invoke upgrade --new_wasm_hash "$hash"

echo "== the old settings do not decode yet"
if invoke step; then
  echo "expected step() to fail before migrate()" >&2
  exit 1
fi

echo "== migrate"
invoke migrate --limit 100
step=$(invoke step)
count=$(invoke get --user "$admin")
echo "step=$step count=$count"
[ "$step" = 5 ] && [ "$count" = 10 ]
echo "OK: https://stellar.expert/explorer/testnet/contract/$id"
