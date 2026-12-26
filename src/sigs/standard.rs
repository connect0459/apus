use super::*;

pub(super) fn box_decl() -> StructDecl {
    StructDecl::new(
        0,
        BOX.to_string(),
        vec![Field::new("value".to_string(), false, TypeRef::from("T"))],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

pub(super) fn array_decl() -> StructDecl {
    StructDecl::new(
        0,
        ARRAY.to_string(),
        vec![
            Field::new("count".to_string(), false, TypeRef::from("Int")),
            Field::new("$capacity".to_string(), true, TypeRef::from("Int")),
            Field::new("$buffer".to_string(), true, TypeRef::from("Int")),
        ],
    )
    .with_generics(vec!["Element".to_string()])
    .as_class()
}

pub(super) fn table_fields() -> Vec<Field> {
    vec![
        Field::new("count".to_string(), false, TypeRef::from("Int")),
        Field::new("$used".to_string(), true, TypeRef::from("Int")),
        Field::new("$capacity".to_string(), true, TypeRef::from("Int")),
        Field::new("$entries".to_string(), true, TypeRef::from("Int")),
        Field::new("$table".to_string(), true, TypeRef::from("Int")),
    ]
}

pub(super) fn tuple_decl(count: usize) -> StructDecl {
    let mut generics: Vec<String> = (0..count).map(|i| format!("T{i}")).collect();
    let fields = generics
        .iter()
        .enumerate()
        .map(|(index, generic)| {
            Field::new(index.to_string(), true, TypeRef::from(generic.as_str()))
        })
        .collect();
    generics.extend((0..count).map(|i| format!("L{i}")));
    StructDecl::new(0, format!("$Tuple{count}"), fields).with_generics(generics)
}

pub(super) fn pack_decl(count: usize) -> StructDecl {
    let generics: Vec<String> = (0..count).map(|i| format!("T{i}")).collect();
    let fields = generics
        .iter()
        .enumerate()
        .map(|(index, generic)| {
            Field::new(index.to_string(), false, TypeRef::from(generic.as_str()))
        })
        .collect();
    StructDecl::new(0, format!("$Pack{count}"), fields).with_generics(generics)
}

pub(super) fn weak_cell_decl() -> StructDecl {
    StructDecl::new(
        0,
        "$WeakCell".to_string(),
        vec![
            Field::new(
                "value".to_string(),
                true,
                TypeRef::new("Optional".to_string(), vec![TypeRef::from("T")]),
            )
            .as_weak(),
        ],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

pub(super) fn unowned_cell_decl() -> StructDecl {
    StructDecl::new(
        0,
        "$UnownedCell".to_string(),
        vec![Field::new("value".to_string(), false, TypeRef::from("T")).as_unowned()],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

pub(super) fn meta_decl() -> StructDecl {
    StructDecl::new(
        0,
        META.to_string(),
        vec![Field::new("desc".to_string(), false, TypeRef::from("Int"))],
    )
    .with_generics(vec!["T".to_string()])
}

pub(super) fn string_index_decl() -> StructDecl {
    StructDecl::new(
        0,
        STRING_INDEX.to_string(),
        vec![Field::new(
            "offset".to_string(),
            false,
            TypeRef::from("Int"),
        )],
    )
}

pub(super) fn cell_decl() -> StructDecl {
    StructDecl::new(
        0,
        CELL.to_string(),
        vec![Field::new("value".to_string(), true, TypeRef::from("T"))],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

pub(super) fn dictionary_decl() -> StructDecl {
    StructDecl::new(0, DICTIONARY.to_string(), table_fields())
        .with_generics(vec!["Key".to_string(), "Value".to_string()])
        .as_class()
}

pub(super) fn set_decl() -> StructDecl {
    StructDecl::new(0, SET.to_string(), table_fields())
        .with_generics(vec!["Element".to_string()])
        .as_class()
}

pub(super) fn result_decl() -> EnumDecl {
    EnumDecl::new(
        0,
        RESULT.to_string(),
        vec![
            EnumCaseDecl::new("success".to_string(), vec![TypeRef::from("Value")]),
            EnumCaseDecl::new(
                "failure".to_string(),
                vec![TypeRef::from("Value"), TypeRef::from(ERROR)],
            ),
        ],
    )
    .with_generics(vec!["Value".to_string()])
}

pub(super) fn optional_decl() -> EnumDecl {
    EnumDecl::new(
        0,
        OPTIONAL.to_string(),
        vec![
            EnumCaseDecl::new("none".to_string(), Vec::new()),
            EnumCaseDecl::new("some".to_string(), vec![TypeRef::from("Wrapped")]),
        ],
    )
    .with_generics(vec!["Wrapped".to_string()])
}

pub(super) fn arithmetic_requirement(name: &str) -> Requirement {
    Requirement {
        ret: Ty::Param(0),
        ..operator_requirement(name)
    }
}

pub(super) fn operator_requirement(name: &str) -> Requirement {
    let operand = ParamSig {
        label: None,
        ty: Ty::Param(0),
        inout: false,
        autoclosure: false,
        default: None,
        variadic: false,
        pack: false,
    };
    Requirement {
        name: name.to_string(),
        params: vec![operand.clone(), operand],
        ret: Ty::Bool,
        mutating: false,
        generics: Vec::new(),
        bounds: Vec::new(),
    }
}

pub(super) fn standard_protocols() -> HashMap<String, ProtocolSig> {
    let equatable = ProtocolSig {
        name: EQUATABLE.to_string(),
        requirements: vec![operator_requirement("==")],
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: Vec::new(),
        class_only: false,
    };
    let comparable = ProtocolSig {
        name: COMPARABLE.to_string(),
        requirements: ["<", ">", "<=", ">="]
            .iter()
            .map(|op| operator_requirement(op))
            .collect(),
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: Vec::new(),
        class_only: false,
    };
    let hashable = ProtocolSig {
        name: HASHABLE.to_string(),
        requirements: Vec::new(),
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: vec![EQUATABLE.to_string()],
        class_only: false,
    };
    let numeric = ProtocolSig {
        name: NUMERIC.to_string(),
        requirements: ["+", "-", "*"]
            .iter()
            .map(|op| arithmetic_requirement(op))
            .collect(),
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: Vec::new(),
        class_only: false,
    };
    let error = ProtocolSig {
        name: ERROR.to_string(),
        requirements: Vec::new(),
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: Vec::new(),
        class_only: false,
    };
    let marker = |name: &str, inherits: &[&str]| ProtocolSig {
        name: name.to_string(),
        requirements: Vec::new(),
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: inherits.iter().map(ToString::to_string).collect(),
        class_only: false,
    };
    let encodable = marker(ENCODABLE, &[]);
    let decodable = marker(DECODABLE, &[]);
    let codable = marker(CODABLE, &[ENCODABLE, DECODABLE]);
    let case_iterable = marker(CASE_ITERABLE, &[]);
    [
        equatable,
        comparable,
        hashable,
        numeric,
        error,
        encodable,
        decodable,
        codable,
        case_iterable,
    ]
    .into_iter()
    .map(|p| (p.name.clone(), p))
    .collect()
}
