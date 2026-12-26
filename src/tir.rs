use crate::ast::{BinOp, UnaryOp};
use crate::types::{StructId, Ty};

mod ops;
pub use ops::{ArrayOp, Descriptor, DictOp, StrOp};
mod rewrite;
pub use rewrite::{Dispatched, Witnessed};

pub const TAG_SLOT: usize = 0;
pub const RC_SLOT: usize = 1;
pub const DESC_SLOT: usize = 2;
pub const DESC_PARENT: usize = 1;
pub const DESC_NAME: usize = 2;
pub const DESC_WITNESS: usize = 3;
pub const DESC_SHOW: usize = 4;
pub const DESC_METHODS: usize = 6;
pub const WITNESS_CALL: usize = 1 << 20;
pub const SHOW_CALL: usize = 1 << 21;
pub const CONFORMS_METHOD: &str = "$conforms";
pub const CONFORMS_NONCLASS: &str = "$conforms-nonclass";
pub const UNOWNED_SLOT: usize = 3;
pub const HEADER_SLOTS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(usize);

impl LocalId {
    pub fn new(index: usize) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TStruct {
    name: String,
    fields: Vec<Ty>,
    starts: Vec<usize>,
    unowned: Vec<bool>,
}

impl TStruct {
    pub fn new(name: String, fields: Vec<Ty>, starts: Vec<usize>, unowned: Vec<bool>) -> Self {
        Self {
            name,
            fields,
            starts,
            unowned,
        }
    }

    pub fn is_unowned_slot(&self, slot: usize) -> bool {
        self.unowned.get(slot).copied().unwrap_or(false)
    }

    pub fn starts(&self) -> &[usize] {
        &self.starts
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn fields(&self) -> &[Ty] {
        &self.fields
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TFunc {
    name: String,
    param_count: usize,
    ret: Ty,
    locals: Vec<Ty>,
    body: Vec<TStmt>,
}

impl TFunc {
    pub fn new(
        name: String,
        param_count: usize,
        ret: Ty,
        locals: Vec<Ty>,
        body: Vec<TStmt>,
    ) -> Self {
        Self {
            name,
            param_count,
            ret,
            locals,
            body,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn param_count(&self) -> usize {
        self.param_count
    }

    pub fn param_types(&self) -> &[Ty] {
        &self.locals[..self.param_count]
    }

    pub fn ret(&self) -> Ty {
        self.ret
    }

    pub fn locals(&self) -> &[Ty] {
        &self.locals
    }

    pub fn body(&self) -> &[TStmt] {
        &self.body
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TStmt {
    Let {
        local: LocalId,
        init: TExpr,
    },
    Assign {
        local: LocalId,
        value: TExpr,
    },
    AssignField {
        local: LocalId,
        index: usize,
        value: TExpr,
    },
    AssignPath {
        base: TExpr,
        index: usize,
        value: TExpr,
    },
    Return(Option<TExpr>),
    Break(usize),
    Continue(usize),
    Block(Vec<TStmt>),
    If {
        cond: TExpr,
        then_body: Vec<TStmt>,
        else_body: Vec<TStmt>,
    },
    While {
        cond: TExpr,
        body: Vec<TStmt>,
    },
    ForPack {
        pack: TExpr,
        element: usize,
        local: LocalId,
        locals_start: usize,
        locals_end: usize,
        body: Vec<TStmt>,
    },
    ForRange {
        local: LocalId,
        lo: TExpr,
        hi: TExpr,
        inclusive: bool,
        body: Vec<TStmt>,
    },
    Print(TExpr),
    PrintPart(TExpr),
    Fatal(String),
    FatalText(TExpr),
    Eval(TExpr),
    Release(TExpr),
    Clear(LocalId),
    Free(TExpr),
    ReleaseUnowned(TExpr),
    SetGlobal {
        name: String,
        value: TExpr,
    },
    DropArray {
        array: TExpr,
        elem: Ty,
    },
    DropTable {
        table: TExpr,
        key: Ty,
        value: Ty,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TExpr {
    Int(i64),
    Double(f64),
    Bool(bool),
    Str(String),
    Char(u32),
    Local(LocalId, Ty),
    Unary {
        op: UnaryOp,
        expr: Box<TExpr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<TExpr>,
        rhs: Box<TExpr>,
    },
    Call {
        callee: String,
        type_args: Vec<Ty>,
        args: Vec<TExpr>,
        ret: Ty,
    },
    Virtual {
        cases: Vec<(i64, String)>,
        default: String,
        args: Vec<TExpr>,
        ret: Ty,
    },
    StructInit {
        ty: Ty,
        args: Vec<TExpr>,
    },
    New {
        ty: Ty,
        args: Vec<TExpr>,
    },
    Field {
        base: Box<TExpr>,
        index: usize,
        ty: Ty,
    },
    EnumCase {
        ty: Ty,
        index: usize,
    },
    Zero(Ty),
    Retain(Box<TExpr>),
    Moved(Box<TExpr>),
    Bind {
        local: LocalId,
        init: Box<TExpr>,
    },
    FuncAddr(String),
    ClassDesc(Ty),
    Descriptor(Box<Descriptor>),
    VCall {
        slot: usize,
        args: Vec<TExpr>,
        ret: Ty,
    },
    InstanceOf {
        object: Box<TExpr>,
        class: Box<TExpr>,
    },
    Conforms {
        object: Box<TExpr>,
        protocol: String,
    },
    StrOp {
        op: StrOp,
        args: Vec<TExpr>,
    },
    ArrayOp {
        op: ArrayOp,
        elem: Ty,
        args: Vec<TExpr>,
        ty: Ty,
    },
    Then {
        value: Box<TExpr>,
        after: Vec<TStmt>,
    },
    DictOp {
        op: DictOp,
        key: Ty,
        value: Ty,
        hash: String,
        equal: String,
        args: Vec<TExpr>,
        ty: Ty,
    },
    HashMix {
        acc: Box<TExpr>,
        value: Box<TExpr>,
    },
    Closure {
        func: String,
        type_args: Vec<Ty>,
        captures: Vec<TExpr>,
        params: Vec<Ty>,
        ret: Ty,
        ty: Ty,
        drop: String,
    },
    EnvCount(Box<TExpr>),
    DescName(Box<TExpr>),
    Retag(Box<TExpr>, Ty),
    ToExistential(Box<TExpr>, Ty),
    CastParam(Box<CastParam>),
    CallValue {
        func: Box<TExpr>,
        args: Vec<TExpr>,
        params: Vec<Ty>,
        ret: Ty,
    },
    GlobalCell {
        name: String,
        ty: Ty,
    },
    EnvCell {
        env: Box<TExpr>,
        index: usize,
        ty: Ty,
    },
    Capture(LocalId, Ty),
    Witness {
        protocol: String,
        method: String,
        self_ty: Ty,
        method_args: Vec<Ty>,
        args: Vec<TExpr>,
        ret: Ty,
    },
    Dispatch {
        protocol: String,
        method: String,
        args: Vec<TExpr>,
        ret: Ty,
    },
    Select {
        cond: Box<TExpr>,
        then: Box<TExpr>,
        otherwise: Box<TExpr>,
        ty: Ty,
    },
    Unwrap {
        base: Box<TExpr>,
        ty: Ty,
    },
    RetainUnowned(Box<TExpr>),
    LoadUnowned(Box<TExpr>),
    RetainWeak(Box<TExpr>),
    LoadWeak(Box<TExpr>),
}

impl TExpr {
    pub fn ty(&self) -> Ty {
        match self {
            TExpr::Int(_) => Ty::Int,
            TExpr::Double(_) => Ty::Double,
            TExpr::Bool(_) => Ty::Bool,
            TExpr::Str(_) => Ty::Str,
            TExpr::Char(_) => Ty::Char,
            TExpr::Local(_, ty) => *ty,
            TExpr::Unary {
                op: UnaryOp::ToDouble,
                ..
            } => Ty::Double,
            TExpr::Unary {
                op: UnaryOp::ToInt, ..
            } => Ty::Int,
            TExpr::Unary { expr, .. } => expr.ty(),
            TExpr::Binary { op, .. } => match op {
                BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv => Ty::Double,
                BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Rem
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor
                | BinOp::Shl
                | BinOp::Shr => Ty::Int,
                _ => Ty::Bool,
            },
            TExpr::Call { ret, .. }
            | TExpr::Virtual { ret, .. }
            | TExpr::Witness { ret, .. }
            | TExpr::VCall { ret, .. }
            | TExpr::Dispatch { ret, .. } => *ret,
            TExpr::Retain(inner)
            | TExpr::Moved(inner)
            | TExpr::RetainUnowned(inner)
            | TExpr::LoadUnowned(inner)
            | TExpr::RetainWeak(inner)
            | TExpr::LoadWeak(inner) => inner.ty(),
            TExpr::Bind { init, .. } => init.ty(),
            TExpr::Then { value, .. } => value.ty(),
            TExpr::HashMix { .. } | TExpr::EnvCount(_) => Ty::Int,
            TExpr::DescName(_) => Ty::Str,
            TExpr::Closure { ty, .. }
            | TExpr::EnvCell { ty, .. }
            | TExpr::GlobalCell { ty, .. }
            | TExpr::Capture(_, ty)
            | TExpr::Retag(_, ty)
            | TExpr::ToExistential(_, ty) => *ty,
            TExpr::CastParam(cast) => cast.runtime.ty(),
            TExpr::CallValue { ret, .. } => *ret,
            TExpr::DictOp { ty, .. } => *ty,
            TExpr::FuncAddr(_) | TExpr::ClassDesc(_) | TExpr::Descriptor(_) => Ty::Int,
            TExpr::InstanceOf { .. } | TExpr::Conforms { .. } => Ty::Bool,
            TExpr::StrOp { op, .. } => op.result(),
            TExpr::Unwrap { ty, .. } | TExpr::Select { ty, .. } | TExpr::ArrayOp { ty, .. } => *ty,
            TExpr::StructInit { ty, .. }
            | TExpr::New { ty, .. }
            | TExpr::Field { ty, .. }
            | TExpr::EnumCase { ty, .. }
            | TExpr::Zero(ty) => *ty,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CastParam {
    pub value: TExpr,
    pub runtime: TExpr,
    pub protocol: String,
    pub target: Ty,
    pub optional: Ty,
    pub forced: bool,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conversion {
    ToExistential {
        target: Ty,
    },
    Cast {
        protocol: String,
        target: Ty,
        optional: Ty,
        forced: bool,
        checked: bool,
    },
}

type ConvertMap<'a, E> = &'a mut dyn FnMut(TExpr, Conversion) -> Result<Option<TExpr>, E>;
type TyMap<'a, E> = &'a mut dyn FnMut(Ty) -> Result<Ty, E>;
type CallMap<'a, E> = &'a mut dyn FnMut(String, Vec<Ty>) -> Result<(String, Vec<Ty>), E>;
type WitnessMap<'a, E> = &'a mut dyn FnMut(&str, &str, Ty, &[Ty]) -> Result<Witnessed, E>;
type DispatchMap<'a, E> = &'a mut dyn FnMut(&str, &str) -> Result<Option<Dispatched>, E>;
type DescribeMap<'a, E> = &'a mut dyn FnMut(Ty) -> Result<Option<Box<Descriptor>>, E>;

pub trait LocalHook {
    fn expr(&mut self, expr: &TExpr) -> Option<TExpr>;
    fn stmt(&mut self, stmt: &TStmt) -> Option<TStmt>;
}
