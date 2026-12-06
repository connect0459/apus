use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::ast::{
    AliasDecl, Constraint, Decl, EnumCaseDecl, EnumDecl, Expr, ExtensionDecl, Field, FuncDecl,
    MAX_TUPLE, ProtocolDecl, StructDecl, TypeRef, WhereRequirement, composition_members,
};
use crate::items::operator_of_function;
use crate::tir::{TExpr, TFunc, TStruct};
use crate::types::{EnumId, StructId, Ty};

pub const PRINT: &str = "print";
pub const FATAL_ERROR: &str = "fatalError";

#[derive(Debug, Clone, PartialEq)]
pub struct CheckError {
    line: u32,
    message: String,
}

impl CheckError {
    pub(crate) fn at(line: u32, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

fn validate_where(extension: &ExtensionDecl, generics: &[String]) -> CResult<()> {
    for requirement in extension.requirements() {
        if !generics.contains(&requirement.name().to_string()) {
            return Err(CheckError::at(
                extension.line(),
                format!(
                    "'{}' is not a type parameter of '{}'",
                    requirement.name(),
                    extension.type_name()
                ),
            ));
        }
    }
    Ok(())
}

fn identity(generics: &[String]) -> Vec<Ty> {
    (0..generics.len()).map(Ty::Param).collect()
}

const HEADER_FIELDS: [&str; 4] = ["$class", "$rc", "$drop", "$unowned"];

pub const BOX: &str = "$Box";
pub const ARRAY: &str = "Array";
pub const CELL: &str = "$Cell";
pub const CELL_DEF: usize = 4;
pub const TUPLE_DEF: usize = 5;
pub const WEAK_CELL_DEF: usize = TUPLE_DEF + MAX_TUPLE - 1;
pub const UNOWNED_CELL_DEF: usize = WEAK_CELL_DEF + 1;
pub const META: &str = "$Meta";
pub const META_DEF: usize = UNOWNED_CELL_DEF + 1;
pub const STRING_INDEX: &str = "String.Index";
pub const STRING_INDEX_DEF: usize = META_DEF + 1;
pub const DICTIONARY: &str = "Dictionary";
pub const SET: &str = "Set";
pub const DICT_COUNT: usize = 4;
pub const DICT_USED: usize = 5;
pub const DICT_CAPACITY: usize = 6;
pub const DICT_ENTRIES: usize = 7;
pub const DICT_TABLE: usize = 8;
pub const HASH: &str = "$hash";
pub const KEYS: &str = "$keys";
pub const ZIP: &str = "$zip";
pub const ENTRIES: &str = "$entries";
pub const RANGE: &str = "$range";
pub const CHARACTERS: &str = "$characters";
pub const ENUMERATED: &str = "$enumerated";
pub const FROM_PAIRS: &str = "$fromPairs";
pub const TO_SET: &str = "$toset";
pub const REPEATING: &str = "$repeating";
pub const VALUES: &str = "$values";
pub const EQUAL: &str = "$equal";
pub const CONTAINS: &str = "$contains";
pub const SPLIT: &str = "$split";
pub const JOINED: &str = "$joined";
pub const ARRAY_TEXT: &str = "$arrayText";
pub const ARRAY_COUNT: usize = 4;
pub const ARRAY_CAPACITY: usize = 5;
pub const ARRAY_BUFFER: usize = 6;
pub const OPTIONAL: &str = "Optional";
pub const NONE_CASE: usize = 0;
pub const SOME_CASE: usize = 1;

fn box_decl() -> StructDecl {
    StructDecl::new(
        0,
        BOX.to_string(),
        vec![Field::new("value".to_string(), false, TypeRef::from("T"))],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

fn array_decl() -> StructDecl {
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

fn table_fields() -> Vec<Field> {
    vec![
        Field::new("count".to_string(), false, TypeRef::from("Int")),
        Field::new("$used".to_string(), true, TypeRef::from("Int")),
        Field::new("$capacity".to_string(), true, TypeRef::from("Int")),
        Field::new("$entries".to_string(), true, TypeRef::from("Int")),
        Field::new("$table".to_string(), true, TypeRef::from("Int")),
    ]
}

fn tuple_decl(count: usize) -> StructDecl {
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

fn weak_cell_decl() -> StructDecl {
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

fn unowned_cell_decl() -> StructDecl {
    StructDecl::new(
        0,
        "$UnownedCell".to_string(),
        vec![Field::new("value".to_string(), false, TypeRef::from("T")).as_unowned()],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

fn meta_decl() -> StructDecl {
    StructDecl::new(
        0,
        META.to_string(),
        vec![Field::new("desc".to_string(), false, TypeRef::from("Int"))],
    )
    .with_generics(vec!["T".to_string()])
}

fn string_index_decl() -> StructDecl {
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

fn cell_decl() -> StructDecl {
    StructDecl::new(
        0,
        CELL.to_string(),
        vec![Field::new("value".to_string(), true, TypeRef::from("T"))],
    )
    .with_generics(vec!["T".to_string()])
    .as_class()
}

fn dictionary_decl() -> StructDecl {
    StructDecl::new(0, DICTIONARY.to_string(), table_fields())
        .with_generics(vec!["Key".to_string(), "Value".to_string()])
        .as_class()
}

fn set_decl() -> StructDecl {
    StructDecl::new(0, SET.to_string(), table_fields())
        .with_generics(vec!["Element".to_string()])
        .as_class()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conformer {
    Class(Ty),
    Boxed { value: Ty, boxed: Ty },
}

fn result_decl() -> EnumDecl {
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

fn optional_decl() -> EnumDecl {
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

const ALIAS_DEPTH_LIMIT: usize = 32;

fn substitute_type(tr: &TypeRef, generics: &[String], args: &[TypeRef]) -> TypeRef {
    if tr.args().is_empty()
        && let Some(at) = generics.iter().position(|g| g == tr.name())
    {
        return args[at].clone();
    }
    TypeRef::new(
        tr.name().to_string(),
        tr.args()
            .iter()
            .map(|arg| substitute_type(arg, generics, args))
            .collect(),
    )
}

pub const CONTEXT_MARK: &str = "$owner:";
pub const SELF_MARK: &str = "$self:";
pub const ANY: &str = "Any";
pub const ANY_OBJECT: &str = "AnyObject";
pub const ERROR: &str = "Error";
pub const RESULT: &str = "$Result";
pub const SUCCESS_CASE: usize = 0;
pub const FAILURE_CASE: usize = 1;
pub const EQUATABLE: &str = "Equatable";
pub const COMPARABLE: &str = "Comparable";
pub const SELF_TYPE: &str = "Self";

pub type CResult<T> = Result<T, CheckError>;

#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    name: String,
    params: Vec<ParamSig>,
    ret: Ty,
    mutating: bool,
}

impl Requirement {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn params(&self) -> &[ParamSig] {
        &self.params
    }

    pub fn ret(&self) -> Ty {
        self.ret
    }

    pub fn is_mutating(&self) -> bool {
        self.mutating
    }
}

#[derive(Debug, Clone)]
pub struct MethodCandidate {
    member: String,
    params: Vec<ParamSig>,
    generics: usize,
}

impl MethodCandidate {
    pub fn new(member: String, params: Vec<ParamSig>, generics: usize) -> Self {
        Self {
            member,
            params,
            generics,
        }
    }

    pub fn member(&self) -> &str {
        &self.member
    }

    pub fn params(&self) -> &[ParamSig] {
        &self.params
    }

    pub fn generics(&self) -> usize {
        self.generics
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProtocolSig {
    name: String,
    requirements: Vec<Requirement>,
    associated: Vec<String>,
    associated_bounds: Vec<Vec<String>>,
    inherits: Vec<String>,
    class_only: bool,
}

impl ProtocolSig {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn requirements(&self) -> &[Requirement] {
        &self.requirements
    }

    pub fn associated(&self) -> &[String] {
        &self.associated
    }

    pub fn requirement(&self, name: &str) -> Option<&Requirement> {
        self.requirements.iter().find(|r| r.name == name)
    }
}

fn operator_requirement(name: &str) -> Requirement {
    let operand = ParamSig {
        label: None,
        ty: Ty::Param(0),
        inout: false,
        default: None,
        variadic: false,
    };
    Requirement {
        name: name.to_string(),
        params: vec![operand.clone(), operand],
        ret: Ty::Bool,
        mutating: false,
    }
}

fn standard_protocols() -> HashMap<String, ProtocolSig> {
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
    let error = ProtocolSig {
        name: ERROR.to_string(),
        requirements: Vec::new(),
        associated: Vec::new(),
        associated_bounds: Vec::new(),
        inherits: Vec::new(),
        class_only: false,
    };
    [equatable, comparable, error]
        .into_iter()
        .map(|p| (p.name.clone(), p))
        .collect()
}

fn basic_type(name: &str) -> Option<Ty> {
    match name {
        "Int" => Some(Ty::Int),
        "Bool" => Some(Ty::Bool),
        "String" => Some(Ty::Str),
        "Character" | "UnicodeScalar" => Some(Ty::Char),
        _ => None,
    }
}

fn shown_name(name: &str) -> String {
    if name.starts_with('$') {
        name.to_string()
    } else {
        name.replace('$', ".")
    }
}

pub fn bound_includes(bound: &[String], protocol: &str) -> bool {
    bound
        .iter()
        .any(|have| have == protocol || (protocol == EQUATABLE && have == COMPARABLE))
}

pub type Scope = [(String, Ty)];

pub fn scope_of(generics: &[String]) -> Vec<(String, Ty)> {
    generics
        .iter()
        .enumerate()
        .map(|(index, name)| (name.clone(), Ty::Param(index)))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParamSig {
    label: Option<String>,
    ty: Ty,
    inout: bool,
    default: Option<Expr>,
    variadic: bool,
}

impl ParamSig {
    pub fn new(label: Option<String>, ty: Ty) -> Self {
        Self {
            label,
            ty,
            inout: false,
            default: None,
            variadic: false,
        }
    }

    pub fn is_variadic(&self) -> bool {
        self.variadic
    }

    pub fn default(&self) -> Option<&Expr> {
        self.default.as_ref()
    }

    pub fn is_inout(&self) -> bool {
        self.inout
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn ty(&self) -> Ty {
        self.ty
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FuncSig {
    generics: Vec<String>,
    bounds: Vec<Vec<String>>,
    fixed: Vec<(usize, Ty)>,
    params: Vec<ParamSig>,
    ret: Ty,
    receiver: bool,
    mutating: bool,
    thrown: Option<Ty>,
    rewrites: Vec<(Ty, Ty)>,
    projected_bounds: Vec<(Ty, Vec<String>)>,
}

impl FuncSig {
    pub fn throws(&self) -> Option<Ty> {
        self.thrown
    }

    pub fn rewrites(&self) -> &[(Ty, Ty)] {
        &self.rewrites
    }

    pub fn projected_bounds(&self) -> &[(Ty, Vec<String>)] {
        &self.projected_bounds
    }

    pub fn new(
        generics: Vec<String>,
        bounds: Vec<Vec<String>>,
        params: Vec<ParamSig>,
        ret: Ty,
    ) -> Self {
        Self {
            generics,
            bounds,
            fixed: Vec::new(),
            params,
            ret,
            receiver: false,
            mutating: false,
            thrown: None,
            rewrites: Vec::new(),
            projected_bounds: Vec::new(),
        }
    }

    pub fn fixed(&self) -> &[(usize, Ty)] {
        &self.fixed
    }

    pub fn preset(&self) -> Vec<Option<Ty>> {
        let mut preset = vec![None; self.generics.len()];
        for (index, ty) in &self.fixed {
            preset[*index] = Some(*ty);
        }
        preset
    }

    pub fn has_receiver(&self) -> bool {
        self.receiver
    }

    pub fn is_mutating(&self) -> bool {
        self.mutating
    }

    pub fn generics(&self) -> &[String] {
        &self.generics
    }

    pub fn bounds(&self) -> &[Vec<String>] {
        &self.bounds
    }

    pub fn params(&self) -> &[ParamSig] {
        &self.params
    }

    pub fn ret(&self) -> Ty {
        self.ret
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldSig {
    name: String,
    ty: Ty,
    mutable: bool,
    unowned: bool,
    weak: bool,
}

impl FieldSig {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn ty(&self) -> Ty {
        self.ty
    }

    pub fn is_mutable(&self) -> bool {
        self.mutable
    }

    pub fn is_unowned(&self) -> bool {
        self.unowned
    }

    pub fn is_weak(&self) -> bool {
        self.weak
    }

    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('$')
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructSig {
    name: String,
    fields: Vec<FieldSig>,
}

impl StructSig {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn fields(&self) -> &[FieldSig] {
        &self.fields
    }

    pub fn field(&self, name: &str) -> Option<(usize, &FieldSig)> {
        self.fields.iter().enumerate().find(|(_, f)| f.name == name)
    }

    pub fn members(&self) -> impl Iterator<Item = (usize, &FieldSig)> {
        self.fields
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.is_hidden())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaseSig {
    name: String,
    payload: Vec<Ty>,
    slots: Vec<usize>,
    labels: Vec<Option<String>>,
}

impl CaseSig {
    pub fn labels(&self) -> &[Option<String>] {
        &self.labels
    }

    pub fn slots(&self) -> &[usize] {
        &self.slots
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn payload(&self) -> &[Ty] {
        &self.payload
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumSig {
    name: String,
    base_name: String,
    cases: Vec<CaseSig>,
    has_payload: bool,
    layout: Option<StructId>,
}

impl EnumSig {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn base_name(&self) -> &str {
        &self.base_name
    }

    pub fn cases(&self) -> &[CaseSig] {
        &self.cases
    }

    pub fn has_payload(&self) -> bool {
        self.has_payload
    }

    pub fn case_index(&self, name: &str) -> Option<usize> {
        self.cases.iter().position(|c| c.name == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Origin {
    Struct { def: usize, args: Vec<Ty> },
    EnumLayout(EnumId),
    EnumCell(EnumId),
    Existential(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Struct,
    Enum,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Instances {
    alias_depth: usize,
    structs: Vec<Rc<StructSig>>,
    struct_origin: Vec<Origin>,
    struct_index: HashMap<(usize, Vec<Ty>), StructId>,
    struct_pending: HashSet<(usize, Vec<Ty>)>,
    enums: Vec<Rc<EnumSig>>,
    enum_origin: Vec<(usize, Vec<Ty>)>,
    enum_index: HashMap<(usize, Vec<Ty>), EnumId>,
    enum_pending: HashSet<(usize, Vec<Ty>)>,
    layout_owner: HashMap<StructId, EnumId>,
    superclass: HashMap<StructId, StructId>,
    cell_owner: HashMap<StructId, EnumId>,
    cell_index: HashMap<EnumId, StructId>,
    existentials: HashMap<String, StructId>,
    funcs: Vec<(Vec<Ty>, Ty)>,
    func_index: HashMap<(Vec<Ty>, Ty), usize>,
    labels: Vec<String>,
    label_index: HashMap<String, usize>,
    closures: HashMap<String, Rc<TFunc>>,
    globals: Vec<(String, Ty, bool)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Conditional {
    type_name: String,
    conformances: Vec<String>,
    requirements: Vec<WhereRequirement>,
    line: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signatures {
    funcs: HashMap<String, FuncSig>,
    aliases: HashMap<String, AliasDecl>,
    nested: bool,
    operators: Vec<(String, Vec<Ty>, String)>,
    struct_defs: Vec<StructDecl>,
    struct_def_ids: HashMap<String, usize>,
    enum_defs: Vec<EnumDecl>,
    enum_def_ids: HashMap<String, usize>,
    protocols: HashMap<String, ProtocolSig>,
    assoc_types: Vec<(String, String)>,
    inits: HashMap<String, Vec<String>>,
    overloads: HashMap<String, Vec<String>>,
    overloaded_methods: std::collections::HashSet<String>,
    primitive_conformances: Vec<(Ty, Vec<String>, u32)>,
    conditional: Vec<Conditional>,
    instances: RefCell<Instances>,
}

impl Signatures {
    pub fn collect(decls: &[Decl]) -> CResult<Self> {
        let mut sigs = Self {
            funcs: HashMap::new(),
            aliases: HashMap::new(),
            nested: false,
            operators: Vec::new(),
            struct_defs: Vec::new(),
            struct_def_ids: HashMap::new(),
            enum_defs: Vec::new(),
            enum_def_ids: HashMap::new(),
            protocols: standard_protocols(),
            assoc_types: Vec::new(),
            inits: HashMap::new(),
            overloads: HashMap::new(),
            overloaded_methods: std::collections::HashSet::new(),
            primitive_conformances: Vec::new(),
            conditional: Vec::new(),
            instances: RefCell::new(Instances::default()),
        };
        let mut protocol_decls: Vec<&ProtocolDecl> = Vec::new();
        for decl in decls {
            if let Decl::Protocol(p) = decl {
                sigs.register_protocol_name(p)?;
                protocol_decls.push(p);
            }
        }
        let mut normalized: Vec<Decl> = decls
            .iter()
            .filter(|decl| !matches!(decl, Decl::Extension(_)))
            .map(|decl| match decl {
                Decl::Struct(s)
                    if s.superclass().is_some_and(|parent| {
                        parent.args().is_empty() && sigs.protocols.contains_key(parent.name())
                    }) =>
                {
                    let mut names = vec![
                        s.superclass()
                            .map_or_else(String::new, |p| p.name().to_string()),
                    ];
                    names.extend(s.conformances().iter().cloned());
                    Decl::Struct(s.clone().without_superclass().with_conformances(names))
                }
                Decl::Struct(s)
                    if s.superclass()
                        .is_some_and(|parent| parent.name().contains('.')) =>
                {
                    let parent = s.superclass().cloned().unwrap_or_else(|| TypeRef::from(""));
                    let joined =
                        TypeRef::new(parent.name().replace('.', "$"), parent.args().to_vec());
                    Decl::Struct(s.clone().with_superclass(joined))
                }
                other => other.clone(),
            })
            .collect();
        for decl in decls {
            if let Decl::Extension(extension) = decl {
                sigs.merge_extension(&mut normalized, extension)?;
            }
        }
        infer_associated_types(&mut normalized);
        let decls = &normalized[..];
        sigs.register_enum_def(&optional_decl())?;
        sigs.register_enum_def(&result_decl())?;
        sigs.register_struct_def(&box_decl())?;
        sigs.register_struct_def(&array_decl())?;
        sigs.register_struct_def(&dictionary_decl())?;
        sigs.register_struct_def(&set_decl())?;
        sigs.register_struct_def(&cell_decl())?;
        for count in 2..=MAX_TUPLE {
            sigs.register_struct_def(&tuple_decl(count))?;
        }
        sigs.register_struct_def(&weak_cell_decl())?;
        sigs.register_struct_def(&unowned_cell_decl())?;
        sigs.register_struct_def(&meta_decl())?;
        sigs.register_struct_def(&string_index_decl())?;
        for decl in decls {
            match decl {
                Decl::Struct(s) => sigs.register_struct_def(s)?,
                Decl::Enum(e) => sigs.register_enum_def(e)?,
                Decl::Func(_) | Decl::Protocol(_) | Decl::Extension(_) | Decl::Alias(_) => {}
            }
        }
        for decl in decls {
            if let Decl::Alias(alias) = decl {
                sigs.register_alias(alias)?;
            }
        }
        sigs.check_alias_cycles()?;
        sigs.nested = sigs
            .struct_def_ids
            .keys()
            .chain(sigs.enum_def_ids.keys())
            .chain(sigs.aliases.keys())
            .any(|name| name.find('$').is_some_and(|at| at > 0));
        sigs.validate_protocol_names()?;
        for (def, decl) in sigs.enum_defs.clone().iter().enumerate() {
            if decl.generics().is_empty() {
                sigs.instantiate_enum(def, Vec::new(), &[], decl.line())?;
            }
        }
        for (def, decl) in sigs.struct_defs.clone().iter().enumerate() {
            if decl.generics().is_empty() {
                sigs.instantiate_struct(def, Vec::new(), &[], decl.line())?;
            }
        }
        sigs.instantiate_boxes()?;
        sigs.validate_inheritance(&protocol_decls)?;
        for decl in protocol_decls {
            sigs.resolve_protocol(decl)?;
        }
        for decl in decls {
            if let Decl::Func(func) = decl {
                sigs.register_func(func)?;
            }
        }
        for decl in decls {
            if let Decl::Func(func) = decl {
                sigs.check_override(func)?;
            }
        }
        sigs.collect_operators();
        sigs.check_conformances()?;
        Ok(sigs)
    }

    fn collect_operators(&mut self) {
        let mut found: Vec<(String, Vec<Ty>, String)> = self
            .funcs
            .iter()
            .filter_map(|(name, sig)| {
                let op = operator_of_function(name)?;
                let operands = sig.params().iter().map(ParamSig::ty).collect();
                Some((op, operands, name.clone()))
            })
            .collect();
        found.sort_by(|a, b| a.2.cmp(&b.2));
        self.operators = found;
    }

    pub fn has_operator_functions(&self) -> bool {
        !self.operators.is_empty()
    }

    fn is_generic_function(&self, function: &str) -> bool {
        self.funcs
            .get(function)
            .is_some_and(|sig| !sig.generics.is_empty())
    }

    fn unifies(&self, function: &str, patterns: &[Ty], actual: &[Ty]) -> bool {
        let Some(sig) = self.funcs.get(function) else {
            return false;
        };
        let mut bound: Vec<Option<Ty>> = vec![None; sig.generics.len()];
        patterns.len() == actual.len()
            && patterns
                .iter()
                .zip(actual)
                .all(|(pattern, actual)| self.unify(*pattern, *actual, &mut bound))
    }

    pub fn inout_operator_function(&self, op: &str, first: Ty, arity: usize) -> Option<&str> {
        let inout = |function: &str| {
            self.funcs
                .get(function)
                .is_some_and(|sig| sig.params().first().is_some_and(ParamSig::is_inout))
        };
        let candidates = || {
            self.operators
                .iter()
                .filter(move |(name, params, function)| {
                    name == op && params.len() == arity && inout(function)
                })
        };
        candidates()
            .find(|(_, params, function)| params[0] == first && !self.is_generic_function(function))
            .or_else(|| {
                candidates().find(|(_, params, function)| {
                    self.is_generic_function(function)
                        && self.unifies(function, &params[..1], &[first])
                })
            })
            .map(|(_, _, function)| function.as_str())
    }

    pub fn operator_function(&self, op: &str, operands: &[Ty]) -> Option<&str> {
        let candidates = || {
            self.operators
                .iter()
                .filter(move |(name, params, _)| name == op && params.len() == operands.len())
        };
        candidates()
            .find(|(_, params, function)| params == operands && !self.is_generic_function(function))
            .or_else(|| {
                candidates().find(|(_, params, function)| {
                    self.is_generic_function(function) && self.unifies(function, params, operands)
                })
            })
            .map(|(_, _, function)| function.as_str())
    }

    fn merge_extension(&mut self, decls: &mut [Decl], extension: &ExtensionDecl) -> CResult<()> {
        let name = extension.type_name();
        let line = extension.line();
        let merged = |own: &[String], more: &[String]| -> Vec<String> {
            let mut all = own.to_vec();
            for item in more {
                if !all.contains(item) {
                    all.push(item.clone());
                }
            }
            all
        };
        for decl in decls.iter_mut() {
            match decl {
                Decl::Struct(target) if target.name() == name => {
                    validate_where(extension, target.generics())?;
                    if self.conditional_conformance(extension)? {
                        return Ok(());
                    }
                    let conformances = merged(target.conformances(), extension.conformances());
                    let mut aliases = target.aliases().to_vec();
                    aliases.extend(extension.aliases().iter().cloned());
                    *target = target
                        .clone()
                        .with_conformances(conformances)
                        .with_aliases(aliases);
                    return Ok(());
                }
                Decl::Enum(target) if target.name() == name => {
                    validate_where(extension, target.generics())?;
                    if self.conditional_conformance(extension)? {
                        return Ok(());
                    }
                    let conformances = merged(target.conformances(), extension.conformances());
                    let mut aliases = target.aliases().to_vec();
                    aliases.extend(extension.aliases().iter().cloned());
                    *target = target
                        .clone()
                        .with_conformances(conformances)
                        .with_aliases(aliases);
                    return Ok(());
                }
                Decl::Protocol(_) if decl.name() == name => {
                    validate_where(extension, &[SELF_TYPE.to_string()])?;
                    if !extension.conformances().is_empty() || !extension.aliases().is_empty() {
                        return Err(CheckError::at(
                            line,
                            format!(
                                "an extension of the protocol '{name}' cannot declare conformances or type aliases yet"
                            ),
                        ));
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        let basic = match name {
            "Int" => Some(Ty::Int),
            "Bool" => Some(Ty::Bool),
            "String" => Some(Ty::Str),
            "Character" | "UnicodeScalar" => Some(Ty::Char),
            _ => None,
        };
        if let Some(ty) = basic {
            validate_where(extension, &[])?;
            if !extension.aliases().is_empty() {
                return Err(CheckError::at(
                    line,
                    format!("an extension of '{name}' cannot declare a type alias yet"),
                ));
            }
            self.primitive_conformances
                .push((ty, extension.conformances().to_vec(), line));
            return Ok(());
        }
        let builtin: Option<&[&str]> = match name {
            ARRAY | SET => Some(&["Element"]),
            DICTIONARY => Some(&["Key", "Value"]),
            _ => None,
        };
        if let Some(generics) = builtin {
            let generics: Vec<String> = generics.iter().map(ToString::to_string).collect();
            validate_where(extension, &generics)?;
            if !extension.aliases().is_empty() {
                return Err(CheckError::at(
                    line,
                    format!("an extension of '{name}' cannot declare a type alias yet"),
                ));
            }
            if !extension.conformances().is_empty() {
                self.conditional.push(Conditional {
                    type_name: name.to_string(),
                    conformances: extension.conformances().to_vec(),
                    requirements: extension.requirements().to_vec(),
                    line,
                });
            }
            return Ok(());
        }
        if name == OPTIONAL {
            return Err(CheckError::at(
                line,
                format!("'{name}' cannot be extended yet"),
            ));
        }
        Err(CheckError::at(line, format!("unknown type '{name}'")))
    }

    fn conditional_conformance(&mut self, extension: &ExtensionDecl) -> CResult<bool> {
        if extension.requirements().is_empty() || extension.conformances().is_empty() {
            return Ok(false);
        }
        if !extension.aliases().is_empty() {
            return Err(CheckError::at(
                extension.line(),
                "a conditional conformance cannot declare a type alias yet",
            ));
        }
        self.conditional.push(Conditional {
            type_name: extension.type_name().to_string(),
            conformances: extension.conformances().to_vec(),
            requirements: extension.requirements().to_vec(),
            line: extension.line(),
        });
        Ok(true)
    }

    fn instantiate_boxes(&self) -> CResult<()> {
        for def in 0..self.struct_defs.len() {
            let decl = &self.struct_defs[def];
            if decl.name() == BOX || decl.is_class() || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_struct(def, Vec::new(), &[], decl.line())?;
            self.box_of(self.struct_ty(def, id), decl.line())?;
        }
        for def in 0..self.enum_defs.len() {
            let decl = &self.enum_defs[def];
            if decl.name() == OPTIONAL || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_enum(def, Vec::new(), &[], decl.line())?;
            self.box_of(self.enum_ty(id), decl.line())?;
        }
        for ty in [Ty::Int, Ty::Bool, Ty::Str, Ty::Char] {
            self.box_of(ty, 0)?;
        }
        Ok(())
    }

    fn register_protocol_name(&mut self, decl: &ProtocolDecl) -> CResult<()> {
        if decl.name() == EQUATABLE || decl.name() == COMPARABLE {
            return Err(CheckError::at(
                decl.line(),
                format!(
                    "'{}' is a standard protocol and cannot be declared again",
                    decl.name()
                ),
            ));
        }
        let placeholder = ProtocolSig {
            name: decl.name().to_string(),
            requirements: Vec::new(),
            associated: decl.associated().to_vec(),
            associated_bounds: decl.associated_bounds().to_vec(),
            inherits: decl.inherited().to_vec(),
            class_only: decl.is_class_only(),
        };
        if self
            .protocols
            .insert(decl.name().to_string(), placeholder)
            .is_some()
        {
            return Err(CheckError::at(
                decl.line(),
                format!("duplicate protocol '{}'", decl.name()),
            ));
        }
        for name in decl.associated() {
            self.assoc_types
                .push((decl.name().to_string(), name.clone()));
        }
        Ok(())
    }

    fn require_protocol(&self, name: &str, line: u32) -> CResult<()> {
        if self.protocols.contains_key(name) {
            Ok(())
        } else if self.struct_def_ids.contains_key(name) || self.enum_def_ids.contains_key(name) {
            Err(CheckError::at(line, format!("'{name}' is not a protocol")))
        } else {
            Err(CheckError::at(line, format!("unknown protocol '{name}'")))
        }
    }

    fn validate_inheritance(&self, decls: &[&ProtocolDecl]) -> CResult<()> {
        for decl in decls {
            for name in decl.inherited() {
                self.require_protocol(name, decl.line())?;
            }
        }
        for decl in decls {
            let mut seen: Vec<&str> = Vec::new();
            let mut stack: Vec<&str> = decl.inherited().iter().map(String::as_str).collect();
            while let Some(name) = stack.pop() {
                if name == decl.name() {
                    return Err(CheckError::at(
                        decl.line(),
                        format!(
                            "protocol '{}' inherits from itself (an inheritance cycle)",
                            decl.name()
                        ),
                    ));
                }
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name);
                if let Some(parent) = self.protocols.get(name) {
                    stack.extend(parent.inherits.iter().map(String::as_str));
                }
            }
        }
        Ok(())
    }

    pub fn protocol_closure<'s>(&'s self, names: &'s [String]) -> Vec<&'s str> {
        let mut found: Vec<&str> = Vec::new();
        let mut stack: Vec<&str> = names.iter().rev().map(String::as_str).collect();
        while let Some(name) = stack.pop() {
            if found.contains(&name) {
                continue;
            }
            if let Some(members) = composition_members(name) {
                stack.extend(members.into_iter().rev());
                continue;
            }
            found.push(name);
            if let Some(protocol) = self.protocols.get(name) {
                stack.extend(protocol.inherits.iter().rev().map(String::as_str));
            }
        }
        found
    }

    pub fn witness_layout(&self) -> Vec<(String, Vec<String>)> {
        let mut names: Vec<String> = Vec::new();
        let generic_types = self
            .struct_defs
            .iter()
            .filter(|decl| !decl.generics().is_empty())
            .map(|decl| (decl.name(), decl.conformances()))
            .chain(
                self.enum_defs
                    .iter()
                    .filter(|decl| !decl.generics().is_empty())
                    .map(|decl| (decl.name(), decl.conformances())),
            );
        for (type_name, declared) in generic_types {
            let mut found: Vec<&str> = self.protocol_closure(declared);
            for conditional in &self.conditional {
                if conditional.type_name == type_name {
                    found.extend(self.protocol_closure(&conditional.conformances));
                }
            }
            for name in found {
                if !names.iter().any(|n| n == name) && self.is_witness_capable(name) {
                    names.push(name.to_string());
                }
            }
        }
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let mut methods: Vec<String> = Vec::new();
                for member in self.protocol_closure(std::slice::from_ref(&name)) {
                    if let Some(protocol) = self.protocols.get(member) {
                        for requirement in protocol.requirements() {
                            if !methods.iter().any(|m| m == requirement.name()) {
                                methods.push(requirement.name().to_string());
                            }
                        }
                    }
                }
                (name, methods)
            })
            .collect()
    }

    fn is_witness_capable(&self, name: &str) -> bool {
        let Some(sig) = self.protocols.get(name) else {
            return false;
        };
        name != EQUATABLE
            && name != COMPARABLE
            && name != ERROR
            && !sig.requirements().iter().any(|r| {
                !r.name().starts_with("init(")
                    && (self.has_param(r.ret())
                        || r.params().iter().any(|p| self.has_param(p.ty())))
            })
    }

    pub fn witness_slot(&self, protocol: &str, method: Option<&str>) -> Option<usize> {
        let mut base = 0;
        for (name, methods) in self.witness_layout() {
            if name == protocol {
                return match method {
                    None => Some(base),
                    Some(method) => methods
                        .iter()
                        .position(|m| m == method)
                        .map(|i| base + 1 + i),
                };
            }
            base += 1 + methods.len();
        }
        None
    }

    pub fn witness_size(&self) -> usize {
        self.witness_layout()
            .iter()
            .map(|(_, methods)| 1 + methods.len())
            .sum()
    }

    fn is_protocol_type(&self, name: &str) -> bool {
        name == ANY
            || name == ANY_OBJECT
            || self.protocols.contains_key(name)
            || composition_members(name).is_some_and(|members| {
                members
                    .iter()
                    .all(|m| *m == ANY_OBJECT || self.protocols.contains_key(*m))
            })
    }

    fn existential_implies(&self, held: &str, wanted: &str) -> bool {
        if wanted == ANY {
            return true;
        }
        let held_names = [held.to_string()];
        let have = self.protocol_closure(&held_names);
        let wanted_names = [wanted.to_string()];
        self.protocol_closure(&wanted_names)
            .iter()
            .all(|name| have.contains(name))
    }

    pub fn expanded_bound(&self, names: &[String]) -> Vec<String> {
        self.protocol_closure(names)
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    fn validate_protocol_names(&self) -> CResult<()> {
        for decl in &self.struct_defs {
            for name in decl.conformances() {
                self.require_protocol(name, decl.line())?;
            }
            for index in 0..decl.generics().len() {
                for name in decl.bound(index) {
                    self.require_protocol(name, decl.line())?;
                }
            }
        }
        for (_, conformances, line) in &self.primitive_conformances {
            for name in conformances {
                self.require_protocol(name, *line)?;
            }
        }
        for decl in &self.enum_defs {
            for name in decl.conformances() {
                self.require_protocol(name, decl.line())?;
            }
            for index in 0..decl.generics().len() {
                for name in decl.bound(index) {
                    self.require_protocol(name, decl.line())?;
                }
            }
        }
        Ok(())
    }

    fn resolve_protocol(&mut self, decl: &ProtocolDecl) -> CResult<()> {
        let mut scope = vec![(SELF_TYPE.to_string(), Ty::Param(0))];
        for name in decl.associated() {
            if let Some(id) = self.assoc_id(decl.name(), name) {
                scope.push((name.clone(), Ty::assoc(0, id)));
            }
        }
        let mut requirements: Vec<Requirement> = Vec::new();
        for requirement in decl.requirements() {
            if requirements.iter().any(|r| r.name == requirement.name()) {
                return Err(CheckError::at(
                    requirement.line(),
                    format!("duplicate requirement '{}'", requirement.name()),
                ));
            }
            if !requirement.generics().is_empty() {
                return Err(CheckError::at(
                    requirement.line(),
                    "a protocol requirement cannot declare type parameters yet",
                ));
            }
            let mut params = Vec::new();
            for param in requirement.params() {
                if param.is_variadic() {
                    return Err(CheckError::at(
                        requirement.line(),
                        "a protocol requirement cannot have a variadic parameter yet",
                    ));
                }
                if param.default().is_some() {
                    return Err(CheckError::at(
                        requirement.line(),
                        "a protocol requirement cannot have a default value for a parameter",
                    ));
                }
                if param.is_inout() {
                    return Err(CheckError::at(
                        requirement.line(),
                        "a protocol requirement cannot have an inout parameter yet",
                    ));
                }
                params.push(ParamSig {
                    label: param.label().map(str::to_string),
                    ty: self.resolve_type(param.ty(), &scope, requirement.line())?,
                    inout: false,
                    default: None,
                    variadic: false,
                });
            }
            let ret = if requirement.is_init() {
                Ty::Param(0)
            } else {
                self.resolve_result(requirement.ret(), &scope, requirement.line())?
            };
            if let Some((base, _)) = requirement.name().split_once('(')
                && !requirement.is_init()
            {
                self.overloaded_methods.insert(base.to_string());
            }
            requirements.push(Requirement {
                name: requirement.name().to_string(),
                params,
                ret,
                mutating: requirement.is_mutating(),
            });
        }
        self.protocols.insert(
            decl.name().to_string(),
            ProtocolSig {
                name: decl.name().to_string(),
                requirements,
                associated: decl.associated().to_vec(),
                associated_bounds: decl.associated_bounds().to_vec(),
                inherits: decl.inherited().to_vec(),
                class_only: decl.is_class_only(),
            },
        );
        Ok(())
    }

    fn assoc_id(&self, protocol: &str, name: &str) -> Option<usize> {
        self.assoc_types
            .iter()
            .position(|(p, n)| p == protocol && n == name)
    }

    pub fn scope_for(&self, generics: &[String], bounds: &[Vec<String>]) -> Vec<(String, Ty)> {
        let mut scope = scope_of(generics);
        for (index, name) in generics.iter().enumerate() {
            for protocol in bounds.get(index).map_or(&[][..], Vec::as_slice) {
                let Some(sig) = self.protocols.get(protocol) else {
                    continue;
                };
                for item in sig.associated() {
                    if let Some(id) = self.assoc_id(protocol, item) {
                        let path = format!("{name}.{item}");
                        self.push_projection(&mut scope, &path, Ty::Param(index), &[id]);
                    }
                }
            }
        }
        scope
    }

    fn push_projection(&self, scope: &mut Vec<(String, Ty)>, path: &str, base: Ty, ids: &[usize]) {
        let projected = match base {
            Ty::Param(p) => Some(Ty::assoc_path(p, ids)),
            other => self.project(other, ids, 0).ok(),
        };
        let Some(projected) = projected else { return };
        scope.push((path.to_string(), projected));
        if ids.len() >= Ty::MAX_ASSOC_DEPTH {
            return;
        }
        let Some(last) = ids.last() else { return };
        for protocol in self.declared_bound_of(*last) {
            let Some(sig) = self.protocols.get(&protocol) else {
                continue;
            };
            for item in sig.associated() {
                if let Some(id) = self.assoc_id(&protocol, item) {
                    let mut deeper = ids.to_vec();
                    deeper.push(id);
                    self.push_projection(scope, &format!("{path}.{item}"), base, &deeper);
                }
            }
        }
    }

    fn declared_bound_of(&self, id: usize) -> Vec<String> {
        let Some((protocol, name)) = self.assoc_types.get(id) else {
            return Vec::new();
        };
        let Some(sig) = self.protocols.get(protocol) else {
            return Vec::new();
        };
        let Some(position) = sig.associated.iter().position(|n| n == name) else {
            return Vec::new();
        };
        let own = sig
            .associated_bounds
            .get(position)
            .cloned()
            .unwrap_or_default();
        self.expanded_bound(&own)
    }

    pub fn assoc_bounds(&self, ty: Ty) -> Vec<String> {
        let Ty::Assoc(packed) = ty else {
            return Vec::new();
        };
        let (_, ids) = Ty::assoc_parts(packed);
        ids.last()
            .map_or_else(Vec::new, |id| self.declared_bound_of(*id))
    }

    fn type_scope(
        &self,
        owner: &str,
        decl_generics: &[String],
        bounds: &[Vec<String>],
        args: &[Ty],
    ) -> Vec<(String, Ty)> {
        let mut scope: Vec<(String, Ty)> = decl_generics
            .iter()
            .cloned()
            .zip(args.iter().copied())
            .collect();
        scope.push((format!("{CONTEXT_MARK}{owner}"), Ty::Void));
        for (index, name) in decl_generics.iter().enumerate() {
            let Some(arg) = args.get(index) else { continue };
            for protocol in bounds.get(index).map_or(&[][..], Vec::as_slice) {
                let Some(sig) = self.protocols.get(protocol) else {
                    continue;
                };
                for item in sig.associated() {
                    let Some(id) = self.assoc_id(protocol, item) else {
                        continue;
                    };
                    let path = format!("{name}.{item}");
                    self.push_projection(&mut scope, &path, *arg, &[id]);
                }
            }
        }
        scope
    }

    pub fn assoc_binding(&self, ty: Ty, id: usize) -> Option<Ty> {
        let (_, name) = self.assoc_types.get(id)?;
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some((kind, def, args)) = self.origin_of(t) {
                let (generics, aliases) = match kind {
                    Kind::Struct => (
                        self.struct_defs[def].generics(),
                        self.struct_defs[def].aliases(),
                    ),
                    Kind::Enum => (
                        self.enum_defs[def].generics(),
                        self.enum_defs[def].aliases(),
                    ),
                };
                if let Some((_, alias)) = aliases.iter().find(|(n, _)| n == name) {
                    let scope: Vec<(String, Ty)> =
                        generics.iter().cloned().zip(args.iter().copied()).collect();
                    return self.resolve_type(alias, &scope, 0).ok();
                }
                if let Some(index) = generics.iter().position(|g| g == name) {
                    return args.get(index).copied();
                }
            }
            current = self.superclass(t);
        }
        None
    }

    pub fn member_scope(
        &self,
        context: &str,
        owner: Option<&str>,
        generics: &[String],
        bounds: &[Vec<String>],
        fixed: &[(usize, Ty)],
        line: u32,
    ) -> CResult<Vec<(String, Ty)>> {
        let mut scope = self.scope_for(generics, bounds);
        scope.push((
            format!("{CONTEXT_MARK}{}", context.replace('.', "$")),
            Ty::Void,
        ));
        if let Some(owner) = owner {
            scope.push((format!("{SELF_MARK}{}", owner.replace('.', "$")), Ty::Void));
        }
        for (index, ty) in fixed {
            if let Some(entry) = scope.iter_mut().find(|(name, _)| *name == generics[*index]) {
                entry.1 = *ty;
            }
        }
        let aliases = owner.map_or(&[][..], |owner| self.owner_aliases(owner));
        for (name, alias) in aliases {
            let ty = self.resolve_type(alias, &scope, line)?;
            scope.push((name.clone(), ty));
        }
        Ok(scope)
    }

    fn owner_aliases(&self, owner: &str) -> &[(String, TypeRef)] {
        if let Some(def) = self.struct_def_ids.get(owner) {
            self.struct_defs[*def].aliases()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            self.enum_defs[*def].aliases()
        } else {
            &[]
        }
    }

    pub fn protocol(&self, name: &str) -> Option<&ProtocolSig> {
        self.protocols.get(name)
    }

    fn declared_conformances(&self, ty: Ty, caller: &[Vec<String>]) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some((kind, def, args)) = self.origin_of(t) {
                let (declared, type_name, generics) = match kind {
                    Kind::Struct => {
                        let decl = &self.struct_defs[def];
                        (decl.conformances(), decl.name(), decl.generics())
                    }
                    Kind::Enum => {
                        let decl = &self.enum_defs[def];
                        (decl.conformances(), decl.name(), decl.generics())
                    }
                };
                names.extend(self.protocol_closure(declared));
                for conditional in &self.conditional {
                    if conditional.type_name == type_name
                        && self.condition_holds(generics, &conditional.requirements, &args, caller)
                    {
                        names.extend(self.protocol_closure(&conditional.conformances));
                    }
                }
            }
            current = self.superclass(t);
        }
        for (basic, declared, _) in &self.primitive_conformances {
            if *basic == ty {
                names.extend(self.protocol_closure(declared));
            }
        }
        names
    }

    pub fn type_arguments(&self, ty: Ty) -> Vec<Ty> {
        self.origin_of(ty)
            .map(|(_, _, args)| args)
            .unwrap_or_default()
    }

    pub fn existential_protocol(&self, ty: Ty) -> Option<String> {
        let Ty::Class(id) = ty else { return None };
        match self.instances.borrow().struct_origin.get(id.index())? {
            Origin::Existential(name) => Some(name.clone()),
            _ => None,
        }
    }

    pub fn existential(&self, protocol: &str, line: u32) -> CResult<Ty> {
        let members: Vec<&str> = if protocol == ANY || protocol == ANY_OBJECT {
            Vec::new()
        } else {
            composition_members(protocol).unwrap_or_else(|| vec![protocol])
        };
        for member in members {
            if member == ANY_OBJECT {
                continue;
            }
            let sig = self
                .protocols
                .get(member)
                .ok_or_else(|| CheckError::at(line, format!("unknown protocol '{member}'")))?;
            let standard = member == EQUATABLE || member == COMPARABLE;
            let mentions_self = sig.requirements().iter().any(|r| {
                !r.name().starts_with("init(")
                    && (self.has_param(r.ret())
                        || r.params().iter().any(|p| self.has_param(p.ty())))
            });
            if standard || mentions_self {
                return Err(CheckError::at(
                    line,
                    format!(
                        "the protocol '{member}' can only be used as a constraint: it has associated types or requirements that mention Self"
                    ),
                ));
            }
        }
        let mut instances = self.instances.borrow_mut();
        if let Some(id) = instances.existentials.get(protocol) {
            return Ok(Ty::Class(*id));
        }
        let id = StructId::new(instances.structs.len());
        let fields = HEADER_FIELDS
            .iter()
            .map(|name| FieldSig {
                name: (*name).to_string(),
                ty: Ty::Int,
                mutable: true,
                unowned: false,
                weak: false,
            })
            .collect();
        instances.structs.push(Rc::new(StructSig {
            name: protocol.to_string(),
            fields,
        }));
        instances
            .struct_origin
            .push(Origin::Existential(protocol.to_string()));
        instances.existentials.insert(protocol.to_string(), id);
        Ok(Ty::Class(id))
    }

    pub fn box_of(&self, value: Ty, line: u32) -> CResult<Ty> {
        let def = self
            .struct_def_ids
            .get(BOX)
            .copied()
            .ok_or_else(|| CheckError::at(line, "internal error: no box class"))?;
        let id = self.instantiate_struct(def, vec![value], &[], line)?;
        Ok(self.struct_ty(def, id))
    }

    pub fn existential_conformers(&self, protocol: &str) -> CResult<Vec<Conformer>> {
        let mut found = Vec::new();
        for def in 0..self.struct_defs.len() {
            let decl = &self.struct_defs[def];
            if decl.name() == BOX || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_struct(def, Vec::new(), &[], decl.line())?;
            let ty = self.struct_ty(def, id);
            if !self.conforms(ty, protocol) {
                continue;
            }
            found.push(if ty.is_class() {
                Conformer::Class(ty)
            } else {
                Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, decl.line())?,
                }
            });
        }
        for def in 0..self.enum_defs.len() {
            let decl = &self.enum_defs[def];
            if decl.name() == OPTIONAL || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_enum(def, Vec::new(), &[], decl.line())?;
            let ty = self.enum_ty(id);
            if self.conforms(ty, protocol) {
                found.push(Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, decl.line())?,
                });
            }
        }
        Ok(found)
    }

    pub fn conforms(&self, ty: Ty, protocol: &str) -> bool {
        self.conforms_in(ty, protocol, &[])
    }

    fn conforms_in(&self, ty: Ty, protocol: &str, caller: &[Vec<String>]) -> bool {
        if let Some(members) = composition_members(protocol) {
            return members
                .iter()
                .all(|member| self.conforms_in(ty, member, caller));
        }
        match protocol {
            ANY => true,
            ANY_OBJECT => ty.is_class() && self.existential_protocol(ty).is_none(),
            EQUATABLE => {
                matches!(ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_))
                    || self.declared_conformances(ty, caller).contains(&protocol)
                    || self
                        .unwrapped(ty)
                        .is_some_and(|inner| self.conforms_in(inner, EQUATABLE, caller))
                    || self.tuple_elements(ty).is_some_and(|all| {
                        all.iter().all(|e| self.conforms_in(*e, EQUATABLE, caller))
                    })
                    || self
                        .array_element(ty)
                        .is_some_and(|inner| self.conforms_in(inner, EQUATABLE, caller))
                    || self.table_parts(ty).is_some_and(|(_, value)| {
                        value == Ty::Void || self.conforms_in(value, EQUATABLE, caller)
                    })
            }
            COMPARABLE => matches!(ty, Ty::Int | Ty::Str | Ty::Char),
            _ => self.declared_conformances(ty, caller).contains(&protocol),
        }
    }

    fn condition_holds(
        &self,
        generics: &[String],
        requirements: &[WhereRequirement],
        args: &[Ty],
        caller: &[Vec<String>],
    ) -> bool {
        requirements.iter().all(|requirement| {
            let Some(arg) = generics
                .iter()
                .position(|g| g == requirement.name())
                .and_then(|index| args.get(index))
            else {
                return false;
            };
            match requirement.constraint() {
                Constraint::Conforms(names) => names.iter().all(|protocol| match arg {
                    Ty::Param(index) => caller
                        .get(*index)
                        .is_some_and(|have| bound_includes(have, protocol)),
                    other => self.conforms_in(*other, protocol, caller),
                }),
                Constraint::SameType(target) => {
                    let scope: Vec<(String, Ty)> =
                        generics.iter().cloned().zip(args.iter().copied()).collect();
                    self.resolve_type(target, &scope, 0).ok() == Some(*arg)
                }
            }
        })
    }

    pub fn protocol_requirement(&self, protocol: &str, name: &str) -> Option<&Requirement> {
        self.protocols.get(protocol)?.requirement(name)
    }

    pub fn matching_initializer(&self, ty: Ty, requirement: &Requirement) -> Option<String> {
        let owner = self.owner_name(ty)?;
        self.initializers(&owner)
            .iter()
            .find(|init| {
                self.funcs.get(*init).is_some_and(|sig| {
                    sig.params().len() == requirement.params().len()
                        && sig
                            .params()
                            .iter()
                            .zip(requirement.params())
                            .all(|(have, want)| {
                                have.label() == want.label()
                                    && self.subst(want.ty(), &[ty], &[], 0).is_ok_and(|wanted| {
                                        have.ty() == wanted || self.has_param(have.ty())
                                    })
                            })
                })
            })
            .cloned()
    }

    pub fn init_requirements(&self, bound: &[String]) -> Vec<(&ProtocolSig, &Requirement)> {
        let mut found = Vec::new();
        for name in self.protocol_closure(bound) {
            let Some(protocol) = self.protocols.get(name) else {
                continue;
            };
            found.extend(
                protocol
                    .requirements()
                    .iter()
                    .filter(|r| r.name().starts_with("init("))
                    .map(|r| (protocol, r)),
            );
        }
        found
    }

    pub fn find_requirement(
        &self,
        bound: &[String],
        method: &str,
    ) -> Option<(&ProtocolSig, &Requirement)> {
        bound.iter().find_map(|name| {
            let protocol = self.protocols.get(name)?;
            Some((protocol, protocol.requirement(method)?))
        })
    }

    pub fn unsatisfied_bound(
        &self,
        bounds: &[Vec<String>],
        type_args: &[Ty],
        caller_bounds: &[Vec<String>],
        extras: &[(Ty, Vec<String>)],
    ) -> Option<(Ty, String)> {
        for (bound, ty) in bounds.iter().zip(type_args) {
            for protocol in bound {
                let holds = match ty {
                    Ty::Param(index) => caller_bounds
                        .get(*index)
                        .is_some_and(|have| bound_includes(have, protocol)),
                    Ty::Assoc(_) => {
                        bound_includes(&self.assoc_bounds(*ty), protocol)
                            || extras
                                .iter()
                                .any(|(t, bound)| t == ty && bound_includes(bound, protocol))
                    }
                    other => self.conforms_in(*other, protocol, caller_bounds),
                };
                if !holds {
                    return Some((*ty, protocol.clone()));
                }
            }
        }
        None
    }

    fn check_type_bounds(
        &self,
        bounds: &[Vec<String>],
        args: &[Ty],
        type_name: &str,
        line: u32,
    ) -> CResult<()> {
        if args.iter().any(|a| self.has_param(*a)) {
            return Ok(());
        }
        match self.unsatisfied_bound(bounds, args, &[], &[]) {
            Some((ty, protocol)) => Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{type_name}'",
                    self.type_name(ty)
                ),
            )),
            None => Ok(()),
        }
    }

    fn equatable_value(&self, ty: Ty) -> bool {
        match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) => true,
            Ty::Class(_) => {
                self.array_element(ty)
                    .is_some_and(|inner| self.equatable_value(inner))
                    || self
                        .table_parts(ty)
                        .is_some_and(|(_, value)| value == Ty::Void || self.equatable_value(value))
            }
            Ty::Struct(_) => match self.unwrapped(ty) {
                Some(inner) => self.equatable_value(inner),
                None => self.enum_of(ty).is_none() && self.equality_leaves(0, ty).is_ok(),
            },
            _ => false,
        }
    }

    pub fn equality_leaves(&self, line: u32, ty: Ty) -> CResult<Vec<Vec<(usize, Ty)>>> {
        let mut leaves = Vec::new();
        self.collect_equality_leaves(line, ty, &mut Vec::new(), &mut leaves)?;
        Ok(leaves)
    }

    fn collect_equality_leaves(
        &self,
        line: u32,
        ty: Ty,
        path: &mut Vec<(usize, Ty)>,
        leaves: &mut Vec<Vec<(usize, Ty)>>,
    ) -> CResult<()> {
        let Ty::Struct(id) = ty else {
            return Ok(());
        };
        let sig = self
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
        for (index, field) in sig.members() {
            let member = field.ty();
            path.push((index, member));
            match member {
                Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) => leaves.push(path.clone()),
                Ty::Struct(_) if self.enum_of(member).is_none() => {
                    self.collect_equality_leaves(line, member, path, leaves)?;
                }
                Ty::Struct(_)
                    if self
                        .unwrapped(member)
                        .is_some_and(|inner| self.equatable_value(inner)) =>
                {
                    leaves.push(path.clone());
                }
                _ => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "equality is not supported for {}: member '{}' has type {}",
                            self.type_name(ty),
                            field.name(),
                            self.type_name(member)
                        ),
                    ));
                }
            }
            path.pop();
        }
        Ok(())
    }

    fn check_conformances(&self) -> CResult<()> {
        for def in 0..self.struct_defs.len() {
            let decl = &self.struct_defs[def];
            let generics = decl.generics().to_vec();
            let id = self.instantiate_struct(
                def,
                identity(&generics),
                &scope_of(&generics),
                decl.line(),
            )?;
            let ty = self.struct_ty(def, id);
            self.check_type_conformances(
                ty,
                decl.name(),
                decl.conformances(),
                !generics.is_empty(),
                decl.line(),
            )?;
        }
        for def in 0..self.enum_defs.len() {
            let decl = &self.enum_defs[def];
            let generics = decl.generics().to_vec();
            let id =
                self.instantiate_enum(def, identity(&generics), &scope_of(&generics), decl.line())?;
            let ty = self.enum_ty(id);
            self.check_type_conformances(
                ty,
                decl.name(),
                decl.conformances(),
                !generics.is_empty(),
                decl.line(),
            )?;
        }
        for (ty, conformances, line) in &self.primitive_conformances {
            let name = self.owner_name(*ty).unwrap_or_default();
            self.check_type_conformances(*ty, &name, conformances, false, *line)?;
        }
        for conditional in &self.conditional {
            let line = conditional.line;
            for name in &conditional.conformances {
                self.require_protocol(name, line)?;
            }
            for requirement in &conditional.requirements {
                if let Constraint::Conforms(names) = requirement.constraint() {
                    for name in names {
                        self.require_protocol(name, line)?;
                    }
                }
            }
            let name = &conditional.type_name;
            let generics = if let Some(def) = self.struct_def_ids.get(name) {
                self.struct_defs[*def].generics().to_vec()
            } else if let Some(def) = self.enum_def_ids.get(name) {
                self.enum_defs[*def].generics().to_vec()
            } else {
                Vec::new()
            };
            let ty = self.owner_instance(name, identity(&generics), &generics, line)?;
            self.check_type_conformances(ty, name, &conditional.conformances, true, line)?;
        }
        Ok(())
    }

    fn check_type_conformances(
        &self,
        ty: Ty,
        name: &str,
        conformances: &[String],
        generic: bool,
        line: u32,
    ) -> CResult<()> {
        for protocol in self.protocol_closure(conformances) {
            if self.protocols.get(protocol).is_some_and(|p| p.class_only) && !ty.is_class() {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{name}' cannot conform to '{protocol}': only a class can conform to a class-only protocol"
                    ),
                ));
            }
            match protocol {
                COMPARABLE => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "'{name}' cannot conform to 'Comparable': only Int and String are Comparable yet"
                        ),
                    ));
                }
                EQUATABLE => self.check_equatable(ty, name, generic, line)?,
                _ => self.check_requirements(ty, name, protocol, line)?,
            }
        }
        Ok(())
    }

    fn check_equatable(&self, ty: Ty, name: &str, generic: bool, line: u32) -> CResult<()> {
        if generic {
            return Err(CheckError::at(
                line,
                format!("the generic type '{name}' cannot conform to 'Equatable' yet"),
            ));
        }
        if ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("the class '{name}' cannot conform to 'Equatable' yet"),
            ));
        }
        if matches!(ty, Ty::Enum(_)) {
            return Ok(());
        }
        if self.enum_of(ty).is_some() {
            return Err(CheckError::at(
                line,
                format!(
                    "equality is not supported for '{name}': an enum with payloads cannot conform to 'Equatable' yet"
                ),
            ));
        }
        self.equality_leaves(line, ty).map(|_| ())
    }

    fn check_requirements(&self, ty: Ty, name: &str, protocol: &str, line: u32) -> CResult<()> {
        let Some(sig) = self.protocols.get(protocol) else {
            return Ok(());
        };
        let owner_generics = self.owner_generics(name);
        for item in sig.associated() {
            let bound = self
                .assoc_id(protocol, item)
                .and_then(|id| self.assoc_binding(ty, id));
            if bound.is_none() {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{name}' does not define the associated type '{item}' of '{protocol}': add 'typealias {item} = ...'"
                    ),
                ));
            }
            if let (Some(id), Some(held)) = (self.assoc_id(protocol, item), bound)
                && !self.has_param(held)
            {
                for required in self.declared_bound_of(id) {
                    if !self.conforms(held, &required) {
                        return Err(CheckError::at(
                            line,
                            format!(
                                "'{name}' binds '{item}' to '{}', which does not conform to '{required}'",
                                self.type_name(held)
                            ),
                        ));
                    }
                }
            }
        }
        for requirement in sig.requirements() {
            let mismatch = |why: &str| {
                CheckError::at(
                    line,
                    format!(
                        "'{name}' does not implement the requirement '{}' of '{protocol}': {why}",
                        requirement.name()
                    ),
                )
            };
            if requirement.name().starts_with("init(") {
                let met =
                    self.initializers(name).iter().any(|init| {
                        self.funcs.get(init).is_some_and(|sig| {
                            sig.params().len() == requirement.params().len()
                                && sig.params().iter().zip(requirement.params()).all(
                                    |(have, want)| {
                                        have.label() == want.label()
                                            && self
                                                .subst(want.ty(), &[ty], &[], line)
                                                .is_ok_and(|wanted| have.ty() == wanted)
                                    },
                                )
                        })
                    });
                if !met {
                    return Err(mismatch("no initializer has these labels and types"));
                }
                continue;
            }
            let own = self.resolve_method(ty, requirement.name());
            if own.is_none()
                && let Some((_, field)) = self.stored_property(ty, requirement.name())
            {
                let setter = requirement.name().starts_with("$set_");
                let (want, writable) = if setter {
                    (requirement.params()[0].ty(), true)
                } else {
                    (requirement.ret(), false)
                };
                let want = self.subst(want, &[ty], &[], line)?;
                if field.ty() != want {
                    return Err(mismatch("the type of the property differs"));
                }
                if writable && !field.is_mutable() {
                    return Err(mismatch("the property is a constant but must be settable"));
                }
                continue;
            }
            if own.is_none() && self.extension_method(ty, requirement.name(), &[]).is_some() {
                continue;
            }
            let qualified = own.ok_or_else(|| mismatch("the method is missing"))?;
            let method = self
                .funcs
                .get(&qualified)
                .ok_or_else(|| mismatch("the method is missing"))?;
            if method.generics().len() != owner_generics {
                return Err(mismatch("a generic method cannot satisfy a requirement"));
            }
            let given = &method.params()[1..];
            if given.len() != requirement.params().len() {
                return Err(mismatch("the number of parameters differs"));
            }
            for (have, want) in given.iter().zip(requirement.params()) {
                let wanted = self.subst(want.ty(), &[ty], &[], line)?;
                if have.label() != want.label() || have.ty() != wanted {
                    return Err(mismatch("a parameter label or type differs"));
                }
            }
            if method.ret() != self.subst(requirement.ret(), &[ty], &[], line)? {
                return Err(mismatch("the result type differs"));
            }
            if method.is_mutating() && !requirement.is_mutating() {
                return Err(mismatch(
                    "the method is mutating but the requirement is not",
                ));
            }
            if requirement.is_mutating() && !method.is_mutating() && !ty.is_class() {
                return Err(mismatch(
                    "the requirement is mutating but the method is not",
                ));
            }
            if requirement.is_mutating() && matches!(ty, Ty::Enum(_)) {
                return Err(mismatch(
                    "an enum without payloads cannot satisfy a mutating requirement yet",
                ));
            }
        }
        Ok(())
    }

    pub fn owner_generics(&self, owner: &str) -> usize {
        if let Some(def) = self.struct_def_ids.get(owner) {
            self.struct_defs[*def].generics().len()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            self.enum_defs[*def].generics().len()
        } else if self.protocols.contains_key(owner) {
            1
        } else {
            0
        }
    }

    fn owner_bounds(&self, owner: &str) -> Vec<Vec<String>> {
        if let Some(def) = self.struct_def_ids.get(owner) {
            let decl = &self.struct_defs[*def];
            (0..decl.generics().len())
                .map(|i| self.expanded_bound(decl.bound(i)))
                .collect()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            let decl = &self.enum_defs[*def];
            (0..decl.generics().len())
                .map(|i| self.expanded_bound(decl.bound(i)))
                .collect()
        } else if self.protocols.contains_key(owner) {
            vec![self.expanded_bound(&[owner.to_string()])]
        } else {
            Vec::new()
        }
    }

    fn register_struct_def(&mut self, decl: &StructDecl) -> CResult<()> {
        if self.struct_def_ids.contains_key(decl.name())
            || self.enum_def_ids.contains_key(decl.name())
            || self.protocols.contains_key(decl.name())
        {
            return Err(CheckError::at(
                decl.line(),
                format!("duplicate type '{}'", decl.name()),
            ));
        }
        self.struct_def_ids
            .insert(decl.name().to_string(), self.struct_defs.len());
        self.struct_defs.push(decl.clone());
        Ok(())
    }

    fn register_enum_def(&mut self, decl: &EnumDecl) -> CResult<()> {
        if self.struct_def_ids.contains_key(decl.name())
            || self.enum_def_ids.contains_key(decl.name())
            || self.protocols.contains_key(decl.name())
        {
            return Err(CheckError::at(
                decl.line(),
                format!("duplicate type '{}'", decl.name()),
            ));
        }
        self.enum_def_ids
            .insert(decl.name().to_string(), self.enum_defs.len());
        self.enum_defs.push(decl.clone());
        Ok(())
    }

    fn register_func(&mut self, func: &FuncDecl) -> CResult<()> {
        if func.name() == FATAL_ERROR {
            return Err(CheckError::at(
                func.line(),
                format!("'{}' is a reserved function name", func.name()),
            ));
        }
        if self.struct_def_ids.contains_key(func.name())
            || self.enum_def_ids.contains_key(func.name())
        {
            return Err(CheckError::at(
                func.line(),
                format!("'{}' is already the name of a type", func.name()),
            ));
        }
        let owner = match func.owner() {
            Some(owner) => Some(self.member_owner(func, owner)?),
            None if func.is_mutating() || func.is_init() => {
                return Err(CheckError::at(
                    func.line(),
                    "'mutating' and 'init' belong inside a type",
                ));
            }
            None => None,
        };
        let mut owner_ty = owner.as_ref().map(|(ty, _)| *ty);
        let generics = match &owner {
            Some((_, generics)) => {
                if func.is_init() && !func.generics().is_empty() && generics.is_empty() {
                    return Err(CheckError::at(
                        func.line(),
                        "an initializer can declare type parameters only in a generic type",
                    ));
                }
                if let Some(name) = func.generics().iter().find(|g| generics.contains(g)) {
                    return Err(CheckError::at(
                        func.line(),
                        format!("'{name}' is already a type parameter of the enclosing type"),
                    ));
                }
                generics.iter().chain(func.generics()).cloned().collect()
            }
            None => func.generics().to_vec(),
        };
        let mut bounds = func
            .owner()
            .map(|owner| self.owner_bounds(owner))
            .unwrap_or_default();
        for index in 0..func.generics().len() {
            for name in func.bound(index) {
                self.require_protocol(name, func.line())?;
            }
            bounds.push(self.expanded_bound(func.bound(index)));
        }
        let owner_count = owner
            .as_ref()
            .map_or(0, |(_, owner_generics)| owner_generics.len());
        let mut fixed: Vec<(usize, Ty)> = Vec::new();
        let own_projection = |name: &str| {
            name.split_once('.')
                .is_some_and(|(base, _)| generics[owner_count..].iter().any(|g| g == base))
        };
        for requirement in func.context().iter().filter(|r| !own_projection(r.name())) {
            let Some(index) = generics[..owner_count]
                .iter()
                .position(|g| g == requirement.name())
            else {
                return Err(CheckError::at(
                    func.line(),
                    format!(
                        "'{}' is not a type parameter of this declaration",
                        requirement.name()
                    ),
                ));
            };
            match requirement.constraint() {
                Constraint::Conforms(names) => {
                    for name in names {
                        self.require_protocol(name, func.line())?;
                    }
                    let more = self.expanded_bound(names);
                    for name in more {
                        if !bounds[index].contains(&name) {
                            bounds[index].push(name);
                        }
                    }
                }
                Constraint::SameType(_)
                    if func.owner().is_some_and(|o| self.protocols.contains_key(o)) =>
                {
                    return Err(CheckError::at(
                        func.line(),
                        "a same-type requirement on Self is not supported yet",
                    ));
                }
                Constraint::SameType(target) => {
                    let others: Vec<(String, Ty)> = scope_of(&generics)
                        .into_iter()
                        .filter(|(name, _)| name != &generics[index])
                        .collect();
                    let ty = self.resolve_type(target, &others, func.line()).map_err(|_| {
                        CheckError::at(
                            func.line(),
                            "a same-type requirement must name a type that does not mention the constrained parameter",
                        )
                    })?;
                    if fixed.iter().any(|(i, _)| *i == index) {
                        return Err(CheckError::at(
                            func.line(),
                            "a same-type requirement must name one concrete type",
                        ));
                    }
                    fixed.push((index, ty));
                }
            }
        }
        if let (Some(name), false) = (func.owner(), fixed.is_empty()) {
            let args: Vec<Ty> = (0..owner_count)
                .map(|i| {
                    fixed
                        .iter()
                        .find(|(index, _)| *index == i)
                        .map_or(Ty::Param(i), |(_, ty)| *ty)
                })
                .collect();
            owner_ty =
                Some(self.owner_instance(name, args, &generics[..owner_count], func.line())?);
        }
        let mut scope = self.member_scope(
            func.name(),
            func.owner(),
            &generics,
            &bounds,
            &fixed,
            func.line(),
        )?;
        let mut rewrites: Vec<(Ty, Ty)> = Vec::new();
        let mut projected_bounds: Vec<(Ty, Vec<String>)> = Vec::new();
        for requirement in func.context().iter().filter(|r| own_projection(r.name())) {
            let Some(target) = scope
                .iter()
                .find(|(name, _)| name == requirement.name())
                .map(|(_, ty)| *ty)
            else {
                return Err(CheckError::at(
                    func.line(),
                    format!(
                        "'{}' is not an associated type of a constraint of this function",
                        requirement.name()
                    ),
                ));
            };
            match requirement.constraint() {
                Constraint::Conforms(names) => {
                    for name in names {
                        self.require_protocol(name, func.line())?;
                    }
                    projected_bounds.push((target, self.expanded_bound(names)));
                }
                Constraint::SameType(other) => {
                    let to = self.resolve_type(other, &scope, func.line())?;
                    if to != target {
                        rewrites.push((target, to));
                    }
                }
            }
        }
        Self::apply_rewrites(&mut scope, &rewrites);
        for (ty, _) in &mut projected_bounds {
            *ty = Self::rewritten(*ty, &rewrites);
        }
        let receiver = owner_ty.filter(|_| !func.is_init() && !func.is_static());
        let receiver_param = receiver.map(|ty| match ty {
            Ty::Enum(id) if func.is_mutating() => self.enum_cell(id),
            other => other,
        });
        let mut params: Vec<ParamSig> = receiver_param
            .map(|ty| ParamSig::new(None, ty))
            .into_iter()
            .collect();
        for p in func.params() {
            let element = self.resolve_type(p.ty(), &scope, func.line())?;
            let ty = if p.is_variadic() {
                self.array_of(element, func.line())?
            } else {
                element
            };
            params.push(ParamSig {
                label: p.label().map(str::to_string),
                ty,
                inout: p.is_inout(),
                default: p.default().cloned(),
                variadic: p.is_variadic(),
            });
        }
        let ret = match (func.ret(), owner_ty) {
            (_, Some(ty)) if func.is_init() => ty,
            (ty, _) => self.resolve_result(ty, &scope, func.line())?,
        };
        let (ret, thrown) = if func.is_throwing() {
            (self.result_of(ret, func.line())?, Some(ret))
        } else {
            (ret, None)
        };
        let sig = FuncSig {
            thrown,
            generics,
            bounds,
            fixed,
            params,
            ret,
            receiver: receiver.is_some(),
            mutating: func.is_mutating() && !receiver.is_some_and(Ty::is_class),
            rewrites,
            projected_bounds,
        };
        if self.funcs.insert(func.name().to_string(), sig).is_some() {
            let kind = if func.is_init() {
                "initializer"
            } else {
                "function"
            };
            return Err(CheckError::at(
                func.line(),
                format!("duplicate {kind} '{}'", func.name()),
            ));
        }
        if let (false, None, Some((base, _))) =
            (func.is_init(), func.owner(), func.name().split_once('('))
        {
            self.overloads
                .entry(base.to_string())
                .or_default()
                .push(func.name().to_string());
        }
        if let (false, false, Some(owner)) = (func.is_init(), func.is_deinit(), func.owner())
            && let Some((base, _)) = func
                .name()
                .strip_prefix(owner)
                .and_then(|rest| rest.strip_prefix('.'))
                .and_then(|member| member.split_once('('))
            && (!base.starts_with('$') || base.ends_with("_subscript"))
        {
            self.overloaded_methods.insert(base.to_string());
        }
        if let (true, Some(owner)) = (func.is_init(), func.owner()) {
            self.inits
                .entry(owner.to_string())
                .or_default()
                .push(func.name().to_string());
        }
        Ok(())
    }

    fn check_init_override(&self, func: &FuncDecl, owner: &str) -> CResult<()> {
        let line = func.line();
        let (ty, _) = self.member_owner(func, owner)?;
        if !ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("'override' applies only to initializers of a class, not of '{owner}'"),
            ));
        }
        let Some(parent) = self.superclass(ty) else {
            return Err(CheckError::at(
                line,
                format!("'init' is marked 'override', but '{owner}' has no superclass"),
            ));
        };
        let Some(mine) = self.funcs.get(func.name()) else {
            return Ok(());
        };
        let mut current = Some(parent);
        let mut inherited = false;
        while let Some(candidate) = current {
            let Some(name) = self.owner_name(candidate) else {
                break;
            };
            if self.has_init(&name) {
                let args = self.type_arguments(candidate);
                let seen = |ty: Ty| self.subst(ty, &args, &[], line).unwrap_or(ty);
                inherited = self.initializers(&name).iter().any(|init| {
                    self.funcs.get(init).is_some_and(|theirs| {
                        mine.params.len() == theirs.params.len()
                            && mine
                                .params
                                .iter()
                                .zip(&theirs.params)
                                .all(|(a, b)| a.ty == seen(b.ty) && a.label == b.label)
                    })
                });
                break;
            }
            current = self.superclass(candidate);
            inherited = mine.params.is_empty() && current.is_none();
        }
        if inherited {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                format!(
                    "'init' is marked 'override', but no initializer of a superclass of '{owner}' has these parameters"
                ),
            ))
        }
    }

    fn check_override(&self, func: &FuncDecl) -> CResult<()> {
        if func.is_init()
            && func.is_override()
            && let Some(owner) = func.owner()
        {
            return self.check_init_override(func, owner);
        }
        let Some(owner) = func
            .owner()
            .filter(|_| !func.is_init() && !func.is_deinit())
        else {
            return Ok(());
        };
        let (ty, _) = self.member_owner(func, owner)?;
        let name = func.name().strip_prefix(owner).map_or("", |n| &n[1..]);
        let inherited = self
            .superclass(ty)
            .and_then(|parent| self.resolve_method(parent, name));
        let line = func.line();
        let own_generics = self.owner_generics(owner);
        let has_own_parameters = self
            .funcs
            .get(func.name())
            .is_some_and(|sig| sig.generics().len() > own_generics);
        if has_own_parameters && (func.is_override() || inherited.is_some()) {
            return Err(CheckError::at(
                line,
                format!("'{name}' has type parameters of its own and cannot be overridden"),
            ));
        }
        match (func.is_override(), inherited) {
            (true, None) => Err(CheckError::at(
                line,
                format!("'{name}' is marked 'override', but no superclass of '{owner}' has it"),
            )),
            (false, Some(_)) if name.starts_with("$set_") => Ok(()),
            (false, Some(_)) => Err(CheckError::at(
                line,
                format!("'{name}' overrides an inherited method: write 'override'"),
            )),
            (true, Some(inherited)) => {
                let (Some(mine), Some(theirs)) =
                    (self.funcs.get(func.name()), self.funcs.get(&inherited))
                else {
                    return Ok(());
                };
                let owner_args = self
                    .superclass(ty)
                    .and_then(|parent| self.resolve_method_owner(parent, name))
                    .map(|(_, owner_ty)| self.type_arguments(owner_ty))
                    .unwrap_or_default();
                let seen = |ty: Ty| self.subst(ty, &owner_args, &[], line).unwrap_or(ty);
                let same = mine.ret == seen(theirs.ret)
                    && mine.params.len() == theirs.params.len()
                    && mine
                        .params
                        .iter()
                        .zip(&theirs.params)
                        .skip(1)
                        .all(|(a, b)| a.ty == seen(b.ty) && a.label == b.label);
                if same {
                    Ok(())
                } else {
                    Err(CheckError::at(
                        line,
                        format!("'{name}' must keep the signature of '{inherited}' to override it"),
                    ))
                }
            }
            (false, None) => Ok(()),
        }
    }

    pub fn is_overloaded_method(&self, base: &str) -> bool {
        self.overloaded_methods.contains(base)
    }

    pub fn method_candidates(
        &self,
        ty: Ty,
        base: &str,
        bound: &[String],
        caller: &[Vec<String>],
    ) -> Vec<MethodCandidate> {
        let prefix = format!("{base}(");
        let mut owners: Vec<String> = Vec::new();
        let mut requirement_protocols: Vec<String> = Vec::new();
        match ty {
            Ty::Param(_) | Ty::Assoc(_) => {
                requirement_protocols
                    .extend(self.protocol_closure(bound).into_iter().map(String::from));
                if let Ty::Param(index) = ty {
                    let declared: &[String] = caller.get(index).map_or(&[], Vec::as_slice);
                    owners.extend(
                        self.protocol_closure(declared)
                            .into_iter()
                            .map(String::from),
                    );
                }
            }
            other => {
                if let Some(protocol) = self.existential_protocol(other) {
                    let members = if protocol == ANY || protocol == ANY_OBJECT {
                        Vec::new()
                    } else {
                        composition_members(&protocol).unwrap_or_else(|| vec![protocol.as_str()])
                    };
                    let names: Vec<String> = members.into_iter().map(String::from).collect();
                    requirement_protocols
                        .extend(self.protocol_closure(&names).into_iter().map(String::from));
                } else {
                    let mut current = Some(other);
                    while let Some(t) = current {
                        owners.extend(self.owner_name(t));
                        current = self.superclass(t);
                    }
                    owners.extend(
                        self.declared_conformances(other, caller)
                            .into_iter()
                            .map(String::from),
                    );
                }
            }
        }
        let mut found: Vec<MethodCandidate> = Vec::new();
        for owner in &owners {
            let owner_prefix = format!("{owner}.{prefix}");
            let mut names: Vec<&String> = self
                .funcs
                .keys()
                .filter(|key| key.starts_with(&owner_prefix))
                .collect();
            names.sort();
            for key in names {
                let sig = &self.funcs[key];
                let member = key[owner.len() + 1..].to_string();
                if sig.has_receiver() && !found.iter().any(|c| c.member == member) {
                    found.push(MethodCandidate {
                        member,
                        params: sig.params()[1..].to_vec(),
                        generics: sig.generics().len(),
                    });
                }
            }
        }
        for protocol in &requirement_protocols {
            let Some(sig) = self.protocols.get(protocol) else {
                continue;
            };
            for requirement in sig.requirements() {
                if requirement.name().starts_with(&prefix)
                    && !found.iter().any(|c| c.member == requirement.name())
                {
                    found.push(MethodCandidate {
                        member: requirement.name().to_string(),
                        params: requirement.params().to_vec(),
                        generics: 0,
                    });
                }
            }
        }
        found
    }

    pub fn function_name(&self, name: &str) -> Option<&String> {
        self.funcs.get_key_value(name).map(|(key, _)| key)
    }

    pub fn overloads(&self, base: &str) -> &[String] {
        self.overloads.get(base).map_or(&[], Vec::as_slice)
    }

    pub fn initializers(&self, owner: &str) -> &[String] {
        self.inits.get(owner).map_or(&[], Vec::as_slice)
    }

    pub fn has_init(&self, owner: &str) -> bool {
        !self.initializers(owner).is_empty()
    }

    pub fn inherited_member_count(&self, ty: Ty) -> usize {
        match self.superclass(ty) {
            Some(Ty::Class(id)) => self.struct_sig(id).map_or(0, |sig| sig.members().count()),
            _ => 0,
        }
    }

    pub fn inherited_init_owner(&self, ty: Ty) -> Option<String> {
        let mut current = self.superclass(ty);
        while let Some(t) = current {
            let owner = self.owner_name(t)?;
            if self.has_init(&owner) {
                return Some(owner);
            }
            current = self.superclass(t);
        }
        None
    }

    pub fn stored_property(&self, ty: Ty, accessor: &str) -> Option<(usize, FieldSig)> {
        let name = accessor
            .strip_prefix("$get_")
            .or_else(|| accessor.strip_prefix("$set_"))?;
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return None;
        };
        if self.enum_of(ty).is_some() {
            return None;
        }
        let sig = self.struct_sig(id)?;
        let (index, field) = sig.field(name)?;
        Some((index, field.clone()))
    }

    fn assoc_extension_method(&self, ty: Ty, name: &str) -> Option<String> {
        self.assoc_bounds(ty).into_iter().find_map(|protocol| {
            let qualified = format!("{protocol}.{name}");
            self.funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
                .then_some(qualified)
        })
    }

    pub fn extension_method(&self, ty: Ty, name: &str, caller: &[Vec<String>]) -> Option<String> {
        let protocols: Vec<&str> = match ty {
            Ty::Param(index) => caller
                .get(index)
                .map(|bound| bound.iter().map(String::as_str).collect())
                .unwrap_or_default(),
            Ty::Assoc(_) => {
                return self.assoc_extension_method(ty, name);
            }
            other => self.declared_conformances(other, caller),
        };
        protocols.into_iter().find_map(|protocol| {
            let qualified = format!("{protocol}.{name}");
            self.funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
                .then_some(qualified)
        })
    }

    pub fn resolve_method(&self, ty: Ty, name: &str) -> Option<String> {
        let mut current = Some(ty);
        while let Some(t) = current {
            let qualified = format!("{}.{name}", self.owner_name(t)?);
            if self
                .funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
            {
                return Some(qualified);
            }
            current = self.superclass(t);
        }
        None
    }

    pub fn mangled_call(&self, callee: &str, args: &[Ty]) -> String {
        let names: Vec<String> = args.iter().map(|a| self.type_name(*a)).collect();
        format!("{callee}<{}>", names.join(","))
    }

    pub fn deinit_of(&self, class: Ty) -> Option<(String, Vec<Ty>)> {
        let qualified = format!("{}.deinit", self.owner_name(class)?);
        self.funcs.get(&qualified)?;
        Some((qualified, self.type_arguments(class)))
    }

    pub fn deinit_name(&self, class: Ty) -> Option<String> {
        let (qualified, args) = self.deinit_of(class)?;
        Some(if args.is_empty() {
            qualified
        } else {
            self.mangled_call(&qualified, &args)
        })
    }

    pub fn descriptor_name(&self, class: Ty) -> String {
        format!("apus_class_{}", self.type_name(class))
    }

    pub fn resolve_method_owner(&self, ty: Ty, name: &str) -> Option<(String, Ty)> {
        let mut current = Some(ty);
        while let Some(t) = current {
            let qualified = format!("{}.{name}", self.owner_name(t)?);
            if self
                .funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
            {
                return Some((qualified, t));
            }
            current = self.superclass(t);
        }
        None
    }

    fn virtual_candidates(&self, class: Ty) -> Vec<String> {
        let Some(owner) = self.owner_name(class) else {
            return Vec::new();
        };
        let own_generics = self.owner_generics(&owner);
        let prefix = format!("{owner}.");
        let mut names: Vec<String> = self
            .funcs
            .iter()
            .filter(|(_, sig)| {
                sig.has_receiver() && !sig.is_mutating() && sig.generics().len() == own_generics
            })
            .filter_map(|(name, _)| name.strip_prefix(&prefix))
            .filter(|name| !name.contains('.') && *name != "deinit")
            .map(str::to_string)
            .collect();
        names.sort();
        names
    }

    pub fn vtable_methods(&self, class: Ty) -> Vec<String> {
        let mut chain = Vec::new();
        let mut current = Some(class);
        while let Some(t) = current {
            chain.push(t);
            current = self.superclass(t);
        }
        let mut methods: Vec<String> = Vec::new();
        for t in chain.into_iter().rev() {
            for name in self.virtual_candidates(t) {
                if !methods.contains(&name) {
                    methods.push(name);
                }
            }
        }
        methods
    }

    pub fn vtable_slot(&self, class: Ty, name: &str) -> Option<usize> {
        self.vtable_methods(class)
            .iter()
            .position(|method| method == name)
    }

    pub fn is_overridden_below(&self, class: Ty, name: &str) -> bool {
        let Some((Kind::Struct, def, _)) = self.origin_of(class) else {
            return false;
        };
        (0..self.struct_defs.len()).any(|candidate| {
            if candidate == def || !self.struct_defs[candidate].is_class() {
                return false;
            }
            let mut current = self.struct_defs[candidate].superclass();
            let mut steps = 0;
            while let Some(parent) = current {
                let Some(parent_def) = self.struct_def_ids.get(parent.name()).copied() else {
                    return false;
                };
                if parent_def == def {
                    let method = format!("{}.{name}", self.struct_defs[candidate].name());
                    return self.funcs.get(&method).is_some_and(FuncSig::has_receiver);
                }
                current = self.struct_defs[parent_def].superclass();
                steps += 1;
                if steps > self.struct_defs.len() {
                    return false;
                }
            }
            false
        })
    }

    fn owner_instance(
        &self,
        owner: &str,
        args: Vec<Ty>,
        generics: &[String],
        line: u32,
    ) -> CResult<Ty> {
        let scope = scope_of(generics);
        if let Some(def) = self.struct_def_ids.get(owner).copied() {
            let id = self.instantiate_struct(def, args, &scope, line)?;
            Ok(self.struct_ty(def, id))
        } else if let Some(def) = self.enum_def_ids.get(owner).copied() {
            let id = self.instantiate_enum(def, args, &scope, line)?;
            Ok(self.enum_ty(id))
        } else {
            Err(CheckError::at(line, format!("unknown type '{owner}'")))
        }
    }

    fn member_owner(&self, func: &FuncDecl, owner: &str) -> CResult<(Ty, Vec<String>)> {
        let line = func.line();
        if let Some(ty) = basic_type(owner) {
            if func.is_mutating() || func.is_init() || func.is_deinit() || func.is_override() {
                return Err(CheckError::at(
                    line,
                    format!("a method of '{owner}' cannot be mutating, an initializer or a deinit"),
                ));
            }
            return Ok((ty, Vec::new()));
        }
        if self.protocols.contains_key(owner)
            && !self.struct_def_ids.contains_key(owner)
            && !self.enum_def_ids.contains_key(owner)
        {
            if func.is_mutating() || func.is_init() || func.is_deinit() || func.is_override() {
                return Err(CheckError::at(
                    line,
                    format!(
                        "a method of the protocol '{owner}' cannot be mutating, an initializer or a deinit yet"
                    ),
                ));
            }
            return Ok((Ty::Param(0), vec![SELF_TYPE.to_string()]));
        }
        let (ty, generics) = if let Some(def) = self.struct_def_ids.get(owner).copied() {
            let generics = self.struct_defs[def].generics().to_vec();
            let id =
                self.instantiate_struct(def, identity(&generics), &scope_of(&generics), line)?;
            (self.struct_ty(def, id), generics)
        } else if let Some(def) = self.enum_def_ids.get(owner).copied() {
            let generics = self.enum_defs[def].generics().to_vec();
            let id = self.instantiate_enum(def, identity(&generics), &scope_of(&generics), line)?;
            (self.enum_ty(id), generics)
        } else {
            return Err(CheckError::at(line, format!("unknown type '{owner}'")));
        };
        if func.is_deinit() && !ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("'deinit' applies only to a class, not to '{owner}'"),
            ));
        }
        if func.is_override() && !ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("'override' applies only to methods of a class, not of '{owner}'"),
            ));
        }
        if func.is_mutating() && ty.is_class() && !func.is_setter() {
            return Err(CheckError::at(
                line,
                format!("a method of the class '{owner}' cannot be mutating"),
            ));
        }
        Ok((ty, generics))
    }

    pub fn method_names(&self, ty: Ty) -> Vec<String> {
        let mut names = Vec::new();
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some(owner) = self.owner_name(t) {
                let prefix = format!("{owner}.");
                names.extend(
                    self.funcs
                        .iter()
                        .filter(|(_, sig)| sig.has_receiver())
                        .filter_map(|(name, _)| name.strip_prefix(&prefix).map(str::to_string)),
                );
            }
            current = self.superclass(t);
        }
        names
    }

    pub fn owner_name(&self, ty: Ty) -> Option<String> {
        let basic = match ty {
            Ty::Int => Some("Int"),
            Ty::Bool => Some("Bool"),
            Ty::Str => Some("String"),
            Ty::Char => Some("Character"),
            _ => None,
        };
        if let Some(name) = basic {
            return Some(name.to_string());
        }
        let (kind, def, _) = self.origin_of(ty)?;
        Some(match kind {
            Kind::Struct => self.struct_defs[def].name().to_string(),
            Kind::Enum => self.enum_defs[def].name().to_string(),
        })
    }

    pub fn result_of(&self, value: Ty, line: u32) -> CResult<Ty> {
        let payload = if value == Ty::Void { Ty::Bool } else { value };
        let def = self
            .enum_def_ids
            .get(RESULT)
            .copied()
            .ok_or_else(|| CheckError::at(line, "internal error: no result enum"))?;
        let id = self.instantiate_enum(def, vec![payload], &[], line)?;
        Ok(self.enum_ty(id))
    }

    pub fn result_payload(&self, ty: Ty) -> Option<Ty> {
        if !self.is_result(ty) {
            return None;
        }
        self.origin_of(ty)?.2.first().copied()
    }

    pub fn is_result(&self, ty: Ty) -> bool {
        self.enum_def_ids.get(RESULT).is_some_and(|def| {
            self.origin_of(ty)
                .is_some_and(|(kind, origin, _)| kind == Kind::Enum && origin == *def)
        })
    }

    pub fn resolve_result(&self, ret: Option<&TypeRef>, scope: &Scope, line: u32) -> CResult<Ty> {
        match ret {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Ok(Ty::Void),
            Some(tr) => self.resolve_type(tr, scope, line),
            None => Ok(Ty::Void),
        }
    }

    fn is_declared_type(&self, name: &str) -> bool {
        self.struct_def_ids.contains_key(name)
            || self.enum_def_ids.contains_key(name)
            || self.aliases.contains_key(name)
    }

    fn register_alias(&mut self, alias: &AliasDecl) -> CResult<()> {
        let name = alias.name();
        if self.struct_def_ids.contains_key(name)
            || self.enum_def_ids.contains_key(name)
            || self.protocols.contains_key(name)
            || Ty::from_builtin_name(name).is_some()
            || name == "Void"
        {
            return Err(CheckError::at(
                alias.line(),
                format!("'{name}' is already the name of a type"),
            ));
        }
        if self
            .aliases
            .insert(name.to_string(), alias.clone())
            .is_some()
        {
            return Err(CheckError::at(
                alias.line(),
                format!("duplicate type alias '{name}'"),
            ));
        }
        Ok(())
    }

    fn check_alias_cycles(&self) -> CResult<()> {
        fn mentions(tr: &TypeRef, names: &mut Vec<String>) {
            names.push(tr.name().to_string());
            for arg in tr.args() {
                mentions(arg, names);
            }
        }
        for alias in self.aliases.values() {
            let mut seen: Vec<String> = vec![alias.name().to_string()];
            let mut stack: Vec<&AliasDecl> = vec![alias];
            while let Some(current) = stack.pop() {
                let mut names = Vec::new();
                mentions(current.target(), &mut names);
                for name in names {
                    let context = current.name();
                    let resolved = self.alias_name(&name, context);
                    let Some(target) = resolved.and_then(|n| self.aliases.get(&n)) else {
                        continue;
                    };
                    if target.name() == alias.name() {
                        return Err(CheckError::at(
                            alias.line(),
                            format!("the type alias '{}' refers to itself", alias.name()),
                        ));
                    }
                    if !seen.iter().any(|s| s == target.name()) {
                        seen.push(target.name().to_string());
                        stack.push(target);
                    }
                }
            }
        }
        Ok(())
    }

    fn alias_name(&self, name: &str, context: &str) -> Option<String> {
        let scope = [(format!("{CONTEXT_MARK}{context}"), Ty::Void)];
        let found = self
            .qualify(name, &scope)
            .unwrap_or_else(|| name.to_string());
        self.aliases.contains_key(&found).then_some(found)
    }

    pub fn alias_generic_count(&self, name: &str, scope: &Scope) -> usize {
        let found = self
            .qualify(name, scope)
            .unwrap_or_else(|| name.to_string());
        self.aliases
            .get(&found)
            .map_or(0, |alias| alias.generics().len())
    }

    pub fn has_aliases(&self) -> bool {
        !self.aliases.is_empty()
    }

    pub fn alias_target(&self, name: &str, scope: &Scope, args: &[TypeRef]) -> Option<TypeRef> {
        let found = self
            .qualify(name, scope)
            .unwrap_or_else(|| name.to_string());
        let alias = self.aliases.get(&found)?;
        if alias.generics().len() != args.len() {
            return None;
        }
        Some(substitute_type(alias.target(), alias.generics(), args))
    }

    pub fn has_nested_types(&self) -> bool {
        self.nested
    }

    pub fn qualify(&self, name: &str, scope: &Scope) -> Option<String> {
        if !self.nested {
            return None;
        }
        let normalized = name.replace('.', "$");
        for context in scope
            .iter()
            .rev()
            .filter_map(|(entry, _)| entry.strip_prefix(CONTEXT_MARK))
        {
            let mut prefix = context;
            loop {
                let candidate = format!("{prefix}${normalized}");
                if self.is_declared_type(&candidate) {
                    return Some(candidate);
                }
                match prefix.rfind('$') {
                    Some(at) if at > 0 => prefix = &prefix[..at],
                    _ => break,
                }
            }
        }
        (normalized != name && self.is_declared_type(&normalized)).then_some(normalized)
    }

    pub fn resolve_type(&self, tr: &TypeRef, scope: &Scope, line: u32) -> CResult<Ty> {
        let name = tr.name();
        let args_given = !tr.args().is_empty();
        if name == "->" {
            let Some((ret, params)) = tr.args().split_last() else {
                return Err(CheckError::at(line, "a function type needs a result type"));
            };
            let params = params
                .iter()
                .map(|p| self.resolve_type(p, scope, line))
                .collect::<CResult<Vec<_>>>()?;
            let ret = if ret.name() == "Void" && ret.args().is_empty() {
                Ty::Void
            } else {
                self.resolve_type(ret, scope, line)?
            };
            return Ok(self.func_ty(params, ret));
        }
        if let Some(rest) = name.strip_prefix("$Tuple") {
            let labels: Vec<Option<String>> = match rest.split_once('(') {
                Some((_, labels)) => labels
                    .trim_end_matches(')')
                    .split(',')
                    .map(|l| (!l.is_empty()).then(|| l.to_string()))
                    .collect(),
                None => vec![None; tr.args().len()],
            };
            let elements = tr
                .args()
                .iter()
                .map(|arg| self.resolve_type(arg, scope, line))
                .collect::<CResult<Vec<_>>>()?;
            return self.tuple_of_labeled(elements, &labels, line);
        }
        if let Some((_, ty)) = scope.iter().find(|(n, _)| n == name) {
            return self.reject_args(args_given, name, line).map(|()| *ty);
        }
        if let Some(ty) = Ty::from_builtin_name(name) {
            return self.reject_args(args_given, name, line).map(|()| ty);
        }
        if name == "Void" {
            return self.reject_args(args_given, name, line).map(|()| Ty::Void);
        }
        if name == "AnyClass" && !self.struct_def_ids.contains_key(name) {
            self.reject_args(args_given, name, line)?;
            let object = self.existential(ANY_OBJECT, line)?;
            return self.meta_of(object);
        }
        let qualified = self.qualify(name, scope);
        let name = qualified.as_deref().unwrap_or(name);
        if let Some(alias) = self.aliases.get(name) {
            let args = self.resolve_args(tr, alias.generics().len(), scope, line)?;
            let mut inner: Vec<(String, Ty)> = alias.generics().iter().cloned().zip(args).collect();
            inner.push((format!("{CONTEXT_MARK}{}", alias.name()), Ty::Void));
            let depth = {
                let mut instances = self.instances.borrow_mut();
                instances.alias_depth += 1;
                instances.alias_depth
            };
            let resolved = if depth > ALIAS_DEPTH_LIMIT {
                Err(CheckError::at(
                    line,
                    format!("the type alias '{name}' is expanded too deeply"),
                ))
            } else {
                self.resolve_type(alias.target(), &inner, line)
            };
            self.instances.borrow_mut().alias_depth -= 1;
            return resolved;
        }
        if let Some(def) = self.struct_def_ids.get(name).copied() {
            let own = self
                .own_parameters(tr, name, self.struct_defs[def].generics(), scope)
                .or_else(|| {
                    self.outer_parameters(tr, name, self.struct_defs[def].generics(), scope)
                });
            let tr = own.as_ref().unwrap_or(tr);
            let args =
                self.resolve_args(tr, self.struct_defs[def].generics().len(), scope, line)?;
            let id = self.instantiate_struct(def, args, scope, line)?;
            return Ok(self.struct_ty(def, id));
        }
        if let Some(def) = self.enum_def_ids.get(name).copied() {
            let own = self
                .own_parameters(tr, name, self.enum_defs[def].generics(), scope)
                .or_else(|| self.outer_parameters(tr, name, self.enum_defs[def].generics(), scope));
            let tr = own.as_ref().unwrap_or(tr);
            let args = self.resolve_args(tr, self.enum_defs[def].generics().len(), scope, line)?;
            let id = self.instantiate_enum(def, args, scope, line)?;
            return Ok(self.enum_ty(id));
        }
        if self.is_protocol_type(name) {
            let primary = self
                .protocols
                .get(name)
                .is_some_and(|sig| !sig.associated().is_empty());
            if !primary {
                self.reject_args(args_given, name, line)?;
            }
            return self.existential(name, line);
        }
        if let Some(members) = composition_members(name) {
            for member in members {
                self.require_protocol(member, line)?;
            }
        }
        Err(CheckError::at(line, format!("unknown type '{name}'")))
    }

    fn own_parameters(
        &self,
        tr: &TypeRef,
        name: &str,
        generics: &[String],
        scope: &Scope,
    ) -> Option<TypeRef> {
        let inside = scope
            .iter()
            .any(|(entry, _)| entry.strip_prefix(SELF_MARK) == Some(name));
        let bound = generics
            .iter()
            .all(|g| scope.iter().any(|(entry, _)| entry == g));
        (tr.args().is_empty() && !generics.is_empty() && inside && bound).then(|| {
            let args = generics
                .iter()
                .map(|g| TypeRef::new(g.clone(), Vec::new()))
                .collect();
            TypeRef::new(tr.name().to_string(), args)
        })
    }

    fn outer_count(&self, name: &str, generics: &[String]) -> usize {
        let Some((owner, _)) = name.rsplit_once('$') else {
            return 0;
        };
        let owner_generics = if let Some(def) = self.struct_def_ids.get(owner) {
            self.struct_defs[*def].generics()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            self.enum_defs[*def].generics()
        } else {
            return 0;
        };
        if !owner_generics.is_empty() && generics.starts_with(owner_generics) {
            owner_generics.len()
        } else {
            0
        }
    }

    fn outer_parameters(
        &self,
        tr: &TypeRef,
        name: &str,
        generics: &[String],
        scope: &Scope,
    ) -> Option<TypeRef> {
        let outer = self.outer_count(name, generics);
        let named_in_scope = generics[..outer]
            .iter()
            .all(|g| scope.iter().any(|(entry, _)| entry == g));
        (outer > 0 && tr.args().len() + outer == generics.len() && named_in_scope).then(|| {
            let mut args: Vec<TypeRef> = generics[..outer]
                .iter()
                .map(|g| TypeRef::new(g.clone(), Vec::new()))
                .collect();
            args.extend(tr.args().iter().cloned());
            TypeRef::new(tr.name().to_string(), args)
        })
    }

    pub fn with_outer_arguments(
        &self,
        name: &str,
        given: &[TypeRef],
        scope: &Scope,
    ) -> Option<Vec<TypeRef>> {
        let generics = if let Some(def) = self.struct_def_ids.get(name) {
            self.struct_defs[*def].generics()
        } else {
            let def = self.enum_def_ids.get(name)?;
            self.enum_defs[*def].generics()
        };
        self.outer_parameters(
            &TypeRef::new(name.to_string(), given.to_vec()),
            name,
            generics,
            scope,
        )
        .map(|completed| completed.args().to_vec())
    }

    fn reject_args(&self, args_given: bool, name: &str, line: u32) -> CResult<()> {
        if args_given {
            Err(CheckError::at(
                line,
                format!("'{name}' does not take type arguments"),
            ))
        } else {
            Ok(())
        }
    }

    fn resolve_args(
        &self,
        tr: &TypeRef,
        expected: usize,
        scope: &Scope,
        line: u32,
    ) -> CResult<Vec<Ty>> {
        if tr.args().len() != expected {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}' expects {expected} type argument(s), but {} were given",
                    tr.name(),
                    tr.args().len()
                ),
            ));
        }
        tr.args()
            .iter()
            .map(|arg| self.resolve_type(arg, scope, line))
            .collect()
    }

    pub fn instance_name(&self, base: &str, args: &[Ty], scope: &Scope) -> String {
        if args.is_empty() {
            return base.to_string();
        }
        let names: Vec<String> = args.iter().map(|a| self.display(*a, scope)).collect();
        format!("{base}<{}>", names.join(","))
    }

    pub fn instantiate_struct(
        &self,
        def: usize,
        args: Vec<Ty>,
        scope: &Scope,
        line: u32,
    ) -> CResult<StructId> {
        let key = (def, args);
        if let Some(id) = self.instances.borrow().struct_index.get(&key) {
            return Ok(*id);
        }
        let decl = &self.struct_defs[def];
        let name = self.instance_name(decl.name(), &key.1, scope);
        if decl.name() == ARRAY && key.1.first() == Some(&Ty::Void) {
            return Err(CheckError::at(line, "an array cannot hold Void"));
        }
        if (decl.name() == DICTIONARY || decl.name() == SET)
            && let Some(element) = key.1.first()
            && !self.hashable(*element)
        {
            return Err(CheckError::at(
                line,
                format!(
                    "{} cannot be a key: only values that can be compared and hashed can",
                    self.display(*element, scope)
                ),
            ));
        }
        if decl.name() == DICTIONARY && key.1.get(1) == Some(&Ty::Void) {
            return Err(CheckError::at(line, "a dictionary cannot hold Void"));
        }
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        self.check_type_bounds(&bounds, &key.1, decl.name(), line)?;
        if !self
            .instances
            .borrow_mut()
            .struct_pending
            .insert(key.clone())
        {
            return Err(CheckError::at(
                line,
                format!("a struct cannot contain itself: '{name}'"),
            ));
        }
        let reserved = decl.is_class().then(|| {
            let mut instances = self.instances.borrow_mut();
            let id = StructId::new(instances.structs.len());
            instances.structs.push(Rc::new(StructSig {
                name: name.clone(),
                fields: Vec::new(),
            }));
            instances.struct_origin.push(Origin::Struct {
                def,
                args: key.1.clone(),
            });
            instances.struct_index.insert(key.clone(), id);
            id
        });
        let fields = self.struct_fields(decl, &key.1, &name, scope, line);
        self.instances.borrow_mut().struct_pending.remove(&key);
        let (fields, superclass) = fields?;
        let mut instances = self.instances.borrow_mut();
        let id = match reserved {
            Some(id) => {
                instances.structs[id.index()] = Rc::new(StructSig { name, fields });
                id
            }
            None => {
                let id = StructId::new(instances.structs.len());
                instances.structs.push(Rc::new(StructSig { name, fields }));
                instances.struct_origin.push(Origin::Struct {
                    def,
                    args: key.1.clone(),
                });
                instances.struct_index.insert(key, id);
                id
            }
        };
        if let Some(parent) = superclass {
            instances.superclass.insert(id, parent);
        }
        Ok(id)
    }

    fn struct_fields(
        &self,
        decl: &StructDecl,
        args: &[Ty],
        name: &str,
        scope: &Scope,
        line: u32,
    ) -> CResult<(Vec<FieldSig>, Option<StructId>)> {
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        let own_scope = self.type_scope(decl.name(), decl.generics(), &bounds, args);
        let at = if line == 0 { decl.line() } else { line };
        let mut fields: Vec<FieldSig> = Vec::new();
        let mut parent = None;
        if decl.is_class() {
            fields.extend(HEADER_FIELDS.iter().map(|name| FieldSig {
                name: (*name).to_string(),
                ty: Ty::Int,
                mutable: true,
                unowned: false,
                weak: false,
            }));
            if let Some(superclass) = decl.superclass() {
                let id = self.superclass_id(decl, superclass, &own_scope, at)?;
                let inherited = self.struct_sig(id).ok_or_else(|| {
                    CheckError::at(at, "internal error: unknown superclass layout")
                })?;
                fields.extend(inherited.members().map(|(_, f)| f.clone()));
                parent = Some(id);
            }
        }
        for field in decl.fields() {
            let ty = self.resolve_type(field.ty(), &own_scope, at)?;
            if fields.iter().any(|f| f.name == field.name()) {
                return Err(CheckError::at(
                    at,
                    format!("duplicate field '{}' in '{name}'", field.name()),
                ));
            }
            if field.is_weak() {
                let holds_class = self.unwrapped(ty).is_some_and(|inner| {
                    matches!(inner, Ty::Class(_) | Ty::Param(_) | Ty::Assoc(_))
                });
                if !holds_class || !field.is_mutable() {
                    return Err(CheckError::at(
                        at,
                        format!(
                            "'weak' needs a 'var' member of an optional class type, but '{}' in '{name}' is {}",
                            field.name(),
                            self.display(ty, scope)
                        ),
                    ));
                }
            }
            if field.is_unowned() && !ty.is_class() && !matches!(ty, Ty::Param(_) | Ty::Assoc(_)) {
                return Err(CheckError::at(
                    at,
                    format!(
                        "'unowned' needs a class type, but '{}' in '{name}' is {}",
                        field.name(),
                        self.display(ty, scope)
                    ),
                ));
            }
            fields.push(FieldSig {
                name: field.name().to_string(),
                ty,
                mutable: field.is_mutable(),
                unowned: field.is_unowned(),
                weak: field.is_weak(),
            });
        }
        Ok((fields, parent))
    }

    fn superclass_id(
        &self,
        decl: &StructDecl,
        superclass: &TypeRef,
        scope: &Scope,
        at: u32,
    ) -> CResult<StructId> {
        let qualified = self.qualify(superclass.name(), scope);
        let name = qualified.as_deref().unwrap_or(superclass.name());
        let Some(def) = self.struct_def_ids.get(name).copied() else {
            return Err(CheckError::at(at, format!("unknown type '{name}'")));
        };
        let parent = &self.struct_defs[def];
        if !parent.is_class() {
            return Err(CheckError::at(
                at,
                format!(
                    "'{name}' is not a class, so '{}' cannot inherit from it",
                    decl.name()
                ),
            ));
        }
        if name == decl.name()
            || self
                .instances
                .borrow()
                .struct_pending
                .iter()
                .any(|(pending, _)| *pending == def)
        {
            return Err(CheckError::at(
                at,
                format!(
                    "'{}' cannot inherit from itself, directly or not",
                    decl.name()
                ),
            ));
        }
        match self.resolve_type(superclass, scope, at)? {
            Ty::Class(id) => Ok(id),
            _ => Err(CheckError::at(
                at,
                format!(
                    "'{name}' is not a class, so '{}' cannot inherit from it",
                    decl.name()
                ),
            )),
        }
    }

    pub fn hierarchy_has_generic(&self, ty: Ty) -> bool {
        let mut current = Some(ty).filter(|t| t.is_class());
        while let Some(t) = current {
            if let Some((Kind::Struct, def, _)) = self.origin_of(t)
                && !self.struct_defs[def].generics().is_empty()
            {
                return true;
            }
            current = self.superclass(t);
        }
        false
    }

    pub fn drop_name(&self, id: StructId) -> String {
        let name = self
            .struct_sig(id)
            .map_or_else(String::new, |s| s.name.clone());
        format!("{name}.$drop")
    }

    pub fn construct(&self, ty: Ty, members: Vec<TExpr>) -> TExpr {
        match ty {
            Ty::Class(id) => {
                let tag = i64::try_from(id.index()).unwrap_or(i64::MAX);
                let header = [
                    TExpr::Int(tag),
                    TExpr::Int(1),
                    TExpr::ClassDesc(ty),
                    TExpr::Int(0),
                ];
                let args = header.into_iter().chain(members).collect();
                TExpr::New { ty, args }
            }
            _ => TExpr::StructInit { ty, args: members },
        }
    }

    pub fn superclass(&self, ty: Ty) -> Option<Ty> {
        let Ty::Class(id) = ty else { return None };
        let parent = self.instances.borrow().superclass.get(&id).copied()?;
        Some(Ty::Class(parent))
    }

    pub fn is_subclass(&self, sub: Ty, sup: Ty) -> bool {
        if sub == sup {
            return true;
        }
        if let (Some(from), Some(to)) = (self.meta_target(sub), self.meta_target(sup)) {
            return self.meta_converts(from, to);
        }
        if let Some(protocol) = self.existential_protocol(sup) {
            if let Some(held) = self.existential_protocol(sub) {
                return self.existential_implies(&held, &protocol);
            }
            return sub.is_class()
                && (self.type_arguments(sub).is_empty()
                    || protocol == ANY
                    || self.witness_slot(&protocol, None).is_some())
                && self.conforms(sub, &protocol);
        }
        let mut current = Some(sub);
        while let Some(ty) = current {
            if ty == sup {
                return true;
            }
            current = self.superclass(ty);
        }
        false
    }

    pub fn instantiate_enum(
        &self,
        def: usize,
        args: Vec<Ty>,
        scope: &Scope,
        line: u32,
    ) -> CResult<EnumId> {
        let key = (def, args);
        if let Some(id) = self.instances.borrow().enum_index.get(&key) {
            return Ok(*id);
        }
        let decl = &self.enum_defs[def];
        let name = self.instance_name(decl.name(), &key.1, scope);
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        self.check_type_bounds(&bounds, &key.1, decl.name(), line)?;
        if !self.instances.borrow_mut().enum_pending.insert(key.clone()) {
            return Err(CheckError::at(
                line,
                format!("an enum cannot contain itself: '{name}'"),
            ));
        }
        let cases = self.enum_cases(decl, &key.1, &name, line);
        self.instances.borrow_mut().enum_pending.remove(&key);
        let mut cases = cases?;
        let has_payload = decl.has_payload();
        let at = if line == 0 { decl.line() } else { line };
        let mut instances = self.instances.borrow_mut();
        let id = EnumId::new(instances.enums.len());
        let layout = if has_payload {
            let widest = cases.iter().map(|c| c.payload.len()).max().unwrap_or(0);
            let mut fields = vec![FieldSig {
                name: "tag".to_string(),
                ty: Ty::Int,
                mutable: false,
                unowned: false,
                weak: false,
            }];
            let mut string_slots: Vec<Option<usize>> = vec![None; widest];
            let mut extra = 0;
            for (slot, string_slot) in string_slots.iter_mut().enumerate() {
                let (ty, mixed) = Self::slot_plan(&cases, slot).ok_or_else(|| {
                    CheckError::at(
                        at,
                        format!(
                            "the payloads at position {slot} of '{name}' must have the same type when it is a class or a struct"
                        ),
                    )
                })?;
                if mixed {
                    *string_slot = Some(1 + widest + extra);
                    extra += 1;
                }
                fields.push(FieldSig {
                    name: format!("payload{slot}"),
                    ty,
                    mutable: false,
                    unowned: false,
                    weak: false,
                });
            }
            for (slot, string_slot) in string_slots.iter().enumerate() {
                if string_slot.is_some() {
                    fields.push(FieldSig {
                        name: format!("payload_string{slot}"),
                        ty: Ty::Str,
                        mutable: false,
                        unowned: false,
                        weak: false,
                    });
                }
            }
            for case in &mut cases {
                case.slots = case
                    .payload
                    .iter()
                    .enumerate()
                    .map(|(position, ty)| match (ty, string_slots[position]) {
                        (Ty::Str, Some(slot)) => slot,
                        _ => 1 + position,
                    })
                    .collect();
            }
            let layout = StructId::new(instances.structs.len());
            instances.structs.push(Rc::new(StructSig {
                name: name.clone(),
                fields,
            }));
            instances.struct_origin.push(Origin::EnumLayout(id));
            instances.layout_owner.insert(layout, id);
            Some(layout)
        } else {
            None
        };
        instances.enums.push(Rc::new(EnumSig {
            name,
            base_name: decl.name().to_string(),
            cases,
            has_payload,
            layout,
        }));
        instances.enum_origin.push((def, key.1.clone()));
        instances.enum_index.insert(key, id);
        Ok(id)
    }

    fn slot_plan(cases: &[CaseSig], slot: usize) -> Option<(Ty, bool)> {
        let types: Vec<Ty> = cases
            .iter()
            .filter_map(|c| c.payload.get(slot).copied())
            .collect();
        let first = *types.first()?;
        if types.iter().all(|t| *t == first) {
            return Some((first, false));
        }
        let mixed = types.contains(&Ty::Str);
        let others: Vec<Ty> = types.into_iter().filter(|t| *t != Ty::Str).collect();
        let head = *others.first()?;
        if others.iter().all(|t| *t == head) {
            Some((head, mixed))
        } else if others
            .iter()
            .any(|t| matches!(t, Ty::Class(_) | Ty::Struct(_) | Ty::Func(_)))
        {
            None
        } else {
            Some((Ty::Int, mixed))
        }
    }

    fn enum_cases(
        &self,
        decl: &EnumDecl,
        args: &[Ty],
        name: &str,
        line: u32,
    ) -> CResult<Vec<CaseSig>> {
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        let own_scope = self.type_scope(decl.name(), decl.generics(), &bounds, args);
        let at = if line == 0 { decl.line() } else { line };
        let mut cases: Vec<CaseSig> = Vec::new();
        for case in decl.cases() {
            if cases.iter().any(|c| c.name == case.name()) {
                return Err(CheckError::at(
                    at,
                    format!("duplicate case '{}' in '{name}'", case.name()),
                ));
            }
            let mut payload = Vec::new();
            for tr in case.payload() {
                payload.push(self.resolve_type(tr, &own_scope, at)?);
            }
            let slots = (0..payload.len()).map(|position| 1 + position).collect();
            cases.push(CaseSig {
                name: case.name().to_string(),
                payload,
                slots,
                labels: case.labels().to_vec(),
            });
        }
        Ok(cases)
    }

    pub fn struct_ty(&self, def: usize, id: StructId) -> Ty {
        if self.struct_defs[def].is_class() {
            Ty::Class(id)
        } else {
            Ty::Struct(id)
        }
    }

    pub fn enum_ty(&self, id: EnumId) -> Ty {
        match self.instances.borrow().enums[id.index()].layout {
            Some(layout) => Ty::Struct(layout),
            None => Ty::Enum(id),
        }
    }

    fn enum_cell(&mut self, id: EnumId) -> Ty {
        let mut instances = self.instances.borrow_mut();
        if let Some(cell) = instances.cell_index.get(&id) {
            return Ty::Struct(*cell);
        }
        let name = format!("{}.self", instances.enums[id.index()].name);
        let cell = StructId::new(instances.structs.len());
        instances.structs.push(Rc::new(StructSig {
            name,
            fields: vec![FieldSig {
                name: "value".to_string(),
                ty: Ty::Int,
                mutable: true,
                unowned: false,
                weak: false,
            }],
        }));
        instances.struct_origin.push(Origin::EnumCell(id));
        instances.cell_owner.insert(cell, id);
        instances.cell_index.insert(id, cell);
        Ty::Struct(cell)
    }

    pub fn cell_enum(&self, ty: Ty) -> Option<Ty> {
        let Ty::Struct(cell) = ty else { return None };
        let id = self.instances.borrow().cell_owner.get(&cell).copied()?;
        Some(Ty::Enum(id))
    }

    pub fn enum_of(&self, ty: Ty) -> Option<Rc<EnumSig>> {
        let instances = self.instances.borrow();
        match ty {
            Ty::Enum(id) => instances.enums.get(id.index()).cloned(),
            Ty::Struct(layout) => {
                let id = instances.layout_owner.get(&layout)?;
                instances.enums.get(id.index()).cloned()
            }
            _ => None,
        }
    }

    pub fn struct_sig(&self, id: StructId) -> Option<Rc<StructSig>> {
        self.instances.borrow().structs.get(id.index()).cloned()
    }

    pub fn enum_sig(&self, id: EnumId) -> Option<Rc<EnumSig>> {
        self.instances.borrow().enums.get(id.index()).cloned()
    }

    pub fn func(&self, name: &str) -> Option<&FuncSig> {
        self.funcs.get(name)
    }

    pub fn field_default(&self, struct_name: &str, field: &str) -> Option<&Expr> {
        let def = self.struct_def_ids.get(struct_name)?;
        self.struct_defs
            .get(*def)?
            .fields()
            .iter()
            .find(|f| f.name() == field)?
            .default()
    }

    pub fn has_field_defaults(&self, struct_name: &str) -> bool {
        self.struct_def_ids
            .get(struct_name)
            .and_then(|def| self.struct_defs.get(*def))
            .is_some_and(|decl| decl.fields().iter().any(|f| f.default().is_some()))
    }

    pub fn struct_def(&self, name: &str) -> Option<usize> {
        self.struct_def_ids.get(name).copied()
    }

    pub fn enum_def(&self, name: &str) -> Option<usize> {
        self.enum_def_ids.get(name).copied()
    }

    pub fn struct_sig_of_def(&self, def: usize) -> Option<String> {
        self.struct_defs.get(def).map(|d| d.name().to_string())
    }

    pub fn struct_generics(&self, def: usize) -> &[String] {
        self.struct_defs[def].generics()
    }

    pub fn enum_generics(&self, def: usize) -> &[String] {
        self.enum_defs[def].generics()
    }

    pub fn is_enum_ty(&self, ty: Ty) -> bool {
        self.enum_of(ty).is_some()
    }

    pub fn type_name(&self, ty: Ty) -> String {
        self.display(ty, &[])
    }

    pub fn optional_of(&self, ty: Ty) -> CResult<Ty> {
        let id = self.instantiate_enum(0, vec![ty], &[], 0)?;
        Ok(self.enum_ty(id))
    }

    pub fn array_element(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Struct, 1, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn hashable(&self, ty: Ty) -> bool {
        match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) | Ty::Param(_) => true,
            Ty::Class(_) => self
                .array_element(ty)
                .is_some_and(|element| self.hashable(element)),
            Ty::Struct(_) => match self.unwrapped(ty) {
                Some(inner) => self.hashable(inner),
                None => self.enum_of(ty).is_none() && self.equality_leaves(0, ty).is_ok(),
            },
            _ => false,
        }
    }

    pub fn table_parts(&self, ty: Ty) -> Option<(Ty, Ty)> {
        match self.origin_of(ty)? {
            (Kind::Struct, 2, args) => Some((*args.first()?, *args.get(1)?)),
            (Kind::Struct, 3, args) => Some((*args.first()?, Ty::Void)),
            _ => None,
        }
    }

    pub fn is_set(&self, ty: Ty) -> bool {
        matches!(self.origin_of(ty), Some((Kind::Struct, 3, _)))
    }

    pub fn dictionary_of(&self, key: Ty, value: Ty, line: u32) -> CResult<Ty> {
        let id = self.instantiate_struct(2, vec![key, value], &[], line)?;
        Ok(self.struct_ty(2, id))
    }

    pub fn set_of(&self, element: Ty, line: u32) -> CResult<Ty> {
        let id = self.instantiate_struct(3, vec![element], &[], line)?;
        Ok(self.struct_ty(3, id))
    }

    pub fn array_of(&self, element: Ty, line: u32) -> CResult<Ty> {
        let id = self.instantiate_struct(1, vec![element], &[], line)?;
        Ok(self.struct_ty(1, id))
    }

    pub fn unwrapped(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Enum, 0, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn display(&self, ty: Ty, scope: &Scope) -> String {
        if let Some(inner) = self.unwrapped(ty) {
            return format!("{}?", self.display(inner, scope));
        }
        if let Some(elements) = self.tuple_elements(ty) {
            let labels = self.tuple_labels(ty).unwrap_or_default();
            let shown: Vec<String> = elements
                .iter()
                .enumerate()
                .map(|(index, e)| {
                    let text = self.display(*e, scope);
                    match labels.get(index).cloned().flatten() {
                        Some(label) => format!("{label}: {text}"),
                        None => text,
                    }
                })
                .collect();
            return format!("({})", shown.join(", "));
        }
        if let Some((params, ret)) = self.func_parts(ty) {
            let shown: Vec<String> = params.iter().map(|p| self.display(*p, scope)).collect();
            return format!("({}) -> {}", shown.join(", "), self.display(ret, scope));
        }
        if let Some(target) = self.meta_target(ty) {
            return format!("{}.Type", self.display(target, scope));
        }
        if let Some(element) = self.array_element(ty) {
            return format!("[{}]", self.display(element, scope));
        }
        if let Some((key, value)) = self.table_parts(ty) {
            return if self.is_set(ty) {
                format!("Set<{}>", self.display(key, scope))
            } else {
                format!(
                    "[{}: {}]",
                    self.display(key, scope),
                    self.display(value, scope)
                )
            };
        }
        match ty {
            Ty::Int => "Int".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Str => "String".to_string(),
            Ty::Char => "Character".to_string(),
            Ty::Void => "Void".to_string(),
            Ty::Param(index) => scope
                .iter()
                .find(|(_, t)| *t == Ty::Param(index))
                .map_or_else(|| format!("T{index}"), |(name, _)| name.clone()),
            Ty::Assoc(packed) => {
                let (index, ids) = Ty::assoc_parts(packed);
                scope.iter().find(|(_, t)| *t == ty).map_or_else(
                    || {
                        let names: Vec<&str> = ids
                            .iter()
                            .map(|id| self.assoc_types.get(*id).map_or("?", |(_, n)| n.as_str()))
                            .collect();
                        format!("T{index}.{}", names.join("."))
                    },
                    |(name, _)| name.clone(),
                )
            }
            Ty::Struct(id) | Ty::Class(id) => self
                .struct_sig(id)
                .map_or_else(String::new, |s| shown_name(&s.name)),
            Ty::Enum(id) => self
                .enum_sig(id)
                .map_or_else(String::new, |e| shown_name(&e.name)),
            Ty::Func(_) => "function".to_string(),
            Ty::Tag(index) => self
                .instances
                .borrow()
                .labels
                .get(index)
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn origin_of(&self, ty: Ty) -> Option<(Kind, usize, Vec<Ty>)> {
        let instances = self.instances.borrow();
        match ty {
            Ty::Struct(id) | Ty::Class(id) => match instances.struct_origin.get(id.index())? {
                Origin::Struct { def, args } => Some((Kind::Struct, *def, args.clone())),
                Origin::EnumLayout(owner) | Origin::EnumCell(owner) => {
                    let (def, args) = instances.enum_origin.get(owner.index())?;
                    Some((Kind::Enum, *def, args.clone()))
                }
                Origin::Existential(_) => None,
            },
            Ty::Enum(id) => {
                let (def, args) = instances.enum_origin.get(id.index())?;
                Some((Kind::Enum, *def, args.clone()))
            }
            _ => None,
        }
    }

    pub fn label_tag(&self, label: Option<&str>) -> Ty {
        let Some(text) = label.filter(|l| !l.is_empty()) else {
            return Ty::Tag(0);
        };
        let mut instances = self.instances.borrow_mut();
        if instances.labels.is_empty() {
            instances.labels.push(String::new());
        }
        if let Some(index) = instances.label_index.get(text) {
            return Ty::Tag(*index);
        }
        let index = instances.labels.len();
        instances.labels.push(text.to_string());
        instances.label_index.insert(text.to_string(), index);
        Ty::Tag(index)
    }

    pub fn tuple_of(&self, elements: Vec<Ty>, line: u32) -> CResult<Ty> {
        let labels = vec![None; elements.len()];
        self.tuple_of_labeled(elements, &labels, line)
    }

    pub fn tuple_of_labeled(
        &self,
        elements: Vec<Ty>,
        labels: &[Option<String>],
        line: u32,
    ) -> CResult<Ty> {
        let def = TUPLE_DEF + elements.len().saturating_sub(2);
        let mut args = elements;
        args.extend(labels.iter().map(|l| self.label_tag(l.as_deref())));
        let id = self.instantiate_struct(def, args, &[], line)?;
        Ok(self.struct_ty(def, id))
    }

    pub fn is_instance_of(&self, ty: Ty, base: &str) -> bool {
        matches!(self.origin_of(ty), Some((Kind::Struct, def, _)) if self.struct_def(base) == Some(def))
    }

    pub fn tuple_elements(&self, ty: Ty) -> Option<Vec<Ty>> {
        match self.origin_of(ty)? {
            (Kind::Struct, def, args) if (TUPLE_DEF..TUPLE_DEF + MAX_TUPLE - 1).contains(&def) => {
                Some(args[..args.len() / 2].to_vec())
            }
            _ => None,
        }
    }

    pub fn tuple_labels(&self, ty: Ty) -> Option<Vec<Option<String>>> {
        match self.origin_of(ty)? {
            (Kind::Struct, def, args) if (TUPLE_DEF..TUPLE_DEF + MAX_TUPLE - 1).contains(&def) => {
                let instances = self.instances.borrow();
                Some(
                    args[args.len() / 2..]
                        .iter()
                        .map(|tag| match tag {
                            Ty::Tag(index) if *index > 0 => instances.labels.get(*index).cloned(),
                            _ => None,
                        })
                        .collect(),
                )
            }
            _ => None,
        }
    }

    pub fn weak_cell_of(&self, class: Ty) -> Ty {
        let id = self
            .instantiate_struct(WEAK_CELL_DEF, vec![class], &[], 0)
            .unwrap_or(StructId::new(0));
        self.struct_ty(WEAK_CELL_DEF, id)
    }

    pub fn unowned_cell_of(&self, class: Ty) -> Ty {
        let id = self
            .instantiate_struct(UNOWNED_CELL_DEF, vec![class], &[], 0)
            .unwrap_or(StructId::new(0));
        self.struct_ty(UNOWNED_CELL_DEF, id)
    }

    pub fn cell_of(&self, ty: Ty) -> Ty {
        let id = self
            .instantiate_struct(CELL_DEF, vec![ty], &[], 0)
            .unwrap_or(StructId::new(0));
        self.struct_ty(CELL_DEF, id)
    }

    pub fn register_global(&self, name: &str, ty: Ty, mutable: bool) -> bool {
        let mut instances = self.instances.borrow_mut();
        if instances.globals.iter().any(|(n, _, _)| n == name) {
            return false;
        }
        instances.globals.push((name.to_string(), ty, mutable));
        true
    }

    pub fn global(&self, name: &str) -> Option<(Ty, bool)> {
        self.instances
            .borrow()
            .globals
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, ty, mutable)| (*ty, *mutable))
    }

    pub fn string_index(&self) -> CResult<Ty> {
        let id = self.instantiate_struct(STRING_INDEX_DEF, Vec::new(), &[], 0)?;
        Ok(self.struct_ty(STRING_INDEX_DEF, id))
    }

    pub fn meta_of(&self, ty: Ty) -> CResult<Ty> {
        let id = self.instantiate_struct(META_DEF, vec![ty], &[], 0)?;
        Ok(self.struct_ty(META_DEF, id))
    }

    pub fn box_target(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Struct, 0, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn runtime_name(&self, ty: Ty) -> String {
        if let Some(element) = self.array_element(ty) {
            format!("Array<{}>", self.type_name(element))
        } else if let Some((key, value)) = self.table_parts(ty) {
            if self.is_set(ty) {
                format!("Set<{}>", self.type_name(key))
            } else {
                format!(
                    "Dictionary<{}, {}>",
                    self.type_name(key),
                    self.type_name(value)
                )
            }
        } else if let Some(inner) = self.unwrapped(ty) {
            format!("Optional<{}>", self.type_name(inner))
        } else {
            self.type_name(ty)
        }
    }

    pub fn meta_converts(&self, from: Ty, to: Ty) -> bool {
        from == to
            || self.is_subclass(from, to)
            || self
                .existential_protocol(to)
                .is_some_and(|protocol| self.conforms(from, &protocol))
    }

    pub fn meta_target(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Struct, META_DEF, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn cell_value(&self, cell: Ty) -> Option<Ty> {
        match self.origin_of(cell)? {
            (Kind::Struct, CELL_DEF, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn register_closure(&self, name: String, body: Rc<TFunc>) {
        self.instances.borrow_mut().closures.insert(name, body);
    }

    pub fn closure(&self, name: &str) -> Option<Rc<TFunc>> {
        self.instances.borrow().closures.get(name).cloned()
    }

    pub fn func_ty(&self, params: Vec<Ty>, ret: Ty) -> Ty {
        let mut instances = self.instances.borrow_mut();
        let key = (params, ret);
        if let Some(index) = instances.func_index.get(&key) {
            return Ty::Func(*index);
        }
        let index = instances.funcs.len();
        instances.funcs.push(key.clone());
        instances.func_index.insert(key, index);
        Ty::Func(index)
    }

    pub fn func_parts(&self, ty: Ty) -> Option<(Vec<Ty>, Ty)> {
        let Ty::Func(index) = ty else { return None };
        self.instances.borrow().funcs.get(index).cloned()
    }

    pub fn contains_func(&self, ty: Ty) -> bool {
        match ty {
            Ty::Func(_) => true,
            _ => self
                .origin_of(ty)
                .is_some_and(|(_, _, args)| args.iter().any(|a| self.contains_func(*a))),
        }
    }

    pub fn collect_params(&self, ty: Ty, out: &mut Vec<usize>) {
        if let Some((params, ret)) = self.func_parts(ty) {
            for param in params {
                self.collect_params(param, out);
            }
            self.collect_params(ret, out);
            return;
        }
        match ty {
            Ty::Param(index) => out.push(index),
            Ty::Assoc(packed) => out.push(Ty::assoc_parts(packed).0),
            _ => {
                if let Some((_, _, args)) = self.origin_of(ty) {
                    for arg in args {
                        self.collect_params(arg, out);
                    }
                }
            }
        }
    }

    pub fn subst_known(&self, ty: Ty, bound: &[Option<Ty>]) -> Option<Ty> {
        let mut used = Vec::new();
        self.collect_params(ty, &mut used);
        if used
            .iter()
            .any(|index| bound.get(*index).copied().flatten().is_none())
        {
            return None;
        }
        let args: Vec<Ty> = bound.iter().map(|b| b.unwrap_or(Ty::Void)).collect();
        self.subst(ty, &args, &[], 0).ok()
    }

    pub fn has_param(&self, ty: Ty) -> bool {
        if let Some((params, ret)) = self.func_parts(ty) {
            return params.iter().any(|p| self.has_param(*p)) || self.has_param(ret);
        }
        match ty {
            Ty::Param(_) | Ty::Assoc(_) => true,
            _ => self
                .origin_of(ty)
                .is_some_and(|(_, _, args)| args.iter().any(|a| self.has_param(*a))),
        }
    }

    pub fn unify(&self, pattern: Ty, actual: Ty, bound: &mut [Option<Ty>]) -> bool {
        if matches!(pattern, Ty::Assoc(_)) {
            return true;
        }
        if let Ty::Param(index) = pattern {
            return match bound.get_mut(index) {
                Some(slot @ None) => {
                    *slot = Some(actual);
                    true
                }
                Some(Some(existing)) => *existing == actual,
                None => false,
            };
        }
        if let (Some((pattern_params, pattern_ret)), Some((actual_params, actual_ret))) =
            (self.func_parts(pattern), self.func_parts(actual))
        {
            return pattern_params.len() == actual_params.len()
                && pattern_params
                    .iter()
                    .zip(&actual_params)
                    .all(|(p, a)| self.unify(*p, *a, bound))
                && self.unify(pattern_ret, actual_ret, bound);
        }
        if pattern.is_class()
            && let Some((_, pattern_def, _)) = self.origin_of(pattern)
        {
            let mut current = Some(actual);
            while let Some(candidate) = current {
                if self
                    .origin_of(candidate)
                    .is_some_and(|(_, d, _)| d == pattern_def)
                {
                    return self.unify_instances(pattern, candidate, bound);
                }
                current = self.superclass(candidate);
            }
        }
        self.unify_instances(pattern, actual, bound)
    }

    fn unify_instances(&self, pattern: Ty, actual: Ty, bound: &mut [Option<Ty>]) -> bool {
        match (self.origin_of(pattern), self.origin_of(actual)) {
            (Some((pk, pd, pargs)), Some((ak, ad, aargs))) if pk == ak && pd == ad => pargs
                .iter()
                .zip(aargs.iter())
                .all(|(p, a)| self.unify(*p, *a, bound)),
            _ => pattern == actual,
        }
    }

    fn project(&self, base: Ty, ids: &[usize], line: u32) -> CResult<Ty> {
        let mut current = base;
        for (position, id) in ids.iter().enumerate() {
            match current {
                Ty::Param(p) => return self.projected_path(p, &[], &ids[position..], line),
                Ty::Assoc(packed) => {
                    let (index, held) = Ty::assoc_parts(packed);
                    return self.projected_path(index, &held, &ids[position..], line);
                }
                concrete => {
                    current = self.assoc_binding(concrete, *id).ok_or_else(|| {
                        let (protocol, name) = self
                            .assoc_types
                            .get(*id)
                            .map_or(("?", "?"), |(p, n)| (p.as_str(), n.as_str()));
                        CheckError::at(
                            line,
                            format!(
                                "'{}' does not define the associated type '{name}' of '{protocol}'",
                                self.type_name(concrete)
                            ),
                        )
                    })?;
                }
            }
        }
        Ok(current)
    }

    fn projected_path(
        &self,
        index: usize,
        held: &[usize],
        more: &[usize],
        line: u32,
    ) -> CResult<Ty> {
        let path: Vec<usize> = held.iter().chain(more).copied().collect();
        if path.len() > Ty::MAX_ASSOC_DEPTH {
            return Err(CheckError::at(
                line,
                "an associated type of an associated type is nested too deeply",
            ));
        }
        Ok(Ty::assoc_path(index, &path))
    }

    pub fn subst(&self, ty: Ty, args: &[Ty], scope: &Scope, line: u32) -> CResult<Ty> {
        self.subst_with(ty, args, scope, &[], line)
    }

    pub fn subst_with(
        &self,
        ty: Ty,
        args: &[Ty],
        scope: &Scope,
        rewrites: &[(Ty, Ty)],
        line: u32,
    ) -> CResult<Ty> {
        if let Ty::Assoc(packed) = ty {
            let (index, ids) = Ty::assoc_parts(packed);
            let base = args
                .get(index)
                .copied()
                .ok_or_else(|| CheckError::at(line, "internal error: unbound type parameter"))?;
            let projected = self.project(base, &ids, line)?;
            return Ok(Self::rewritten(projected, rewrites));
        }
        if let Ty::Param(index) = ty {
            return args
                .get(index)
                .copied()
                .ok_or_else(|| CheckError::at(line, "internal error: unbound type parameter"));
        }
        if let Some((params, ret)) = self.func_parts(ty) {
            let params = params
                .iter()
                .map(|p| self.subst_with(*p, args, scope, rewrites, line))
                .collect::<CResult<Vec<_>>>()?;
            let ret = self.subst_with(ret, args, scope, rewrites, line)?;
            return Ok(self.func_ty(params, ret));
        }
        let Some((kind, def, inner)) = self.origin_of(ty) else {
            return Ok(ty);
        };
        if !inner.iter().any(|a| self.has_param(*a)) {
            return Ok(ty);
        }
        let substituted = inner
            .iter()
            .map(|a| self.subst_with(*a, args, scope, rewrites, line))
            .collect::<CResult<Vec<_>>>()?;
        match kind {
            Kind::Struct => {
                let id = self.instantiate_struct(def, substituted, scope, line)?;
                Ok(self.struct_ty(def, id))
            }
            Kind::Enum => {
                let id = self.instantiate_enum(def, substituted, scope, line)?;
                Ok(self.enum_ty(id))
            }
        }
    }

    pub fn apply_rewrites(scope: &mut [(String, Ty)], rewrites: &[(Ty, Ty)]) {
        for entry in scope.iter_mut() {
            entry.1 = Self::rewritten(entry.1, rewrites);
        }
    }

    pub fn unsatisfied_projection(
        &self,
        sig: &FuncSig,
        type_args: &[Ty],
        caller_bounds: &[Vec<String>],
        extras: &[(Ty, Vec<String>)],
    ) -> Option<String> {
        for (assoc, protocols) in &sig.projected_bounds {
            let Ok(actual) = self.subst(*assoc, type_args, &[], 0) else {
                continue;
            };
            for protocol in protocols {
                let holds = match actual {
                    Ty::Param(index) => caller_bounds
                        .get(index)
                        .is_some_and(|have| bound_includes(have, protocol)),
                    Ty::Assoc(_) => {
                        bound_includes(&self.assoc_bounds(actual), protocol)
                            || extras
                                .iter()
                                .any(|(ty, bound)| *ty == actual && bound_includes(bound, protocol))
                    }
                    other => self.conforms_in(other, protocol, caller_bounds),
                };
                if !holds {
                    return Some(format!(
                        "type '{}' does not conform to the protocol '{protocol}' required of its associated type",
                        self.type_name(actual)
                    ));
                }
            }
        }
        for (from, to) in &sig.rewrites {
            let (Ok(left), Ok(right)) = (
                self.subst(*from, type_args, &[], 0),
                self.subst(*to, type_args, &[], 0),
            ) else {
                continue;
            };
            if left != right {
                return Some(format!(
                    "the associated type '{}' is not the same type as '{}'",
                    self.type_name(left),
                    self.type_name(right)
                ));
            }
        }
        None
    }

    fn rewritten(ty: Ty, rewrites: &[(Ty, Ty)]) -> Ty {
        rewrites
            .iter()
            .find(|(from, _)| *from == ty)
            .map_or(ty, |(_, to)| *to)
    }

    pub fn layouts(&self) -> Vec<TStruct> {
        let instances = self.instances.borrow();
        instances
            .structs
            .iter()
            .map(|s| {
                let mut slots = Vec::new();
                let mut starts = Vec::new();
                for field in &s.fields {
                    starts.push(slots.len());
                    Self::flatten(&instances, field.ty, &mut slots);
                }
                TStruct::new(s.name.clone(), slots, starts)
            })
            .collect()
    }

    fn flatten(instances: &Instances, ty: Ty, slots: &mut Vec<Ty>) {
        match ty {
            Ty::Struct(id) => match instances.structs.get(id.index()) {
                Some(sig) => {
                    for field in &sig.fields {
                        Self::flatten(instances, field.ty, slots);
                    }
                }
                None => slots.push(ty),
            },
            other => slots.push(other),
        }
    }
}

fn infer_associated_types(decls: &mut [Decl]) {
    let protocols: HashMap<String, ProtocolDecl> = decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Protocol(p) => Some((p.name().to_string(), p.clone())),
            _ => None,
        })
        .collect();
    let methods: Vec<FuncDecl> = decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Func(f) if f.owner().is_some() => Some(f.clone()),
            _ => None,
        })
        .collect();
    for decl in decls.iter_mut() {
        match decl {
            Decl::Struct(s) => {
                let inferred = inferred_aliases(
                    s.name(),
                    s.generics(),
                    s.conformances(),
                    s.aliases(),
                    &protocols,
                    &methods,
                );
                if !inferred.is_empty() {
                    let mut aliases = s.aliases().to_vec();
                    aliases.extend(inferred);
                    *s = s.clone().with_aliases(aliases);
                }
            }
            Decl::Enum(e) => {
                let inferred = inferred_aliases(
                    e.name(),
                    e.generics(),
                    e.conformances(),
                    e.aliases(),
                    &protocols,
                    &methods,
                );
                if !inferred.is_empty() {
                    let mut aliases = e.aliases().to_vec();
                    aliases.extend(inferred);
                    *e = e.clone().with_aliases(aliases);
                }
            }
            _ => {}
        }
    }
}

fn inferred_aliases(
    owner: &str,
    generics: &[String],
    conformances: &[String],
    declared: &[(String, TypeRef)],
    protocols: &HashMap<String, ProtocolDecl>,
    methods: &[FuncDecl],
) -> Vec<(String, TypeRef)> {
    let mut found: Vec<(String, TypeRef)> = Vec::new();
    let mut pending: Vec<&str> = conformances.iter().map(String::as_str).collect();
    let mut seen: Vec<&str> = Vec::new();
    while let Some(name) = pending.pop() {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let Some(protocol) = protocols.get(name) else {
            continue;
        };
        pending.extend(protocol.inherited().iter().map(String::as_str));
        for item in protocol.associated() {
            if declared.iter().chain(&found).any(|(n, _)| n == item) {
                continue;
            }
            let binding = protocol.requirements().iter().find_map(|requirement| {
                methods
                    .iter()
                    .filter(|m| m.owner() == Some(owner))
                    .filter(|m| {
                        m.name().rsplit('.').next() == requirement.name().rsplit('.').next()
                            && m.params().len() == requirement.params().len()
                    })
                    .find_map(|method| {
                        let mut bound = None;
                        let pairs = requirement
                            .params()
                            .iter()
                            .zip(method.params())
                            .filter(|(r, m)| r.label() == m.label())
                            .map(|(r, m)| (r.ty(), m.ty()))
                            .chain(requirement.ret().zip(method.ret()));
                        for (pattern, actual) in pairs {
                            match_associated(pattern, actual, item, &mut bound);
                        }
                        bound
                    })
            });
            if let Some(binding) = binding {
                found.push((item.clone(), with_own_parameters(&binding, owner, generics)));
            }
        }
    }
    found
}

fn match_associated(pattern: &TypeRef, actual: &TypeRef, item: &str, bound: &mut Option<TypeRef>) {
    if pattern.name() == item && pattern.args().is_empty() {
        if bound.is_none() {
            *bound = Some(actual.clone());
        }
    } else if pattern.name() == actual.name() && pattern.args().len() == actual.args().len() {
        for (p, a) in pattern.args().iter().zip(actual.args()) {
            match_associated(p, a, item, bound);
        }
    }
}

fn with_own_parameters(ty: &TypeRef, owner: &str, generics: &[String]) -> TypeRef {
    if ty.name() == owner && ty.args().is_empty() && !generics.is_empty() {
        let args = generics
            .iter()
            .map(|g| TypeRef::new(g.clone(), Vec::new()))
            .collect();
        return TypeRef::new(owner.to_string(), args);
    }
    let args = ty
        .args()
        .iter()
        .map(|a| with_own_parameters(a, owner, generics))
        .collect();
    TypeRef::new(ty.name().to_string(), args)
}
