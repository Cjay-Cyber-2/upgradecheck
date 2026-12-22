//! Run the real upgrade on the Soroban host, using the compiled Wasm files in
//! `tests/fixtures/wasm` (rebuild them with `scripts/build-fixtures.sh`).

use soroban_sdk::{Address, Bytes, Env, testutils::Address as _};
use upgradecheck_counter_v2::CounterClient;

const V1: &[u8] = include_bytes!("../../../../tests/fixtures/wasm/upgradecheck_counter_v1.wasm");
const V2: &[u8] = include_bytes!("../../../../tests/fixtures/wasm/upgradecheck_counter_v2.wasm");
const V2_BREAKING: &[u8] =
    include_bytes!("../../../../tests/fixtures/wasm/upgradecheck_counter_v2_breaking.wasm");

/// Deploy version 1 and give one user a count of 10.
fn deployed(env: &Env) -> (CounterClient<'_>, Address) {
    env.mock_all_auths();
    let admin = Address::generate(env);
    let id = env.register(V1, (&admin, 5u32));
    let client = CounterClient::new(env, &id);
    let user = Address::generate(env);
    client.increment(&user);
    client.increment(&user);
    (client, user)
}

fn upgrade_to(env: &Env, client: &CounterClient, wasm: &[u8]) {
    let hash = env
        .deployer()
        .upload_contract_wasm(Bytes::from_slice(env, wasm));
    client.upgrade(&hash);
}

#[test]
fn old_settings_fail_to_decode_until_migrated() {
    let env = Env::default();
    let (client, user) = deployed(&env);
    upgrade_to(&env, &client, V2);

    assert!(client.try_step().is_err(), "old settings must not decode");
    client.migrate(&100);

    assert_eq!(client.step(), 5);
    assert_eq!(client.get(&user), 10);
    assert_eq!(client.increment(&user), 15);
}

#[test]
fn migrate_runs_only_once() {
    let env = Env::default();
    let (client, _) = deployed(&env);
    upgrade_to(&env, &client, V2);
    client.migrate(&100);
    assert!(client.try_migrate(&1).is_err());
}

#[test]
fn breaking_upgrade_loses_data() {
    let env = Env::default();
    let (client, user) = deployed(&env);
    upgrade_to(&env, &client, V2_BREAKING);

    // The renamed key variant makes the count unreachable, without any error.
    assert_eq!(client.get(&user), 0);
    // The widened field no longer decodes.
    assert!(client.try_step().is_err());
}
