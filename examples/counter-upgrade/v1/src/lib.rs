//! Counter, version 1: the contract that is "already deployed".
#![no_std]

use soroban_sdk::{
    Address, BytesN, ContractExecutable, Env, Symbol, contract, contractimpl, contracttype,
    symbol_short,
};

#[contracttype]
pub enum DataKey {
    Admin,
    Settings,
    Count(Address),
}

#[contracttype]
pub struct CounterConfig {
    pub step: u32,
    pub label: Symbol,
}

#[contract]
pub struct Counter;

fn settings(env: &Env) -> CounterConfig {
    env.storage().instance().get(&DataKey::Settings).unwrap()
}

#[contractimpl]
impl Counter {
    pub fn __constructor(env: Env, admin: Address, step: u32) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(
            &DataKey::Settings,
            &CounterConfig {
                step,
                label: symbol_short!("counter"),
            },
        );
    }

    pub fn increment(env: Env, user: Address) -> u32 {
        user.require_auth();
        let key = DataKey::Count(user);
        let next = env.storage().persistent().get(&key).unwrap_or(0u32) + settings(&env).step;
        env.storage().persistent().set(&key, &next);
        next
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
        let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }
}
