//! Fixture model shared by the integration tests and `examples/gen_fixtures.rs`.
//!
//! The fixtures are Wasm modules that contain only a `contractspecv0` section,
//! which is all Upgradecheck reads. `v1` is the deployed contract; every other case
//! is a `v2` that applies exactly one kind of change.
#![allow(dead_code, clippy::type_complexity)]

use stellar_xdr::{
    ScSpecEntry, ScSpecFunctionInputV0, ScSpecFunctionV0, ScSpecTypeBytesN, ScSpecTypeDef,
    ScSpecTypeUdt, ScSpecUdtEnumCaseV0, ScSpecUdtEnumV0, ScSpecUdtErrorEnumCaseV0,
    ScSpecUdtErrorEnumV0, ScSpecUdtStructFieldV0, ScSpecUdtStructV0, ScSpecUdtUnionCaseTupleV0,
    ScSpecUdtUnionCaseV0, ScSpecUdtUnionCaseVoidV0, ScSpecUdtUnionV0,
};

pub type Ty = ScSpecTypeDef;

pub fn udt(name: &str) -> Ty {
    Ty::Udt(ScSpecTypeUdt {
        name: name.try_into().unwrap(),
    })
}

pub fn bytes_n(n: u32) -> Ty {
    Ty::BytesN(ScSpecTypeBytesN { n })
}

#[derive(Clone, Default)]
pub struct Model {
    /// soroban-sdk version written into the metadata section.
    pub sdk: Option<&'static str>,
    pub funcs: Vec<(String, Vec<(String, Ty)>, Option<Ty>)>,
    pub structs: Vec<(String, Vec<(String, Ty)>)>,
    pub unions: Vec<(String, Vec<(String, Vec<Ty>)>)>,
    pub enums: Vec<(String, Vec<(String, u32)>)>,
    pub errors: Vec<(String, Vec<(String, u32)>)>,
}

impl Model {
    pub fn to_entries(&self) -> Vec<ScSpecEntry> {
        let mut out = Vec::new();
        for (name, inputs, output) in &self.funcs {
            out.push(ScSpecEntry::FunctionV0(ScSpecFunctionV0 {
                doc: "".try_into().unwrap(),
                name: name.as_str().try_into().unwrap(),
                inputs: inputs
                    .iter()
                    .map(|(n, t)| ScSpecFunctionInputV0 {
                        doc: "".try_into().unwrap(),
                        name: n.as_str().try_into().unwrap(),
                        type_: t.clone(),
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
                outputs: output
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            }));
        }
        for (name, fields) in &self.structs {
            out.push(ScSpecEntry::UdtStructV0(ScSpecUdtStructV0 {
                doc: "".try_into().unwrap(),
                lib: "".try_into().unwrap(),
                name: name.as_str().try_into().unwrap(),
                fields: fields
                    .iter()
                    .map(|(n, t)| ScSpecUdtStructFieldV0 {
                        doc: "".try_into().unwrap(),
                        name: n.as_str().try_into().unwrap(),
                        type_: t.clone(),
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            }));
        }
        for (name, cases) in &self.unions {
            out.push(ScSpecEntry::UdtUnionV0(ScSpecUdtUnionV0 {
                doc: "".try_into().unwrap(),
                lib: "".try_into().unwrap(),
                name: name.as_str().try_into().unwrap(),
                cases: cases
                    .iter()
                    .map(|(n, tys)| {
                        if tys.is_empty() {
                            ScSpecUdtUnionCaseV0::VoidV0(ScSpecUdtUnionCaseVoidV0 {
                                doc: "".try_into().unwrap(),
                                name: n.as_str().try_into().unwrap(),
                            })
                        } else {
                            ScSpecUdtUnionCaseV0::TupleV0(ScSpecUdtUnionCaseTupleV0 {
                                doc: "".try_into().unwrap(),
                                name: n.as_str().try_into().unwrap(),
                                type_: tys.clone().try_into().unwrap(),
                            })
                        }
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            }));
        }
        for (name, cases) in &self.enums {
            out.push(ScSpecEntry::UdtEnumV0(ScSpecUdtEnumV0 {
                doc: "".try_into().unwrap(),
                lib: "".try_into().unwrap(),
                name: name.as_str().try_into().unwrap(),
                cases: cases
                    .iter()
                    .map(|(n, v)| ScSpecUdtEnumCaseV0 {
                        doc: "".try_into().unwrap(),
                        name: n.as_str().try_into().unwrap(),
                        value: *v,
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            }));
        }
        for (name, cases) in &self.errors {
            out.push(ScSpecEntry::UdtErrorEnumV0(ScSpecUdtErrorEnumV0 {
                doc: "".try_into().unwrap(),
                lib: "".try_into().unwrap(),
                name: name.as_str().try_into().unwrap(),
                cases: cases
                    .iter()
                    .map(|(n, v)| ScSpecUdtErrorEnumCaseV0 {
                        doc: "".try_into().unwrap(),
                        name: n.as_str().try_into().unwrap(),
                        value: *v,
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            }));
        }
        out
    }

    pub fn to_wasm(&self) -> Vec<u8> {
        upgradecheck::spec::build_spec_wasm(&self.to_entries(), self.sdk).unwrap()
    }

    pub fn struct_mut(&mut self, name: &str) -> &mut Vec<(String, Ty)> {
        &mut self.structs.iter_mut().find(|s| s.0 == name).unwrap().1
    }
    pub fn union_mut(&mut self, name: &str) -> &mut Vec<(String, Vec<Ty>)> {
        &mut self.unions.iter_mut().find(|s| s.0 == name).unwrap().1
    }
    pub fn enum_mut(&mut self, name: &str) -> &mut Vec<(String, u32)> {
        &mut self.enums.iter_mut().find(|s| s.0 == name).unwrap().1
    }
}

fn s(x: &str) -> String {
    x.to_string()
}

/// The deployed contract.
pub fn v1() -> Model {
    Model {
        sdk: Some("27.0.0"),
        funcs: vec![
            (s("init"), vec![(s("admin"), Ty::Address)], None),
            (s("increment"), vec![], Some(Ty::U32)),
            (s("get"), vec![], Some(Ty::U32)),
        ],
        structs: vec![
            (
                s("Config"),
                vec![
                    (s("admin"), Ty::Address),
                    (s("fee"), Ty::U32),
                    (s("origin"), udt("Position")),
                ],
            ),
            (s("Position"), vec![(s("x"), Ty::U32), (s("y"), Ty::U32)]),
        ],
        unions: vec![(
            s("DataKey"),
            vec![
                (s("Admin"), vec![]),
                (s("Balance"), vec![Ty::Address]),
                (s("Counter"), vec![]),
            ],
        )],
        enums: vec![(s("Status"), vec![(s("Active"), 0), (s("Paused"), 1)])],
        errors: vec![(
            s("Error"),
            vec![(s("NotInitialized"), 1), (s("Unauthorized"), 2)],
        )],
    }
}

/// Every `v2` case: name and the model after exactly one change.
pub fn cases() -> Vec<(&'static str, Model)> {
    let mut out: Vec<(&'static str, Model)> = Vec::new();
    let mut add = |name: &'static str, f: &dyn Fn(&mut Model)| {
        let mut m = v1();
        f(&mut m);
        out.push((name, m));
    };

    add("identical", &|_| {});
    add("variant_added", &|m| {
        m.union_mut("DataKey").push((s("Pending"), vec![Ty::U32]));
    });
    add("variant_renamed", &|m| {
        m.union_mut("DataKey")[2].0 = s("Count");
    });
    add("variant_removed", &|m| {
        m.union_mut("DataKey").pop();
    });
    add("variant_arity", &|m| {
        m.union_mut("DataKey")[1].1.push(Ty::U32);
    });
    add("field_added", &|m| {
        m.struct_mut("Config").push((s("paused"), Ty::Bool));
    });
    add("field_removed", &|m| {
        m.struct_mut("Config").pop();
        m.struct_mut("Config").pop();
        m.struct_mut("Config").push((s("origin"), udt("Position")));
    });
    add("field_renamed", &|m| {
        m.struct_mut("Config")[1].0 = s("fee_bps");
    });
    add("field_widened", &|m| {
        m.struct_mut("Config")[1].1 = Ty::U64;
    });
    add("referenced_type_changed", &|m| {
        m.struct_mut("Position")[0].1 = Ty::I32;
    });
    add("enum_value_removed", &|m| {
        m.enum_mut("Status").pop();
    });
    add("enum_renamed", &|m| {
        m.enum_mut("Status")[1].0 = s("Frozen");
    });
    add("enum_case_added", &|m| {
        m.enum_mut("Status").push((s("Closed"), 2));
    });
    add("type_removed", &|m| {
        m.unions.clear();
        m.unions.push((s("Other"), vec![(s("A"), vec![])]));
    });
    add("kind_changed", &|m| {
        m.enums.clear();
        m.structs.push((s("Status"), vec![(s("active"), Ty::Bool)]));
    });
    add("function_added", &|m| {
        m.funcs.push((s("decrement"), vec![], Some(Ty::U32)));
    });
    add("function_removed", &|m| {
        m.funcs.pop();
    });
    add("argument_type_changed", &|m| {
        m.funcs[0].1[0].1 = Ty::String;
    });
    add("return_type_changed", &|m| {
        m.funcs[1].2 = Some(Ty::U64);
    });
    add("error_code_changed", &|m| {
        m.errors[0].1[1].1 = 5;
    });
    add("error_case_added", &|m| {
        m.errors[0].1.push((s("Paused"), 3));
    });
    out
}
