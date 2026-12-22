//! Counter, a deliberately unsafe version 2. Do not deploy.
//!
//! * `DataKey::Count` is renamed to `DataKey::Counter`: every user's count is
//!   silently lost, because variants are encoded by name.
//! * `CounterConfig::step` widens from `u32` to `u64`: the stored settings no
//!   longer decode.
#![no_std]

use soroban_sdk::{
    Address, BytesN, ContractExecutable, Env, Symbol, contract, contractimpl, contracttype,
};

#[contracttype]
pub enum DataKey {
    Admin,
    Settings,
    Counter(Address),
}

#[contracttype]
pub struct CounterConfig {
    pub step: u64,
    pub label: Symbol,
}

#[contract]
pub struct Counter;

#[contractimpl]
impl Counter {
    pub fn get(env: Env, user: Address) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::Counter(user))
            .unwrap_or(0)
    }

    pub fn step(env: Env) -> u64 {
        let settings: CounterConfig = env.storage().instance().get(&DataKey::Settings).unwrap();
        settings.step
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }
}
