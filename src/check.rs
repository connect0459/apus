use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::{
    Arg, BinOp, CaptureKind, CaseLabel, Catch, CatchKind, ClosureExpr, Condition, Expr, ExprKind,
    FuncDecl, Pattern, Stmt, StmtKind, SwitchCase, TryKind, TuplePart, TypeCase, TypeRef, UnaryOp,
};
use crate::capture::EnvKind;
use crate::init_check::{
    InitScope, assigns_whole_self, check_enum_initialization, check_initialization,
    delegates_repeatedly,
};
use crate::items::{operator_call_name, operator_of_call};
use crate::sigs::{
    ANY, ARRAY, ARRAY_COUNT, ARRAY_TEXT, CHARACTERS, COMBINE, COMPARABLE, CONTAINS, CResult,
    DICT_COUNT, DICT_USED, DICTIONARY, ENTRIES, ENUMERATED, EQUAL, EQUATABLE, ERROR, EnumSig,
    FATAL_ERROR, FROM_PAIRS, FieldSig, FuncSig, GENERIC_ELEMENT_TEXT, GENERIC_TEXT, HASH, JOINED,
    KEYS, MethodCandidate, NONE_CASE, NUMERIC, PRECONDITION_FAILURE, PRINT, ParamSig, RANGE,
    REPEATING, Requirement, SELF_TYPE, SEQUENCE, SET, SHOW, SHOW_ELEMENT, SOME_CASE, SPLIT,
    TABLE_TEXT, TO_SET, VALUES, ZIP, bound_includes, scope_of,
};
use crate::tir::{ArrayOp, DESC_SLOT, DictOp, LocalId, StrOp, TExpr, TFunc, TStmt};
use crate::types::{StructId, Ty};

mod array_methods;
mod assign;
mod builtins;
mod calls;
mod closures;
mod collections;
use collections::*;
mod conditions;
mod conversions;
mod dictionaries;
mod enums;
mod equality;
pub use equality::{combine_function, equality_function, hash_function};
mod errors;
mod expr;
mod flow;
use flow::*;
mod higher_order;
pub use higher_order::{HofOp, higher_order_function};
mod initializers;
use initializers::*;
mod library;
mod members;
mod metatypes;
mod methods;
mod overloads;
mod scope;
mod sequence_fns;
pub use sequence_fns::{
    array_text_function, boxed_requirement, characters_function, contains_function,
    generic_text_function, joined_function, property_function, range_function, show_function,
    split_function,
};
mod stmt;
mod strings;
mod switch;
mod synthetic;
use synthetic::*;
mod table_fns;
pub use table_fns::{
    EntryOp, Listing, SetOp, entry_function, env_drop_function, pairs_function, repeating_function,
    set_from_array_function, set_function, table_listing_function, table_text_function,
};
mod writeback;

const SUPER: &str = "super";

pub use crate::sigs::{CheckError, Signatures};

pub fn check_func(func: &FuncDecl, sigs: &Signatures) -> CResult<TFunc> {
    let sig = sigs.func(func.name()).ok_or_else(|| {
        CheckError::at(
            func.line(),
            format!("function '{}' has no signature", func.name()),
        )
    })?;
    let mut cx = FnCx {
        sigs,
        scope: {
            let mut scope = sigs.member_scope(
                func.name(),
                func.owner(),
                sig.generics(),
                sig.bounds(),
                sig.fixed(),
                func.line(),
            )?;
            Signatures::apply_rewrites(&mut scope, sig.rewrites());
            scope
        },
        expected: None,
        ret: sig.ret(),
        locals: Vec::new(),
        scopes: vec![HashMap::new()],
        init_self: None,
        cell_self: None,
        cell_call: CellCall::default(),
        super_initialized: false,
        raw_assign: false,
        init_only: false,
        chain_values: Vec::new(),
        targets: Vec::new(),
        pending_label: None,
        bounds: sig.bounds().to_vec(),
        name: func.name().to_string(),
        owner: func.name().to_string(),
        counter: Rc::new(Cell::new(0)),
        captured: Vec::new(),
        unowned: Vec::new(),
        environment: Vec::new(),
        local_params: HashMap::new(),
        hoisted: Vec::new(),
        templates: Vec::new(),
        globals: Vec::new(),
        inout_params: Vec::new(),
        inout_after: Vec::new(),
        thrown: sig.throws(),
        try_depth: 0,
        prelude: Vec::new(),
        handlers: vec![Handler::Function],
        rewrites: sig.rewrites().to_vec(),
        extra_bounds: sig.projected_bounds().to_vec(),
        pack_parameters: sig.packs().to_vec(),
        open_packs: Vec::new(),
        lenient_text: false,
        defers: Vec::new(),
    };
    if func.is_top_level() {
        cx.handlers = vec![Handler::TopLevel];
    }
    let receiver = sig.has_receiver();
    cx.scopes.push(HashMap::new());
    let mut cell_enum = None;
    if let Some(self_sig) = sig.params().first().filter(|_| receiver) {
        match cx.sigs.cell_enum(self_sig.ty()) {
            Some(enum_ty) => {
                let cell = cx.declare(func.line(), "self$cell", self_sig.ty(), false)?;
                cell_enum = Some((cell, enum_ty));
            }
            None => {
                let local = cx.declare(func.line(), "self", self_sig.ty(), sig.is_mutating())?;
                if self_sig.is_inout() {
                    cx.inout_params.push(local);
                }
            }
        }
    }
    for (param, param_sig) in func
        .params()
        .iter()
        .zip(sig.params().iter().skip(usize::from(receiver)))
    {
        let local = cx.declare(func.line(), param.name(), param_sig.ty(), param.is_inout())?;
        if param.is_inout() {
            cx.inout_params.push(local);
        }
    }
    if !func.is_top_level() {
        let self_ty = sig.params().first().filter(|_| receiver).map(ParamSig::ty);
        for name in crate::free::names_in(func.body()) {
            let Some((ty, mutable)) = sigs.global(&name) else {
                continue;
            };
            let member = self_ty.is_some_and(|owner| {
                cx.member_of(func.line(), owner, &name).is_ok()
                    || sigs.resolve_method(owner, &name).is_some()
            });
            if !member && !cx.scopes[0].contains_key(name.as_str()) {
                cx.declare_global(&name, ty, mutable)?;
            }
        }
    }
    let init_ty = {
        let declared = sig.throws().unwrap_or(sig.ret());
        if func.is_failable() {
            sigs.unwrapped(declared).unwrap_or(declared)
        } else {
            declared
        }
    };
    let init_body = func.is_init().then(|| {
        let body = with_member_defaults(sigs, func, init_ty);
        with_implicit_super_init(sigs, func, init_ty, body)
    });
    let statements: &[Stmt] = init_body.as_deref().unwrap_or(func.body());
    let prelude = if func.is_init() {
        init_prelude(&mut cx, func, init_ty, statements)?
    } else if let Some((cell, enum_ty)) = cell_enum {
        let value = cx.declare(func.line(), "self", enum_ty, true)?;
        cx.cell_self = Some(CellSelf {
            cell,
            value,
            ty: enum_ty,
        });
        vec![TStmt::Let {
            local: value,
            init: TExpr::Field {
                base: Box::new(TExpr::Local(cell, cx.locals[cell.index()])),
                index: 0,
                ty: enum_ty,
            },
        }]
    } else {
        Vec::new()
    };
    let mut body = if func.is_top_level() {
        cx.top_level_block(func.body())?
    } else {
        cx.block(statements)?
    };
    if func.is_top_level() {
        let mut allocation = Vec::new();
        for (local, name) in &cx.globals {
            let ty = cx.locals[local.index()];
            allocation.push(TStmt::SetGlobal {
                name: name.clone(),
                value: sigs.construct(sigs.cell_of(ty), vec![TExpr::Zero(ty)]),
            });
        }
        body.splice(0..0, allocation);
    }
    if let Some(cell_self) = cx.cell_self {
        body.splice(0..0, prelude);
        body.push(cell_self.write_back());
    } else if let Some(local) = cx.init_self {
        body.splice(0..0, prelude);
        let mut made = TExpr::Local(local, init_ty);
        if func.is_failable() {
            let held = sig.throws().unwrap_or(sig.ret());
            made = cx.coerce(func.line(), held, made)?;
        }
        if sig.throws().is_some() {
            cx.success_return(func.line(), Some(made), &mut body)?;
        } else {
            body.push(TStmt::Return(Some(made)));
        }
    }
    let declared = sig.throws().unwrap_or(sig.ret());
    if declared != Ty::Void && !func.is_init() && !always_returns(func.body()) {
        return Err(CheckError::at(
            func.line(),
            format!(
                "function '{}' must return a value on every path",
                func.name()
            ),
        ));
    }
    if declared == Ty::Void && sig.throws().is_some() && !always_returns(func.body()) {
        cx.success_return(func.line(), None, &mut body)?;
    }
    let typed = TFunc::new(
        func.name().to_string(),
        func.params().len() + usize::from(receiver),
        sig.ret(),
        cx.locals,
        body,
    );
    Ok(crate::capture::lower(
        &typed,
        &cx.captured,
        &cx.unowned,
        &[],
        &cx.globals,
        &cx.inout_params,
        sigs,
    ))
}

impl CellSelf {
    fn write_back(self) -> TStmt {
        TStmt::AssignField {
            local: self.cell,
            index: 0,
            value: TExpr::Local(self.value, self.ty),
        }
    }
}

fn argument_count_error(line: u32, callee: &str, wanted: usize, args: &[Arg]) -> CheckError {
    if args.len() > wanted && args[wanted..].iter().any(|a| a.label().is_some()) {
        return CheckError::at(
            line,
            format!("'{callee}' needs its labeled arguments in the order of its parameters"),
        );
    }
    CheckError::at(
        line,
        format!(
            "'{callee}' takes {wanted} argument(s), but {} were given",
            args.len()
        ),
    )
}

#[derive(Clone, Copy)]
struct Cand<'a> {
    name: &'a str,
    params: &'a [ParamSig],
    generics: usize,
    bounds: &'a [Vec<String>],
}

fn cands_of<'a>(sigs: &'a Signatures, names: &[&'a String]) -> Vec<Cand<'a>> {
    names
        .iter()
        .filter_map(|name| {
            let sig = sigs.func(name)?;
            Some(Cand {
                name,
                params: sig.params(),
                generics: sig.generics().len(),
                bounds: sig.bounds(),
            })
        })
        .collect()
}

enum Choice {
    Chosen(String, Vec<TExpr>),
    Tied,
    Nothing,
}

const PACK_LITERAL: &str = "$pack";

const CALL_AS_FUNCTION: &str = "callAsFunction";

const CUSTOM_STRING_CONVERTIBLE: &str = "CustomStringConvertible";

fn complete_arguments<'a>(params: &[ParamSig], args: &'a [Arg]) -> std::borrow::Cow<'a, [Arg]> {
    if params
        .iter()
        .all(|p| p.default().is_none() && !p.is_variadic() && !p.is_pack())
    {
        return std::borrow::Cow::Borrowed(args);
    }
    let mut complete = Vec::with_capacity(params.len());
    let mut given = args.iter().peekable();
    for (position, param) in params.iter().enumerate() {
        let required_after = params[position + 1..]
            .iter()
            .filter(|p| p.default().is_none() && !p.is_variadic())
            .count();
        let closure_for_later = param.default().is_some()
            && given.len() <= required_after
            && given.peek().is_some_and(|a| {
                a.label().is_none() && matches!(a.value().kind(), ExprKind::Closure(_))
            });
        let last = position + 1 == params.len();
        let matches = !closure_for_later
            && given
                .peek()
                .is_some_and(|a| a.label() == param.label() || (a.is_trailing() && last));
        if param.is_variadic() || param.is_pack() {
            let line = given.peek().map_or(0, |a| a.value().line());
            let mut values = Vec::new();
            if matches {
                values.extend(given.next().map(|a| a.value().clone()));
                while let Some(more) = given.next_if(|a| a.label().is_none() && !a.is_trailing()) {
                    values.push(more.value().clone());
                }
            }
            let collected = if param.is_pack() {
                Expr::new(
                    line,
                    ExprKind::Call {
                        callee: PACK_LITERAL.to_string(),
                        args: values.into_iter().map(|v| Arg::new(None, v)).collect(),
                    },
                )
            } else {
                Expr::new(line, ExprKind::ArrayLiteral(values))
            };
            complete.push(Arg::new(param.label().map(str::to_string), collected));
            continue;
        }
        match (matches, param.default()) {
            (true, _) => complete.extend(given.next().cloned()),
            (false, Some(default)) => {
                complete.push(Arg::new(param.label().map(str::to_string), default.clone()));
            }
            (false, None) => complete.extend(given.next().cloned()),
        }
    }
    complete.extend(given.cloned());
    std::borrow::Cow::Owned(complete)
}

struct PartNode {
    local: LocalId,
    ty: Ty,
    children: Vec<PartNode>,
}

struct EnumTarget<'e> {
    def: usize,
    explicit: Option<&'e [TypeRef]>,
    name: String,
}

#[derive(Clone, Copy)]
enum Update<'e> {
    Assign {
        op: Option<BinOp>,
        value: &'e Expr,
    },
    Append(&'e [Arg]),
    Insert(&'e [Arg]),
    RemoveLast(&'e [Arg]),
    Remove(&'e [Arg]),
    Unique,
    Sort(&'e [Arg]),
    Algebra(SetOp, &'e str, &'e [Arg]),
    RemoveAll(&'e [Arg]),
    Entry {
        key: &'e Expr,
        default: Option<&'e Expr>,
        op: Option<BinOp>,
        value: &'e Expr,
    },
    SetInsert(&'e [Arg]),
    SetRemove(&'e [Arg]),
    Default {
        key: &'e Expr,
        default: Option<&'e Expr>,
        inner: &'e Update<'e>,
    },
    EnsureKey(&'e Expr, Option<&'e Expr>),
    Within {
        index: &'e Expr,
        inner: &'e Update<'e>,
    },
    Element {
        index: &'e Expr,
        op: Option<BinOp>,
        value: &'e Expr,
    },
}

struct ListedCapture {
    name: String,
    kind: EnvKind,
    copy: bool,
    init: Option<TExpr>,
}

enum ChainKind<'e> {
    Assign { op: Option<BinOp>, value: &'e Expr },
    Call { name: &'e str, args: &'e [Arg] },
}

struct AssignPath {
    value: TExpr,
    root: String,
    root_mutable: bool,
    crossed_class: bool,
}

const LAZY_SEQUENCE: &str = "LazySequence";

type LocalSignature = (Vec<(String, Ty)>, Vec<ParamSig>, Ty);

#[derive(Clone, Copy)]
struct Binding {
    local: LocalId,
    ty: Ty,
    mutable: bool,
}

struct FnCx<'a> {
    sigs: &'a Signatures,
    scope: Vec<(String, Ty)>,
    expected: Option<Ty>,
    ret: Ty,
    locals: Vec<Ty>,
    scopes: Vec<HashMap<String, Binding>>,
    init_self: Option<LocalId>,
    cell_self: Option<CellSelf>,
    cell_call: CellCall,
    super_initialized: bool,
    raw_assign: bool,
    init_only: bool,
    chain_values: Vec<TExpr>,
    targets: Vec<Target>,
    pending_label: Option<String>,
    bounds: Vec<Vec<String>>,
    name: String,
    owner: String,
    counter: Rc<Cell<usize>>,
    captured: Vec<LocalId>,
    unowned: Vec<LocalId>,
    environment: Vec<(LocalId, usize, EnvKind)>,
    local_params: HashMap<LocalId, Vec<ParamSig>>,
    hoisted: Vec<LocalId>,
    templates: Vec<(String, Rc<FuncDecl>)>,
    globals: Vec<(LocalId, String)>,
    inout_params: Vec<LocalId>,
    inout_after: Vec<TStmt>,
    thrown: Option<Ty>,
    try_depth: usize,
    prelude: Vec<TStmt>,
    handlers: Vec<Handler>,
    rewrites: Vec<(Ty, Ty)>,
    extra_bounds: Vec<(Ty, Vec<String>)>,
    pack_parameters: Vec<(usize, usize)>,
    open_packs: Vec<usize>,
    lenient_text: bool,
    defers: Vec<Vec<Vec<Stmt>>>,
}

#[derive(Clone, Copy)]
enum Handler {
    Function,
    Block { err: LocalId, target: usize },
    Force,
    TopLevel,
}

#[derive(Clone, Copy, PartialEq)]
enum TargetKind {
    Loop,
    Switch,
    Do,
}

struct Target {
    label: Option<String>,
    kind: TargetKind,
    frames: usize,
}

#[derive(Clone, Copy)]
struct CellSelf {
    cell: LocalId,
    value: LocalId,
    ty: Ty,
}

#[derive(Default)]
struct CellCall {
    allowed: bool,
    pending: Option<(TStmt, TStmt)>,
}

#[cfg(test)]
mod tests;
