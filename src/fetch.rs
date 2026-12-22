//! Fetch deployed contract Wasm through Stellar RPC `getLedgerEntries`.

use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use stellar_xdr::{
    ContractDataDurability, ContractExecutable, Hash, LedgerEntryData, LedgerKey,
    LedgerKeyContractCode, LedgerKeyContractData, Limits, ReadXdr, ScAddress, ScVal, WriteXdr,
};

/// True when `s` looks like a contract strkey (`C...`, 56 characters).
pub fn looks_like_contract_id(s: &str) -> bool {
    s.len() == 56 && s.starts_with('C') && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Scheme and host of an RPC URL. Providers often put API keys in the path,
/// query or user info, so error messages show only this part.
fn endpoint(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    format!("{scheme}://{host}")
}

fn rpc_call(rpc_url: &str, method: &str, params: Value) -> Result<Value> {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let mut resp = agent
        .post(rpc_url)
        .send_json(&body)
        .with_context(|| format!("RPC request to {} failed", endpoint(rpc_url)))?;
    let v: Value = resp
        .body_mut()
        .read_json()
        .context("RPC response is not JSON")?;
    if let Some(err) = v.get("error") {
        bail!("RPC error from {method}: {err}");
    }
    v.get("result")
        .cloned()
        .ok_or_else(|| anyhow!("RPC response has no result"))
}

fn get_entry(rpc_url: &str, key: &LedgerKey) -> Result<Option<LedgerEntryData>> {
    let key_b64 = key.to_xdr_base64(Limits::none())?;
    let result = rpc_call(rpc_url, "getLedgerEntries", json!({"keys": [key_b64]}))?;
    let Some(entry) = result
        .get("entries")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    else {
        return Ok(None);
    };
    let xdr = entry
        .get("xdr")
        .and_then(Value::as_str)
        .context("entry has no xdr field")?;
    // `xdr` is a LedgerEntryData in current RPC versions.
    let data = LedgerEntryData::from_xdr_base64(xdr, Limits::none())
        .context("cannot decode ledger entry data")?;
    Ok(Some(data))
}

/// Resolve a contract ID to its Wasm hash via the contract instance entry.
pub fn fetch_wasm_hash(rpc_url: &str, contract_id: &str) -> Result<Hash> {
    let address = ScAddress::from_str(contract_id)
        .map_err(|e| anyhow!("invalid contract ID `{contract_id}`: {e}"))?;
    if !matches!(address, ScAddress::Contract(_)) {
        bail!("`{contract_id}` is not a contract address (expected C...)");
    }
    let key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: address,
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
    });
    let data = get_entry(rpc_url, &key)?
        .with_context(|| format!("contract {contract_id} not found on this network"))?;
    let LedgerEntryData::ContractData(cd) = data else {
        bail!("unexpected ledger entry type for contract instance");
    };
    let ScVal::ContractInstance(inst) = cd.val else {
        bail!("contract data entry is not a contract instance");
    };
    match inst.executable {
        ContractExecutable::Wasm(h) => Ok(h),
        ContractExecutable::StellarAsset => {
            bail!("{contract_id} is a Stellar Asset Contract; it has no Wasm to check")
        }
        ContractExecutable::ExternalRef(_) => {
            bail!("{contract_id} uses an external executable reference; there is no Wasm to check")
        }
    }
}

/// Fetch the Wasm bytes for a Wasm hash.
pub fn fetch_wasm_by_hash(rpc_url: &str, hash: &Hash) -> Result<Vec<u8>> {
    let key = LedgerKey::ContractCode(LedgerKeyContractCode { hash: hash.clone() });
    let data = get_entry(rpc_url, &key)?.context("contract code entry not found (archived?)")?;
    let LedgerEntryData::ContractCode(code) = data else {
        bail!("unexpected ledger entry type for contract code");
    };
    Ok(code.code.to_vec())
}

/// Fetch the deployed Wasm of a contract by its `C...` ID.
pub fn fetch_wasm(rpc_url: &str, contract_id: &str) -> Result<Vec<u8>> {
    let hash = fetch_wasm_hash(rpc_url, contract_id)?;
    fetch_wasm_by_hash(rpc_url, &hash)
}

#[cfg(test)]
mod tests {
    use super::endpoint;

    #[test]
    fn endpoint_drops_credentials() {
        assert_eq!(
            endpoint("https://user:pw@rpc.example.com:8000/v1/KEY?token=KEY"),
            "https://rpc.example.com:8000"
        );
        assert_eq!(endpoint("localhost:8000/rpc"), "http://localhost:8000");
    }
}
