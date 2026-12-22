//! Read the `contractspecv0` custom section of a Soroban contract Wasm and
//! turn it into a simple, comparable model.

use std::collections::BTreeMap;
use std::io::Cursor;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use stellar_xdr::{
    Limited, Limits, ReadXdr, ScMetaEntry, ScSpecEntry, ScSpecTypeDef, ScSpecUdtUnionCaseV0,
    WriteXdr,
};

/// Name of the Wasm custom section that holds the contract spec.
pub const SPEC_SECTION: &str = "contractspecv0";
/// Name of the Wasm custom section that holds contract metadata.
pub const META_SECTION: &str = "contractmetav0";
/// Metadata key under which soroban-sdk records its own version.
pub const SDK_VERSION_KEY: &str = "rssdkver";

/// A function argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Arg {
    pub name: String,
    pub ty: String,
}

/// A public contract function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Function {
    pub inputs: Vec<Arg>,
    /// Rendered return type; `void` when the function returns nothing.
    pub output: String,
}

/// A field of a `#[contracttype]` struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Field {
    pub name: String,
    pub ty: String,
}

/// A case of a `#[contracttype]` union (a Rust enum, possibly with payloads).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnionCase {
    pub name: String,
    /// Payload types; empty for a unit variant.
    pub types: Vec<String>,
}

/// The shape of a user-defined type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeDef {
    /// Struct encoded as a map keyed by field name.
    Struct { fields: Vec<Field> },
    /// Enum with payloads, encoded as a vector whose first item is the case symbol.
    Union { cases: Vec<UnionCase> },
    /// C-like `#[repr(u32)]` enum, encoded as a `u32`.
    Enum { cases: Vec<(String, u32)> },
}

impl TypeDef {
    pub fn kind_name(&self) -> &'static str {
        match self {
            TypeDef::Struct { .. } => "struct",
            TypeDef::Union { .. } => "union",
            TypeDef::Enum { .. } => "enum",
        }
    }
}

/// A parsed contract spec.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ContractSpec {
    pub functions: BTreeMap<String, Function>,
    pub types: BTreeMap<String, TypeDef>,
    /// Error enums (`#[contracterror]`): name to `(case, code)` pairs.
    pub errors: BTreeMap<String, Vec<(String, u32)>>,
    /// soroban-sdk version recorded in the Wasm metadata, if any.
    pub sdk_version: Option<String>,
    /// True once type definitions from Rust source were merged in.
    pub from_source: bool,
}

impl ContractSpec {
    /// Major version of the soroban-sdk that built the contract.
    pub fn sdk_major(&self) -> Option<u32> {
        self.sdk_version.as_deref()?.split('.').next()?.parse().ok()
    }

    /// True when the spec may omit stored types: soroban-sdk 28 and newer keep
    /// only the types reachable from the public interface and events.
    pub fn may_omit_types(&self) -> bool {
        !self.from_source && self.sdk_major().is_some_and(|v| v >= 28)
    }
}

/// Render a spec type as a stable, human readable string.
pub fn render_type(t: &ScSpecTypeDef) -> String {
    match t {
        ScSpecTypeDef::Val => "val".into(),
        ScSpecTypeDef::Bool => "bool".into(),
        ScSpecTypeDef::Void => "void".into(),
        ScSpecTypeDef::Error => "error".into(),
        ScSpecTypeDef::U32 => "u32".into(),
        ScSpecTypeDef::I32 => "i32".into(),
        ScSpecTypeDef::U64 => "u64".into(),
        ScSpecTypeDef::I64 => "i64".into(),
        ScSpecTypeDef::Timepoint => "timepoint".into(),
        ScSpecTypeDef::Duration => "duration".into(),
        ScSpecTypeDef::U128 => "u128".into(),
        ScSpecTypeDef::I128 => "i128".into(),
        ScSpecTypeDef::U256 => "u256".into(),
        ScSpecTypeDef::I256 => "i256".into(),
        ScSpecTypeDef::Bytes => "bytes".into(),
        ScSpecTypeDef::String => "string".into(),
        ScSpecTypeDef::Symbol => "symbol".into(),
        ScSpecTypeDef::Address => "address".into(),
        ScSpecTypeDef::MuxedAddress => "muxed_address".into(),
        ScSpecTypeDef::Option(o) => format!("Option<{}>", render_type(&o.value_type)),
        ScSpecTypeDef::Result(r) => format!(
            "Result<{}, {}>",
            render_type(&r.ok_type),
            render_type(&r.error_type)
        ),
        ScSpecTypeDef::Vec(v) => format!("Vec<{}>", render_type(&v.element_type)),
        ScSpecTypeDef::Map(m) => format!(
            "Map<{}, {}>",
            render_type(&m.key_type),
            render_type(&m.value_type)
        ),
        ScSpecTypeDef::Tuple(t) => {
            let items: Vec<String> = t.value_types.iter().map(render_type).collect();
            format!("({})", items.join(", "))
        }
        ScSpecTypeDef::BytesN(b) => format!("BytesN<{}>", b.n),
        ScSpecTypeDef::Udt(u) => u.name.to_utf8_string_lossy(),
    }
}

/// Concatenate the payloads of every custom section called `name` in a Wasm
/// module. Returns `None` when there is no such section.
pub fn custom_section(wasm: &[u8], name: &str) -> Result<Option<Vec<u8>>> {
    if wasm.len() < 8 || &wasm[0..4] != b"\0asm" {
        bail!("not a WebAssembly module (missing \\0asm magic)");
    }
    let mut pos = 8usize;
    let mut out: Option<Vec<u8>> = None;
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let (size, n) = read_leb_u32(&wasm[pos..]).context("invalid section size")?;
        pos += n;
        let end = pos
            .checked_add(size as usize)
            .filter(|e| *e <= wasm.len())
            .context("section extends past end of module")?;
        if id == 0 {
            let body = &wasm[pos..end];
            let (name_len, n) = read_leb_u32(body).context("invalid custom section name")?;
            let name_end = n
                .checked_add(name_len as usize)
                .filter(|e| *e <= body.len())
                .context("custom section name out of bounds")?;
            if &body[n..name_end] == name.as_bytes() {
                out.get_or_insert_default()
                    .extend_from_slice(&body[name_end..]);
            }
        }
        pos = end;
    }
    Ok(out)
}

fn read_leb_u32(buf: &[u8]) -> Option<(u32, usize)> {
    let mut result: u64 = 0;
    for (i, b) in buf.iter().enumerate().take(5) {
        result |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return u32::try_from(result).ok().map(|v| (v, i + 1));
        }
    }
    None
}

fn write_leb_u32(mut v: u32, out: &mut Vec<u8>) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn push_custom_section(wasm: &mut Vec<u8>, name: &str, payload: &[u8]) {
    let mut body = Vec::new();
    write_leb_u32(name.len() as u32, &mut body);
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(payload);
    wasm.push(0);
    write_leb_u32(body.len() as u32, wasm);
    wasm.extend(body);
}

/// Build a minimal Wasm module that only carries a `contractspecv0` section and,
/// optionally, a soroban-sdk version in `contractmetav0`.
///
/// Used to generate test fixtures; the module has no code and cannot be executed.
pub fn build_spec_wasm(entries: &[ScSpecEntry], sdk_version: Option<&str>) -> Result<Vec<u8>> {
    let mut payload = Vec::new();
    for e in entries {
        payload.extend(e.to_xdr(Limits::none())?);
    }
    let mut wasm = b"\0asm\x01\0\0\0".to_vec();
    push_custom_section(&mut wasm, SPEC_SECTION, &payload);
    if let Some(v) = sdk_version {
        let meta = ScMetaEntry::ScMetaV0(stellar_xdr::ScMetaV0 {
            key: SDK_VERSION_KEY.try_into()?,
            val: v.try_into()?,
        });
        push_custom_section(&mut wasm, META_SECTION, &meta.to_xdr(Limits::none())?);
    }
    Ok(wasm)
}

/// Parse raw spec XDR (a concatenation of `ScSpecEntry`) into a [`ContractSpec`].
pub fn parse_spec_xdr(bytes: &[u8]) -> Result<ContractSpec> {
    let mut limited = Limited::new(Cursor::new(bytes), Limits::none());
    let mut spec = ContractSpec::default();
    for entry in ScSpecEntry::read_xdr_iter(&mut limited) {
        match entry.context("invalid ScSpecEntry in contract spec")? {
            ScSpecEntry::FunctionV0(f) => {
                let output = f
                    .outputs
                    .first()
                    .map(render_type)
                    .unwrap_or_else(|| "void".into());
                let inputs = f
                    .inputs
                    .iter()
                    .map(|i| Arg {
                        name: i.name.to_utf8_string_lossy(),
                        ty: render_type(&i.type_),
                    })
                    .collect();
                spec.functions
                    .insert(f.name.to_utf8_string_lossy(), Function { inputs, output });
            }
            ScSpecEntry::UdtStructV0(s) => {
                let fields = s
                    .fields
                    .iter()
                    .map(|f| Field {
                        name: f.name.to_utf8_string_lossy(),
                        ty: render_type(&f.type_),
                    })
                    .collect();
                spec.types
                    .insert(s.name.to_utf8_string_lossy(), TypeDef::Struct { fields });
            }
            ScSpecEntry::UdtUnionV0(u) => {
                let cases = u
                    .cases
                    .iter()
                    .map(|c| match c {
                        ScSpecUdtUnionCaseV0::VoidV0(v) => UnionCase {
                            name: v.name.to_utf8_string_lossy(),
                            types: vec![],
                        },
                        ScSpecUdtUnionCaseV0::TupleV0(t) => UnionCase {
                            name: t.name.to_utf8_string_lossy(),
                            types: t.type_.iter().map(render_type).collect(),
                        },
                    })
                    .collect();
                spec.types
                    .insert(u.name.to_utf8_string_lossy(), TypeDef::Union { cases });
            }
            ScSpecEntry::UdtEnumV0(e) => {
                let cases = e
                    .cases
                    .iter()
                    .map(|c| (c.name.to_utf8_string_lossy(), c.value))
                    .collect();
                spec.types
                    .insert(e.name.to_utf8_string_lossy(), TypeDef::Enum { cases });
            }
            ScSpecEntry::UdtErrorEnumV0(e) => {
                let cases = e
                    .cases
                    .iter()
                    .map(|c| (c.name.to_utf8_string_lossy(), c.value))
                    .collect();
                spec.errors.insert(e.name.to_utf8_string_lossy(), cases);
            }
            ScSpecEntry::EventV0(_) => {}
        }
    }
    Ok(spec)
}

/// Read the soroban-sdk version from the contract metadata, if present.
fn read_sdk_version(wasm: &[u8]) -> Result<Option<String>> {
    let Some(bytes) = custom_section(wasm, META_SECTION)? else {
        return Ok(None);
    };
    let mut limited = Limited::new(Cursor::new(bytes.as_slice()), Limits::none());
    for entry in ScMetaEntry::read_xdr_iter(&mut limited) {
        let ScMetaEntry::ScMetaV0(m) = entry.context("invalid contract metadata")?;
        if m.key.to_utf8_string_lossy() == SDK_VERSION_KEY {
            return Ok(Some(m.val.to_utf8_string_lossy()));
        }
    }
    Ok(None)
}

/// Read the contract spec and soroban-sdk version out of Wasm bytes.
pub fn read_spec(wasm: &[u8]) -> Result<ContractSpec> {
    let Some(bytes) = custom_section(wasm, SPEC_SECTION)? else {
        bail!("no `{SPEC_SECTION}` custom section found: is this a Soroban contract Wasm?");
    };
    let mut spec = parse_spec_xdr(&bytes)?;
    spec.sdk_version = read_sdk_version(wasm)?;
    Ok(spec)
}

/// Every type string used by a type definition.
pub fn type_strings(def: &TypeDef) -> Vec<&str> {
    match def {
        TypeDef::Struct { fields } => fields.iter().map(|f| f.ty.as_str()).collect(),
        TypeDef::Union { cases } => cases
            .iter()
            .flat_map(|c| c.types.iter().map(String::as_str))
            .collect(),
        TypeDef::Enum { .. } => vec![],
    }
}

/// Identifiers that appear in a rendered type string.
pub fn idents(rendered: &str) -> impl Iterator<Item = &str> {
    rendered
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|s| !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()))
}

/// Type names that [`render_type`] produces for host types.
pub const BUILTIN_TYPES: [&str; 25] = [
    "val",
    "bool",
    "void",
    "error",
    "u32",
    "i32",
    "u64",
    "i64",
    "timepoint",
    "duration",
    "u128",
    "i128",
    "u256",
    "i256",
    "bytes",
    "string",
    "symbol",
    "address",
    "muxed_address",
    "Option",
    "Result",
    "Vec",
    "Map",
    "BytesN",
    "Error",
];

/// Names of the user-defined types a type definition refers to, whether or not
/// their definitions are known (sorted, deduplicated).
pub fn referenced_udts(def: &TypeDef) -> Vec<String> {
    let mut found: Vec<String> = type_strings(def)
        .into_iter()
        .flat_map(idents)
        .filter(|i| !BUILTIN_TYPES.contains(i))
        .map(str::to_string)
        .collect();
    found.sort();
    found.dedup();
    found
}
