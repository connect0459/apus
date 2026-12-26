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

mod aliases;
mod associated;
use associated::*;
mod conformance;
mod existentials;
mod instances;
mod methods;
mod protocols;
mod queries;
mod registration;
mod resolution;
mod standard;
use standard::*;
mod unify;

pub const PRINT: &str = "print";
pub const FATAL_ERROR: &str = "fatalError";
pub const PRECONDITION_FAILURE: &str = "preconditionFailure";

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
pub const PACK_DEF: usize = STRING_INDEX_DEF + 1;
pub const MAX_PACK: usize = 8;
const LAST_BUILTIN_DEF: usize = PACK_DEF + MAX_PACK;
pub const DICTIONARY: &str = "Dictionary";
pub const SET: &str = "Set";
pub const DICT_COUNT: usize = 4;
pub const DICT_USED: usize = 5;
pub const DICT_CAPACITY: usize = 6;
pub const DICT_ENTRIES: usize = 7;
pub const DICT_TABLE: usize = 8;
pub const HASH: &str = "$hash";
pub const GENERIC_TEXT: &str = "$genericText";
pub const GENERIC_ELEMENT_TEXT: &str = "$genericElementText";
pub const COMBINE: &str = "$combine";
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
pub const TABLE_TEXT: &str = "$tableText";
pub const SHOW: &str = "$show";
pub const SHOW_ELEMENT: &str = "$showElement";
pub const ARRAY_COUNT: usize = 4;
pub const ARRAY_CAPACITY: usize = 5;
pub const ARRAY_BUFFER: usize = 6;
pub const OPTIONAL: &str = "Optional";
pub const NONE_CASE: usize = 0;
pub const SOME_CASE: usize = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Conformer {
    Class(Ty),
    Boxed { value: Ty, boxed: Ty },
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
pub const ENCODABLE: &str = "Encodable";
pub const DECODABLE: &str = "Decodable";
pub const CODABLE: &str = "Codable";
pub const CASE_ITERABLE: &str = "CaseIterable";
pub const RESULT: &str = "$Result";
pub const SUCCESS_CASE: usize = 0;
pub const FAILURE_CASE: usize = 1;
pub const EQUATABLE: &str = "Equatable";
pub const SEQUENCE: &str = "Sequence";
pub const COMPARABLE: &str = "Comparable";
pub const HASHABLE: &str = "Hashable";
pub const NUMERIC: &str = "Numeric";
pub const SELF_TYPE: &str = "Self";
pub type CResult<T> = Result<T, CheckError>;

#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    name: String,
    params: Vec<ParamSig>,
    ret: Ty,
    mutating: bool,
    generics: Vec<String>,
    bounds: Vec<Vec<String>>,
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

    pub fn generics(&self) -> &[String] {
        &self.generics
    }

    pub fn bounds(&self) -> &[Vec<String>] {
        &self.bounds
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

pub(crate) fn is_basic(ty: Ty) -> bool {
    matches!(ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char)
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
    autoclosure: bool,
    default: Option<Expr>,
    variadic: bool,
    pack: bool,
}

impl ParamSig {
    pub fn new(label: Option<String>, ty: Ty) -> Self {
        Self {
            label,
            ty,
            inout: false,
            autoclosure: false,
            default: None,
            variadic: false,
            pack: false,
        }
    }

    pub fn is_autoclosure(&self) -> bool {
        self.autoclosure
    }

    pub fn as_inout(mut self) -> Self {
        self.inout = true;
        self
    }

    pub fn as_variadic(mut self) -> Self {
        self.variadic = true;
        self
    }

    pub fn is_pack(&self) -> bool {
        self.pack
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
    packs: Vec<(usize, usize)>,
}

impl FuncSig {
    pub fn packs(&self) -> &[(usize, usize)] {
        &self.packs
    }

    pub fn caller_bounds(&self) -> Vec<Vec<String>> {
        let mut bounds = self.bounds.clone();
        for (_, element) in &self.packs {
            if let Some(bound) = bounds.get_mut(*element) {
                bound.clear();
            }
        }
        bounds
    }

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
            packs: Vec::new(),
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
        for (_, element) in &self.packs {
            preset[*element] = Some(Ty::Void);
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
    body_inits: HashSet<String>,
    overloads: HashMap<String, Vec<String>>,
    overloaded_methods: std::collections::HashSet<String>,
    primitive_conformances: Vec<(Ty, Vec<String>, u32)>,
    conditional: Vec<Conditional>,
    builtin_aliases: Vec<(String, String, TypeRef)>,
    instances: RefCell<Instances>,
}
