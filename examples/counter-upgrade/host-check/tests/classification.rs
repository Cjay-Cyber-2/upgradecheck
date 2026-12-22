//! Each test defines an old and a new version of a stored type, observes on
//! the Soroban host what happens to data written by the old version, and checks
//! that Upgradecheck classifies the same change accordingly.
//!
//! * Values: an entry is written with the old type and read back as the new
//!   type, the way contract code does after an upgrade.
//! * Struct decoding: soroban-sdk 28 and newer (used here) unpack stored maps
//!   with the host's sparse unpack, which Upgradecheck calls `tolerant`. soroban-sdk
//!   27 and older used the dense `map_unpack_to_slice`, which Upgradecheck calls
//!   `strict`; [`strict_decodes`] calls that host function directly.
//! * Keys: an entry is written under the old key, then looked up with the new
//!   key.

use std::panic::{AssertUnwindSafe, catch_unwind};

use soroban_sdk::testutils::Address as _;
use soroban_sdk::{
    Address, Env, EnvBase, IntoVal, MapObject, TryFromVal, Val, contract, contractimpl,
    symbol_short,
};
use upgradecheck::diff::{Decoding, Role, Severity};
use upgradecheck::source::{merge_into, parse_sources};
use upgradecheck::spec::ContractSpec;
use upgradecheck::storage::{Config, StorageEntry, StorageKind};
use upgradecheck::{Options, check};

#[contract]
pub struct Probe;

#[contractimpl]
impl Probe {
    pub fn noop() {}
}

/// Define a module with the given items and keep their source text in `SRC`.
macro_rules! version {
    ($name:ident { $($body:tt)* }) => {
        #[allow(dead_code, unused_imports)]
        mod $name {
            use soroban_sdk::{Address, contracttype};
            $($body)*
            pub const SRC: &str = stringify!($($body)*);
        }
    };
}

fn spec(src: &str) -> ContractSpec {
    let mut spec = ContractSpec::default();
    merge_into(&mut spec, parse_sources([("lib.rs", src)]).unwrap()).unwrap();
    spec
}

fn entry(root: &str, role: Role) -> StorageEntry {
    StorageEntry {
        type_name: root.into(),
        old_name: None,
        role: Some(role),
        kind: None,
        old_kind: None,
    }
}

/// The most severe finding Upgradecheck reports for `root` between two sources.
fn classify_with(old: &str, new: &str, e: StorageEntry, decoding: Decoding) -> Severity {
    let cfg = Config {
        heuristics: false,
        storage: vec![e],
        ..Config::default()
    };
    let options = Options {
        include_interface: false,
        decoding: Some(decoding),
    };
    let report = check(&spec(old), &spec(new), &cfg, options);
    assert!(
        report.unverified.is_empty(),
        "unexpected gaps: {:?}",
        report.unverified
    );
    report
        .findings
        .iter()
        .map(|f| f.severity)
        .max()
        .unwrap_or(Severity::Safe)
}

fn classify(old: &str, new: &str, root: &str, role: Role, decoding: Decoding) -> Severity {
    classify_with(old, new, entry(root, role), decoding)
}

/// Write the value built by `store` to persistent storage, then read it back
/// as `N`. `None` means the new contract cannot read the entry.
fn read_back<N>(store: impl FnOnce(&Env) -> Val) -> Option<N>
where
    N: TryFromVal<Env, Val>,
{
    let env = Env::default();
    let id = env.register(Probe, ());
    let key = symbol_short!("entry");
    env.as_contract(&id, || {
        let value = store(&env);
        env.storage().persistent().set(&key, &value);
    });
    // Conversion failures inside the host surface as panics under testutils.
    catch_unwind(AssertUnwindSafe(|| {
        env.as_contract(&id, || {
            let raw: Val = env.storage().persistent().get(&key).unwrap();
            N::try_from_val(&env, &raw).ok()
        })
    }))
    .ok()
    .flatten()
}

/// Whether soroban-sdk 27 and older could unpack the stored struct: the dense
/// host unpack requires the stored field names to equal `fields` exactly.
fn strict_decodes(store: impl FnOnce(&Env) -> Val, fields: &[&str]) -> bool {
    let env = Env::default();
    let map = MapObject::try_from(store(&env)).unwrap();
    let mut keys = fields.to_vec();
    keys.sort();
    let mut vals = vec![Val::VOID.to_val(); keys.len()];
    env.host()
        .map_unpack_to_slice(map, &keys, &mut vals)
        .is_ok()
}

/// Write an entry under the old key and look it up with the new key.
fn key_survives(
    old_key: impl Fn(&Env, &Address) -> Val,
    new_key: impl Fn(&Env, &Address) -> Val,
) -> bool {
    let env = Env::default();
    let id = env.register(Probe, ());
    let user = Address::generate(&env);
    env.as_contract(&id, || {
        env.storage().persistent().set(&old_key(&env, &user), &7u32);
        env.storage().persistent().has(&new_key(&env, &user))
    })
}

use Decoding::{Strict, Tolerant};
use Severity::{Breaking, MigrationRequired, Safe};

// Struct values -------------------------------------------------------------

version!(opt_added_old { #[contracttype] pub struct Rec { pub a: u32 } });
version!(opt_added_new { #[contracttype] pub struct Rec { pub a: u32, pub b: Option<u32> } });

#[test]
fn optional_field_added() {
    let (o, n) = (opt_added_old::SRC, opt_added_new::SRC);
    let store = |e: &Env| opt_added_old::Rec { a: 7 }.into_val(e);
    let read: opt_added_new::Rec = read_back(store).expect("tolerant decoding reads it");
    assert_eq!((read.a, read.b), (7, None));
    assert_eq!(classify(o, n, "Rec", Role::Value, Tolerant), Safe);

    assert!(!strict_decodes(store, &["a", "b"]));
    assert_eq!(
        classify(o, n, "Rec", Role::Value, Strict),
        MigrationRequired
    );
}

version!(req_added_old { #[contracttype] pub struct Rec { pub a: u32 } });
version!(req_added_new { #[contracttype] pub struct Rec { pub a: u32, pub b: u32 } });

#[test]
fn required_field_added() {
    let (o, n) = (req_added_old::SRC, req_added_new::SRC);
    let store = |e: &Env| req_added_old::Rec { a: 7 }.into_val(e);
    assert!(read_back::<req_added_new::Rec>(store).is_none());
    assert!(!strict_decodes(store, &["a", "b"]));
    assert_eq!(
        classify(o, n, "Rec", Role::Value, Tolerant),
        MigrationRequired
    );
    assert_eq!(
        classify(o, n, "Rec", Role::Value, Strict),
        MigrationRequired
    );
}

version!(removed_old { #[contracttype] pub struct Rec { pub a: u32, pub b: u32 } });
version!(removed_new { #[contracttype] pub struct Rec { pub a: u32 } });

#[test]
fn field_removed() {
    let (o, n) = (removed_old::SRC, removed_new::SRC);
    let store = |e: &Env| removed_old::Rec { a: 7, b: 9 }.into_val(e);
    // Tolerant decoding ignores the extra key; `b` is lost on the next write.
    let read: removed_new::Rec = read_back(store).expect("tolerant decoding reads it");
    assert_eq!(read.a, 7);
    assert_eq!(
        classify(o, n, "Rec", Role::Value, Tolerant),
        MigrationRequired
    );

    assert!(!strict_decodes(store, &["a"]));
    assert_eq!(classify(o, n, "Rec", Role::Value, Strict), Breaking);
}

version!(renamed_old { #[contracttype] pub struct Rec { pub a: u32 } });
version!(renamed_new { #[contracttype] pub struct Rec { pub b: Option<u32> } });

#[test]
fn field_renamed() {
    let (o, n) = (renamed_old::SRC, renamed_new::SRC);
    // The entry decodes, but the value under the old name is gone.
    let read: renamed_new::Rec =
        read_back(|e| renamed_old::Rec { a: 7 }.into_val(e)).expect("decodes");
    assert_eq!(read.b, None);
    assert_eq!(classify(o, n, "Rec", Role::Value, Tolerant), Breaking);
}

version!(made_opt_old { #[contracttype] pub struct Rec { pub a: u32 } });
version!(made_opt_new { #[contracttype] pub struct Rec { pub a: Option<u32> } });

#[test]
fn field_made_optional() {
    let (o, n) = (made_opt_old::SRC, made_opt_new::SRC);
    let store = |e: &Env| made_opt_old::Rec { a: 7 }.into_val(e);
    let read: made_opt_new::Rec = read_back(store).expect("decodes");
    assert_eq!(read.a, Some(7));
    assert!(strict_decodes(store, &["a"]));
    assert_eq!(classify(o, n, "Rec", Role::Value, Tolerant), Safe);
    assert_eq!(classify(o, n, "Rec", Role::Value, Strict), Safe);
}

version!(made_req_old { #[contracttype] pub struct Rec { pub a: Option<u32> } });
version!(made_req_new { #[contracttype] pub struct Rec { pub a: u32 } });

#[test]
fn field_made_required() {
    let (o, n) = (made_req_old::SRC, made_req_new::SRC);
    let some: made_req_new::Rec =
        read_back(|e| made_req_old::Rec { a: Some(7) }.into_val(e)).expect("Some decodes");
    assert_eq!(some.a, 7);
    assert!(
        read_back::<made_req_new::Rec>(|e| made_req_old::Rec { a: None }.into_val(e)).is_none()
    );
    assert_eq!(
        classify(o, n, "Rec", Role::Value, Tolerant),
        MigrationRequired
    );
}

version!(widened_old { #[contracttype] pub struct Rec { pub a: u32 } });
version!(widened_new { #[contracttype] pub struct Rec { pub a: u64 } });

#[test]
fn integer_widened() {
    let (o, n) = (widened_old::SRC, widened_new::SRC);
    assert!(read_back::<widened_new::Rec>(|e| widened_old::Rec { a: 7 }.into_val(e)).is_none());
    assert_eq!(classify(o, n, "Rec", Role::Value, Tolerant), Breaking);
}

version!(reorder_old { #[contracttype] pub struct Rec { pub a: u32, pub b: u32 } });
version!(reorder_new { #[contracttype] pub struct Rec { pub b: u32, pub a: u32 } });

#[test]
fn fields_reordered() {
    let (o, n) = (reorder_old::SRC, reorder_new::SRC);
    let store = |e: &Env| reorder_old::Rec { a: 7, b: 9 }.into_val(e);
    let read: reorder_new::Rec = read_back(store).expect("decodes");
    assert_eq!((read.a, read.b), (7, 9));
    assert!(strict_decodes(store, &["b", "a"]));
    assert_eq!(classify(o, n, "Rec", Role::Value, Tolerant), Safe);
    assert_eq!(classify(o, n, "Rec", Role::Value, Strict), Safe);
}

version!(nested_old {
    #[contracttype] pub struct Inner { pub x: u32 }
    #[contracttype] pub struct Rec { pub inner: Inner }
});
version!(nested_new {
    #[contracttype] pub struct Inner { pub x: u32, pub y: u32 }
    #[contracttype] pub struct Rec { pub inner: Inner }
});

#[test]
fn nested_type_changed() {
    let (o, n) = (nested_old::SRC, nested_new::SRC);
    let store = |e: &Env| {
        nested_old::Rec {
            inner: nested_old::Inner { x: 7 },
        }
        .into_val(e)
    };
    assert!(read_back::<nested_new::Rec>(store).is_none());
    assert_eq!(
        classify(o, n, "Rec", Role::Value, Tolerant),
        MigrationRequired
    );
}

// Union and integer enum values ---------------------------------------------

version!(union_old { #[contracttype] pub enum State { Idle, Running(u32) } });
version!(union_added { #[contracttype] pub enum State { Idle, Running(u32), Done } });
version!(union_renamed { #[contracttype] pub enum State { Idle, Active(u32) } });
version!(union_arity { #[contracttype] pub enum State { Idle, Running(u32, u32) } });
version!(union_opt { #[contracttype] pub enum State { Idle, Running(Option<u32>) } });

fn running(e: &Env) -> Val {
    union_old::State::Running(3).into_val(e)
}

#[test]
fn union_variant_added() {
    let read: union_added::State = read_back(running).expect("decodes");
    assert!(matches!(read, union_added::State::Running(3)));
    let severity = classify(
        union_old::SRC,
        union_added::SRC,
        "State",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Safe);
}

#[test]
fn union_variant_renamed() {
    assert!(read_back::<union_renamed::State>(running).is_none());
    let severity = classify(
        union_old::SRC,
        union_renamed::SRC,
        "State",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Breaking);
}

#[test]
fn union_payload_arity_changed() {
    assert!(read_back::<union_arity::State>(running).is_none());
    let severity = classify(
        union_old::SRC,
        union_arity::SRC,
        "State",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Breaking);
}

#[test]
fn union_payload_made_optional() {
    let read: union_opt::State = read_back(running).expect("decodes");
    assert!(matches!(read, union_opt::State::Running(Some(3))));
    let severity = classify(
        union_old::SRC,
        union_opt::SRC,
        "State",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Safe);
}

version!(level_old {
    #[contracttype] #[derive(Clone, Copy, Debug, PartialEq, Eq)] #[repr(u32)]
    pub enum Level { Low = 1, High = 2 }
});
version!(level_renamed {
    #[contracttype] #[derive(Clone, Copy, Debug, PartialEq, Eq)] #[repr(u32)]
    pub enum Level { Low = 1, Top = 2 }
});
version!(level_swapped {
    #[contracttype] #[derive(Clone, Copy, Debug, PartialEq, Eq)] #[repr(u32)]
    pub enum Level { Low = 2, High = 1 }
});
version!(level_removed {
    #[contracttype] #[derive(Clone, Copy, Debug, PartialEq, Eq)] #[repr(u32)]
    pub enum Level { Low = 1 }
});

fn high(e: &Env) -> Val {
    level_old::Level::High.into_val(e)
}

#[test]
fn integer_enum_case_renamed() {
    assert_eq!(read_back(high), Some(level_renamed::Level::Top));
    let severity = classify(
        level_old::SRC,
        level_renamed::SRC,
        "Level",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Safe);
}

#[test]
fn integer_enum_values_swapped() {
    // The stored number now means a different case.
    assert_eq!(read_back(high), Some(level_swapped::Level::Low));
    let severity = classify(
        level_old::SRC,
        level_swapped::SRC,
        "Level",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Breaking);
}

#[test]
fn integer_enum_case_removed() {
    assert_eq!(read_back::<level_removed::Level>(high), None);
    let severity = classify(
        level_old::SRC,
        level_removed::SRC,
        "Level",
        Role::Value,
        Tolerant,
    );
    assert_eq!(severity, Breaking);
}

version!(pair_old { #[contracttype] pub struct Pair(pub u32, pub u32); });
version!(pair_short { #[contracttype] pub struct Pair(pub u32); });
version!(pair_signed { #[contracttype] pub struct Pair(pub u32, pub i32); });

#[test]
fn tuple_struct_changes() {
    let store = |e: &Env| pair_old::Pair(1, 2).into_val(e);
    assert!(read_back::<pair_short::Pair>(store).is_none());
    assert!(read_back::<pair_signed::Pair>(store).is_none());
    let short = classify(
        pair_old::SRC,
        pair_short::SRC,
        "Pair",
        Role::Value,
        Tolerant,
    );
    let signed = classify(
        pair_old::SRC,
        pair_signed::SRC,
        "Pair",
        Role::Value,
        Tolerant,
    );
    assert_eq!((short, signed), (Breaking, Breaking));
}

// Keys ------------------------------------------------------------------------

version!(key_old { #[contracttype] pub enum DataKey { Admin, Count(Address) } });
version!(key_added { #[contracttype] pub enum DataKey { Admin, Count(Address), Paused } });
version!(key_renamed { #[contracttype] pub enum DataKey { Admin, Counter(Address) } });
version!(key_opt { #[contracttype] pub enum DataKey { Admin, Count(Option<Address>) } });

fn old_count(e: &Env, user: &Address) -> Val {
    key_old::DataKey::Count(user.clone()).into_val(e)
}

#[test]
fn key_variant_added() {
    assert!(key_survives(old_count, |e, u| key_added::DataKey::Count(
        u.clone()
    )
    .into_val(e)));
    let severity = classify(key_old::SRC, key_added::SRC, "DataKey", Role::Key, Tolerant);
    assert_eq!(severity, Safe);
}

#[test]
fn key_variant_renamed() {
    assert!(!key_survives(old_count, |e, u| {
        key_renamed::DataKey::Counter(u.clone()).into_val(e)
    }));
    let severity = classify(
        key_old::SRC,
        key_renamed::SRC,
        "DataKey",
        Role::Key,
        Tolerant,
    );
    assert_eq!(severity, Breaking);
}

#[test]
fn key_payload_made_optional() {
    // `Some(x)` is stored exactly like `x`, so existing keys still match.
    assert!(key_survives(old_count, |e, u| key_opt::DataKey::Count(
        Some(u.clone())
    )
    .into_val(e)));
    let severity = classify(key_old::SRC, key_opt::SRC, "DataKey", Role::Key, Tolerant);
    assert_eq!(severity, Safe);
}

version!(skey_old { #[contracttype] pub struct UserKey { pub user: Address } });
version!(skey_added { #[contracttype] pub struct UserKey { pub user: Address, pub tag: Option<u32> } });
version!(skey_opt { #[contracttype] pub struct UserKey { pub user: Option<Address> } });

fn old_user_key(e: &Env, user: &Address) -> Val {
    skey_old::UserKey { user: user.clone() }.into_val(e)
}

#[test]
fn key_struct_optional_field_added() {
    // Even with tolerant decoding the new key carries `tag: void`, so it is a
    // different key.
    let new_key = |e: &Env, u: &Address| {
        skey_added::UserKey {
            user: u.clone(),
            tag: None,
        }
        .into_val(e)
    };
    assert!(!key_survives(old_user_key, new_key));
    let severity = classify(
        skey_old::SRC,
        skey_added::SRC,
        "UserKey",
        Role::Key,
        Tolerant,
    );
    assert_eq!(severity, Breaking);
}

#[test]
fn key_struct_field_made_optional() {
    let new_key = |e: &Env, u: &Address| {
        skey_opt::UserKey {
            user: Some(u.clone()),
        }
        .into_val(e)
    };
    assert!(key_survives(old_user_key, new_key));
    let severity = classify(skey_old::SRC, skey_opt::SRC, "UserKey", Role::Key, Tolerant);
    assert_eq!(severity, Safe);
}

// Storage kind ----------------------------------------------------------------

#[test]
fn storage_kind_changed() {
    let env = Env::default();
    let id = env.register(Probe, ());
    let found = env.as_contract(&id, || {
        let key = key_old::DataKey::Admin;
        env.storage().instance().set(&key, &7u32);
        env.storage().persistent().has(&key)
    });
    assert!(!found);

    let moved = StorageEntry {
        kind: Some(StorageKind::Persistent),
        old_kind: Some(StorageKind::Instance),
        ..entry("DataKey", Role::Key)
    };
    let severity = classify_with(key_old::SRC, key_old::SRC, moved, Tolerant);
    assert_eq!(severity, Breaking);
}
