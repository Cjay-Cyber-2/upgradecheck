//! Counter, version 2: a safe upgrade that needs a migration.
//!
//! * `CounterConfig` gains a required `limit` field, so the stored settings must
//!   be rewritten once with [`Counter::migrate`].
//! * `DataKey::Paused` is a new variant, which is safe on its own.
#![no_std]

use soroban_sdk::{
    Address, BytesN, ContractExecutable, Env, Symbol, contract, contracterror, contractimpl,
    contracttype, panic_with_error,
};

#[contracterror]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    AlreadyMigrated = 1,
    LimitReached = 2,
    Paused = 3,
}

#[contracttype]
pub enum DataKey {
    Admin,
    Settings,
    Count(Address),
    Paused,
}

#[contracttype]
pub struct CounterConfig {
    pub step: u32,
    pub label: Symbol,
    pub limit: u32,
}

/// The version 1 shape of `CounterConfig`, kept only to read old data.
#[contracttype]
pub struct CounterConfigV1 {
    pub step: u32,
    pub label: Symbol,
}

#[contract]
pub struct Counter;

fn settings(env: &Env) -> CounterConfig {
    env.storage().instance().get(&DataKey::Settings).unwrap()
}

fn require_admin(env: &Env) {
    let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
    admin.require_auth();
}

#[contractimpl]
impl Counter {
    pub fn __constructor(env: Env, admin: Address, step: u32) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(
            &DataKey::Settings,
            &CounterConfig {
                step,
                label: Symbol::new(&env, "counter"),
                limit: u32::MAX,
            },
        );
    }

    /// Rewrite the version 1 settings. Run once, right after the upgrade.
    pub fn migrate(env: Env, limit: u32) {
        require_admin(&env);
        // soroban-sdk 28+ reads a missing key as void, which is not a valid
        // u32, so check for the old shape through the raw map.
        let stored: soroban_sdk::Map<Symbol, soroban_sdk::Val> =
            env.storage().instance().get(&DataKey::Settings).unwrap();
        if stored.contains_key(Symbol::new(&env, "limit")) {
            panic_with_error!(&env, Error::AlreadyMigrated);
        }
        let old: CounterConfigV1 = env.storage().instance().get(&DataKey::Settings).unwrap();
        env.storage().instance().set(
            &DataKey::Settings,
            &CounterConfig {
                step: old.step,
                label: old.label,
                limit,
            },
        );
    }

    pub fn increment(env: Env, user: Address) -> u32 {
        user.require_auth();
        if env.storage().instance().has(&DataKey::Paused) {
            panic_with_error!(&env, Error::Paused);
        }
        let config = settings(&env);
        let key = DataKey::Count(user);
        let next = env.storage().persistent().get(&key).unwrap_or(0u32) + config.step;
        if next > config.limit {
            panic_with_error!(&env, Error::LimitReached);
        }
        env.storage().persistent().set(&key, &next);
        next
    }

    pub fn pause(env: Env) {
        require_admin(&env);
        env.storage().instance().set(&DataKey::Paused, &true);
    }

    pub fn get(env: Env, user: Address) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::Count(user))
            .unwrap_or(0)
    }

    pub fn step(env: Env) -> u32 {
        settings(&env).step
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        require_admin(&env);
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }
}
