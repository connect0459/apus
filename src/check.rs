use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::{
    Arg, BinOp, CaptureKind, CaseLabel, Catch, CatchKind, ClosureExpr, Condition, Expr, ExprKind,
    FuncDecl, Pattern, Stmt, StmtKind, SwitchCase, TryKind, TuplePart, TypeCase, TypeRef, UnaryOp,
};
use crate::capture::EnvKind;
use crate::init_check::{InitScope, check_enum_initialization, check_initialization};
use crate::items::{operator_call_name, operator_of_call};
use crate::sigs::{
    ANY, ARRAY, ARRAY_COUNT, ARRAY_TEXT, CHARACTERS, COMPARABLE, CONTAINS, CResult, DICT_COUNT,
    DICT_USED, DICTIONARY, ENTRIES, ENUMERATED, EQUAL, EQUATABLE, ERROR, EnumSig, FATAL_ERROR,
    FROM_PAIRS, FieldSig, FuncSig, HASH, JOINED, KEYS, MethodCandidate, NONE_CASE, PRINT, ParamSig,
    RANGE, REPEATING, SET, SOME_CASE, SPLIT, TO_SET, VALUES, ZIP, bound_includes, scope_of,
};
use crate::tir::{ArrayOp, DESC_SLOT, DictOp, LocalId, StrOp, TExpr, TFunc, TStmt};
use crate::types::{StructId, Ty};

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
        environment: Vec::new(),
        labels: HashMap::new(),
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
                cx.declare(func.line(), "self", self_sig.ty(), sig.is_mutating())?;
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
    let init_body = func
        .is_init()
        .then(|| with_member_defaults(sigs, func, sig.ret()));
    let statements: &[Stmt] = init_body.as_deref().unwrap_or(func.body());
    let prelude = if func.is_init() {
        init_prelude(&mut cx, func, sig.ret(), statements)?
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
        body.push(TStmt::Return(Some(TExpr::Local(local, sig.ret()))));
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

struct Cand<'a> {
    name: &'a str,
    params: &'a [ParamSig],
    generics: usize,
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
            })
        })
        .collect()
}

enum Choice {
    Chosen(String, Vec<TExpr>),
    Tied,
    Nothing,
}

const CALL_AS_FUNCTION: &str = "callAsFunction";
const CUSTOM_STRING_CONVERTIBLE: &str = "CustomStringConvertible";

fn complete_arguments<'a>(params: &[ParamSig], args: &'a [Arg]) -> std::borrow::Cow<'a, [Arg]> {
    if params
        .iter()
        .all(|p| p.default().is_none() && !p.is_variadic())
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
        let matches =
            !closure_for_later && given.peek().is_some_and(|a| a.label() == param.label());
        if param.is_variadic() {
            let line = given.peek().map_or(0, |a| a.value().line());
            let mut values = Vec::new();
            if matches {
                values.extend(given.next().map(|a| a.value().clone()));
                while let Some(more) = given.next_if(|a| a.label().is_none()) {
                    values.push(more.value().clone());
                }
            }
            let collected = Expr::new(line, ExprKind::ArrayLiteral(values));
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

fn init_prelude(cx: &mut FnCx, func: &FuncDecl, ty: Ty, body: &[Stmt]) -> CResult<Vec<TStmt>> {
    let methods = cx.sigs.method_names(ty);
    let methods: Vec<&str> = methods.iter().map(String::as_str).collect();
    let params: Vec<&str> = func.params().iter().map(|p| p.name()).collect();
    let init = if cx.sigs.is_enum_ty(ty) {
        let scope = InitScope::new(&[], &methods, &params);
        check_enum_initialization(body, scope, func.line())
            .map_err(|violation| CheckError::at(violation.line(), violation.message()))?;
        match ty {
            Ty::Struct(id) => zero_struct(cx, func, id, ty)?,
            _ => TExpr::Zero(ty),
        }
    } else {
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return Err(CheckError::at(
                func.line(),
                "internal error: an initializer needs a struct, a class or an enum",
            ));
        };
        let sig = cx
            .sigs
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(func.line(), "internal error: unknown struct"))?;
        let members: Vec<&str> = sig.members().map(|(_, f)| f.name()).collect();
        let parent = cx.sigs.superclass(ty);
        let inherited = match parent {
            Some(Ty::Class(parent)) => cx
                .sigs
                .struct_sig(parent)
                .map_or(0, |s| s.members().count()),
            _ => 0,
        };
        let own = &members[inherited.min(members.len())..];
        let scope = InitScope::new(&members, &methods, &params);
        let scope = if parent.is_some() {
            scope.with_superclass(own)
        } else {
            scope
        };
        check_initialization(body, scope, func.line())
            .map_err(|violation| CheckError::at(violation.line(), violation.message()))?;
        zero_struct(cx, func, id, ty)?
    };
    let local = cx.declare(func.line(), "self", ty, true)?;
    cx.init_self = Some(local);
    Ok(vec![TStmt::Let { local, init }])
}

fn with_member_defaults(sigs: &Signatures, func: &FuncDecl, ty: Ty) -> Vec<Stmt> {
    let delegates = func.body().iter().any(|stmt| {
        matches!(stmt.kind(), StmtKind::Expr(expr)
            if matches!(expr.kind(), ExprKind::MemberCall { base, name, .. }
                if name == "init" && matches!(base.kind(), ExprKind::Ident(n) if n == "self")))
    });
    let (Ty::Struct(id) | Ty::Class(id)) = ty else {
        return func.body().to_vec();
    };
    let (Some(sig), Some(owner)) = (sigs.struct_sig(id), sigs.owner_name(ty)) else {
        return func.body().to_vec();
    };
    if delegates || !sigs.has_field_defaults(&owner) {
        return func.body().to_vec();
    }
    let inherited = match sigs.superclass(ty) {
        Some(Ty::Class(parent)) => sigs.struct_sig(parent).map_or(0, |s| s.members().count()),
        _ => 0,
    };
    let line = func.line();
    let mut body: Vec<Stmt> = sig
        .members()
        .skip(inherited)
        .filter_map(|(_, field)| {
            let value = sigs.field_default(&owner, field.name())?;
            let target = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(Expr::new(line, ExprKind::Ident("self".to_string()))),
                    name: field.name().to_string(),
                },
            );
            Some(Stmt::new(
                line,
                StmtKind::Assign {
                    target,
                    op: None,
                    value: value.clone(),
                },
            ))
        })
        .collect();
    body.extend(func.body().iter().cloned());
    body
}

fn zero_struct(cx: &FnCx, func: &FuncDecl, id: StructId, ty: Ty) -> CResult<TExpr> {
    let sig = cx
        .sigs
        .struct_sig(id)
        .ok_or_else(|| CheckError::at(func.line(), "internal error: unknown struct"))?;
    let zeros: Vec<TExpr> = sig.members().map(|(_, f)| TExpr::Zero(f.ty())).collect();
    Ok(cx.sigs.construct(ty, zeros))
}

fn is_fatal_error(stmt: &StmtKind) -> bool {
    matches!(
        stmt,
        StmtKind::Expr(expr)
            if matches!(expr.kind(), ExprKind::Call { callee, .. } if callee == FATAL_ERROR)
    )
}

fn always_returns(stmts: &[Stmt]) -> bool {
    match stmts.last().map(Stmt::kind) {
        Some(StmtKind::Return(_) | StmtKind::Throw(_)) => true,
        Some(other) if is_fatal_error(other) => true,
        Some(StmtKind::If {
            then_body,
            else_body: Some(else_body),
            ..
        }) => always_returns(then_body) && always_returns(else_body),
        Some(StmtKind::IfLet {
            then_body,
            else_body: Some(else_body),
            ..
        })
        | Some(StmtKind::IfCase {
            then_body,
            else_body: Some(else_body),
            ..
        })
        | Some(StmtKind::IfConds {
            then_body,
            else_body: Some(else_body),
            ..
        }) => always_returns(then_body) && always_returns(else_body),
        Some(StmtKind::Switch { cases, .. }) => {
            !cases.is_empty() && cases.iter().all(|case| always_returns(case.body()))
        }
        Some(StmtKind::Do { body, catches }) => {
            always_returns(body) && catches.iter().all(|catch| always_returns(catch.body()))
        }
        _ => false,
    }
}

fn chain_branches(
    mut branches: Vec<(TExpr, Vec<TStmt>)>,
    default_body: Option<Vec<TStmt>>,
) -> Vec<TStmt> {
    let mut tail = default_body;
    while let Some((condition, body)) = branches.pop() {
        tail = Some(match tail {
            None => body,
            Some(else_body) => vec![TStmt::If {
                cond: condition,
                then_body: body,
                else_body,
            }],
        });
    }
    tail.unwrap_or_default()
}

fn flag_branches(
    branches: Vec<(TExpr, Vec<TStmt>)>,
    default_body: Option<Vec<TStmt>>,
    matched: LocalId,
) -> Vec<TStmt> {
    let open = || TExpr::Unary {
        op: UnaryOp::Not,
        expr: Box::new(local(matched, Ty::Bool)),
    };
    let mut out = Vec::new();
    for (condition, body) in branches {
        let mut then_body = vec![TStmt::Assign {
            local: matched,
            value: TExpr::Bool(true),
        }];
        then_body.extend(body);
        out.push(TStmt::If {
            cond: compare(BinOp::And, open(), condition),
            then_body,
            else_body: Vec::new(),
        });
    }
    if let Some(body) = default_body {
        out.push(TStmt::If {
            cond: open(),
            then_body: body,
            else_body: Vec::new(),
        });
    }
    out
}

fn guarded(guard: TExpr, matched: LocalId, body: Vec<TStmt>) -> TStmt {
    TStmt::If {
        cond: guard,
        then_body: body,
        else_body: vec![TStmt::Assign {
            local: matched,
            value: TExpr::Bool(false),
        }],
    }
}

struct PartNode {
    local: LocalId,
    ty: Ty,
    children: Vec<PartNode>,
}

fn synthetic_cx<'a>(sigs: &'a Signatures, name: &str, ret: Ty) -> FnCx<'a> {
    FnCx {
        sigs,
        scope: Vec::new(),
        expected: None,
        ret,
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
        bounds: Vec::new(),
        name: name.to_string(),
        owner: name.to_string(),
        counter: Rc::new(Cell::new(0)),
        captured: Vec::new(),
        environment: Vec::new(),
        labels: HashMap::new(),
        hoisted: Vec::new(),
        templates: Vec::new(),
        globals: Vec::new(),
        inout_params: Vec::new(),
        inout_after: Vec::new(),
        thrown: None,
        try_depth: 0,
        prelude: Vec::new(),
        handlers: Vec::new(),
        rewrites: Vec::new(),
        extra_bounds: Vec::new(),
        defers: Vec::new(),
    }
}

fn array_count(array: LocalId, ty: Ty) -> TExpr {
    TExpr::Field {
        base: Box::new(TExpr::Local(array, ty)),
        index: ARRAY_COUNT,
        ty: Ty::Int,
    }
}

fn array_get(array: LocalId, ty: Ty, position: LocalId, elem: Ty) -> TExpr {
    TExpr::ArrayOp {
        op: ArrayOp::Get,
        elem,
        args: vec![TExpr::Local(array, ty), TExpr::Local(position, Ty::Int)],
        ty: elem,
    }
}

fn return_if(cond: TExpr, value: bool) -> TStmt {
    TStmt::If {
        cond,
        then_body: vec![TStmt::Return(Some(TExpr::Bool(value)))],
        else_body: Vec::new(),
    }
}

fn step(position: LocalId) -> TStmt {
    TStmt::Assign {
        local: position,
        value: TExpr::Binary {
            op: BinOp::Add,
            lhs: Box::new(TExpr::Local(position, Ty::Int)),
            rhs: Box::new(TExpr::Int(1)),
        },
    }
}

fn each_position(array: LocalId, ty: Ty, position: LocalId, body: Vec<TStmt>) -> Vec<TStmt> {
    vec![
        TStmt::Let {
            local: position,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: TExpr::Binary {
                op: BinOp::Lt,
                lhs: Box::new(TExpr::Local(position, Ty::Int)),
                rhs: Box::new(array_count(array, ty)),
            },
            body: body.into_iter().chain([step(position)]).collect(),
        },
    ]
}

pub fn equality_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let mut cx = synthetic_cx(sigs, &name, Ty::Bool);
    let left = cx.declare(0, "left", ty, false)?;
    let right = cx.declare(0, "right", ty, false)?;
    let body = if let Some((key, value)) = sigs.table_parts(ty) {
        let position = cx.temp(Ty::Int);
        let at = cx.temp(Ty::Int);
        let entry = |op: DictOp, table: LocalId, index: TExpr, result: Ty| {
            table_op(op, key, value, vec![local(table, ty), index], result)
        };
        let mut checks = vec![
            TStmt::Let {
                local: at,
                init: entry(
                    DictOp::Find,
                    right,
                    entry(DictOp::Key, left, local(position, Ty::Int), key),
                    Ty::Int,
                ),
            },
            return_if(compare(BinOp::Lt, local(at, Ty::Int), TExpr::Int(0)), false),
        ];
        if value != Ty::Void {
            let same = cx.equality_of(
                0,
                value,
                entry(DictOp::Value, left, local(position, Ty::Int), value),
                entry(DictOp::Value, right, local(at, Ty::Int), value),
            )?;
            checks.push(return_if(
                TExpr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(same),
                },
                false,
            ));
        }
        let differs = compare(
            BinOp::Ne,
            TExpr::Field {
                base: Box::new(local(left, ty)),
                index: DICT_COUNT,
                ty: Ty::Int,
            },
            TExpr::Field {
                base: Box::new(local(right, ty)),
                index: DICT_COUNT,
                ty: Ty::Int,
            },
        );
        vec![
            return_if(differs, false),
            TStmt::Let {
                local: position,
                init: TExpr::Int(0),
            },
            TStmt::While {
                cond: compare(
                    BinOp::Lt,
                    local(position, Ty::Int),
                    TExpr::Field {
                        base: Box::new(local(left, ty)),
                        index: DICT_USED,
                        ty: Ty::Int,
                    },
                ),
                body: vec![
                    TStmt::If {
                        cond: entry(DictOp::Live, left, local(position, Ty::Int), Ty::Bool),
                        then_body: checks,
                        else_body: Vec::new(),
                    },
                    step(position),
                ],
            },
            TStmt::Return(Some(TExpr::Bool(true))),
        ]
    } else if let Some(elem) = sigs.array_element(ty) {
        let position = cx.temp(Ty::Int);
        let same = cx.equality_of(
            0,
            elem,
            array_get(left, ty, position, elem),
            array_get(right, ty, position, elem),
        )?;
        let differs = TExpr::Binary {
            op: BinOp::Ne,
            lhs: Box::new(array_count(left, ty)),
            rhs: Box::new(array_count(right, ty)),
        };
        let mut body = vec![return_if(differs, false)];
        body.extend(each_position(
            left,
            ty,
            position,
            vec![return_if(
                TExpr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(same),
                },
                false,
            )],
        ));
        body.push(TStmt::Return(Some(TExpr::Bool(true))));
        body
    } else {
        let same = cx.equality_of(0, ty, TExpr::Local(left, ty), TExpr::Local(right, ty))?;
        vec![TStmt::Return(Some(same))]
    };
    Ok(TFunc::new(name, 2, Ty::Bool, cx.locals, body))
}

fn local(id: LocalId, ty: Ty) -> TExpr {
    TExpr::Local(id, ty)
}

fn compare(op: BinOp, lhs: TExpr, rhs: TExpr) -> TExpr {
    TExpr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

fn text_op(op: StrOp, args: Vec<TExpr>) -> TExpr {
    TExpr::StrOp { op, args }
}

fn table_op(op: DictOp, key: Ty, value: Ty, args: Vec<TExpr>, ty: Ty) -> TExpr {
    TExpr::DictOp {
        op,
        key,
        value,
        hash: String::new(),
        equal: String::new(),
        args,
        ty,
    }
}

fn empty_table(sigs: &Signatures, ty: Ty) -> TExpr {
    sigs.construct(ty, vec![TExpr::Int(0); 5])
}

fn empty_array(sigs: &Signatures, ty: Ty, elem: Ty) -> TExpr {
    sigs.construct(
        ty,
        vec![
            TExpr::Int(0),
            TExpr::Int(0),
            TExpr::ArrayOp {
                op: ArrayOp::Buffer,
                elem,
                args: Vec::new(),
                ty: Ty::Int,
            },
        ],
    )
}

fn hash_value(ty: Ty, expr: TExpr) -> TExpr {
    match ty {
        Ty::Int | Ty::Char | Ty::Enum(_) => expr,
        Ty::Bool => TExpr::Select {
            cond: Box::new(expr),
            then: Box::new(TExpr::Int(1)),
            otherwise: Box::new(TExpr::Int(0)),
            ty: Ty::Int,
        },
        Ty::Str => text_op(StrOp::Hash, vec![expr]),
        other => TExpr::Call {
            callee: HASH.to_string(),
            type_args: vec![other],
            args: vec![expr],
            ret: Ty::Int,
        },
    }
}

fn mix(acc: TExpr, value: TExpr) -> TExpr {
    TExpr::HashMix {
        acc: Box::new(acc),
        value: Box::new(value),
    }
}

pub fn hash_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let mut cx = synthetic_cx(sigs, &name, Ty::Int);
    let subject = cx.declare(0, "subject", ty, false)?;
    let body = if let Some(elem) = sigs.array_element(ty) {
        let position = cx.temp(Ty::Int);
        let acc = cx.temp(Ty::Int);
        let mut body = vec![TStmt::Let {
            local: acc,
            init: array_count(subject, ty),
        }];
        body.extend(each_position(
            subject,
            ty,
            position,
            vec![TStmt::Assign {
                local: acc,
                value: mix(
                    local(acc, Ty::Int),
                    hash_value(elem, array_get(subject, ty, position, elem)),
                ),
            }],
        ));
        body.push(TStmt::Return(Some(local(acc, Ty::Int))));
        body
    } else if let Some(inner) = sigs.unwrapped(ty) {
        let tag = TExpr::Field {
            base: Box::new(local(subject, ty)),
            index: 0,
            ty: Ty::Int,
        };
        let payload = TExpr::Field {
            base: Box::new(local(subject, ty)),
            index: 1,
            ty: inner,
        };
        vec![TStmt::Return(Some(TExpr::Select {
            cond: Box::new(compare(BinOp::Eq, tag, TExpr::Int(NONE_CASE as i64))),
            then: Box::new(TExpr::Int(0)),
            otherwise: Box::new(mix(TExpr::Int(1), hash_value(inner, payload))),
            ty: Ty::Int,
        }))]
    } else {
        let leaves = sigs.equality_leaves(0, ty)?;
        let mut acc = TExpr::Int(17);
        for path in &leaves {
            let reach = path
                .iter()
                .fold(local(subject, ty), |base, (index, leaf)| TExpr::Field {
                    base: Box::new(base),
                    index: *index,
                    ty: *leaf,
                });
            let leaf = path.last().map_or(ty, |(_, leaf)| *leaf);
            acc = mix(acc, hash_value(leaf, reach));
        }
        vec![TStmt::Return(Some(acc))]
    };
    Ok(TFunc::new(name, 1, Ty::Int, cx.locals, body))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetOp {
    Union,
    Intersection,
    Subtracting,
    Symmetric,
    Subset,
    StrictSubset,
    Disjoint,
}

impl SetOp {
    pub fn callee(self) -> &'static str {
        match self {
            SetOp::Union => "$union",
            SetOp::Intersection => "$intersection",
            SetOp::Subtracting => "$subtracting",
            SetOp::Symmetric => "$symmetric",
            SetOp::Subset => "$subset",
            SetOp::StrictSubset => "$strictSubset",
            SetOp::Disjoint => "$disjoint",
        }
    }

    pub fn from_callee(callee: &str) -> Option<SetOp> {
        [
            SetOp::Union,
            SetOp::Intersection,
            SetOp::Subtracting,
            SetOp::Symmetric,
            SetOp::Subset,
            SetOp::StrictSubset,
            SetOp::Disjoint,
        ]
        .into_iter()
        .find(|op| op.callee() == callee)
    }

    fn is_predicate(self) -> bool {
        matches!(self, SetOp::Subset | SetOp::StrictSubset | SetOp::Disjoint)
    }
}

pub fn set_function(sigs: &Signatures, ty: Ty, name: String, op: SetOp) -> CResult<TFunc> {
    let (member, _) = sigs
        .table_parts(ty)
        .ok_or_else(|| CheckError::at(0, "internal error: a set operation needs a set"))?;
    let ret = if op.is_predicate() { Ty::Bool } else { ty };
    let mut cx = synthetic_cx(sigs, &name, ret);
    let left = cx.declare(0, "left", ty, false)?;
    let right = cx.declare(0, "right", ty, false)?;
    let result = cx.temp(ty);
    let position = cx.temp(Ty::Int);
    let key_of = |table: LocalId| {
        table_op(
            DictOp::Key,
            member,
            Ty::Void,
            vec![local(table, ty), local(position, Ty::Int)],
            member,
        )
    };
    let find_in = |table: LocalId, wanted: TExpr| {
        table_op(
            DictOp::Find,
            member,
            Ty::Void,
            vec![local(table, ty), wanted],
            Ty::Int,
        )
    };
    let add = |wanted: TExpr| TStmt::Assign {
        local: result,
        value: table_op(
            DictOp::Set,
            member,
            Ty::Void,
            vec![local(result, ty), wanted],
            ty,
        ),
    };
    let records = |table: LocalId, body: Vec<TStmt>| {
        vec![
            TStmt::Let {
                local: position,
                init: TExpr::Int(0),
            },
            TStmt::While {
                cond: compare(
                    BinOp::Lt,
                    local(position, Ty::Int),
                    TExpr::Field {
                        base: Box::new(local(table, ty)),
                        index: DICT_USED,
                        ty: Ty::Int,
                    },
                ),
                body: vec![
                    TStmt::If {
                        cond: table_op(
                            DictOp::Live,
                            member,
                            Ty::Void,
                            vec![local(table, ty), local(position, Ty::Int)],
                            Ty::Bool,
                        ),
                        then_body: body,
                        else_body: Vec::new(),
                    },
                    step(position),
                ],
            },
        ]
    };
    let when = |cond: TExpr, then_body: Vec<TStmt>| TStmt::If {
        cond,
        then_body,
        else_body: Vec::new(),
    };
    let absent =
        |table: LocalId, wanted: TExpr| compare(BinOp::Lt, find_in(table, wanted), TExpr::Int(0));
    let present =
        |table: LocalId, wanted: TExpr| compare(BinOp::Ge, find_in(table, wanted), TExpr::Int(0));
    let fresh = |init: TExpr| TStmt::Let {
        local: result,
        init,
    };
    let count = |table: LocalId| TExpr::Field {
        base: Box::new(local(table, ty)),
        index: DICT_COUNT,
        ty: Ty::Int,
    };
    let mut body = Vec::new();
    match op {
        SetOp::Union => {
            body.push(fresh(local(left, ty)));
            body.extend(records(right, vec![add(key_of(right))]));
        }
        SetOp::Intersection => {
            body.push(fresh(empty_table(sigs, ty)));
            body.extend(records(
                left,
                vec![when(present(right, key_of(left)), vec![add(key_of(left))])],
            ));
        }
        SetOp::Subtracting => {
            body.push(fresh(empty_table(sigs, ty)));
            body.extend(records(
                left,
                vec![when(absent(right, key_of(left)), vec![add(key_of(left))])],
            ));
        }
        SetOp::Symmetric => {
            body.push(fresh(empty_table(sigs, ty)));
            body.extend(records(
                left,
                vec![when(absent(right, key_of(left)), vec![add(key_of(left))])],
            ));
            body.extend(records(
                right,
                vec![when(absent(left, key_of(right)), vec![add(key_of(right))])],
            ));
        }
        SetOp::Subset | SetOp::StrictSubset => {
            let too_big = if op == SetOp::Subset {
                compare(BinOp::Gt, count(left), count(right))
            } else {
                compare(BinOp::Ge, count(left), count(right))
            };
            body.push(return_if(too_big, false));
            body.extend(records(
                left,
                vec![return_if(absent(right, key_of(left)), false)],
            ));
            body.push(TStmt::Return(Some(TExpr::Bool(true))));
        }
        SetOp::Disjoint => {
            body.extend(records(
                left,
                vec![return_if(present(right, key_of(left)), false)],
            ));
            body.push(TStmt::Return(Some(TExpr::Bool(true))));
        }
    }
    if !op.is_predicate() {
        body.push(TStmt::Return(Some(local(result, ty))));
    }
    Ok(TFunc::new(name, 2, ret, cx.locals, body))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HofOp {
    Map,
    Filter,
    Reduce,
    ForEach,
    ContainsWhere,
    FirstWhere,
    FirstIndexWhere,
    AllSatisfy,
    SortedBy,
    Sorted,
    CompactMap,
    FlatMap,
    CountWhere,
    MinBy,
    MaxBy,
    Min,
    Max,
}

impl HofOp {
    const ALL: [HofOp; 17] = [
        HofOp::Map,
        HofOp::Filter,
        HofOp::Reduce,
        HofOp::ForEach,
        HofOp::ContainsWhere,
        HofOp::FirstWhere,
        HofOp::FirstIndexWhere,
        HofOp::AllSatisfy,
        HofOp::SortedBy,
        HofOp::Sorted,
        HofOp::CompactMap,
        HofOp::FlatMap,
        HofOp::CountWhere,
        HofOp::MinBy,
        HofOp::MaxBy,
        HofOp::Min,
        HofOp::Max,
    ];

    pub fn callee(self) -> &'static str {
        match self {
            HofOp::Map => "$map",
            HofOp::Filter => "$filter",
            HofOp::Reduce => "$reduce",
            HofOp::ForEach => "$forEach",
            HofOp::ContainsWhere => "$containsWhere",
            HofOp::FirstWhere => "$firstWhere",
            HofOp::FirstIndexWhere => "$firstIndexWhere",
            HofOp::AllSatisfy => "$allSatisfy",
            HofOp::SortedBy => "$sortedBy",
            HofOp::Sorted => "$sorted",
            HofOp::CompactMap => "$compactMap",
            HofOp::FlatMap => "$flatMap",
            HofOp::CountWhere => "$countWhere",
            HofOp::MinBy => "$minBy",
            HofOp::MaxBy => "$maxBy",
            HofOp::Min => "$min",
            HofOp::Max => "$max",
        }
    }

    pub fn from_callee(callee: &str) -> Option<HofOp> {
        Self::ALL.into_iter().find(|op| op.callee() == callee)
    }
}

pub fn higher_order_function(
    sigs: &Signatures,
    op: HofOp,
    args: &[Ty],
    name: String,
) -> CResult<TFunc> {
    let array = *args.first().ok_or_else(|| {
        CheckError::at(0, "internal error: a higher-order function needs an array")
    })?;
    let elem = sigs
        .array_element(array)
        .ok_or_else(|| CheckError::at(0, "internal error: not an array"))?;
    let func_ty = args.get(1).copied();
    let (params, result) = func_ty
        .and_then(|ty| sigs.func_parts(ty))
        .unwrap_or((Vec::new(), Ty::Void));
    let ret = match op {
        HofOp::Map => sigs.array_of(result, 0)?,
        HofOp::Filter | HofOp::SortedBy | HofOp::Sorted => array,
        HofOp::Reduce => result,
        HofOp::ForEach => Ty::Void,
        HofOp::ContainsWhere | HofOp::AllSatisfy => Ty::Bool,
        HofOp::FirstWhere | HofOp::MinBy | HofOp::MaxBy | HofOp::Min | HofOp::Max => {
            sigs.optional_of(elem)?
        }
        HofOp::FirstIndexWhere => sigs.optional_of(Ty::Int)?,
        HofOp::CompactMap => {
            let inner = sigs
                .unwrapped(result)
                .ok_or_else(|| CheckError::at(0, "compactMap needs an optional result"))?;
            sigs.array_of(inner, 0)?
        }
        HofOp::FlatMap => result,
        HofOp::CountWhere => Ty::Int,
    };
    let mut cx = synthetic_cx(sigs, &name, ret);
    let source = cx.declare(0, "source", array, false)?;
    let initial = if op == HofOp::Reduce {
        Some(cx.declare(0, "initial", result, false)?)
    } else {
        None
    };
    let callable = match func_ty {
        Some(ty) if has_closure(op) => Some(cx.declare(0, "body", ty, false)?),
        _ => None,
    };
    let position = cx.temp(Ty::Int);
    let item = array_get(source, array, position, elem);
    let call = |arguments: Vec<TExpr>| -> TExpr {
        let (Some(callable), Some(ty)) = (callable, func_ty) else {
            return TExpr::Bool(false);
        };
        TExpr::CallValue {
            func: Box::new(local(callable, ty)),
            args: arguments,
            params: params.clone(),
            ret: result,
        }
    };
    let mut body = Vec::new();
    match op {
        HofOp::Map | HofOp::Filter => {
            let built = cx.temp(ret);
            let (kept, stored) = if op == HofOp::Map {
                (None, call(vec![item]))
            } else {
                (Some(call(vec![item.clone()])), item)
            };
            let append = TStmt::Assign {
                local: built,
                value: TExpr::ArrayOp {
                    op: ArrayOp::Append,
                    elem: if op == HofOp::Map { result } else { elem },
                    args: vec![local(built, ret), stored],
                    ty: ret,
                },
            };
            let step_body = match kept {
                Some(condition) => TStmt::If {
                    cond: condition,
                    then_body: vec![append],
                    else_body: Vec::new(),
                },
                None => append,
            };
            body.push(TStmt::Let {
                local: built,
                init: empty_array(sigs, ret, if op == HofOp::Map { result } else { elem }),
            });
            body.extend(each_position(source, array, position, vec![step_body]));
            body.push(TStmt::Return(Some(local(built, ret))));
        }
        HofOp::Reduce => {
            let accumulator = cx.temp(result);
            let Some(initial) = initial else {
                return Err(CheckError::at(
                    0,
                    "internal error: reduce has no initial value",
                ));
            };
            body.push(TStmt::Let {
                local: accumulator,
                init: local(initial, result),
            });
            body.extend(each_position(
                source,
                array,
                position,
                vec![TStmt::Assign {
                    local: accumulator,
                    value: call(vec![local(accumulator, result), item]),
                }],
            ));
            body.push(TStmt::Return(Some(local(accumulator, result))));
        }
        HofOp::ForEach => {
            body.extend(each_position(
                source,
                array,
                position,
                vec![TStmt::Eval(call(vec![item]))],
            ));
        }
        HofOp::ContainsWhere => {
            body.extend(each_position(
                source,
                array,
                position,
                vec![return_if(call(vec![item]), true)],
            ));
            body.push(TStmt::Return(Some(TExpr::Bool(false))));
        }
        HofOp::AllSatisfy => {
            body.extend(each_position(
                source,
                array,
                position,
                vec![return_if(
                    TExpr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(call(vec![item])),
                    },
                    false,
                )],
            ));
            body.push(TStmt::Return(Some(TExpr::Bool(true))));
        }
        HofOp::FirstWhere | HofOp::FirstIndexWhere => {
            let wrapped = if op == HofOp::FirstWhere {
                item.clone()
            } else {
                local(position, Ty::Int)
            };
            body.extend(each_position(
                source,
                array,
                position,
                vec![TStmt::If {
                    cond: call(vec![item]),
                    then_body: vec![TStmt::Return(Some(TExpr::StructInit {
                        ty: ret,
                        args: vec![TExpr::Int(SOME_CASE as i64), wrapped],
                    }))],
                    else_body: Vec::new(),
                }],
            ));
            body.push(TStmt::Return(Some(cx.none_of(ret))));
        }
        HofOp::CompactMap => {
            let inner = sigs
                .unwrapped(result)
                .ok_or_else(|| CheckError::at(0, "compactMap needs an optional result"))?;
            let built = cx.temp(ret);
            let produced = cx.temp(result);
            body.push(TStmt::Let {
                local: built,
                init: empty_array(sigs, ret, inner),
            });
            body.extend(each_position(
                source,
                array,
                position,
                vec![
                    TStmt::Let {
                        local: produced,
                        init: call(vec![item]),
                    },
                    TStmt::If {
                        cond: compare(
                            BinOp::Ne,
                            TExpr::Field {
                                base: Box::new(local(produced, result)),
                                index: 0,
                                ty: Ty::Int,
                            },
                            TExpr::Int(NONE_CASE as i64),
                        ),
                        then_body: vec![TStmt::Assign {
                            local: built,
                            value: TExpr::ArrayOp {
                                op: ArrayOp::Append,
                                elem: inner,
                                args: vec![
                                    local(built, ret),
                                    TExpr::Field {
                                        base: Box::new(local(produced, result)),
                                        index: 1,
                                        ty: inner,
                                    },
                                ],
                                ty: ret,
                            },
                        }],
                        else_body: Vec::new(),
                    },
                ],
            ));
            body.push(TStmt::Return(Some(local(built, ret))));
        }
        HofOp::FlatMap => {
            let inner = sigs
                .array_element(result)
                .ok_or_else(|| CheckError::at(0, "flatMap needs an array result"))?;
            let built = cx.temp(ret);
            let chunk = cx.temp(result);
            let inner_position = cx.temp(Ty::Int);
            body.push(TStmt::Let {
                local: built,
                init: empty_array(sigs, ret, inner),
            });
            let mut each = vec![TStmt::Let {
                local: chunk,
                init: call(vec![item]),
            }];
            each.extend(each_position(
                chunk,
                result,
                inner_position,
                vec![TStmt::Assign {
                    local: built,
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Append,
                        elem: inner,
                        args: vec![
                            local(built, ret),
                            array_get(chunk, result, inner_position, inner),
                        ],
                        ty: ret,
                    },
                }],
            ));
            body.extend(each_position(source, array, position, each));
            body.push(TStmt::Return(Some(local(built, ret))));
        }
        HofOp::CountWhere => {
            let total = cx.temp(Ty::Int);
            body.push(TStmt::Let {
                local: total,
                init: TExpr::Int(0),
            });
            body.extend(each_position(
                source,
                array,
                position,
                vec![TStmt::If {
                    cond: call(vec![item]),
                    then_body: vec![TStmt::Assign {
                        local: total,
                        value: compare(BinOp::Add, local(total, Ty::Int), TExpr::Int(1)),
                    }],
                    else_body: Vec::new(),
                }],
            ));
            body.push(TStmt::Return(Some(local(total, Ty::Int))));
        }
        HofOp::MinBy | HofOp::MaxBy | HofOp::Min | HofOp::Max => {
            let best = cx.temp(elem);
            let less = |left: TExpr, right: TExpr| -> TExpr {
                if matches!(op, HofOp::Min | HofOp::Max) {
                    compare(BinOp::Lt, left, right)
                } else {
                    call(vec![left, right])
                }
            };
            let better = if matches!(op, HofOp::MinBy | HofOp::Min) {
                less(item.clone(), local(best, elem))
            } else {
                less(local(best, elem), item.clone())
            };
            body.push(return_if_none(
                compare(BinOp::Eq, array_count(source, array), TExpr::Int(0)),
                cx.none_of(ret),
            ));
            body.push(TStmt::Let {
                local: best,
                init: TExpr::ArrayOp {
                    op: ArrayOp::Get,
                    elem,
                    args: vec![local(source, array), TExpr::Int(0)],
                    ty: elem,
                },
            });
            body.extend(each_position(
                source,
                array,
                position,
                vec![TStmt::If {
                    cond: better,
                    then_body: vec![TStmt::Assign {
                        local: best,
                        value: item,
                    }],
                    else_body: Vec::new(),
                }],
            ));
            body.push(TStmt::Return(Some(TExpr::StructInit {
                ty: ret,
                args: vec![TExpr::Int(SOME_CASE as i64), local(best, elem)],
            })));
        }
        HofOp::SortedBy | HofOp::Sorted => {
            let less = |left: TExpr, right: TExpr| -> TExpr {
                if op == HofOp::Sorted {
                    compare(BinOp::Lt, left, right)
                } else {
                    call(vec![left, right])
                }
            };
            body = sort_body(&mut cx, source, array, elem, &less);
        }
    }
    Ok(TFunc::new(
        name,
        cx.locals.len().min(param_count(op, func_ty)),
        ret,
        cx.locals,
        body,
    ))
}

fn has_closure(op: HofOp) -> bool {
    !matches!(op, HofOp::Sorted | HofOp::Min | HofOp::Max)
}

fn param_count(op: HofOp, func_ty: Option<Ty>) -> usize {
    let mut count = 1;
    if op == HofOp::Reduce {
        count += 1;
    }
    if func_ty.is_some() && has_closure(op) {
        count += 1;
    }
    count
}

fn return_if_none(cond: TExpr, none: TExpr) -> TStmt {
    TStmt::If {
        cond,
        then_body: vec![TStmt::Return(Some(none))],
        else_body: Vec::new(),
    }
}

fn sort_body(
    cx: &mut FnCx,
    source: LocalId,
    array: Ty,
    elem: Ty,
    less: &dyn Fn(TExpr, TExpr) -> TExpr,
) -> Vec<TStmt> {
    let current = cx.temp(array);
    let buffer = cx.temp(array);
    let spare = cx.temp(array);
    let total = cx.temp(Ty::Int);
    let width = cx.temp(Ty::Int);
    let start = cx.temp(Ty::Int);
    let middle = cx.temp(Ty::Int);
    let end = cx.temp(Ty::Int);
    let left = cx.temp(Ty::Int);
    let right = cx.temp(Ty::Int);
    let out = cx.temp(Ty::Int);
    let take_right = cx.temp(Ty::Bool);
    let int = |id: LocalId| local(id, Ty::Int);
    let get = |table: LocalId, at: LocalId| TExpr::ArrayOp {
        op: ArrayOp::Get,
        elem,
        args: vec![local(table, array), int(at)],
        ty: elem,
    };
    let put = TStmt::Assign {
        local: buffer,
        value: TExpr::ArrayOp {
            op: ArrayOp::Set,
            elem,
            args: vec![local(buffer, array), int(out), get(current, right)],
            ty: array,
        },
    };
    let put_left = TStmt::Assign {
        local: buffer,
        value: TExpr::ArrayOp {
            op: ArrayOp::Set,
            elem,
            args: vec![local(buffer, array), int(out), get(current, left)],
            ty: array,
        },
    };
    let bump = |id: LocalId, by: i64| TStmt::Assign {
        local: id,
        value: compare(BinOp::Add, int(id), TExpr::Int(by)),
    };
    let clamp = |id: LocalId| TStmt::If {
        cond: compare(BinOp::Gt, int(id), int(total)),
        then_body: vec![TStmt::Assign {
            local: id,
            value: int(total),
        }],
        else_body: Vec::new(),
    };
    let merge_step = vec![
        TStmt::Let {
            local: take_right,
            init: TExpr::Bool(false),
        },
        TStmt::If {
            cond: compare(BinOp::Ge, int(left), int(middle)),
            then_body: vec![TStmt::Assign {
                local: take_right,
                value: TExpr::Bool(true),
            }],
            else_body: vec![TStmt::If {
                cond: compare(BinOp::Lt, int(right), int(end)),
                then_body: vec![TStmt::Assign {
                    local: take_right,
                    value: less(get(current, right), get(current, left)),
                }],
                else_body: Vec::new(),
            }],
        },
        TStmt::If {
            cond: local(take_right, Ty::Bool),
            then_body: vec![put, bump(right, 1)],
            else_body: vec![put_left, bump(left, 1)],
        },
        bump(out, 1),
    ];
    let one_run = vec![
        TStmt::Let {
            local: middle,
            init: compare(BinOp::Add, int(start), int(width)),
        },
        clamp(middle),
        TStmt::Let {
            local: end,
            init: compare(
                BinOp::Add,
                int(start),
                compare(BinOp::Mul, int(width), TExpr::Int(2)),
            ),
        },
        clamp(end),
        TStmt::Let {
            local: left,
            init: int(start),
        },
        TStmt::Let {
            local: right,
            init: int(middle),
        },
        TStmt::Let {
            local: out,
            init: int(start),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, int(out), int(end)),
            body: merge_step,
        },
        TStmt::Assign {
            local: start,
            value: compare(
                BinOp::Add,
                int(start),
                compare(BinOp::Mul, int(width), TExpr::Int(2)),
            ),
        },
    ];
    let one_pass = vec![
        TStmt::Let {
            local: start,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, int(start), int(total)),
            body: one_run,
        },
        TStmt::Let {
            local: spare,
            init: local(current, array),
        },
        TStmt::Assign {
            local: current,
            value: local(buffer, array),
        },
        TStmt::Assign {
            local: buffer,
            value: local(spare, array),
        },
        TStmt::Assign {
            local: width,
            value: compare(BinOp::Mul, int(width), TExpr::Int(2)),
        },
    ];
    vec![
        TStmt::Let {
            local: current,
            init: local(source, array),
        },
        TStmt::Let {
            local: buffer,
            init: local(source, array),
        },
        TStmt::Let {
            local: total,
            init: array_count(source, array),
        },
        TStmt::Let {
            local: width,
            init: TExpr::Int(1),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, int(width), int(total)),
            body: one_pass,
        },
        TStmt::Return(Some(local(current, array))),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOp {
    MapValues,
    Filter,
    ForEach,
    ContainsWhere,
    AllSatisfy,
    Grouping,
}

impl EntryOp {
    const ALL: [EntryOp; 6] = [
        EntryOp::MapValues,
        EntryOp::Filter,
        EntryOp::ForEach,
        EntryOp::ContainsWhere,
        EntryOp::AllSatisfy,
        EntryOp::Grouping,
    ];

    pub fn callee(self) -> &'static str {
        match self {
            EntryOp::MapValues => "$mapValues",
            EntryOp::Filter => "$filterEntries",
            EntryOp::ForEach => "$forEachEntry",
            EntryOp::ContainsWhere => "$containsEntry",
            EntryOp::AllSatisfy => "$allEntries",
            EntryOp::Grouping => "$grouping",
        }
    }

    pub fn from_callee(callee: &str) -> Option<EntryOp> {
        Self::ALL.into_iter().find(|op| op.callee() == callee)
    }
}

pub fn entry_function(sigs: &Signatures, op: EntryOp, args: &[Ty], name: String) -> CResult<TFunc> {
    let source = *args
        .first()
        .ok_or_else(|| CheckError::at(0, "internal error: an entry function needs a collection"))?;
    let func_ty = *args
        .get(1)
        .ok_or_else(|| CheckError::at(0, "internal error: an entry function needs a closure"))?;
    let (params, result) = sigs
        .func_parts(func_ty)
        .ok_or_else(|| CheckError::at(0, "internal error: not a function"))?;
    if op == EntryOp::Grouping {
        return grouping_function(sigs, source, func_ty, params, result, name);
    }
    let (key, value) = sigs
        .table_parts(source)
        .ok_or_else(|| CheckError::at(0, "internal error: not a dictionary"))?;
    let ret = match op {
        EntryOp::MapValues => sigs.dictionary_of(key, result, 0)?,
        EntryOp::Filter => source,
        EntryOp::ForEach => Ty::Void,
        EntryOp::ContainsWhere | EntryOp::AllSatisfy => Ty::Bool,
        EntryOp::Grouping => source,
    };
    let mut cx = synthetic_cx(sigs, &name, ret);
    let table = cx.declare(0, "table", source, false)?;
    let body_fn = cx.declare(0, "body", func_ty, false)?;
    let result_table = cx.temp(if matches!(op, EntryOp::MapValues | EntryOp::Filter) {
        ret
    } else {
        Ty::Int
    });
    let position = cx.temp(Ty::Int);
    let entry = |kind: DictOp, of: Ty| {
        table_op(
            kind,
            key,
            value,
            vec![local(table, source), local(position, Ty::Int)],
            of,
        )
    };
    let call = |arguments: Vec<TExpr>| TExpr::CallValue {
        func: Box::new(local(body_fn, func_ty)),
        args: arguments,
        params: params.clone(),
        ret: result,
    };
    let pair = || vec![entry(DictOp::Key, key), entry(DictOp::Value, value)];
    let walk = |inner: Vec<TStmt>| {
        vec![
            TStmt::Let {
                local: position,
                init: TExpr::Int(0),
            },
            TStmt::While {
                cond: compare(
                    BinOp::Lt,
                    local(position, Ty::Int),
                    TExpr::Field {
                        base: Box::new(local(table, source)),
                        index: DICT_USED,
                        ty: Ty::Int,
                    },
                ),
                body: vec![
                    TStmt::If {
                        cond: entry(DictOp::Live, Ty::Bool),
                        then_body: inner,
                        else_body: Vec::new(),
                    },
                    step(position),
                ],
            },
        ]
    };
    let mut body = Vec::new();
    match op {
        EntryOp::MapValues | EntryOp::Filter => {
            let stored = if op == EntryOp::MapValues {
                call(vec![entry(DictOp::Value, value)])
            } else {
                entry(DictOp::Value, value)
            };
            let element = if op == EntryOp::MapValues {
                result
            } else {
                value
            };
            let add = TStmt::Assign {
                local: result_table,
                value: table_op(
                    DictOp::Set,
                    key,
                    element,
                    vec![local(result_table, ret), entry(DictOp::Key, key), stored],
                    ret,
                ),
            };
            let inner = if op == EntryOp::Filter {
                vec![TStmt::If {
                    cond: call(pair()),
                    then_body: vec![add],
                    else_body: Vec::new(),
                }]
            } else {
                vec![add]
            };
            body.push(TStmt::Let {
                local: result_table,
                init: empty_table(sigs, ret),
            });
            body.extend(walk(inner));
            body.push(TStmt::Return(Some(local(result_table, ret))));
        }
        EntryOp::ForEach => body.extend(walk(vec![TStmt::Eval(call(pair()))])),
        EntryOp::ContainsWhere => {
            body.extend(walk(vec![return_if(call(pair()), true)]));
            body.push(TStmt::Return(Some(TExpr::Bool(false))));
        }
        EntryOp::AllSatisfy => {
            body.extend(walk(vec![return_if(
                TExpr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(call(pair())),
                },
                false,
            )]));
            body.push(TStmt::Return(Some(TExpr::Bool(true))));
        }
        EntryOp::Grouping => {}
    }
    Ok(TFunc::new(name, 2, ret, cx.locals, body))
}

fn grouping_function(
    sigs: &Signatures,
    array: Ty,
    func_ty: Ty,
    params: Vec<Ty>,
    key: Ty,
    name: String,
) -> CResult<TFunc> {
    let element = sigs
        .array_element(array)
        .ok_or_else(|| CheckError::at(0, "internal error: grouping needs an array"))?;
    let groups = array;
    let value = sigs.array_of(element, 0)?;
    let ret = sigs.dictionary_of(key, value, 0)?;
    let mut cx = synthetic_cx(sigs, &name, ret);
    let source = cx.declare(0, "source", groups, false)?;
    let body_fn = cx.declare(0, "body", func_ty, false)?;
    let result = cx.temp(ret);
    let position = cx.temp(Ty::Int);
    let held = cx.temp(ret);
    let key_local = cx.temp(key);
    let at = cx.temp(Ty::Int);
    let item = array_get(source, groups, position, element);
    let classify = TExpr::CallValue {
        func: Box::new(local(body_fn, func_ty)),
        args: vec![item.clone()],
        params,
        ret: key,
    };
    let ensured = table_op(
        DictOp::Ensure,
        key,
        value,
        vec![
            local(result, ret),
            TExpr::Bind {
                local: key_local,
                init: Box::new(classify),
            },
            empty_array(sigs, value, element),
        ],
        ret,
    );
    let located = table_op(
        DictOp::Find,
        key,
        value,
        vec![local(held, ret), local(key_local, key)],
        Ty::Int,
    );
    let current = table_op(
        DictOp::Value,
        key,
        value,
        vec![local(held, ret), local(at, Ty::Int)],
        value,
    );
    let extended = TExpr::ArrayOp {
        op: ArrayOp::Append,
        elem: element,
        args: vec![current, item],
        ty: value,
    };
    let store = table_op(
        DictOp::Store,
        key,
        value,
        vec![
            TExpr::Bind {
                local: held,
                init: Box::new(ensured),
            },
            TExpr::Bind {
                local: at,
                init: Box::new(located),
            },
            extended,
        ],
        ret,
    );
    let mut body = vec![TStmt::Let {
        local: result,
        init: empty_table(sigs, ret),
    }];
    body.extend(each_position(
        source,
        groups,
        position,
        vec![TStmt::Assign {
            local: result,
            value: store,
        }],
    ));
    body.push(TStmt::Return(Some(local(result, ret))));
    Ok(TFunc::new(name, 2, ret, cx.locals, body))
}

pub fn pairs_function(
    sigs: &Signatures,
    callee: &str,
    args: &[Ty],
    name: String,
) -> CResult<TFunc> {
    let first = *args
        .first()
        .ok_or_else(|| CheckError::at(0, "internal error: no array for a pair function"))?;
    if callee == FROM_PAIRS {
        let tuple = sigs
            .array_element(first)
            .ok_or_else(|| CheckError::at(0, "internal error: not an array of pairs"))?;
        let parts = sigs
            .tuple_elements(tuple)
            .ok_or_else(|| CheckError::at(0, "internal error: not a pair"))?;
        let (key, value) = (parts[0], parts[1]);
        let ret = sigs.dictionary_of(key, value, 0)?;
        let mut cx = synthetic_cx(sigs, &name, ret);
        let source = cx.declare(0, "pairs", first, false)?;
        let result = cx.temp(ret);
        let position = cx.temp(Ty::Int);
        let pair = cx.temp(tuple);
        let at = cx.temp(Ty::Int);
        let field = |index: usize, ty: Ty| TExpr::Field {
            base: Box::new(local(pair, tuple)),
            index,
            ty,
        };
        let mut body = vec![TStmt::Let {
            local: result,
            init: empty_table(sigs, ret),
        }];
        body.extend(each_position(
            source,
            first,
            position,
            vec![
                TStmt::Let {
                    local: pair,
                    init: array_get(source, first, position, tuple),
                },
                TStmt::Let {
                    local: at,
                    init: table_op(
                        DictOp::Find,
                        key,
                        value,
                        vec![local(result, ret), field(0, key)],
                        Ty::Int,
                    ),
                },
                TStmt::If {
                    cond: compare(BinOp::Ge, local(at, Ty::Int), TExpr::Int(0)),
                    then_body: vec![TStmt::Fatal(
                        "Fatal error: Duplicate values for key\n".to_string(),
                    )],
                    else_body: Vec::new(),
                },
                TStmt::Assign {
                    local: result,
                    value: table_op(
                        DictOp::Set,
                        key,
                        value,
                        vec![local(result, ret), field(0, key), field(1, value)],
                        ret,
                    ),
                },
            ],
        ));
        body.push(TStmt::Return(Some(local(result, ret))));
        return Ok(TFunc::new(name, 1, ret, cx.locals, body));
    }
    let left_elem = sigs
        .array_element(first)
        .ok_or_else(|| CheckError::at(0, "internal error: not an array"))?;
    let (second, right_elem, tuple, params) = if callee == ENUMERATED {
        (
            None,
            left_elem,
            sigs.tuple_of_labeled(
                vec![Ty::Int, left_elem],
                &[Some("offset".to_string()), Some("element".to_string())],
                0,
            )?,
            1,
        )
    } else {
        let second = *args
            .get(1)
            .ok_or_else(|| CheckError::at(0, "internal error: zip needs two arrays"))?;
        let right = sigs
            .array_element(second)
            .ok_or_else(|| CheckError::at(0, "internal error: not an array"))?;
        (
            Some(second),
            right,
            sigs.tuple_of(vec![left_elem, right], 0)?,
            2,
        )
    };
    let ret = sigs.array_of(tuple, 0)?;
    let mut cx = synthetic_cx(sigs, &name, ret);
    let left = cx.declare(0, "left", first, false)?;
    let right = match second {
        Some(second) => Some(cx.declare(0, "right", second, false)?),
        None => None,
    };
    let result = cx.temp(ret);
    let position = cx.temp(Ty::Int);
    let total = cx.temp(Ty::Int);
    let paired = match (right, second) {
        (Some(right), Some(second)) => array_get(right, second, position, right_elem),
        _ => local(position, Ty::Int),
    };
    let mut body = vec![
        TStmt::Let {
            local: result,
            init: empty_array(sigs, ret, tuple),
        },
        TStmt::Let {
            local: total,
            init: array_count(left, first),
        },
    ];
    if let (Some(right), Some(second)) = (right, second) {
        body.push(TStmt::If {
            cond: compare(BinOp::Lt, array_count(right, second), local(total, Ty::Int)),
            then_body: vec![TStmt::Assign {
                local: total,
                value: array_count(right, second),
            }],
            else_body: Vec::new(),
        });
    }
    let (head, tail) = if callee == ENUMERATED {
        (paired, array_get(left, first, position, left_elem))
    } else {
        (array_get(left, first, position, left_elem), paired)
    };
    let _ = params;
    body.extend(vec![
        TStmt::Let {
            local: position,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, local(position, Ty::Int), local(total, Ty::Int)),
            body: vec![
                TStmt::Assign {
                    local: result,
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Append,
                        elem: tuple,
                        args: vec![
                            local(result, ret),
                            TExpr::StructInit {
                                ty: tuple,
                                args: vec![head, tail],
                            },
                        ],
                        ty: ret,
                    },
                },
                step(position),
            ],
        },
        TStmt::Return(Some(local(result, ret))),
    ]);
    Ok(TFunc::new(
        name,
        if right.is_some() { 2 } else { 1 },
        ret,
        cx.locals,
        body,
    ))
}

pub fn env_drop_function(sigs: &Signatures, count: usize, name: String) -> CResult<TFunc> {
    let _ = sigs;
    let env = LocalId::new(0);
    let class = Ty::Class(StructId::new(0));
    let mut body: Vec<TStmt> = (0..count)
        .map(|index| {
            TStmt::Release(TExpr::EnvCell {
                env: Box::new(TExpr::Local(env, Ty::Int)),
                index,
                ty: class,
            })
        })
        .collect();
    body.push(TStmt::Free(TExpr::Local(env, Ty::Int)));
    Ok(TFunc::new(name, 1, Ty::Void, vec![Ty::Int], body))
}

pub fn set_from_array_function(sigs: &Signatures, array: Ty, name: String) -> CResult<TFunc> {
    let element = sigs
        .array_element(array)
        .ok_or_else(|| CheckError::at(0, "internal error: a set is built from an array"))?;
    let set = sigs.set_of(element, 0)?;
    let mut cx = synthetic_cx(sigs, &name, set);
    let source = cx.declare(0, "source", array, false)?;
    let result = cx.temp(set);
    let position = cx.temp(Ty::Int);
    let mut body = vec![TStmt::Let {
        local: result,
        init: empty_table(sigs, set),
    }];
    body.extend(each_position(
        source,
        array,
        position,
        vec![TStmt::Assign {
            local: result,
            value: table_op(
                DictOp::Set,
                element,
                Ty::Void,
                vec![
                    local(result, set),
                    array_get(source, array, position, element),
                ],
                set,
            ),
        }],
    ));
    body.push(TStmt::Return(Some(local(result, set))));
    Ok(TFunc::new(name, 1, set, cx.locals, body))
}

pub fn repeating_function(sigs: &Signatures, array: Ty, name: String) -> CResult<TFunc> {
    let element = sigs
        .array_element(array)
        .ok_or_else(|| CheckError::at(0, "internal error: repeating needs an array"))?;
    let mut cx = synthetic_cx(sigs, &name, array);
    let value = cx.declare(0, "value", element, false)?;
    let count = cx.declare(0, "count", Ty::Int, false)?;
    let result = cx.temp(array);
    let position = cx.temp(Ty::Int);
    let body = vec![
        TStmt::If {
            cond: compare(BinOp::Lt, local(count, Ty::Int), TExpr::Int(0)),
            then_body: vec![TStmt::Fatal(
                "Fatal error: Array count must not be negative\n".to_string(),
            )],
            else_body: Vec::new(),
        },
        TStmt::Let {
            local: result,
            init: empty_array(sigs, array, element),
        },
        TStmt::Let {
            local: position,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, local(position, Ty::Int), local(count, Ty::Int)),
            body: vec![
                TStmt::Assign {
                    local: result,
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Append,
                        elem: element,
                        args: vec![local(result, array), local(value, element)],
                        ty: array,
                    },
                },
                step(position),
            ],
        },
        TStmt::Return(Some(local(result, array))),
    ];
    Ok(TFunc::new(name, 2, array, cx.locals, body))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    Keys,
    Values,
    Entries,
}

impl Listing {
    pub fn from_callee(callee: &str) -> Option<Self> {
        match callee {
            KEYS => Some(Self::Keys),
            VALUES => Some(Self::Values),
            ENTRIES => Some(Self::Entries),
            _ => None,
        }
    }
}

pub fn table_listing_function(
    sigs: &Signatures,
    ty: Ty,
    name: String,
    kind: Listing,
) -> CResult<TFunc> {
    let (key, value) = sigs
        .table_parts(ty)
        .ok_or_else(|| CheckError::at(0, "internal error: a listing needs a dictionary"))?;
    let element = match kind {
        Listing::Keys => key,
        Listing::Values => value,
        Listing::Entries => sigs.tuple_of(vec![key, value], 0)?,
    };
    let listing = sigs.array_of(element, 0)?;
    let mut cx = synthetic_cx(sigs, &name, listing);
    let table = cx.declare(0, "table", ty, false)?;
    let result = cx.temp(listing);
    let position = cx.temp(Ty::Int);
    let part = |op: DictOp, ty_of: Ty| {
        table_op(
            op,
            key,
            value,
            vec![local(table, ty), local(position, Ty::Int)],
            ty_of,
        )
    };
    let item = match kind {
        Listing::Keys => part(DictOp::Key, key),
        Listing::Values => part(DictOp::Value, value),
        Listing::Entries => TExpr::StructInit {
            ty: element,
            args: vec![part(DictOp::Key, key), part(DictOp::Value, value)],
        },
    };
    let live = table_op(
        DictOp::Live,
        key,
        value,
        vec![local(table, ty), local(position, Ty::Int)],
        Ty::Bool,
    );
    let body = vec![
        TStmt::Let {
            local: result,
            init: empty_array(sigs, listing, element),
        },
        TStmt::Let {
            local: position,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(
                BinOp::Lt,
                local(position, Ty::Int),
                TExpr::Field {
                    base: Box::new(local(table, ty)),
                    index: DICT_USED,
                    ty: Ty::Int,
                },
            ),
            body: vec![
                TStmt::If {
                    cond: live,
                    then_body: vec![TStmt::Assign {
                        local: result,
                        value: TExpr::ArrayOp {
                            op: ArrayOp::Append,
                            elem: element,
                            args: vec![local(result, listing), item],
                            ty: listing,
                        },
                    }],
                    else_body: Vec::new(),
                },
                step(position),
            ],
        },
        TStmt::Return(Some(local(result, listing))),
    ];
    Ok(TFunc::new(name, 1, listing, cx.locals, body))
}

pub fn range_function(sigs: &Signatures, name: String) -> CResult<TFunc> {
    let listing = sigs.array_of(Ty::Int, 0)?;
    let mut cx = synthetic_cx(sigs, &name, listing);
    let lo = cx.declare(0, "lo", Ty::Int, false)?;
    let hi = cx.declare(0, "hi", Ty::Int, false)?;
    let result = cx.temp(listing);
    let body = vec![
        TStmt::Let {
            local: result,
            init: empty_array(sigs, listing, Ty::Int),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, local(lo, Ty::Int), local(hi, Ty::Int)),
            body: vec![
                TStmt::Assign {
                    local: result,
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Append,
                        elem: Ty::Int,
                        args: vec![local(result, listing), local(lo, Ty::Int)],
                        ty: listing,
                    },
                },
                step(lo),
            ],
        },
        TStmt::Return(Some(local(result, listing))),
    ];
    Ok(TFunc::new(name, 2, listing, cx.locals, body))
}

pub fn characters_function(sigs: &Signatures, name: String) -> CResult<TFunc> {
    let listing = sigs.array_of(Ty::Char, 0)?;
    let mut cx = synthetic_cx(sigs, &name, listing);
    let text = cx.declare(0, "text", Ty::Str, false)?;
    let result = cx.temp(listing);
    let offset = cx.temp(Ty::Int);
    let current = cx.temp(Ty::Char);
    let body = vec![
        TStmt::Let {
            local: result,
            init: empty_array(sigs, listing, Ty::Char),
        },
        TStmt::Let {
            local: offset,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(
                BinOp::Lt,
                local(offset, Ty::Int),
                text_op(StrOp::Count, vec![local(text, Ty::Str)]),
            ),
            body: vec![
                TStmt::Let {
                    local: current,
                    init: text_op(
                        StrOp::CharAt,
                        vec![local(text, Ty::Str), local(offset, Ty::Int)],
                    ),
                },
                TStmt::Assign {
                    local: result,
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Append,
                        elem: Ty::Char,
                        args: vec![local(result, listing), local(current, Ty::Char)],
                        ty: listing,
                    },
                },
                TStmt::Assign {
                    local: offset,
                    value: compare(
                        BinOp::Add,
                        local(offset, Ty::Int),
                        text_op(StrOp::CharWidth, vec![local(current, Ty::Char)]),
                    ),
                },
            ],
        },
        TStmt::Return(Some(local(result, listing))),
    ];
    Ok(TFunc::new(name, 1, listing, cx.locals, body))
}

pub fn split_function(sigs: &Signatures, name: String) -> CResult<TFunc> {
    let parts_ty = sigs.array_of(Ty::Str, 0)?;
    let mut cx = synthetic_cx(sigs, &name, parts_ty);
    let text = cx.declare(0, "text", Ty::Str, false)?;
    let separator = cx.declare(0, "separator", Ty::Str, false)?;
    let parts = cx.temp(parts_ty);
    let length = cx.temp(Ty::Int);
    let width = cx.temp(Ty::Int);
    let start = cx.temp(Ty::Int);
    let found = cx.temp(Ty::Int);
    let push = |piece: TExpr| TStmt::Assign {
        local: parts,
        value: TExpr::ArrayOp {
            op: ArrayOp::Append,
            elem: Ty::Str,
            args: vec![local(parts, parts_ty), piece],
            ty: parts_ty,
        },
    };
    let slice =
        |from: TExpr, to: TExpr| text_op(StrOp::ByteSlice, vec![local(text, Ty::Str), from, to]);
    let empty = sigs.construct(
        parts_ty,
        vec![
            TExpr::Int(0),
            TExpr::Int(0),
            TExpr::ArrayOp {
                op: ArrayOp::Buffer,
                elem: Ty::Str,
                args: Vec::new(),
                ty: Ty::Int,
            },
        ],
    );
    let int = |id: LocalId| local(id, Ty::Int);
    let body = vec![
        TStmt::Let {
            local: parts,
            init: empty,
        },
        TStmt::Let {
            local: length,
            init: text_op(StrOp::Count, vec![local(text, Ty::Str)]),
        },
        TStmt::Let {
            local: width,
            init: text_op(StrOp::Count, vec![local(separator, Ty::Str)]),
        },
        TStmt::Let {
            local: start,
            init: TExpr::Int(0),
        },
        TStmt::If {
            cond: compare(BinOp::Eq, int(width), TExpr::Int(0)),
            then_body: vec![
                TStmt::If {
                    cond: compare(BinOp::Ne, int(length), TExpr::Int(0)),
                    then_body: vec![push(local(text, Ty::Str))],
                    else_body: Vec::new(),
                },
                TStmt::Return(Some(local(parts, parts_ty))),
            ],
            else_body: Vec::new(),
        },
        TStmt::While {
            cond: compare(BinOp::Le, int(start), int(length)),
            body: vec![
                TStmt::Let {
                    local: found,
                    init: text_op(
                        StrOp::ByteIndexFrom,
                        vec![local(text, Ty::Str), local(separator, Ty::Str), int(start)],
                    ),
                },
                TStmt::If {
                    cond: compare(BinOp::Lt, int(found), TExpr::Int(0)),
                    then_body: vec![
                        TStmt::If {
                            cond: compare(BinOp::Lt, int(start), int(length)),
                            then_body: vec![push(slice(int(start), int(length)))],
                            else_body: Vec::new(),
                        },
                        TStmt::Assign {
                            local: start,
                            value: compare(BinOp::Add, int(length), TExpr::Int(1)),
                        },
                    ],
                    else_body: vec![
                        TStmt::If {
                            cond: compare(BinOp::Gt, int(found), int(start)),
                            then_body: vec![push(slice(int(start), int(found)))],
                            else_body: Vec::new(),
                        },
                        TStmt::Assign {
                            local: start,
                            value: compare(BinOp::Add, int(found), int(width)),
                        },
                    ],
                },
            ],
        },
        TStmt::Return(Some(local(parts, parts_ty))),
    ];
    Ok(TFunc::new(name, 2, parts_ty, cx.locals, body))
}

pub fn joined_function(sigs: &Signatures, name: String) -> CResult<TFunc> {
    let parts_ty = sigs.array_of(Ty::Str, 0)?;
    let mut cx = synthetic_cx(sigs, &name, Ty::Str);
    let parts = cx.declare(0, "parts", parts_ty, false)?;
    let separator = cx.declare(0, "separator", Ty::Str, false)?;
    let result = cx.temp(Ty::Str);
    let position = cx.temp(Ty::Int);
    let append = |piece: TExpr| TStmt::Assign {
        local: result,
        value: text_op(StrOp::Concat, vec![local(result, Ty::Str), piece]),
    };
    let body = vec![
        TStmt::Let {
            local: result,
            init: TExpr::Str(String::new()),
        },
        TStmt::Let {
            local: position,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(
                BinOp::Lt,
                local(position, Ty::Int),
                array_count(parts, parts_ty),
            ),
            body: vec![
                TStmt::If {
                    cond: compare(BinOp::Gt, local(position, Ty::Int), TExpr::Int(0)),
                    then_body: vec![append(local(separator, Ty::Str))],
                    else_body: Vec::new(),
                },
                append(array_get(parts, parts_ty, position, Ty::Str)),
                step(position),
            ],
        },
        TStmt::Return(Some(local(result, Ty::Str))),
    ];
    Ok(TFunc::new(name, 2, Ty::Str, cx.locals, body))
}

pub fn array_text_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let elem = sigs
        .array_element(ty)
        .ok_or_else(|| CheckError::at(0, "internal error: array text needs an array"))?;
    let mut cx = synthetic_cx(sigs, &name, Ty::Str);
    let array = cx.declare(0, "array", ty, false)?;
    let result = cx.temp(Ty::Str);
    let position = cx.temp(Ty::Int);
    let append = |piece: TExpr| TStmt::Assign {
        local: result,
        value: text_op(StrOp::Concat, vec![local(result, Ty::Str), piece]),
    };
    let shown = cx.element_text(0, array_get(array, ty, position, elem))?;
    let body = vec![
        TStmt::Let {
            local: result,
            init: TExpr::Str("[".to_string()),
        },
        TStmt::Let {
            local: position,
            init: TExpr::Int(0),
        },
        TStmt::While {
            cond: compare(BinOp::Lt, local(position, Ty::Int), array_count(array, ty)),
            body: vec![
                TStmt::If {
                    cond: compare(BinOp::Gt, local(position, Ty::Int), TExpr::Int(0)),
                    then_body: vec![append(TExpr::Str(", ".to_string()))],
                    else_body: Vec::new(),
                },
                append(shown),
                step(position),
            ],
        },
        TStmt::Return(Some(text_op(
            StrOp::Concat,
            vec![local(result, Ty::Str), TExpr::Str("]".to_string())],
        ))),
    ];
    Ok(TFunc::new(name, 1, Ty::Str, cx.locals, body))
}

pub fn contains_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let elem = sigs
        .array_element(ty)
        .ok_or_else(|| CheckError::at(0, "internal error: contains needs an array"))?;
    let mut cx = synthetic_cx(sigs, &name, Ty::Bool);
    let array = cx.declare(0, "array", ty, false)?;
    let wanted = cx.declare(0, "wanted", elem, false)?;
    let position = cx.temp(Ty::Int);
    let same = cx.equality_of(
        0,
        elem,
        array_get(array, ty, position, elem),
        TExpr::Local(wanted, elem),
    )?;
    let mut body = each_position(array, ty, position, vec![return_if(same, true)]);
    body.push(TStmt::Return(Some(TExpr::Bool(false))));
    Ok(TFunc::new(name, 2, Ty::Bool, cx.locals, body))
}

pub fn property_function(
    sigs: &Signatures,
    name: String,
    accessor: &str,
    self_ty: Ty,
) -> CResult<TFunc> {
    let (index, field) = sigs
        .stored_property(self_ty, accessor)
        .ok_or_else(|| CheckError::at(0, format!("'{accessor}' is not a stored property")))?;
    let this = LocalId::new(0);
    if accessor.starts_with("$get_") {
        let read = TExpr::Field {
            base: Box::new(TExpr::Local(this, self_ty)),
            index,
            ty: field.ty(),
        };
        return Ok(TFunc::new(
            name,
            1,
            field.ty(),
            vec![self_ty],
            vec![TStmt::Return(Some(read))],
        ));
    }
    let body = vec![
        TStmt::AssignField {
            local: this,
            index,
            value: TExpr::Local(LocalId::new(1), field.ty()),
        },
        TStmt::Return(None),
    ];
    Ok(TFunc::new(
        name,
        2,
        Ty::Void,
        vec![self_ty, field.ty()],
        body,
    ))
}

pub fn boxed_requirement(
    sigs: &Signatures,
    name: String,
    boxed: Ty,
    value: Ty,
    qualified: &str,
    type_args: Vec<Ty>,
) -> CResult<TFunc> {
    let (rest, ret): (Vec<Ty>, Ty) = match sigs.func(qualified) {
        Some(sig) => (
            sig.params().iter().skip(1).map(ParamSig::ty).collect(),
            sig.ret(),
        ),
        None => {
            let (_, field) = sigs
                .stored_property(value, qualified)
                .ok_or_else(|| CheckError::at(0, format!("cannot find '{qualified}'")))?;
            if qualified.starts_with("$get_") {
                (Vec::new(), field.ty())
            } else {
                (vec![field.ty()], Ty::Void)
            }
        }
    };
    let mut locals = vec![boxed];
    locals.extend(rest);
    let mut args = vec![TExpr::Field {
        base: Box::new(TExpr::Local(LocalId::new(0), boxed)),
        index: crate::tir::HEADER_SLOTS,
        ty: value,
    }];
    args.extend(
        locals
            .iter()
            .enumerate()
            .skip(1)
            .map(|(index, ty)| TExpr::Local(LocalId::new(index), *ty)),
    );
    let call = TExpr::Call {
        callee: qualified.to_string(),
        type_args,
        args,
        ret,
    };
    let body = if ret == Ty::Void {
        vec![TStmt::Eval(call), TStmt::Return(None)]
    } else {
        vec![TStmt::Return(Some(call))]
    };
    Ok(TFunc::new(name, locals.len(), ret, locals, body))
}

fn always_exits(stmts: &[Stmt]) -> bool {
    exits(stmts, false, &[])
}

fn exits(stmts: &[Stmt], in_switch: bool, inner_labels: &[String]) -> bool {
    match stmts.last().map(Stmt::kind) {
        Some(StmtKind::Return(_) | StmtKind::Continue(_)) => true,
        Some(other) if is_fatal_error(other) => true,
        Some(StmtKind::Break(None)) => !in_switch,
        Some(StmtKind::Break(Some(label))) => !inner_labels.contains(label),
        Some(StmtKind::If {
            then_body,
            else_body: Some(else_body),
            ..
        })
        | Some(StmtKind::IfLet {
            then_body,
            else_body: Some(else_body),
            ..
        })
        | Some(StmtKind::IfCase {
            then_body,
            else_body: Some(else_body),
            ..
        })
        | Some(StmtKind::IfConds {
            then_body,
            else_body: Some(else_body),
            ..
        }) => {
            exits(then_body, in_switch, inner_labels) && exits(else_body, in_switch, inner_labels)
        }
        Some(StmtKind::Switch { cases, .. }) => {
            !cases.is_empty()
                && cases
                    .iter()
                    .all(|case| exits(case.body(), true, inner_labels))
        }
        Some(StmtKind::Labeled { label, stmt }) => {
            let mut labels = inner_labels.to_vec();
            labels.push(label.clone());
            exits(std::slice::from_ref(stmt), in_switch, &labels)
        }
        _ => false,
    }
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

fn chain_names<'e>(link: &'e Expr, names: &mut Vec<&'e str>) -> bool {
    match link.kind() {
        ExprKind::ChainValue => true,
        ExprKind::Member { base, name } => {
            if !chain_names(base, names) {
                return false;
            }
            names.push(name);
            true
        }
        _ => false,
    }
}

fn collection_mutator(name: &str) -> bool {
    matches!(
        name,
        "append"
            | "insert"
            | "remove"
            | "removeLast"
            | "removeAll"
            | "sort"
            | "formUnion"
            | "formIntersection"
            | "subtract"
            | "formSymmetricDifference"
    )
}

fn collection_statement_update<'e>(
    name: &'e str,
    args: &'e [Arg],
    set: bool,
) -> Option<Update<'e>> {
    Some(match name {
        "append" => Update::Append(args),
        "insert" if set => Update::SetInsert(args),
        "insert" => Update::Insert(args),
        "remove" if set => Update::SetRemove(args),
        "remove" => Update::Remove(args),
        "removeAll" => Update::RemoveAll(args),
        "sort" => Update::Sort(args),
        "formUnion" => Update::Algebra(SetOp::Union, name, args),
        "formIntersection" => Update::Algebra(SetOp::Intersection, name, args),
        "subtract" => Update::Algebra(SetOp::Subtracting, name, args),
        "formSymmetricDifference" => Update::Algebra(SetOp::Symmetric, name, args),
        "removeLast" => Update::RemoveLast(args),
        _ => return None,
    })
}

struct AssignPath {
    value: TExpr,
    root: String,
    root_mutable: bool,
    crossed_class: bool,
}

const LAZY_SEQUENCE: &str = "LazySequence";

type LocalSignature = (Vec<(String, Ty)>, Vec<Option<String>>, Ty);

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
    environment: Vec<(LocalId, usize, EnvKind)>,
    labels: HashMap<LocalId, Vec<Option<String>>>,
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

impl<'a> FnCx<'a> {
    fn name_of(&self, ty: Ty) -> String {
        self.sigs.display(ty, &self.scope)
    }

    fn expect(&self, line: u32, expected: Ty, found: Ty) -> CResult<()> {
        if expected == found || self.sigs.is_subclass(found, expected) {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                format!(
                    "expected {}, but found {}",
                    self.name_of(expected),
                    self.name_of(found)
                ),
            ))
        }
    }

    fn convertible(&self, expected: Ty, found: Ty) -> bool {
        expected == found
            || self.sigs.is_subclass(found, expected)
            || self.boxable(expected, found)
            || self
                .sigs
                .unwrapped(expected)
                .is_some_and(|inner| self.convertible(inner, found))
    }

    fn temp(&mut self, ty: Ty) -> LocalId {
        let local = LocalId::new(self.locals.len());
        self.locals.push(ty);
        local
    }

    fn computed_read(&mut self, line: u32, base: &TExpr, name: &str) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let getter = format!("$get_{name}");
        let reads_storage = matches!(base, TExpr::Local(local, _)
            if self.lookup("self", 0).is_ok_and(|b| b.local == *local));
        if reads_storage
            && sigs.stored_property(base.ty(), &getter).is_some()
            && (self.in_accessor("$get_", name)
                || (self.init_self.is_some() && self.own_stored_member(base.ty(), name)))
        {
            return Ok(None);
        }
        let own = sigs.resolve_method(base.ty(), &getter);
        let inherited = if own.is_none() && !self.property_requirement(base.ty(), &getter) {
            sigs.extension_method(base.ty(), &getter, &self.bounds)
        } else {
            None
        };
        let Some(qualified) = own.or(inherited) else {
            if !self.property_requirement(base.ty(), &getter) {
                return Ok(None);
            }
            let placeholder = Expr::new(line, ExprKind::Ident("$property".to_string()));
            let read = match base.ty() {
                ty @ (Ty::Param(_) | Ty::Assoc(_)) => {
                    self.witness_call(line, &placeholder, base.clone(), ty, &getter, &[])?
                }
                other => {
                    let protocol = sigs.existential_protocol(other).unwrap_or_default();
                    self.dispatch_call(line, base.clone(), &protocol, &getter, &[])?
                }
            };
            return Ok(Some(read));
        };
        let sig = sigs
            .func(&qualified)
            .ok_or_else(|| CheckError::at(line, format!("'{name}' has no getter")))?;
        let checked = self.check_values(line, sig, &sig.params()[1..], &[], vec![base.clone()])?;
        let call = self.finish_call(line, &qualified, sig, checked, None, None)?;
        let slot = if base.ty().is_class() && sigs.is_overridden_below(base.ty(), &getter) {
            sigs.vtable_slot(base.ty(), &getter)
        } else {
            None
        };
        Ok(Some(match (call, slot) {
            (TExpr::Call { args, ret, .. }, Some(slot)) => TExpr::VCall { slot, args, ret },
            (other, _) => other,
        }))
    }

    fn bound_of(&self, ty: Ty) -> Vec<String> {
        match ty {
            Ty::Param(index) => self.bounds.get(index).cloned().unwrap_or_default(),
            Ty::Assoc(_) => {
                let mut bound = self.sigs.assoc_bounds(ty);
                for (assoc, more) in &self.extra_bounds {
                    if *assoc == ty {
                        bound.extend(more.iter().cloned());
                    }
                }
                bound
            }
            _ => Vec::new(),
        }
    }

    fn property_requirement(&self, ty: Ty, accessor: &str) -> bool {
        let sigs = self.sigs;
        match ty {
            Ty::Param(_) | Ty::Assoc(_) => sigs
                .find_requirement(&self.bound_of(ty), accessor)
                .is_some(),
            other => sigs.existential_protocol(other).is_some_and(|protocol| {
                let own = [protocol];
                sigs.protocol_closure(&own).into_iter().any(|name| {
                    sigs.protocol(name)
                        .is_some_and(|p| p.requirement(accessor).is_some())
                })
            }),
        }
    }

    fn implicit_computed_read(&mut self, line: u32, name: &str) -> CResult<Option<TExpr>> {
        let Ok(receiver) = self.lookup("self", line) else {
            return Ok(None);
        };
        let base = TExpr::Local(receiver.local, receiver.ty);
        self.computed_read(line, &base, name)
    }

    fn static_getter(&self, base: &Expr, name: &str) -> Option<String> {
        let ExprKind::Ident(owner) = base.kind() else {
            return None;
        };
        if self.lookup(owner, base.line()).is_ok() {
            return None;
        }
        let qualified = format!("{owner}.$sget_{name}");
        self.sigs.func(&qualified).map(|_| qualified)
    }

    fn static_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Member { base, name } = target.kind() else {
            return Ok(None);
        };
        let Some(getter) = self.static_getter(base, name) else {
            return Ok(None);
        };
        let setter = getter.replace(".$sget_", ".$sset_");
        if self.sigs.func(&setter).is_none() {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a get-only property"),
            ));
        }
        let new_value = match op {
            None => value.clone(),
            Some(op) => Expr::new(
                line,
                ExprKind::Binary {
                    op,
                    lhs: Box::new(target.clone()),
                    rhs: Box::new(value.clone()),
                },
            ),
        };
        let call = self.call(line, &setter, &[Arg::new(None, new_value)], None)?;
        Ok(Some(TStmt::Eval(call)))
    }

    fn property_target(&mut self, line: u32, target: &Expr) -> Option<(Expr, String)> {
        match target.kind() {
            ExprKind::Member { base, name } => Some(((**base).clone(), name.clone())),
            ExprKind::Ident(name) if self.lookup(name, line).is_err() => Some((
                Expr::new(line, ExprKind::Ident("self".to_string())),
                name.clone(),
            )),
            _ => None,
        }
    }

    fn observed_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        if self.raw_assign {
            return Ok(None);
        }
        let Some((base, name)) = self.property_target(line, target) else {
            return Ok(None);
        };
        let Ok(subject) = self.value(&base) else {
            return Ok(None);
        };
        let sigs = self.sigs;
        let will_name = format!("$willSet_{name}");
        let did_name = format!("$didSet_{name}");
        let will = sigs.resolve_method(subject.ty(), &will_name).is_some();
        let did = sigs.resolve_method(subject.ty(), &did_name).is_some();
        if !will && !did {
            return Ok(None);
        }
        let setter_name = format!("$set_{name}");
        if sigs.resolve_method(subject.ty(), &setter_name).is_some()
            && sigs
                .stored_property(subject.ty(), &format!("$get_{name}"))
                .is_some()
            && !self.in_accessor("$set_", &name)
        {
            return Ok(None);
        }
        let in_observer = self
            .name
            .rsplit('.')
            .next()
            .is_some_and(|last| last == will_name || last == did_name);
        let initializing =
            matches!(base.kind(), ExprKind::Ident(v) if v == "self") && self.init_self.is_some();
        if in_observer || initializing {
            return Ok(None);
        }
        let (_, field) = self.member_of(line, subject.ty(), &name)?;
        let number = self.counter.get();
        self.counter.set(number + 1);
        let new_name = format!("$new{number}");
        let old_name = format!("$old{number}");
        let named = |text: &str| Expr::new(line, ExprKind::Ident(text.to_string()));
        let new_expr = match op {
            None => value.clone(),
            Some(op) => Expr::new(
                line,
                ExprKind::Binary {
                    op,
                    lhs: Box::new(target.clone()),
                    rhs: Box::new(value.clone()),
                },
            ),
        };
        let mut stmts = Vec::new();
        self.expected = Some(field.ty());
        let computed = self.value(&new_expr)?;
        let computed = self.coerce(line, field.ty(), computed)?;
        let local = self.declare(line, &new_name, field.ty(), false)?;
        stmts.push(TStmt::Let {
            local,
            init: computed,
        });
        let call = |method: &str, argument: &str, base: &Expr| {
            Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(base.clone()),
                    name: method.to_string(),
                    args: vec![Arg::new(None, named(argument))],
                },
            )
        };
        if will {
            stmts.push(self.expr_stmt(&call(&will_name, &new_name, &base))?);
        }
        if did {
            let read = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(base.clone()),
                    name: name.clone(),
                },
            );
            stmts.push(self.stmt(&Stmt::new(
                line,
                StmtKind::Let {
                    name: old_name.clone(),
                    mutable: false,
                    ty: None,
                    init: Some(read),
                },
            ))?);
        }
        let saved = std::mem::replace(&mut self.raw_assign, true);
        let stored = self.assign(line, target, None, &named(&new_name));
        self.raw_assign = saved;
        stmts.push(stored?);
        if did {
            stmts.push(self.expr_stmt(&call(&did_name, &old_name, &base))?);
        }
        Ok(Some(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: stmts,
            else_body: Vec::new(),
        }))
    }

    fn global_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Ident(name) = target.kind() else {
            return Ok(None);
        };
        if self.lookup(name, line).is_ok() || self.sigs.func(&format!("$gget_{name}")).is_none() {
            return Ok(None);
        }
        let setter = format!("$gset_{name}");
        let modify = format!("$gmodify_{name}");
        let has_setter = self.sigs.func(&setter).is_some();
        let has_modify = self.sigs.func(&modify).is_some();
        let call = if has_modify && (op.is_some() || !has_setter) {
            let operand = Expr::new(line, ExprKind::Ident("$0".to_string()));
            let produced = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(operand),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let closure = Expr::new(
                line,
                ExprKind::Closure(Box::new(ClosureExpr::new(
                    None,
                    None,
                    vec![Stmt::new(line, StmtKind::Return(Some(produced)))],
                ))),
            );
            Expr::new(
                line,
                ExprKind::Call {
                    callee: modify,
                    args: vec![Arg::new(None, closure)],
                },
            )
        } else if has_setter {
            let new_value = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(target.clone()),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            Expr::new(
                line,
                ExprKind::Call {
                    callee: setter,
                    args: vec![Arg::new(None, new_value)],
                },
            )
        } else {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a get-only property"),
            ));
        };
        self.expr_stmt(&call).map(Some)
    }

    fn computed_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let (base, name) = match target.kind() {
            ExprKind::Member { base, name } => ((**base).clone(), name.clone()),
            ExprKind::Ident(name) if self.lookup(name, line).is_err() => (
                Expr::new(line, ExprKind::Ident("self".to_string())),
                name.clone(),
            ),
            _ => return Ok(None),
        };
        if self.raw_assign {
            return Ok(None);
        }
        let Ok(subject) = self.value(&base) else {
            return Ok(None);
        };
        if self.stores_directly(&base, subject.ty(), "$set_", &name) {
            return Ok(None);
        }
        let sigs = self.sigs;
        let getter = format!("$get_{name}");
        let setter_name = format!("$set_{name}");
        if sigs.resolve_method(subject.ty(), &getter).is_none()
            && !self.property_requirement(subject.ty(), &getter)
            && sigs
                .extension_method(subject.ty(), &getter, &self.bounds)
                .is_none()
        {
            return Ok(None);
        }
        let modify_name = format!("$modify_{name}");
        let modify = sigs.resolve_method(subject.ty(), &modify_name);
        let setter = sigs.resolve_method(subject.ty(), &setter_name);
        if modify.is_some() && (op.is_some() || setter.is_none()) {
            if !subject.ty().is_class() && !self.is_mutable_variable(&base) {
                return Err(CheckError::at(
                    line,
                    format!("cannot assign to the property '{name}': its owner is a constant"),
                ));
            }
            let operand = Expr::new(line, ExprKind::Ident("$0".to_string()));
            let produced = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(operand),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let closure = Expr::new(
                line,
                ExprKind::Closure(Box::new(ClosureExpr::new(
                    None,
                    None,
                    vec![Stmt::new(line, StmtKind::Return(Some(produced)))],
                ))),
            );
            let call = Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(base),
                    name: modify_name,
                    args: vec![Arg::new(None, closure)],
                },
            );
            return self.expr_stmt(&call).map(Some);
        }
        if setter.is_none() && !self.property_requirement(subject.ty(), &setter_name) {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a get-only property"),
            ));
        }
        let mutating = match &setter {
            Some(setter) => sigs.func(setter).is_some_and(FuncSig::is_mutating),
            None => true,
        };
        if mutating && !subject.ty().is_class() && !self.is_mutable_variable(&base) {
            return Err(CheckError::at(
                line,
                format!("cannot assign to the property '{name}': its owner is a constant"),
            ));
        }
        let new_value = match op {
            None => value.clone(),
            Some(op) => Expr::new(
                line,
                ExprKind::Binary {
                    op,
                    lhs: Box::new(target.clone()),
                    rhs: Box::new(value.clone()),
                },
            ),
        };
        let call = Expr::new(
            line,
            ExprKind::MemberCall {
                base: Box::new(base),
                name: format!("$set_{name}"),
                args: vec![Arg::new(None, new_value)],
            },
        );
        self.expr_stmt(&call).map(Some)
    }

    fn field_of(&mut self, line: u32, base: TExpr, name: &str) -> CResult<TExpr> {
        if let Some(read) = self.computed_read(line, &base, name)? {
            return Ok(read);
        }
        if self.is_lazy(base.ty()) {
            let callee = match name {
                "first" => Some("_lazyFirst"),
                "count" => Some("_lazyCount"),
                "isEmpty" => Some("_lazyIsEmpty"),
                _ => None,
            };
            if let Some(callee) = callee {
                return self.library_call(line, callee, name, vec![base], &[]);
            }
        }
        if base.ty() == Ty::Char {
            return self.character_property(line, base, name);
        }
        if base.ty() == Ty::Str {
            let op = match name {
                "count" => StrOp::Count,
                "isEmpty" => StrOp::IsEmpty,
                "first" | "last" => return Ok(self.string_end(base, name == "first")),
                "startIndex" => return self.string_position(TExpr::Int(0)),
                "endIndex" => {
                    let held = self.temp(Ty::Str);
                    let bytes = TExpr::StrOp {
                        op: StrOp::Count,
                        args: vec![TExpr::Local(held, Ty::Str)],
                    };
                    return self.string_position(TExpr::StrOp {
                        op: StrOp::ScalarCount,
                        args: vec![
                            TExpr::Bind {
                                local: held,
                                init: Box::new(base),
                            },
                            bytes,
                        ],
                    });
                }
                _ => {
                    return Err(CheckError::at(
                        line,
                        format!("String has no member '{name}'"),
                    ));
                }
            };
            return Ok(TExpr::StrOp {
                op,
                args: vec![base],
            });
        }
        if let Some(elem) = self.sigs.array_element(base.ty())
            && matches!(name, "first" | "last")
        {
            return self.array_end(base, elem, name == "first");
        }
        if let Some((key, value)) = self.sigs.table_parts(base.ty()) {
            let ty = base.ty();
            let set = self.sigs.is_set(ty);
            match name {
                "isEmpty" => {
                    return Ok(compare(
                        BinOp::Eq,
                        TExpr::Field {
                            base: Box::new(base),
                            index: DICT_COUNT,
                            ty: Ty::Int,
                        },
                        TExpr::Int(0),
                    ));
                }
                "keys" | "values" if !set => {
                    let element = if name == "keys" { key } else { value };
                    return Ok(TExpr::Call {
                        callee: if name == "keys" { KEYS } else { VALUES }.to_string(),
                        type_args: vec![ty],
                        args: vec![base],
                        ret: self.sigs.array_of(element, line)?,
                    });
                }
                _ => {}
            }
        }
        if name == "isEmpty" && self.sigs.array_element(base.ty()).is_some() {
            return Ok(TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(base),
                    index: ARRAY_COUNT,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(0)),
            });
        }
        let (index, field) = self.member_of(line, base.ty(), name)?;
        let ty = field.ty();
        Ok(TExpr::Field {
            base: Box::new(base),
            index,
            ty,
        })
    }

    fn instance_test(&mut self, subject: TExpr, target: Ty) -> (TExpr, LocalId) {
        let object = self.temp(subject.ty());
        let condition = TExpr::InstanceOf {
            object: Box::new(TExpr::Bind {
                local: object,
                init: Box::new(subject),
            }),
            class: Box::new(TExpr::ClassDesc(target)),
        };
        (condition, object)
    }

    #[inline(never)]
    fn coercion(&mut self, line: u32, expr: &Expr, ty: &TypeRef) -> CResult<TExpr> {
        let target = self.sigs.resolve_type(ty, &self.scope, line)?;
        self.expected = Some(target);
        let value = self.value(expr)?;
        let coerced = self.coerce(line, target, value)?;
        if coerced.ty() == target {
            Ok(coerced)
        } else {
            Ok(TExpr::Retag(Box::new(coerced), target))
        }
    }

    fn cast(
        &mut self,
        line: u32,
        expr: &Expr,
        ty: &TypeRef,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let value = self.value(expr)?;
        let target = self.sigs.resolve_type(ty, &self.scope, line)?;
        if let Some(protocol) = self.sigs.existential_protocol(target) {
            return self.cast_protocol(line, value, target, &protocol, forced, checked);
        }
        if !target.is_class()
            && self.sigs.existential_protocol(value.ty()).is_some()
            && self.sigs.type_arguments(target).is_empty()
        {
            return self.cast_boxed(line, value, target, forced, checked);
        }
        if !target.is_class() {
            return Err(CheckError::at(
                line,
                format!(
                    "'is' and 'as' cast class references, but {} is not a class",
                    self.name_of(target)
                ),
            ));
        }
        let source = value.ty();
        let (class, through_optional) = if source.is_class() {
            (source, false)
        } else if let Some(inner) = self.sigs.unwrapped(source).filter(|t| t.is_class()) {
            (inner, true)
        } else {
            return Err(CheckError::at(
                line,
                format!(
                    "'is' and 'as' cast class references, but found {}",
                    self.name_of(source)
                ),
            ));
        };
        if !self.sigs.is_subclass(class, target) && !self.sigs.is_subclass(target, class) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot cast {} to {}: the classes are unrelated",
                    self.name_of(class),
                    self.name_of(target)
                ),
            ));
        }
        let optional_target = self.sigs.optional_of(target)?;
        let result = if through_optional {
            let held = self.temp(source);
            let payload = TExpr::Field {
                base: Box::new(TExpr::Local(held, source)),
                index: 1,
                ty: class,
            };
            let present = Self::is_some(held, value);
            let inner = self.cast_class(payload, target, optional_target, checked);
            let otherwise = if checked {
                self.none_of(optional_target)
            } else {
                TExpr::Bool(false)
            };
            TExpr::Select {
                cond: Box::new(present),
                ty: otherwise.ty(),
                then: Box::new(inner),
                otherwise: Box::new(otherwise),
            }
        } else {
            self.cast_class(value, target, optional_target, checked)
        };
        Ok(if forced {
            TExpr::Unwrap {
                base: Box::new(result),
                ty: target,
            }
        } else {
            result
        })
    }

    fn cast_protocol(
        &mut self,
        line: u32,
        value: TExpr,
        target: Ty,
        protocol: &str,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let source = value.ty();
        if !source.is_class() && !matches!(source, Ty::Param(_)) {
            return Err(CheckError::at(
                line,
                format!(
                    "'is' and 'as' cast class references, but found {}",
                    self.name_of(source)
                ),
            ));
        }
        let optional_target = self.sigs.optional_of(target)?;
        let object = self.temp(source);
        let condition = TExpr::Conforms {
            object: Box::new(TExpr::Bind {
                local: object,
                init: Box::new(value),
            }),
            protocol: protocol.to_string(),
        };
        let result = if checked {
            TExpr::Select {
                cond: Box::new(condition),
                then: Box::new(TExpr::StructInit {
                    ty: optional_target,
                    args: vec![
                        TExpr::Int(SOME_CASE as i64),
                        TExpr::Retag(Box::new(TExpr::Local(object, source)), target),
                    ],
                }),
                otherwise: Box::new(self.none_of(optional_target)),
                ty: optional_target,
            }
        } else {
            condition
        };
        Ok(if forced {
            TExpr::Unwrap {
                base: Box::new(result),
                ty: target,
            }
        } else {
            result
        })
    }

    fn cast_boxed(
        &mut self,
        line: u32,
        value: TExpr,
        target: Ty,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let boxed = self.sigs.box_of(target, line)?;
        let optional_target = self.sigs.optional_of(target)?;
        let (condition, object) = self.instance_test(value, boxed);
        let result = if checked {
            TExpr::Select {
                cond: Box::new(condition),
                then: Box::new(TExpr::StructInit {
                    ty: optional_target,
                    args: vec![
                        TExpr::Int(SOME_CASE as i64),
                        TExpr::Field {
                            base: Box::new(TExpr::Local(object, boxed)),
                            index: crate::tir::HEADER_SLOTS,
                            ty: target,
                        },
                    ],
                }),
                otherwise: Box::new(self.none_of(optional_target)),
                ty: optional_target,
            }
        } else {
            condition
        };
        Ok(if forced {
            TExpr::Unwrap {
                base: Box::new(result),
                ty: target,
            }
        } else {
            result
        })
    }

    fn cast_class(
        &mut self,
        subject: TExpr,
        target: Ty,
        optional_target: Ty,
        checked: bool,
    ) -> TExpr {
        let (condition, object) = self.instance_test(subject, target);
        if !checked {
            return condition;
        }
        TExpr::Select {
            cond: Box::new(condition),
            then: Box::new(TExpr::StructInit {
                ty: optional_target,
                args: vec![TExpr::Int(SOME_CASE as i64), TExpr::Local(object, target)],
            }),
            otherwise: Box::new(self.none_of(optional_target)),
            ty: optional_target,
        }
    }

    fn optional_chain(&mut self, line: u32, subject: &Expr) -> CResult<(LocalId, TExpr, TExpr)> {
        let value = self.value(subject)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'?.' needs an optional, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        let held = self.temp(optional);
        let payload = TExpr::Field {
            base: Box::new(TExpr::Local(held, optional)),
            index: 1,
            ty: inner,
        };
        Ok((held, value, payload))
    }

    fn is_some(held: LocalId, value: TExpr) -> TExpr {
        TExpr::Binary {
            op: BinOp::Ne,
            lhs: Box::new(TExpr::Field {
                base: Box::new(TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                }),
                index: 0,
                ty: Ty::Int,
            }),
            rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
        }
    }

    fn chain_result(&self, condition: TExpr, access: TExpr) -> CResult<TExpr> {
        let result = access.ty();
        let (ty, then) = if self.sigs.unwrapped(result).is_some() {
            (result, access)
        } else {
            let optional = self.sigs.optional_of(result)?;
            (
                optional,
                TExpr::StructInit {
                    ty: optional,
                    args: vec![TExpr::Int(SOME_CASE as i64), access],
                },
            )
        };
        Ok(TExpr::Select {
            cond: Box::new(condition),
            then: Box::new(then),
            otherwise: Box::new(self.none_of(ty)),
            ty,
        })
    }

    fn branch_value(&mut self, expr: &Expr) -> CResult<TExpr> {
        let mark = self.prelude.len();
        let checked = self.value(expr)?;
        if self.prelude.len() != mark {
            return Err(CheckError::at(
                expr.line(),
                "'try' cannot appear in a conditionally evaluated operand: move it to its own statement",
            ));
        }
        Ok(checked)
    }

    fn coalesce(&mut self, line: u32, lhs: &Expr, rhs: &Expr) -> CResult<TExpr> {
        let value = self.value(lhs)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'??' needs an optional on its left, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        self.expected = Some(if matches!(rhs.kind(), ExprKind::Nil) {
            optional
        } else {
            inner
        });
        let fallback = self.branch_value(rhs)?;
        let held = self.temp(optional);
        let condition = Self::is_some(held, value);
        let (ty, then) = if self.convertible(inner, fallback.ty()) {
            (
                inner,
                TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 1,
                    ty: inner,
                },
            )
        } else if self.convertible(optional, fallback.ty()) {
            (optional, TExpr::Local(held, optional))
        } else {
            self.expect(line, inner, fallback.ty())?;
            (inner, TExpr::Local(held, optional))
        };
        let otherwise = self.coerce(line, ty, fallback)?;
        Ok(TExpr::Select {
            cond: Box::new(condition),
            then: Box::new(then),
            otherwise: Box::new(otherwise),
            ty,
        })
    }

    fn ternary(
        &mut self,
        line: u32,
        cond: &Expr,
        then: &Expr,
        otherwise: &Expr,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        self.expected = Some(Ty::Bool);
        let test = self.value(cond)?;
        self.expect(line, Ty::Bool, test.ty())?;
        let optional_of = |ty: Ty| match sigs.unwrapped(ty) {
            Some(_) => Ok(ty),
            None => sigs.optional_of(ty),
        };
        let then_is_nil = matches!(then.kind(), ExprKind::Nil);
        let (a, b) = if then_is_nil && !matches!(otherwise.kind(), ExprKind::Nil) {
            self.expected = expected;
            let b = self.branch_value(otherwise)?;
            self.expected = Some(optional_of(b.ty())?);
            let a = self.branch_value(then)?;
            (a, b)
        } else {
            self.expected = expected;
            let a = self.branch_value(then)?;
            self.expected = Some(if matches!(otherwise.kind(), ExprKind::Nil) {
                optional_of(a.ty())?
            } else {
                a.ty()
            });
            let b = self.branch_value(otherwise)?;
            (a, b)
        };
        let ty = if self.convertible(a.ty(), b.ty()) {
            a.ty()
        } else if self.convertible(b.ty(), a.ty()) {
            b.ty()
        } else {
            self.expect(line, a.ty(), b.ty())?;
            a.ty()
        };
        let then = self.coerce(line, ty, a)?;
        let otherwise = self.coerce(line, ty, b)?;
        Ok(TExpr::Select {
            cond: Box::new(test),
            then: Box::new(then),
            otherwise: Box::new(otherwise),
            ty,
        })
    }

    fn boxable(&self, expected: Ty, found: Ty) -> bool {
        self.sigs
            .existential_protocol(expected)
            .is_some_and(|protocol| {
                !found.is_class()
                    && (protocol == ANY
                        || self.sigs.witness_slot(&protocol, None).is_some()
                        || self.sigs.type_arguments(found).is_empty())
                    && self.sigs.conforms(found, &protocol)
            })
    }

    fn coerce(&self, line: u32, expected: Ty, value: TExpr) -> CResult<TExpr> {
        let found = value.ty();
        if expected != found
            && let (Some(to), Some(from)) = (
                self.sigs.meta_target(expected),
                self.sigs.meta_target(found),
            )
            && self.sigs.meta_converts(from, to)
        {
            return Ok(TExpr::Retag(Box::new(value), expected));
        }
        if expected == found || self.sigs.is_subclass(found, expected) {
            return Ok(value);
        }
        if let (Some(wanted), Some(have)) = (
            self.sigs.tuple_elements(expected),
            self.sigs.tuple_elements(found),
        ) && wanted == have
            && let (Some(to), Some(from)) = (
                self.sigs.tuple_labels(expected),
                self.sigs.tuple_labels(found),
            )
            && to
                .iter()
                .zip(&from)
                .all(|(a, b)| a == b || a.is_none() || b.is_none())
        {
            return Ok(TExpr::Retag(Box::new(value), expected));
        }
        if let Some(protocol) = self.sigs.existential_protocol(expected)
            && !found.is_class()
        {
            if !self.sigs.conforms(found, &protocol) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "type '{}' does not conform to the protocol '{protocol}'",
                        self.name_of(found)
                    ),
                ));
            }
            if !self.boxable(expected, found) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "{} is generic and cannot be stored in a value of the protocol '{protocol}' yet",
                        self.name_of(found)
                    ),
                ));
            }
            let boxed = self.sigs.box_of(found, line)?;
            return Ok(self.sigs.construct(boxed, vec![value]));
        }
        if let Some(inner) = self.sigs.unwrapped(expected)
            && self.convertible(inner, found)
        {
            let payload = self.coerce(line, inner, value)?;
            return Ok(TExpr::StructInit {
                ty: expected,
                args: vec![TExpr::Int(SOME_CASE as i64), payload],
            });
        }
        self.expect(line, expected, found)?;
        Ok(value)
    }

    fn none_of(&self, ty: Ty) -> TExpr {
        let inner = self.sigs.unwrapped(ty).unwrap_or(Ty::Int);
        TExpr::StructInit {
            ty,
            args: vec![TExpr::Int(NONE_CASE as i64), TExpr::Zero(inner)],
        }
    }

    fn pad_payload(&self, ty: Ty, mut args: Vec<TExpr>) -> Vec<TExpr> {
        if let Ty::Struct(id) = ty
            && let Some(layout) = self.sigs.struct_sig(id)
        {
            for field in layout.fields().iter().skip(args.len()) {
                args.push(TExpr::Zero(field.ty()));
            }
        }
        args
    }

    fn declare(&mut self, line: u32, name: &str, ty: Ty, mutable: bool) -> CResult<LocalId> {
        let local = LocalId::new(self.locals.len());
        let Some(scope) = self.scopes.last_mut() else {
            return Err(CheckError::at(line, "internal error: no open scope"));
        };
        if scope.contains_key(name) {
            return Err(CheckError::at(
                line,
                format!("'{name}' is already declared in this scope"),
            ));
        }
        scope.insert(name.to_string(), Binding { local, ty, mutable });
        self.locals.push(ty);
        Ok(local)
    }

    fn lookup(&self, name: &str, line: u32) -> CResult<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .ok_or_else(|| CheckError::at(line, format!("cannot find '{name}' in scope")))
    }

    fn declare_global(&mut self, name: &str, ty: Ty, mutable: bool) -> CResult<LocalId> {
        let local = LocalId::new(self.locals.len());
        self.locals.push(ty);
        self.scopes[0].insert(name.to_string(), Binding { local, ty, mutable });
        self.globals.push((local, name.to_string()));
        Ok(local)
    }

    fn top_level_block(&mut self, stmts: &[Stmt]) -> CResult<Vec<TStmt>> {
        self.scopes.push(HashMap::new());
        let mut checked = Vec::with_capacity(stmts.len());
        let mut result = Ok(());
        for stmt in stmts {
            result = match stmt.kind() {
                StmtKind::Let { .. } => self.global_declaration(stmt, &mut checked),
                _ => self.lower_stmt(stmt, &mut checked),
            };
            if result.is_err() {
                break;
            }
        }
        self.scopes.pop();
        result.map(|()| checked)
    }

    fn global_declaration(&mut self, stmt: &Stmt, out: &mut Vec<TStmt>) -> CResult<()> {
        let line = stmt.line();
        let StmtKind::Let { name, mutable, .. } = stmt.kind() else {
            return Err(CheckError::at(line, "internal error: not a declaration"));
        };
        let mut lowered = Vec::new();
        self.lower_stmt(stmt, &mut lowered)?;
        let binding = self.lookup(name, line)?;
        if let Some(scope) = self.scopes.last_mut() {
            scope.remove(name);
        }
        let position = lowered
            .iter()
            .rposition(|s| matches!(s, TStmt::Let { local, .. } if *local == binding.local))
            .ok_or_else(|| CheckError::at(line, "internal error: a declaration has no value"))?;
        if !self.sigs.register_global(name, binding.ty, *mutable) {
            return Err(CheckError::at(
                line,
                format!("'{name}' is already declared in this scope"),
            ));
        }
        let cell = self.sigs.cell_of(binding.ty);
        self.declare_global(name, binding.ty, *mutable)?;
        let after = lowered.split_off(position + 1);
        let Some(TStmt::Let { init, .. }) = lowered.pop() else {
            return Err(CheckError::at(
                line,
                "internal error: a declaration has no value",
            ));
        };
        out.extend(lowered);
        out.push(TStmt::AssignPath {
            base: TExpr::GlobalCell {
                name: name.clone(),
                ty: cell,
            },
            index: crate::tir::HEADER_SLOTS,
            value: init,
        });
        out.extend(after);
        Ok(())
    }

    fn block(&mut self, stmts: &[Stmt]) -> CResult<Vec<TStmt>> {
        self.scopes.push(HashMap::new());
        self.defers.push(Vec::new());
        let frame = self.defers.len() - 1;
        let visible = self.templates.len();
        let mut checked = Vec::with_capacity(stmts.len());
        let mut result = self.hoist_local_functions(stmts, &mut checked);
        if result.is_ok() {
            for stmt in stmts {
                result = self.lower_stmt(stmt, &mut checked);
                if result.is_err() {
                    break;
                }
            }
        }
        if result.is_ok()
            && !self.defers[frame].is_empty()
            && !matches!(
                checked.last(),
                Some(TStmt::Return(_) | TStmt::Break(_) | TStmt::Continue(_) | TStmt::Fatal(_))
            )
        {
            result = self.run_defers(frame, &mut checked);
        }
        self.defers.truncate(frame);
        self.scopes.pop();
        self.templates.truncate(visible);
        result.map(|()| checked)
    }

    fn hoist_local_functions(&mut self, stmts: &[Stmt], checked: &mut Vec<TStmt>) -> CResult<()> {
        let mut funcs: Vec<(usize, &FuncDecl)> = Vec::new();
        for (index, stmt) in stmts.iter().enumerate() {
            let StmtKind::LocalFunc(func) = stmt.kind() else {
                continue;
            };
            if func.generics().is_empty() {
                funcs.push((index, &**func));
            } else {
                self.templates
                    .push((func.name().to_string(), Rc::new((**func).clone())));
            }
        }
        let mut hoisted: Vec<(usize, &FuncDecl)> = Vec::new();
        for (index, func) in &funcs {
            let needed = funcs
                .iter()
                .filter(|(earlier, _)| earlier < index)
                .any(|(_, other)| {
                    crate::free::names_in(other.body())
                        .iter()
                        .any(|n| n == func.name())
                });
            if needed {
                hoisted.push((*index, *func));
            }
        }
        for (index, func) in &hoisted {
            let line = stmts[*index].line();
            let (parameters, labels, ret) = self.local_signature(line, func)?;
            let ty = self
                .sigs
                .func_ty(parameters.iter().map(|(_, ty)| *ty).collect(), ret);
            let local = self.declare(line, func.name(), ty, false)?;
            self.labels.insert(local, labels);
            checked.push(TStmt::Let {
                local,
                init: TExpr::Zero(ty),
            });
            self.hoisted.push(local);
        }
        for (index, func) in &hoisted {
            let mut unsafe_names = vec![func.name().to_string()];
            loop {
                let before = unsafe_names.len();
                for (earlier, other) in &funcs {
                    if earlier < index
                        && !unsafe_names.iter().any(|n| n == other.name())
                        && crate::free::names_in(other.body())
                            .iter()
                            .any(|n| unsafe_names.contains(n))
                    {
                        unsafe_names.push(other.name().to_string());
                    }
                }
                if unsafe_names.len() == before {
                    break;
                }
            }
            for stmt in &stmts[..*index] {
                if matches!(stmt.kind(), StmtKind::LocalFunc(_)) {
                    continue;
                }
                let used = crate::free::names_in(std::slice::from_ref(stmt));
                if let Some(name) = used.iter().find(|n| unsafe_names.contains(n)) {
                    return Err(CheckError::at(
                        stmt.line(),
                        format!(
                            "'{name}' is used before the local function '{}' that it needs is declared",
                            func.name()
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    fn in_target<R>(
        &mut self,
        kind: TargetKind,
        check: impl FnOnce(&mut Self) -> CResult<R>,
    ) -> CResult<R> {
        let label = self.pending_label.take();
        self.targets.push(Target {
            label,
            kind,
            frames: self.defers.len(),
        });
        let result = check(self);
        self.targets.pop();
        result
    }

    fn jump_depth(&self, line: u32, keyword: &str, label: Option<&str>) -> CResult<usize> {
        let is_continue = keyword == "continue";
        let mut candidates = self.targets.iter().rev().enumerate();
        match label {
            Some(label) => {
                let found = candidates.find(|(_, t)| t.label.as_deref() == Some(label));
                match found {
                    Some((_, t)) if is_continue && t.kind == TargetKind::Switch => {
                        Err(CheckError::at(
                            line,
                            format!("'continue' cannot target '{label}': it labels a switch"),
                        ))
                    }
                    Some((depth, _)) => Ok(depth),
                    None => Err(CheckError::at(
                        line,
                        format!("cannot find the label '{label}' for '{keyword}'"),
                    )),
                }
            }
            None => candidates
                .find(|(_, t)| {
                    t.kind != TargetKind::Do && (!is_continue || t.kind == TargetKind::Loop)
                })
                .map(|(depth, _)| depth)
                .ok_or_else(|| {
                    let place = if is_continue {
                        "a loop"
                    } else {
                        "a loop or a switch"
                    };
                    CheckError::at(line, format!("'{keyword}' is only allowed inside {place}"))
                }),
        }
    }

    fn has_compound_operator(&mut self, target: &Expr, op: BinOp) -> bool {
        if !self.sigs.has_operator_functions() {
            return false;
        }
        let Ok(value) = self.value(target) else {
            return false;
        };
        let symbol = format!("{}=", op.symbol());
        self.sigs
            .inout_operator_function(&symbol, value.ty(), 2)
            .is_some()
    }

    fn lower_stmt(&mut self, stmt: &Stmt, out: &mut Vec<TStmt>) -> CResult<()> {
        let outer = std::mem::take(&mut self.prelude);
        let mark = out.len();
        let result = self.lower_stmt_inner(stmt, out);
        let mine = std::mem::replace(&mut self.prelude, outer);
        result?;
        if !mine.is_empty() {
            if matches!(
                stmt.kind(),
                StmtKind::While { .. } | StmtKind::WhileConds { .. } | StmtKind::WhileLet { .. }
            ) {
                return Err(CheckError::at(
                    stmt.line(),
                    "'try' cannot appear in the condition of a loop",
                ));
            }
            out.splice(mark..mark, mine);
        }
        Ok(())
    }

    fn has_defers(&self) -> bool {
        self.defers.iter().any(|frame| !frame.is_empty())
    }

    fn run_defers(&mut self, from: usize, out: &mut Vec<TStmt>) -> CResult<()> {
        let saved = self.defers.split_off(from.min(self.defers.len()));
        let mut result = Ok(());
        'frames: for frame in saved.iter().rev() {
            for body in frame.iter().rev() {
                match self.block(body) {
                    Ok(lowered) => out.push(TStmt::Block(lowered)),
                    Err(error) => {
                        result = Err(error);
                        break 'frames;
                    }
                }
            }
        }
        self.defers.extend(saved);
        result
    }

    fn return_after_defers(
        &mut self,
        line: u32,
        value: Option<TExpr>,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        if !self.has_defers() {
            out.push(TStmt::Return(value));
            return Ok(());
        }
        let value = match value {
            Some(expr) => {
                let name = self.fresh_name("$ret");
                let local = self.declare(line, &name, expr.ty(), false)?;
                let ty = expr.ty();
                out.push(TStmt::Let { local, init: expr });
                Some(TExpr::Local(local, ty))
            }
            None => None,
        };
        self.run_defers(0, out)?;
        out.push(TStmt::Return(value));
        Ok(())
    }

    fn fresh_name(&mut self, prefix: &str) -> String {
        let number = self.counter.get();
        self.counter.set(number + 1);
        format!("{prefix}{number}")
    }

    fn make_case(
        &mut self,
        line: u32,
        result: Ty,
        case: &str,
        payload: Vec<TExpr>,
        out: &mut Vec<TStmt>,
    ) -> CResult<TExpr> {
        let mut args = Vec::with_capacity(payload.len());
        for value in payload {
            let name = self.fresh_name("$p");
            let local = self.declare(line, &name, value.ty(), false)?;
            out.push(TStmt::Let { local, init: value });
            args.push(Arg::new(None, Expr::new(line, ExprKind::Ident(name))));
        }
        self.implicit_member_value(line, case, Some(&args), Some(result))
    }

    fn success_return(
        &mut self,
        line: u32,
        value: Option<TExpr>,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let payload = value.unwrap_or(TExpr::Bool(true));
        let success = self.make_case(line, self.ret, "success", vec![payload], out)?;
        self.return_after_defers(line, Some(success), out)
    }

    fn throwing_return(
        &mut self,
        line: u32,
        value: Option<&Expr>,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        if self.cell_self.is_some() {
            return Err(CheckError::at(
                line,
                "a throwing mutating method of an enum is not supported yet",
            ));
        }
        let declared = self.thrown.unwrap_or(Ty::Void);
        match (value, declared) {
            (None, Ty::Void) => self.success_return(line, None, out),
            (None, _) => Err(CheckError::at(line, "this function must return a value")),
            (Some(_), Ty::Void) => Err(CheckError::at(
                line,
                "this function does not return a value",
            )),
            (Some(expr), declared) => {
                self.expected = Some(declared);
                let value = self.value(expr)?;
                let value = self.coerce(line, declared, value)?;
                self.success_return(line, Some(value), out)
            }
        }
    }

    fn throw_stmt(&mut self, line: u32, value: &Expr, out: &mut Vec<TStmt>) -> CResult<()> {
        let error_ty = self.sigs.existential(ERROR, line)?;
        let thrown = self.value(value)?;
        let thrown = self.coerce(line, error_ty, thrown)?;
        match self.handlers.last().copied() {
            Some(Handler::Block { err, target }) => {
                let optional = self.locals[err.index()];
                let held = self.coerce(line, optional, thrown)?;
                out.push(TStmt::Assign {
                    local: err,
                    value: held,
                });
                let frames = self.targets[target].frames;
                self.run_defers(frames, out)?;
                out.push(TStmt::Break(self.targets.len() - 1 - target));
                Ok(())
            }
            Some(Handler::Force) => {
                out.push(TStmt::Fatal(
                    "Fatal error: 'try!' expression unexpectedly raised an error\n".to_string(),
                ));
                Ok(())
            }
            Some(Handler::TopLevel) => {
                out.push(TStmt::Fatal(
                    "Fatal error: Error raised at top level\n".to_string(),
                ));
                Ok(())
            }
            Some(Handler::Function) if self.thrown.is_some() => {
                let filler = TExpr::Zero(self.sigs.result_payload(self.ret).unwrap_or(Ty::Bool));
                let failure =
                    self.make_case(line, self.ret, "failure", vec![filler, thrown], out)?;
                self.return_after_defers(line, Some(failure), out)
            }
            _ => Err(CheckError::at(
                line,
                "'throw' is only allowed in a function that throws",
            )),
        }
    }

    fn do_stmt(
        &mut self,
        line: u32,
        body: &[Stmt],
        catches: &[Catch],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let index = self.targets.len();
        self.targets.push(Target {
            label: None,
            kind: TargetKind::Do,
            frames: self.defers.len(),
        });
        if catches.is_empty() {
            let inner = self.block(body);
            self.targets.pop();
            out.push(TStmt::Block(inner?));
            return Ok(());
        }
        let error_ty = self.sigs.existential(ERROR, line)?;
        let optional = self.sigs.optional_of(error_ty)?;
        let name = self.fresh_name("$err");
        let err = match self.declare(line, &name, optional, true) {
            Ok(err) => err,
            Err(error) => {
                self.targets.pop();
                return Err(error);
            }
        };
        out.push(TStmt::Let {
            local: err,
            init: self.none_of(optional),
        });
        self.handlers.push(Handler::Block { err, target: index });
        let inner = self.block(body);
        self.handlers.pop();
        self.targets.pop();
        out.push(TStmt::Block(inner?));
        let held = self.fresh_name("$caught");
        let chain = self.catch_chain(line, &held, catches)?;
        let dispatch = Stmt::new(
            line,
            StmtKind::IfLet {
                name: held,
                mutable: false,
                value: Expr::new(line, ExprKind::Ident(name)),
                then_body: chain,
                else_body: None,
            },
        );
        self.lower_stmt(&dispatch, out)
    }

    fn catch_chain(&mut self, line: u32, held: &str, catches: &[Catch]) -> CResult<Vec<Stmt>> {
        let ident = |name: &str| Expr::new(line, ExprKind::Ident(name.to_string()));
        let bind = |name: &str, value: Expr| {
            Stmt::new(
                line,
                StmtKind::Let {
                    name: name.to_string(),
                    mutable: false,
                    ty: None,
                    init: Some(value),
                },
            )
        };
        let Some((first, rest)) = catches.split_first() else {
            return Ok(vec![Stmt::new(line, StmtKind::Throw(ident(held)))]);
        };
        let cast = |ty: &TypeRef, checked: bool| {
            Expr::new(
                line,
                ExprKind::Cast {
                    expr: Box::new(ident(held)),
                    ty: ty.clone(),
                    forced: false,
                    checked,
                },
            )
        };
        let mut body = first.body().to_vec();
        let guard = |mut conditions: Vec<Condition>| {
            conditions.extend(first.guard().cloned().map(Condition::Expr));
            conditions
        };
        let kind = match first.kind() {
            CatchKind::All(_) if first.guard().is_some() => {
                return Err(CheckError::at(
                    line,
                    "a 'where' clause on a catch without a pattern is not supported yet",
                ));
            }
            CatchKind::All(name) => {
                body.insert(0, bind(name.as_deref().unwrap_or("error"), ident(held)));
                return Ok(body);
            }
            CatchKind::Is(ty, None) if first.guard().is_some() => StmtKind::IfConds {
                conditions: guard(vec![Condition::Expr(cast(ty, false))]),
                then_body: body,
                else_body: Some(self.catch_chain(line, held, rest)?),
            },
            CatchKind::Is(ty, None) => StmtKind::If {
                cond: cast(ty, false),
                then_body: body,
                else_body: Some(self.catch_chain(line, held, rest)?),
            },
            CatchKind::Is(ty, Some(name)) if first.guard().is_some() => StmtKind::IfConds {
                conditions: guard(vec![Condition::Let {
                    name: name.clone(),
                    mutable: false,
                    value: cast(ty, true),
                }]),
                then_body: body,
                else_body: Some(self.catch_chain(line, held, rest)?),
            },
            CatchKind::Is(ty, Some(name)) => {
                let cast_name = self.fresh_name("$cast");
                body.insert(0, bind(name, ident(&cast_name)));
                StmtKind::IfLet {
                    name: cast_name,
                    mutable: false,
                    value: cast(ty, true),
                    then_body: body,
                    else_body: Some(self.catch_chain(line, held, rest)?),
                }
            }
            CatchKind::Case(pattern) => {
                let Some(type_name) = pattern.type_name() else {
                    return Err(CheckError::at(
                        line,
                        "a catch pattern needs the name of the error type: write 'catch Type.case'",
                    ));
                };
                let cast_name = self.fresh_name("$cast");
                StmtKind::IfConds {
                    conditions: guard(vec![
                        Condition::Let {
                            name: cast_name.clone(),
                            mutable: false,
                            value: cast(&TypeRef::from(type_name), true),
                        },
                        Condition::Case {
                            label: CaseLabel::Patterns(vec![pattern.clone()]),
                            subject: ident(&cast_name),
                        },
                    ]),
                    then_body: body,
                    else_body: Some(self.catch_chain(line, held, rest)?),
                }
            }
        };
        Ok(vec![Stmt::new(line, kind)])
    }

    fn try_optional(&mut self, line: u32, inner: &Expr, expected: Option<Ty>) -> CResult<TExpr> {
        let error_ty = self.sigs.existential(ERROR, line)?;
        let error_optional = self.sigs.optional_of(error_ty)?;
        let name = self.fresh_name("$err");
        let err = self.declare(line, &name, error_optional, true)?;
        let outer = std::mem::take(&mut self.prelude);
        let index = self.targets.len();
        self.targets.push(Target {
            label: None,
            kind: TargetKind::Do,
            frames: self.defers.len(),
        });
        self.handlers.push(Handler::Block { err, target: index });
        self.try_depth += 1;
        self.expected = expected.and_then(|ty| self.sigs.unwrapped(ty));
        let value = self.expr(inner);
        self.try_depth -= 1;
        self.handlers.pop();
        self.targets.pop();
        let mut body = std::mem::replace(&mut self.prelude, outer);
        let value = value?;
        if value.ty() == Ty::Void {
            return Err(CheckError::at(
                line,
                "'try?' needs an expression that has a value",
            ));
        }
        let result_ty = if self.sigs.unwrapped(value.ty()).is_some() {
            value.ty()
        } else {
            self.sigs.optional_of(value.ty())?
        };
        let result_name = self.fresh_name("$try");
        let result = self.declare(line, &result_name, result_ty, true)?;
        self.prelude.push(TStmt::Let {
            local: err,
            init: self.none_of(error_optional),
        });
        self.prelude.push(TStmt::Let {
            local: result,
            init: self.none_of(result_ty),
        });
        let wrapped = self.coerce(line, result_ty, value)?;
        body.push(TStmt::Assign {
            local: result,
            value: wrapped,
        });
        self.prelude.push(TStmt::Block(body));
        Ok(TExpr::Local(result, result_ty))
    }

    fn unwrap_thrown(&mut self, line: u32, call: TExpr) -> CResult<TExpr> {
        let ty = call.ty();
        if !self.sigs.is_result(ty) {
            return Ok(call);
        }
        if self.try_depth == 0 {
            return Err(CheckError::at(
                line,
                "this call can throw: mark it with 'try'",
            ));
        }
        let (held, value, error) = (
            self.fresh_name("$t"),
            self.fresh_name("$v"),
            self.fresh_name("$e"),
        );
        let local = self.declare(line, &held, ty, false)?;
        let ident = |name: &str| Expr::new(line, ExprKind::Ident(name.to_string()));
        let case = |name: &str, bound: &str| {
            let bindings = if name == "failure" {
                vec![None, Some(bound.to_string())]
            } else {
                vec![Some(bound.to_string())]
            };
            CaseLabel::Patterns(vec![Pattern::new(None, name.to_string(), Some(bindings))])
        };
        let failure = Stmt::new(
            line,
            StmtKind::IfCase {
                label: case("failure", &error),
                subject: ident(&held),
                then_body: vec![Stmt::new(line, StmtKind::Throw(ident(&error)))],
                else_body: None,
            },
        );
        let success = Stmt::new(
            line,
            StmtKind::GuardConds {
                conditions: vec![Condition::Case {
                    label: case("success", &value),
                    subject: ident(&held),
                }],
                else_body: vec![Stmt::new(
                    line,
                    StmtKind::Expr(Expr::new(
                        line,
                        ExprKind::Call {
                            callee: FATAL_ERROR.to_string(),
                            args: Vec::new(),
                        },
                    )),
                )],
            },
        );
        let mut hoisted = vec![TStmt::Let { local, init: call }];
        self.lower_stmt(&failure, &mut hoisted)?;
        self.lower_stmt(&success, &mut hoisted)?;
        self.prelude.extend(hoisted);
        self.value(&ident(&value))
    }

    fn lower_stmt_inner(&mut self, stmt: &Stmt, out: &mut Vec<TStmt>) -> CResult<()> {
        match stmt.kind() {
            StmtKind::Throw(value) => self.throw_stmt(stmt.line(), value, out),
            StmtKind::Return(value) if self.thrown.is_some() => {
                self.throwing_return(stmt.line(), value.as_ref(), out)
            }
            StmtKind::Do { body, catches } => self.do_stmt(stmt.line(), body, catches, out),
            StmtKind::Defer(body) => {
                if let Some(frame) = self.defers.last_mut() {
                    frame.push(body.clone());
                }
                Ok(())
            }
            StmtKind::Return(_) if self.thrown.is_none() && self.has_defers() => {
                match self.stmt(stmt)? {
                    TStmt::Return(value) => self.return_after_defers(stmt.line(), value, out),
                    _ => Err(CheckError::at(
                        stmt.line(),
                        "'defer' is not supported with this kind of 'return' yet",
                    )),
                }
            }
            StmtKind::IfConds {
                conditions,
                then_body,
                else_body,
            } => {
                let lowered =
                    self.if_conditions(stmt.line(), conditions, then_body, else_body.as_deref())?;
                out.push(TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: lowered,
                    else_body: Vec::new(),
                });
                Ok(())
            }
            StmtKind::WhileConds { conditions, body } => {
                out.push(self.while_conditions(stmt.line(), conditions, body)?);
                Ok(())
            }
            StmtKind::GuardConds {
                conditions,
                else_body,
            } => self.guard_conditions(stmt.line(), conditions, else_body, out),
            StmtKind::IfCase {
                label,
                subject,
                then_body,
                else_body,
            } => {
                let cases = vec![
                    SwitchCase::new(stmt.line(), label.clone(), then_body.clone()),
                    SwitchCase::new(
                        stmt.line(),
                        CaseLabel::Default,
                        else_body.clone().unwrap_or_default(),
                    ),
                ];
                let mut lowered = Vec::new();
                self.switch_stmt(stmt.line(), subject, &cases, &mut lowered)?;
                out.push(TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: lowered,
                    else_body: Vec::new(),
                });
                Ok(())
            }
            StmtKind::LetTuple {
                names,
                mutable,
                init,
            } => self.let_tuple(stmt.line(), names, *mutable, init, out),
            StmtKind::Assign { target, op, value }
                if matches!(target.kind(), ExprKind::Tuple(..)) =>
            {
                self.assign_tuple(stmt.line(), target, *op, value, out)
            }
            StmtKind::Assign {
                target,
                op: Some(op),
                value,
            } if self.has_compound_operator(target, *op) => {
                let symbol = format!("{}=", op.symbol());
                let call = Expr::new(
                    stmt.line(),
                    ExprKind::Call {
                        callee: operator_call_name(&symbol),
                        args: vec![
                            Arg::new(None, target.clone()),
                            Arg::new(None, value.clone()),
                        ],
                    },
                );
                self.lower_stmt(&Stmt::new(stmt.line(), StmtKind::Expr(call)), out)
            }
            StmtKind::Switch { subject, cases } => {
                let mut lowered = Vec::new();
                self.in_target(TargetKind::Switch, |cx| {
                    cx.switch_stmt(stmt.line(), subject, cases, &mut lowered)
                })?;
                out.push(TStmt::Block(lowered));
                Ok(())
            }
            StmtKind::Labeled { label, stmt: inner } => {
                if self
                    .targets
                    .iter()
                    .any(|t| t.label.as_deref() == Some(label))
                {
                    return Err(CheckError::at(
                        stmt.line(),
                        format!("the label '{label}' is already used by an enclosing statement"),
                    ));
                }
                self.pending_label = Some(label.clone());
                let result = self.lower_stmt(inner, out);
                self.pending_label = None;
                result
            }
            StmtKind::Break(label) => {
                let depth = self.jump_depth(stmt.line(), "break", label.as_deref())?;
                self.run_defers(self.targets[self.targets.len() - 1 - depth].frames, out)?;
                out.push(TStmt::Break(depth));
                Ok(())
            }
            StmtKind::Continue(label) => {
                let depth = self.jump_depth(stmt.line(), "continue", label.as_deref())?;
                self.run_defers(self.targets[self.targets.len() - 1 - depth].frames, out)?;
                out.push(TStmt::Continue(depth));
                Ok(())
            }
            StmtKind::WhileLet {
                name,
                mutable,
                value,
                body,
            } => self.while_let(stmt.line(), name, *mutable, value, body, out),
            StmtKind::Guard { cond, else_body } => {
                self.require_exit(stmt.line(), else_body)?;
                let cond = self.condition(cond)?;
                let leave = self.block(else_body)?;
                out.push(TStmt::If {
                    cond: TExpr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(cond),
                    },
                    then_body: leave,
                    else_body: Vec::new(),
                });
                Ok(())
            }
            StmtKind::GuardLet {
                name,
                mutable,
                value,
                else_body,
            } => self.guard_let(stmt.line(), name, *mutable, value, else_body, out),
            StmtKind::Expr(expr) if matches!(expr.kind(), ExprKind::OptionalChain { .. }) => {
                let ExprKind::OptionalChain { subject, link } = expr.kind() else {
                    return Ok(());
                };
                if let ExprKind::MemberCall { name, args, .. } = link.kind()
                    && let Some(changed) = self.chain_update(
                        stmt.line(),
                        subject,
                        link,
                        ChainKind::Call { name, args },
                    )?
                {
                    out.push(changed);
                    return Ok(());
                }
                self.chain_statements(stmt.line(), subject, link, out)
            }
            StmtKind::Expr(expr) if self.is_self_init(expr) => {
                self.self_init(stmt.line(), expr, out)
            }
            StmtKind::Expr(expr) if self.is_super_init(expr) => {
                self.super_init(stmt.line(), expr, out)
            }
            StmtKind::Expr(_) => {
                self.cell_call.allowed = true;
                let checked = self.stmt(stmt);
                self.cell_call.allowed = false;
                let checked = checked?;
                let pending = self.cell_call.pending.take();
                out.extend(pending.as_ref().map(|(before, _)| before.clone()));
                out.push(checked);
                out.extend(pending.map(|(_, after)| after));
                Ok(())
            }
            _ => {
                out.push(self.stmt(stmt)?);
                Ok(())
            }
        }
    }

    fn if_let(
        &mut self,
        line: u32,
        name: &str,
        mutable: bool,
        value: &Expr,
        then_body: &[Stmt],
        else_body: Option<&[Stmt]>,
    ) -> CResult<TStmt> {
        let value = self.value(value)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'if let' needs an optional, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        let held = self.temp(optional);
        self.scopes.push(HashMap::new());
        let bound = self.declare(line, name, inner, mutable);
        let body = bound.and_then(|local| {
            let mut body = vec![TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 1,
                    ty: inner,
                },
            }];
            body.extend(self.block(then_body)?);
            Ok(body)
        });
        self.scopes.pop();
        let body = body?;
        let otherwise = match else_body {
            Some(stmts) => self.block(stmts)?,
            None => Vec::new(),
        };
        let test = TStmt::If {
            cond: TExpr::Binary {
                op: BinOp::Ne,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 0,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
            },
            then_body: body,
            else_body: otherwise,
        };
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: value,
                },
                test,
            ],
            else_body: Vec::new(),
        })
    }

    fn require_exit(&self, line: u32, else_body: &[Stmt]) -> CResult<()> {
        if always_exits(else_body) {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                "the 'else' body of a 'guard' must leave the scope: end every path with 'return', 'break' or 'continue'",
            ))
        }
    }

    fn guard_let(
        &mut self,
        line: u32,
        name: &str,
        mutable: bool,
        value: &Expr,
        else_body: &[Stmt],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        self.require_exit(line, else_body)?;
        let value = self.value(value)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'guard let' needs an optional, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        let held = self.temp(optional);
        let leave = self.block(else_body)?;
        out.push(TStmt::Let {
            local: held,
            init: value,
        });
        out.push(TStmt::If {
            cond: TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 0,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
            },
            then_body: leave,
            else_body: Vec::new(),
        });
        let local = self.declare(line, name, inner, mutable)?;
        out.push(TStmt::Let {
            local,
            init: TExpr::Field {
                base: Box::new(TExpr::Local(held, optional)),
                index: 1,
                ty: inner,
            },
        });
        Ok(())
    }

    fn while_let(
        &mut self,
        line: u32,
        name: &str,
        mutable: bool,
        value: &Expr,
        body: &[Stmt],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let value = self.value(value)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'while let' needs an optional, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        let running = self.temp(Ty::Bool);
        let held = self.temp(optional);
        self.scopes.push(HashMap::new());
        let bound = self.declare(line, name, inner, mutable);
        let checked = bound.and_then(|local| {
            let mut checked = vec![TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 1,
                    ty: inner,
                },
            }];
            checked.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
            Ok(checked)
        });
        self.scopes.pop();
        let checked = checked?;
        let test = TStmt::If {
            cond: TExpr::Binary {
                op: BinOp::Ne,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 0,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
            },
            then_body: checked,
            else_body: vec![TStmt::Assign {
                local: running,
                value: TExpr::Bool(false),
            }],
        };
        out.push(TStmt::Let {
            local: running,
            init: TExpr::Bool(true),
        });
        out.push(TStmt::While {
            cond: TExpr::Local(running, Ty::Bool),
            body: vec![TStmt::If {
                cond: TExpr::Bool(true),
                then_body: vec![
                    TStmt::Let {
                        local: held,
                        init: value,
                    },
                    test,
                ],
                else_body: Vec::new(),
            }],
        });
        Ok(())
    }

    fn chain_statements(
        &mut self,
        line: u32,
        subject: &Expr,
        link: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let (held, value, payload) = self.optional_chain(line, subject)?;
        let optional = value.ty();
        self.chain_values.push(payload);
        let mut body = Vec::new();
        let checked = match link.kind() {
            ExprKind::OptionalChain {
                subject: next,
                link: rest,
            } => self.chain_statements(line, next, rest, &mut body),
            _ => self.expr(link).map(|call| body.push(TStmt::Eval(call))),
        };
        self.chain_values.pop();
        checked?;
        out.push(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: value,
                },
                TStmt::If {
                    cond: TExpr::Binary {
                        op: BinOp::Ne,
                        lhs: Box::new(TExpr::Field {
                            base: Box::new(TExpr::Local(held, optional)),
                            index: 0,
                            ty: Ty::Int,
                        }),
                        rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
                    },
                    then_body: body,
                    else_body: Vec::new(),
                },
            ],
            else_body: Vec::new(),
        });
        Ok(())
    }

    fn switch_stmt(
        &mut self,
        line: u32,
        subject: &Expr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let subject_value = self.value(subject)?;
        let subject_ty = subject_value.ty();
        if cases
            .iter()
            .any(|case| matches!(case.label(), CaseLabel::Types(_)))
        {
            return self.type_switch(line, subject_value, cases, out);
        }
        if matches!(subject_ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char) {
            return self.value_switch(line, subject_value, cases, out);
        }
        if self.sigs.tuple_elements(subject_ty).is_some() {
            return self.tuple_switch(line, subject_value, cases, out);
        }
        let sigs = self.sigs;
        let Some(sig) = sigs.enum_of(subject_ty) else {
            return Err(CheckError::at(
                line,
                format!(
                    "switch is supported only on enums, Int, Bool and String, not {}",
                    sigs.type_name(subject_ty)
                ),
            ));
        };
        if cases.is_empty() {
            return Err(CheckError::at(line, "a switch needs at least one case"));
        }
        let temporary = LocalId::new(self.locals.len());
        self.locals.push(subject_ty);
        out.push(TStmt::Let {
            local: temporary,
            init: subject_value,
        });

        let flag = cases
            .iter()
            .any(|case| case.guard().is_some())
            .then(|| self.temp(Ty::Bool));
        if let Some(flag) = flag {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let mut covered = vec![false; sig.cases().len()];
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        for (position, case) in cases.iter().enumerate() {
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Values(_) | CaseLabel::Tuples(_) | CaseLabel::Types(_) => {
                    return Err(CheckError::at(
                        case.line(),
                        format!("a case of '{}' cannot be a value", sig.base_name()),
                    ));
                }
                CaseLabel::Patterns(patterns) => {
                    self.scopes.push(HashMap::new());
                    let mut scratch = covered.clone();
                    let target = if case.guard().is_some() {
                        &mut scratch
                    } else {
                        &mut covered
                    };
                    let outcome =
                        self.case_patterns(case, patterns, (&sig, temporary, subject_ty), target);
                    let checked = outcome.and_then(|tests| {
                        let guard = case.guard().map(|g| self.condition(g)).transpose()?;
                        self.block(case.body()).map(|body| (tests, guard, body))
                    });
                    self.scopes.pop();
                    let (tests, guard, body) = checked?;
                    if tests.is_empty() {
                        return Err(CheckError::at(case.line(), "a case needs a pattern"));
                    }
                    if let (Some(guard), Some(flag)) = (guard, flag) {
                        for pattern in &patterns[..patterns.len() - 1] {
                            if let Some(index) = sig.case_index(pattern.case()) {
                                covered[index] = true;
                            }
                        }
                        let last = tests.len() - 1;
                        for (position, (test, mut prelude)) in tests.into_iter().enumerate() {
                            if position == last {
                                prelude.push(guarded(guard.clone(), flag, body.clone()));
                            } else {
                                prelude.extend(body.iter().cloned());
                            }
                            branches.push((test, prelude));
                        }
                    } else if tests.iter().all(|(_, prelude)| prelude.is_empty()) {
                        let mut combined: Option<TExpr> = None;
                        for (test, _) in tests {
                            combined = Some(match combined.take() {
                                None => test,
                                Some(previous) => TExpr::Binary {
                                    op: BinOp::Or,
                                    lhs: Box::new(previous),
                                    rhs: Box::new(test),
                                },
                            });
                        }
                        if let Some(condition) = combined {
                            branches.push((condition, body));
                        }
                    } else {
                        for (test, mut prelude) in tests {
                            prelude.extend(body.iter().cloned());
                            branches.push((test, prelude));
                        }
                    }
                }
            }
        }

        let missing = covered.iter().position(|c| !c);
        if let (None, Some(missing)) = (&default_body, missing) {
            return Err(CheckError::at(
                line,
                format!(
                    "switch must be exhaustive: missing case '{}'",
                    sig.cases()[missing].name()
                ),
            ));
        }
        out.extend(match flag {
            Some(flag) => flag_branches(branches, default_body, flag),
            None => chain_branches(branches, default_body),
        });
        Ok(())
    }

    fn value_switch(
        &mut self,
        line: u32,
        subject: TExpr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ty = subject.ty();
        if cases.is_empty() {
            return Err(CheckError::at(line, "a switch needs at least one case"));
        }
        let temporary = self.temp(ty);
        out.push(TStmt::Let {
            local: temporary,
            init: subject,
        });
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        let mut bools = [false, false];
        for (position, case) in cases.iter().enumerate() {
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Patterns(_) | CaseLabel::Tuples(_) | CaseLabel::Types(_) => {
                    return Err(CheckError::at(
                        case.line(),
                        format!("an enum case cannot match a {}", self.name_of(ty)),
                    ));
                }
                CaseLabel::Values(values) => {
                    let mut condition: Option<TExpr> = None;
                    let guard = case.guard().map(|g| self.condition(g)).transpose()?;
                    for (index, value) in values.iter().enumerate() {
                        let last = index + 1 == values.len();
                        let mut scratch = [false, false];
                        let target = if last && guard.is_some() {
                            &mut scratch
                        } else {
                            &mut bools
                        };
                        let mut test =
                            self.value_test(case.line(), temporary, ty, value, target)?;
                        if let (true, Some(guard)) = (last, &guard) {
                            test = compare(BinOp::And, test, guard.clone());
                        }
                        condition = Some(match condition {
                            None => test,
                            Some(before) => TExpr::Binary {
                                op: BinOp::Or,
                                lhs: Box::new(before),
                                rhs: Box::new(test),
                            },
                        });
                    }
                    let Some(condition) = condition else {
                        return Err(CheckError::at(case.line(), "a case needs a pattern"));
                    };
                    branches.push((condition, self.block(case.body())?));
                }
            }
        }
        if default_body.is_none() {
            if ty == Ty::Bool {
                if !(bools[0] && bools[1]) {
                    let missing = if bools[0] { "true" } else { "false" };
                    return Err(CheckError::at(
                        line,
                        format!("switch must be exhaustive: missing case '{missing}'"),
                    ));
                }
            } else {
                return Err(CheckError::at(
                    line,
                    format!(
                        "switch must be exhaustive: a switch over {} needs a 'default' case",
                        self.name_of(ty)
                    ),
                ));
            }
        }
        out.extend(chain_branches(branches, default_body));
        Ok(())
    }

    fn literal_pattern(&mut self, line: u32, expr: &Expr, expected: Ty) -> CResult<TExpr> {
        self.expected = Some(expected);
        let value = self.value(expr)?;
        let literal = match &value {
            TExpr::Int(_) | TExpr::Bool(_) | TExpr::Str(_) | TExpr::Char(_) => true,
            TExpr::Unary {
                op: UnaryOp::Neg,
                expr,
            } => matches!(**expr, TExpr::Int(_)),
            _ => false,
        };
        if literal {
            Ok(value)
        } else {
            Err(CheckError::at(line, "a case value must be a literal"))
        }
    }

    fn tuple_switch(
        &mut self,
        line: u32,
        subject: TExpr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        if cases.is_empty() {
            return Err(CheckError::at(line, "a switch needs at least one case"));
        }
        let nodes = self.explode_tuple(subject, out);
        let flag = cases
            .iter()
            .any(|case| {
                case.guard().is_some()
                    && matches!(case.label(), CaseLabel::Tuples(alternatives) if alternatives.len() == 1)
            })
            .then(|| self.temp(Ty::Bool));
        if let Some(flag) = flag {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        for (position, case) in cases.iter().enumerate() {
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Tuples(alternatives) => {
                    self.scopes.push(HashMap::new());
                    let checked = self.tuple_case(case, alternatives, &nodes, flag);
                    self.scopes.pop();
                    branches.push(checked?);
                }
                _ => {
                    return Err(CheckError::at(
                        case.line(),
                        "a case of a tuple needs a tuple pattern such as '(1, _)' or '(let a, b)'",
                    ));
                }
            }
        }
        if default_body.is_none() {
            let unguarded = cases.last().is_some_and(|case| case.guard().is_none());
            match branches.pop() {
                Some((TExpr::Bool(true), body)) if unguarded => default_body = Some(body),
                _ => {
                    return Err(CheckError::at(
                        line,
                        "a switch on a tuple needs a 'default' or a last case that matches every tuple",
                    ));
                }
            }
        }
        out.extend(match flag {
            Some(flag) => flag_branches(branches, default_body, flag),
            None => chain_branches(branches, default_body),
        });
        Ok(())
    }

    fn explode_tuple(&mut self, subject: TExpr, out: &mut Vec<TStmt>) -> Vec<PartNode> {
        let ty = subject.ty();
        let held = self.temp(ty);
        out.push(TStmt::Let {
            local: held,
            init: subject,
        });
        self.explode_local(held, ty, out)
    }

    fn explode_local(&mut self, held: LocalId, ty: Ty, out: &mut Vec<TStmt>) -> Vec<PartNode> {
        let elements = self.sigs.tuple_elements(ty).unwrap_or_default();
        let mut nodes = Vec::with_capacity(elements.len());
        for (index, element) in elements.iter().enumerate() {
            let local = self.temp(*element);
            out.push(TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(held, ty)),
                    index,
                    ty: *element,
                },
            });
            let children = if self.sigs.tuple_elements(*element).is_some() {
                self.explode_local(local, *element, out)
            } else {
                Vec::new()
            };
            nodes.push(PartNode {
                local,
                ty: *element,
                children,
            });
        }
        nodes
    }

    fn tuple_case(
        &mut self,
        case: &SwitchCase,
        alternatives: &[Vec<TuplePart>],
        nodes: &[PartNode],
        flag: Option<LocalId>,
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let line = case.line();
        let (condition, mut body) = self.tuple_bindings(line, alternatives, nodes)?;
        let Some(guard) = case.guard() else {
            body.extend(self.block(case.body())?);
            return Ok((condition, body));
        };
        if let (1, Some(flag)) = (alternatives.len(), flag) {
            let guard = self.condition(guard)?;
            let inner = self.block(case.body())?;
            body.push(guarded(guard, flag, inner));
            return Ok((condition, body));
        }
        let split = alternatives.len() - 1;
        let (head, _) = self.tuple_bindings(line, &alternatives[..split], nodes)?;
        let (last, _) = self.tuple_bindings(line, &alternatives[split..], nodes)?;
        let guard = self.condition(guard)?;
        body.extend(self.block(case.body())?);
        let condition = compare(BinOp::Or, head, compare(BinOp::And, last, guard));
        Ok((condition, body))
    }

    fn tuple_bindings(
        &mut self,
        line: u32,
        alternatives: &[Vec<TuplePart>],
        nodes: &[PartNode],
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let mut combined: Option<TExpr> = None;
        let mut body = Vec::new();
        for alternative in alternatives {
            let mut tests = Vec::new();
            self.match_parts(
                line,
                alternative,
                nodes,
                alternatives.len() == 1,
                (&mut tests, &mut body),
            )?;
            let test = tests
                .into_iter()
                .reduce(|before, test| compare(BinOp::And, before, test))
                .unwrap_or(TExpr::Bool(true));
            combined = Some(match combined {
                None => test,
                Some(before) => compare(BinOp::Or, before, test),
            });
        }
        Ok((combined.unwrap_or(TExpr::Bool(true)), body))
    }

    fn match_parts(
        &mut self,
        line: u32,
        parts: &[TuplePart],
        nodes: &[PartNode],
        may_bind: bool,
        found: (&mut Vec<TExpr>, &mut Vec<TStmt>),
    ) -> CResult<()> {
        let (tests, body) = found;
        if parts.len() != nodes.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "this pattern has {} element(s), but the tuple has {}",
                    parts.len(),
                    nodes.len()
                ),
            ));
        }
        let no_names = "a case with several tuple patterns cannot bind names";
        for (part, node) in parts.iter().zip(nodes) {
            match part {
                TuplePart::Wild => {}
                TuplePart::Bind(name) => {
                    if !may_bind {
                        return Err(CheckError::at(line, no_names));
                    }
                    let local = self.declare(line, name, node.ty, false)?;
                    body.push(TStmt::Let {
                        local,
                        init: TExpr::Local(node.local, node.ty),
                    });
                }
                TuplePart::Value(expr) => {
                    let mut bools = [false, false];
                    tests.push(self.value_test(line, node.local, node.ty, expr, &mut bools)?);
                }
                TuplePart::Tuple(inner) => {
                    if node.children.is_empty() {
                        return Err(CheckError::at(
                            line,
                            format!("a tuple pattern cannot match a {}", self.name_of(node.ty)),
                        ));
                    }
                    self.match_parts(line, inner, &node.children, may_bind, (tests, body))?;
                }
                TuplePart::Enum(pattern) => {
                    let Some(sig) = self.sigs.enum_of(node.ty) else {
                        return Err(CheckError::at(
                            line,
                            format!("an enum pattern cannot match a {}", self.name_of(node.ty)),
                        ));
                    };
                    let probe = SwitchCase::new(line, CaseLabel::Patterns(Vec::new()), Vec::new());
                    let mut covered = vec![false; sig.cases().len()];
                    let mut checked = self.case_patterns(
                        &probe,
                        std::slice::from_ref(pattern),
                        (&sig, node.local, node.ty),
                        &mut covered,
                    )?;
                    let (test, prelude) = checked.remove(0);
                    if !prelude.is_empty() && !may_bind {
                        return Err(CheckError::at(line, no_names));
                    }
                    tests.push(test);
                    body.extend(prelude);
                }
            }
        }
        Ok(())
    }

    fn type_condition(
        &mut self,
        line: u32,
        alternatives: &[TypeCase],
        subject: TExpr,
        out: &mut Vec<TStmt>,
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let ty = subject.ty();
        let name = self.fresh_name("$subject");
        let held = self.declare(line, &name, ty, false)?;
        out.push(TStmt::Let {
            local: held,
            init: subject,
        });
        let base = Expr::new(line, ExprKind::Ident(name));
        if let [only] = alternatives
            && let Some((bound, mutable)) = only.binding()
        {
            let cast = self.cast(line, &base, only.ty(), false, true)?;
            let optional = cast.ty();
            let payload = self.sigs.unwrapped(optional).ok_or_else(|| {
                CheckError::at(line, "internal error: a cast does not give an optional")
            })?;
            let found = self.temp(optional);
            out.push(TStmt::Let {
                local: found,
                init: cast,
            });
            let test = compare(
                BinOp::Ne,
                TExpr::Field {
                    base: Box::new(TExpr::Local(found, optional)),
                    index: 0,
                    ty: Ty::Int,
                },
                TExpr::Int(NONE_CASE as i64),
            );
            let local = self.declare(line, bound, payload, mutable)?;
            let binds = vec![TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(found, optional)),
                    index: 1,
                    ty: payload,
                },
            }];
            return Ok((test, binds));
        }
        let mut combined: Option<TExpr> = None;
        for alternative in alternatives {
            if alternative.binding().is_some() {
                return Err(CheckError::at(
                    line,
                    "a pattern that binds a name must be the only pattern",
                ));
            }
            let test = self.cast(line, &base, alternative.ty(), false, false)?;
            combined = Some(match combined {
                None => test,
                Some(before) => compare(BinOp::Or, before, test),
            });
        }
        Ok((combined.unwrap_or(TExpr::Bool(false)), Vec::new()))
    }

    fn type_switch(
        &mut self,
        line: u32,
        subject: TExpr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ty = subject.ty();
        let temporary = self.temp(ty);
        out.push(TStmt::Let {
            local: temporary,
            init: subject,
        });
        let flag = cases
            .iter()
            .any(|case| case.guard().is_some())
            .then(|| self.temp(Ty::Bool));
        if let Some(flag) = flag {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        let mut last_total = false;
        for (position, case) in cases.iter().enumerate() {
            last_total = false;
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Types(alternatives) => {
                    self.scopes.push(HashMap::new());
                    let checked = self
                        .type_condition(case.line(), alternatives, TExpr::Local(temporary, ty), out)
                        .and_then(|(test, binds)| {
                            let guard = case.guard().map(|g| self.condition(g)).transpose()?;
                            let body = self.block(case.body())?;
                            Ok((test, binds, guard, body))
                        });
                    self.scopes.pop();
                    let (test, mut binds, guard, body) = checked?;
                    last_total = guard.is_none()
                        && alternatives.iter().any(|alternative| {
                            self.sigs
                                .resolve_type(alternative.ty(), &self.scope, case.line())
                                .is_ok_and(|wanted| self.sigs.is_subclass(ty, wanted))
                        });
                    match (guard, flag) {
                        (Some(guard), Some(flag)) => binds.push(guarded(guard, flag, body)),
                        _ => binds.extend(body),
                    }
                    branches.push((test, binds));
                }
                CaseLabel::Patterns(_) | CaseLabel::Values(_) | CaseLabel::Tuples(_) => {
                    return Err(CheckError::at(
                        case.line(),
                        "a switch that tests types cannot also have value or enum cases",
                    ));
                }
            }
        }
        if default_body.is_none() {
            match branches.pop() {
                Some((_, body)) if last_total => default_body = Some(body),
                _ => {
                    return Err(CheckError::at(
                        line,
                        "a switch over types needs a default case, or a last case that matches every value",
                    ));
                }
            }
        }
        out.extend(match flag {
            Some(flag) => flag_branches(branches, default_body, flag),
            None => chain_branches(branches, default_body),
        });
        Ok(())
    }

    fn case_condition(
        &mut self,
        line: u32,
        label: &CaseLabel,
        subject: TExpr,
        out: &mut Vec<TStmt>,
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let ty = subject.ty();
        match label {
            CaseLabel::Types(alternatives) => self.type_condition(line, alternatives, subject, out),
            CaseLabel::Patterns(patterns) => {
                let Some(sig) = self.sigs.enum_of(ty) else {
                    return Err(CheckError::at(
                        line,
                        format!("an enum pattern cannot match a {}", self.name_of(ty)),
                    ));
                };
                let held = self.temp(ty);
                out.push(TStmt::Let {
                    local: held,
                    init: subject,
                });
                let mut covered = vec![false; sig.cases().len()];
                let probe = SwitchCase::new(line, label.clone(), Vec::new());
                let tests = self.case_patterns(&probe, patterns, (&sig, held, ty), &mut covered)?;
                if tests.is_empty() {
                    return Err(CheckError::at(line, "a case needs a pattern"));
                }
                if tests.iter().all(|(_, prelude)| prelude.is_empty()) {
                    let mut combined: Option<TExpr> = None;
                    for (test, _) in tests {
                        combined = Some(match combined {
                            None => test,
                            Some(before) => compare(BinOp::Or, before, test),
                        });
                    }
                    return Ok((combined.unwrap_or(TExpr::Bool(false)), Vec::new()));
                }
                let mut tests = tests;
                if tests.len() != 1 {
                    return Err(CheckError::at(
                        line,
                        "a pattern that binds names must be the only pattern",
                    ));
                }
                let (test, prelude) = tests.remove(0);
                Ok((test, prelude))
            }
            CaseLabel::Tuples(alternatives) => {
                if self.sigs.tuple_elements(ty).is_none() {
                    return Err(CheckError::at(
                        line,
                        format!("a tuple pattern cannot match a {}", self.name_of(ty)),
                    ));
                }
                let nodes = self.explode_tuple(subject, out);
                self.tuple_bindings(line, alternatives, &nodes)
            }
            CaseLabel::Values(values) => {
                if !matches!(ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char) {
                    return Err(CheckError::at(
                        line,
                        format!("a value pattern cannot match a {}", self.name_of(ty)),
                    ));
                }
                let held = self.temp(ty);
                out.push(TStmt::Let {
                    local: held,
                    init: subject,
                });
                let mut bools = [false, false];
                let mut combined: Option<TExpr> = None;
                for value in values {
                    let test = self.value_test(line, held, ty, value, &mut bools)?;
                    combined = Some(match combined {
                        None => test,
                        Some(before) => compare(BinOp::Or, before, test),
                    });
                }
                Ok((combined.unwrap_or(TExpr::Bool(false)), Vec::new()))
            }
            CaseLabel::Default => Err(CheckError::at(line, "'default' is not a pattern here")),
        }
    }

    fn conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        inner: &mut dyn FnMut(&mut Self) -> CResult<Vec<TStmt>>,
    ) -> CResult<Vec<TStmt>> {
        let Some((first, rest)) = conditions.split_first() else {
            return inner(self);
        };
        match first {
            Condition::Expr(expr) => {
                let test = self.condition(expr)?;
                let then_body = self.conditions(line, rest, inner)?;
                Ok(vec![TStmt::If {
                    cond: test,
                    then_body,
                    else_body: Vec::new(),
                }])
            }
            Condition::Let {
                name,
                mutable,
                value,
            } => {
                let value = self.value(value)?;
                let optional = value.ty();
                let payload = self.sigs.unwrapped(optional).ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!(
                            "'let' in a condition needs an optional, but found {}",
                            self.name_of(optional)
                        ),
                    )
                })?;
                let held = self.temp(optional);
                self.scopes.push(HashMap::new());
                let body = self
                    .declare(line, name, payload, *mutable)
                    .and_then(|local| {
                        let mut body = vec![TStmt::Let {
                            local,
                            init: TExpr::Field {
                                base: Box::new(TExpr::Local(held, optional)),
                                index: 1,
                                ty: payload,
                            },
                        }];
                        body.extend(self.conditions(line, rest, inner)?);
                        Ok(body)
                    });
                self.scopes.pop();
                let body = body?;
                Ok(vec![TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: vec![
                        TStmt::Let {
                            local: held,
                            init: value,
                        },
                        TStmt::If {
                            cond: compare(
                                BinOp::Ne,
                                TExpr::Field {
                                    base: Box::new(TExpr::Local(held, optional)),
                                    index: 0,
                                    ty: Ty::Int,
                                },
                                TExpr::Int(NONE_CASE as i64),
                            ),
                            then_body: body,
                            else_body: Vec::new(),
                        },
                    ],
                    else_body: Vec::new(),
                }])
            }
            Condition::Case { label, subject } => {
                let subject = self.value(subject)?;
                let mut prefix = Vec::new();
                self.scopes.push(HashMap::new());
                let body = self
                    .case_condition(line, label, subject, &mut prefix)
                    .and_then(|(test, binds)| {
                        let mut body = binds;
                        body.extend(self.conditions(line, rest, inner)?);
                        Ok((test, body))
                    });
                self.scopes.pop();
                let (test, body) = body?;
                prefix.push(TStmt::If {
                    cond: test,
                    then_body: body,
                    else_body: Vec::new(),
                });
                Ok(vec![TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: prefix,
                    else_body: Vec::new(),
                }])
            }
        }
    }

    fn if_conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        then_body: &[Stmt],
        else_body: Option<&[Stmt]>,
    ) -> CResult<Vec<TStmt>> {
        let matched = else_body.map(|_| self.temp(Ty::Bool));
        let mut out = Vec::new();
        if let Some(flag) = matched {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let chain = self.conditions(line, conditions, &mut |cx| {
            let mut body = Vec::new();
            if let Some(flag) = matched {
                body.push(TStmt::Assign {
                    local: flag,
                    value: TExpr::Bool(true),
                });
            }
            body.extend(cx.block(then_body)?);
            Ok(body)
        })?;
        out.extend(chain);
        if let (Some(flag), Some(stmts)) = (matched, else_body) {
            let otherwise = self.block(stmts)?;
            out.push(TStmt::If {
                cond: TExpr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(local(flag, Ty::Bool)),
                },
                then_body: otherwise,
                else_body: Vec::new(),
            });
        }
        Ok(out)
    }

    fn while_conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let matched = self.temp(Ty::Bool);
        let mut stmts = vec![TStmt::Let {
            local: matched,
            init: TExpr::Bool(false),
        }];
        let label = self.pending_label.take();
        self.targets.push(Target {
            label,
            kind: TargetKind::Loop,
            frames: self.defers.len(),
        });
        let chain = self.conditions(line, conditions, &mut |cx| {
            let mut inner = vec![TStmt::Assign {
                local: matched,
                value: TExpr::Bool(true),
            }];
            inner.extend(cx.block(body)?);
            Ok(inner)
        });
        self.targets.pop();
        stmts.extend(chain?);
        stmts.push(TStmt::If {
            cond: TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(local(matched, Ty::Bool)),
            },
            then_body: vec![TStmt::Break(0)],
            else_body: Vec::new(),
        });
        Ok(TStmt::While {
            cond: TExpr::Bool(true),
            body: stmts,
        })
    }

    fn guard_conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        else_body: &[Stmt],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        self.require_exit(line, else_body)?;
        for condition in conditions {
            match condition {
                Condition::Expr(expr) => {
                    let test = self.condition(expr)?;
                    let leave = self.block(else_body)?;
                    out.push(TStmt::If {
                        cond: TExpr::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(test),
                        },
                        then_body: leave,
                        else_body: Vec::new(),
                    });
                }
                Condition::Let {
                    name,
                    mutable,
                    value,
                } => self.guard_let(line, name, *mutable, value, else_body, out)?,
                Condition::Case { label, subject } => {
                    let subject = self.value(subject)?;
                    let leave = self.block(else_body)?;
                    let (test, binds) = self.case_condition(line, label, subject, out)?;
                    out.push(TStmt::If {
                        cond: TExpr::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(test),
                        },
                        then_body: leave,
                        else_body: Vec::new(),
                    });
                    out.extend(binds);
                }
            }
        }
        Ok(())
    }

    fn value_test(
        &mut self,
        line: u32,
        local: LocalId,
        ty: Ty,
        pattern: &Expr,
        bools: &mut [bool; 2],
    ) -> CResult<TExpr> {
        let subject = TExpr::Local(local, ty);
        if let ExprKind::Range { lo, hi, inclusive } = pattern.kind() {
            if !matches!(ty, Ty::Int | Ty::Char) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "a range pattern needs an Int or a Character, not {}",
                        self.name_of(ty)
                    ),
                ));
            }
            let lo = self.literal_pattern(line, lo, ty)?;
            let hi = self.literal_pattern(line, hi, ty)?;
            self.expect(line, ty, lo.ty())?;
            self.expect(line, ty, hi.ty())?;
            let upper = if *inclusive { BinOp::Le } else { BinOp::Lt };
            return Ok(TExpr::Binary {
                op: BinOp::And,
                lhs: Box::new(TExpr::Binary {
                    op: BinOp::Ge,
                    lhs: Box::new(subject.clone()),
                    rhs: Box::new(lo),
                }),
                rhs: Box::new(TExpr::Binary {
                    op: upper,
                    lhs: Box::new(subject),
                    rhs: Box::new(hi),
                }),
            });
        }
        let value = self.literal_pattern(line, pattern, ty)?;
        self.expect(line, ty, value.ty())?;
        if let TExpr::Bool(b) = value {
            bools[usize::from(b)] = true;
        }
        Ok(TExpr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(subject),
            rhs: Box::new(value),
        })
    }

    fn case_patterns(
        &mut self,
        case: &SwitchCase,
        patterns: &[Pattern],
        subject: (&EnumSig, LocalId, Ty),
        covered: &mut [bool],
    ) -> CResult<Vec<(TExpr, Vec<TStmt>)>> {
        let (sig, temporary, subject_ty) = subject;
        let mut tests: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        let mut first_names: Option<Vec<String>> = None;
        for pattern in patterns {
            let mut prelude = Vec::new();
            if pattern.type_name().is_some_and(|n| n != sig.base_name()) {
                return Err(CheckError::at(
                    case.line(),
                    format!("expected a case of '{}'", sig.base_name()),
                ));
            }
            let index = sig.case_index(pattern.case()).ok_or_else(|| {
                CheckError::at(
                    case.line(),
                    format!("'{}' has no case '{}'", sig.name(), pattern.case()),
                )
            })?;
            covered[index] = true;
            if pattern.bindings().is_some() {
                self.bind_payload(
                    case.line(),
                    sig,
                    index,
                    (temporary, subject_ty),
                    pattern,
                    &mut prelude,
                )?;
            }
            let mut names: Vec<String> = pattern
                .bindings()
                .unwrap_or_default()
                .iter()
                .flatten()
                .cloned()
                .collect();
            names.sort();
            match &first_names {
                None => first_names = Some(names),
                Some(expected) if *expected != names => {
                    return Err(CheckError::at(
                        case.line(),
                        "the patterns of a case must bind the same names",
                    ));
                }
                Some(_) => {}
            }
            let tag = if sig.has_payload() {
                TExpr::Field {
                    base: Box::new(TExpr::Local(temporary, subject_ty)),
                    index: 0,
                    ty: Ty::Int,
                }
            } else {
                TExpr::Local(temporary, subject_ty)
            };
            let test = TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(tag),
                rhs: Box::new(self.case_tag(sig, subject_ty, index)),
            };
            tests.push((test, prelude));
        }
        Ok(tests)
    }

    fn case_tag(&self, sig: &EnumSig, ty: Ty, index: usize) -> TExpr {
        if sig.has_payload() {
            TExpr::Int(index as i64)
        } else {
            TExpr::EnumCase { ty, index }
        }
    }

    fn bind_payload(
        &mut self,
        line: u32,
        sig: &EnumSig,
        index: usize,
        subject: (LocalId, Ty),
        pattern: &Pattern,
        prelude: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let bindings = pattern.bindings().unwrap_or_default();
        let given = pattern.labels();
        let mutable = |position: usize| pattern.is_mutable(position);
        let case = &sig.cases()[index];
        for (position, label) in given.iter().enumerate() {
            let declared = case.labels().get(position).and_then(|l| l.as_deref());
            if label.is_some() && label.as_deref() != declared {
                return Err(CheckError::at(
                    line,
                    format!(
                        "the label {:?} of the pattern does not match the label {:?} of '{}.{}'",
                        label,
                        declared,
                        sig.name(),
                        case.name()
                    ),
                ));
            }
        }
        if bindings.len() != case.payload().len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}.{}' carries {} value(s), but the pattern binds {}",
                    sig.name(),
                    case.name(),
                    case.payload().len(),
                    bindings.len()
                ),
            ));
        }
        let (temporary, subject_ty) = subject;
        let mut bound_here: Vec<&str> = Vec::new();
        for (position, (binding, ty)) in bindings.iter().zip(case.payload()).enumerate() {
            let Some(name) = binding else { continue };
            if bound_here.contains(&name.as_str()) {
                return Err(CheckError::at(
                    line,
                    format!("'{name}' is already declared in this scope"),
                ));
            }
            bound_here.push(name);
            let shared = self
                .scopes
                .last()
                .and_then(|scope| scope.get(name))
                .copied();
            let local = match shared {
                Some(existing) if existing.ty == *ty => existing.local,
                Some(existing) => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "'{name}' is bound with the types {} and {} by the patterns of one case",
                            self.name_of(existing.ty),
                            self.name_of(*ty)
                        ),
                    ));
                }
                None => self.declare(line, name, *ty, mutable(position))?,
            };
            prelude.push(TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(temporary, subject_ty)),
                    index: case.slots()[position],
                    ty: *ty,
                },
            });
        }
        Ok(())
    }

    fn stmt(&mut self, stmt: &Stmt) -> CResult<TStmt> {
        let line = stmt.line();
        match stmt.kind() {
            StmtKind::Let {
                name,
                mutable,
                ty,
                init,
            } => {
                let Some(init) = init else {
                    return Err(CheckError::at(
                        line,
                        "a variable must be initialized where it is declared",
                    ));
                };
                let annotated = match ty {
                    Some(annotation) => {
                        Some(self.sigs.resolve_type(annotation, &self.scope, line)?)
                    }
                    None => None,
                };
                self.expected = annotated;
                let mut value = self.value(init)?;
                if let Some(annotated) = annotated {
                    value = self.coerce(line, annotated, value)?;
                }
                let declared = annotated.unwrap_or_else(|| value.ty());
                let local = self.declare(line, name, declared, *mutable)?;
                Ok(TStmt::Let { local, init: value })
            }
            StmtKind::Assign { target, op, value } => self.assign(line, target, *op, value),
            StmtKind::Return(value) => self.return_stmt(line, value.as_ref()),
            StmtKind::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond = self.condition(cond)?;
                let then_body = self.block(then_body)?;
                let else_body = match else_body {
                    Some(body) => self.block(body)?,
                    None => Vec::new(),
                };
                Ok(TStmt::If {
                    cond,
                    then_body,
                    else_body,
                })
            }
            StmtKind::IfLet {
                name,
                value,
                then_body,
                else_body,
                mutable,
            } => self.if_let(line, name, *mutable, value, then_body, else_body.as_deref()),
            StmtKind::While { cond, body } => {
                let cond = self.condition(cond)?;
                let body = self.in_target(TargetKind::Loop, |cx| cx.block(body))?;
                Ok(TStmt::While { cond, body })
            }
            StmtKind::For { var, iter, body } => self.for_stmt(line, var, iter, body),
            StmtKind::ForPair {
                key,
                value,
                iter,
                body,
            } => self.for_pair(line, key, value, iter, body),
            StmtKind::LocalFunc(func) => self.local_function(line, func),
            StmtKind::IfCase { .. }
            | StmtKind::IfConds { .. }
            | StmtKind::WhileConds { .. }
            | StmtKind::GuardConds { .. }
            | StmtKind::LetTuple { .. } => Err(CheckError::at(
                line,
                "internal error: a tuple binding is lowered with its block",
            )),
            StmtKind::Expr(expr) => self.expr_stmt(expr),
            StmtKind::Throw(_)
            | StmtKind::Do { .. }
            | StmtKind::Defer(_)
            | StmtKind::Switch { .. }
            | StmtKind::Labeled { .. }
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::WhileLet { .. }
            | StmtKind::Guard { .. }
            | StmtKind::GuardLet { .. } => Err(CheckError::at(
                line,
                "internal error: this statement must be lowered into a block",
            )),
        }
    }

    fn assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<TStmt> {
        if matches!(target.kind(), ExprKind::Ident(n) if n == "_") {
            if op.is_some() {
                return Err(CheckError::at(line, "'_' can only be assigned to"));
            }
            let held = self.value(value)?;
            return Ok(TStmt::Eval(held));
        }
        if let ExprKind::Member { base, name } = target.kind()
            && self.is_super(base)
        {
            return self.super_member_assign(line, target, name, op, value);
        }
        if let Some(stmt) = self.global_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.static_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.observed_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.computed_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.subscript_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        match target.kind() {
            ExprKind::Index { base, index } => {
                let dictionary = self.value(base).is_ok_and(|v| {
                    self.sigs.table_parts(v.ty()).is_some() && !self.sigs.is_set(v.ty())
                });
                if dictionary {
                    let entry = Update::Entry {
                        key: index,
                        default: None,
                        op,
                        value,
                    };
                    return self.update(line, base, &entry);
                }
                self.update(line, base, &Update::Element { index, op, value })
            }
            ExprKind::OptionalChain { subject, link } => {
                match self.chain_update(line, subject, link, ChainKind::Assign { op, value })? {
                    Some(stmt) => Ok(stmt),
                    None => Err(CheckError::at(
                        line,
                        "an assignment through '?.' needs an optional variable, member or dictionary entry on the left",
                    )),
                }
            }
            ExprKind::IndexDefault {
                base,
                index,
                default,
            } => {
                let entry = Update::Entry {
                    key: index,
                    default: Some(default),
                    op,
                    value,
                };
                self.update(line, base, &entry)
            }
            ExprKind::Ident(_) | ExprKind::Member { .. } => {
                self.update(line, target, &Update::Assign { op, value })
            }
            _ => Err(CheckError::at(
                line,
                "the left side of an assignment must be assignable",
            )),
        }
    }

    fn update(&mut self, line: u32, target: &Expr, update: &Update) -> CResult<TStmt> {
        let mut stmts = self.update_stmts(line, target, update)?;
        Ok(if stmts.len() == 1 {
            stmts.remove(0)
        } else {
            TStmt::If {
                cond: TExpr::Bool(true),
                then_body: stmts,
                else_body: Vec::new(),
            }
        })
    }

    fn computed_kind(&mut self, node: &Expr) -> Option<bool> {
        if let ExprKind::Index { base, index } = node.kind() {
            let subject = self.value(base).ok()?;
            if !self.takes_user_subscript(subject.ty(), index) {
                return None;
            }
            return self.written_back_kind(node);
        }
        let ExprKind::Member { base, name } = node.kind() else {
            return None;
        };
        if self.is_super(base) {
            return None;
        }
        let Ok(subject) = self.value(base) else {
            return None;
        };
        let sigs = self.sigs;
        let getter = format!("$get_{name}");
        if sigs.resolve_method(subject.ty(), &getter).is_none()
            || sigs.stored_property(subject.ty(), &getter).is_some()
            || self.stores_directly(base, subject.ty(), "$get_", name)
        {
            return None;
        }
        self.written_back_kind(node)
    }

    fn written_back_kind(&mut self, node: &Expr) -> Option<bool> {
        let sigs = self.sigs;
        let held = self.value(node).ok()?;
        let ty = held.ty();
        if ty.is_param_like() {
            return None;
        }
        let collection = sigs.array_element(ty).is_some() || sigs.table_parts(ty).is_some();
        Some(!ty.is_class() || collection)
    }

    fn path_below(target: &Expr) -> Vec<&Expr> {
        let mut nodes = vec![target];
        let mut node = target;
        while let ExprKind::Member { base, .. }
        | ExprKind::Index { base, .. }
        | ExprKind::IndexDefault { base, .. } = node.kind()
        {
            node = base;
            nodes.push(node);
        }
        nodes
    }

    fn computed_in_path(&mut self, nodes: &[&Expr], include_target: bool) -> Option<(usize, bool)> {
        let first = usize::from(!include_target);
        (first..nodes.len())
            .rev()
            .find_map(|at| match self.computed_kind(nodes[at]) {
                Some(true) => Some((at, true)),
                Some(false) if at > 0 => Some((at, false)),
                _ => None,
            })
    }

    fn rebuilt_path(nodes: &[&Expr], at: usize, replacement: Expr) -> Expr {
        let mut current = replacement;
        for node in nodes[..at].iter().rev() {
            let line = node.line();
            current = match node.kind() {
                ExprKind::Member { name, .. } => Expr::new(
                    line,
                    ExprKind::Member {
                        base: Box::new(current),
                        name: name.clone(),
                    },
                ),
                ExprKind::Index { index, .. } => Expr::new(
                    line,
                    ExprKind::Index {
                        base: Box::new(current),
                        index: index.clone(),
                    },
                ),
                ExprKind::IndexDefault { index, default, .. } => Expr::new(
                    line,
                    ExprKind::IndexDefault {
                        base: Box::new(current),
                        index: index.clone(),
                        default: default.clone(),
                    },
                ),
                _ => current,
            };
        }
        current
    }

    fn written_back(
        &mut self,
        line: u32,
        nodes: &[&Expr],
        at: usize,
        back: bool,
        change: impl FnOnce(&mut Self, &Expr) -> CResult<Vec<TStmt>>,
    ) -> CResult<Vec<TStmt>> {
        let number = self.counter.get();
        self.counter.set(number + 1);
        let temp = format!("$wb{number}");
        let held = nodes[at];
        let mut stmts = vec![self.stmt(&Stmt::new(
            line,
            StmtKind::Let {
                name: temp.clone(),
                mutable: true,
                ty: None,
                init: Some(held.clone()),
            },
        ))?];
        let named = Expr::new(line, ExprKind::Ident(temp));
        let rewritten = Self::rebuilt_path(nodes, at, named.clone());
        stmts.extend(change(self, &rewritten)?);
        if back {
            stmts.push(self.assign(line, held, None, &named)?);
        }
        Ok(stmts)
    }

    fn update_stmts(&mut self, line: u32, target: &Expr, update: &Update) -> CResult<Vec<TStmt>> {
        let nodes = Self::path_below(target);
        let changes_whole = !matches!(update, Update::Assign { .. });
        if let Some((at, back)) = self.computed_in_path(&nodes, changes_whole) {
            return self.written_back(line, &nodes, at, back, |cx, rewritten| {
                cx.update_stmts(line, rewritten, update)
            });
        }
        match target.kind() {
            ExprKind::Ident(name) => Ok(vec![self.assign_variable(line, name, update)?]),
            ExprKind::Member { base, name } => {
                if let Some(stmts) = self.default_member_update(line, base, name, update)? {
                    return Ok(stmts);
                }
                let mut stmts = self.element_prefix(line, base)?;
                stmts.push(self.assign_member(line, base, name, update)?);
                Ok(stmts)
            }
            ExprKind::IndexDefault {
                base,
                index,
                default,
            } => self.update_stmts(
                line,
                base,
                &Update::Default {
                    key: index,
                    default: Some(default),
                    inner: update,
                },
            ),
            ExprKind::Index { base, index } => {
                let mut stmts = self.update_stmts(line, base, &Update::Unique)?;
                let within = Update::Within {
                    index,
                    inner: update,
                };
                stmts.extend(self.update_stmts(line, base, &within)?);
                Ok(stmts)
            }
            _ => Err(CheckError::at(
                line,
                "only a variable, a member or an element can be changed",
            )),
        }
    }

    fn element_prefix(&mut self, line: u32, expr: &Expr) -> CResult<Vec<TStmt>> {
        match expr.kind() {
            ExprKind::Member { base, .. } => self.element_prefix(line, base),
            ExprKind::Index { base, .. } => {
                let element = self.value(expr)?.ty();
                if element.is_struct() {
                    self.update_stmts(line, base, &Update::Unique)
                } else {
                    Ok(Vec::new())
                }
            }
            _ => Ok(Vec::new()),
        }
    }

    fn updated(
        &mut self,
        line: u32,
        update: &Update,
        target_ty: Ty,
        current: TExpr,
    ) -> CResult<TExpr> {
        match update {
            Update::Assign { op, value } => {
                self.expected = Some(target_ty);
                let rhs = self.value(value)?;
                self.assigned_value(line, target_ty, current, *op, rhs)
            }
            Update::Append(args) => {
                let elem = self.array_target(line, target_ty)?;
                let [arg] = args else {
                    return Err(CheckError::at(line, "append takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "append takes one unlabeled value"));
                }
                self.expected = Some(elem);
                let value = self.value(arg.value())?;
                let value = self.coerce(line, elem, value)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Append,
                    elem,
                    args: vec![current, value],
                    ty: target_ty,
                })
            }
            Update::Insert(args) => {
                let elem = self.array_target(line, target_ty)?;
                let usage = "insert takes a value and 'at:' with a position";
                let [value, at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if value.label().is_some() || at.label() != Some("at") {
                    return Err(CheckError::at(line, usage));
                }
                self.expected = Some(elem);
                let value = self.value(value.value())?;
                let value = self.coerce(line, elem, value)?;
                let position = self.int_value(at.value())?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Insert,
                    elem,
                    args: vec![current, position, value],
                    ty: target_ty,
                })
            }
            Update::Entry {
                key: key_expr,
                default,
                op,
                value,
            } => {
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| !self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a dictionary", self.name_of(target_ty)),
                    ));
                };
                self.expected = Some(key);
                let wanted = self.value(key_expr)?;
                let wanted = self.coerce(line, key, wanted)?;
                if op.is_none() && matches!(value.kind(), ExprKind::Nil) {
                    return Ok(table_op(
                        DictOp::Remove,
                        key,
                        stored,
                        vec![current, wanted],
                        target_ty,
                    ));
                }
                self.expected = Some(stored);
                let rhs = self.value(value)?;
                let held = self.temp(key);
                let (key_arg, new_value) = match op {
                    None => (wanted, self.coerce(line, stored, rhs)?),
                    Some(op) => {
                        let Some(default) = default else {
                            return Err(CheckError::at(
                                line,
                                "changing a dictionary value in place needs 'd[key, default: x]'",
                            ));
                        };
                        self.expected = Some(stored);
                        let fallback = self.value(default)?;
                        let fallback = self.coerce(line, stored, fallback)?;
                        let at = self.temp(Ty::Int);
                        let found = table_op(
                            DictOp::Find,
                            key,
                            stored,
                            vec![current.clone(), local(held, key)],
                            Ty::Int,
                        );
                        let present = TExpr::Select {
                            cond: Box::new(compare(
                                BinOp::Lt,
                                TExpr::Bind {
                                    local: at,
                                    init: Box::new(found),
                                },
                                TExpr::Int(0),
                            )),
                            then: Box::new(fallback),
                            otherwise: Box::new(table_op(
                                DictOp::Value,
                                key,
                                stored,
                                vec![current.clone(), local(at, Ty::Int)],
                                stored,
                            )),
                            ty: stored,
                        };
                        let changed = self.assigned_value(line, stored, present, Some(*op), rhs)?;
                        (
                            TExpr::Bind {
                                local: held,
                                init: Box::new(wanted),
                            },
                            changed,
                        )
                    }
                };
                Ok(table_op(
                    DictOp::Set,
                    key,
                    stored,
                    vec![current, key_arg, new_value],
                    target_ty,
                ))
            }
            Update::Default {
                key: key_expr,
                default,
                inner,
            } => {
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| !self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a dictionary", self.name_of(target_ty)),
                    ));
                };
                self.expected = Some(key);
                let wanted = self.value(key_expr)?;
                let wanted = self.coerce(line, key, wanted)?;
                let fallback = match default {
                    Some(default) => {
                        self.expected = Some(stored);
                        let value = self.value(default)?;
                        self.coerce(line, stored, value)?
                    }
                    None => TExpr::Zero(stored),
                };
                let held = self.temp(target_ty);
                let key_local = self.temp(key);
                let at = self.temp(Ty::Int);
                let ensured = table_op(
                    DictOp::Ensure,
                    key,
                    stored,
                    vec![
                        current,
                        TExpr::Bind {
                            local: key_local,
                            init: Box::new(wanted),
                        },
                        fallback,
                    ],
                    target_ty,
                );
                let position = table_op(
                    DictOp::Find,
                    key,
                    stored,
                    vec![local(held, target_ty), local(key_local, key)],
                    Ty::Int,
                );
                let present = table_op(
                    DictOp::Value,
                    key,
                    stored,
                    vec![local(held, target_ty), local(at, Ty::Int)],
                    stored,
                );
                let changed = self.updated(line, inner, stored, present)?;
                Ok(table_op(
                    DictOp::Store,
                    key,
                    stored,
                    vec![
                        TExpr::Bind {
                            local: held,
                            init: Box::new(ensured),
                        },
                        TExpr::Bind {
                            local: at,
                            init: Box::new(position),
                        },
                        changed,
                    ],
                    target_ty,
                ))
            }
            Update::SetInsert(args) | Update::SetRemove(args) => {
                let Some((element, _)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a set", self.name_of(target_ty)),
                    ));
                };
                let [arg] = args else {
                    return Err(CheckError::at(line, "this takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "this takes one unlabeled value"));
                }
                self.expected = Some(element);
                let member = self.value(arg.value())?;
                let member = self.coerce(line, element, member)?;
                let op = if matches!(update, Update::SetInsert(_)) {
                    DictOp::Set
                } else {
                    DictOp::Remove
                };
                Ok(table_op(
                    op,
                    element,
                    Ty::Void,
                    vec![current, member],
                    target_ty,
                ))
            }
            Update::RemoveAll(args) if self.sigs.table_parts(target_ty).is_some() => {
                if !args.is_empty() {
                    return Err(CheckError::at(line, "removeAll takes no arguments"));
                }
                Ok(empty_table(self.sigs, target_ty))
            }
            Update::RemoveAll(args) => {
                let elem = self.array_target(line, target_ty)?;
                if !args.is_empty() {
                    return Err(CheckError::at(line, "removeAll takes no arguments"));
                }
                let buffer = TExpr::ArrayOp {
                    op: ArrayOp::Buffer,
                    elem,
                    args: Vec::new(),
                    ty: Ty::Int,
                };
                Ok(self
                    .sigs
                    .construct(target_ty, vec![TExpr::Int(0), TExpr::Int(0), buffer]))
            }
            Update::EnsureKey(key_expr, default) => {
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| !self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a dictionary", self.name_of(target_ty)),
                    ));
                };
                self.expected = Some(key);
                let wanted = self.value(key_expr)?;
                let wanted = self.coerce(line, key, wanted)?;
                let fallback = match default {
                    Some(default) => {
                        self.expected = Some(stored);
                        let value = self.value(default)?;
                        self.coerce(line, stored, value)?
                    }
                    None => TExpr::Zero(stored),
                };
                Ok(table_op(
                    DictOp::Ensure,
                    key,
                    stored,
                    vec![current, wanted, fallback],
                    target_ty,
                ))
            }
            Update::Algebra(op, name, args) => {
                if !self.sigs.is_set(target_ty) {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a set", self.name_of(target_ty)),
                    ));
                }
                let other = self.set_operand(line, name, None, target_ty, args)?;
                Ok(TExpr::Call {
                    callee: op.callee().to_string(),
                    type_args: vec![target_ty],
                    args: vec![current, other],
                    ret: target_ty,
                })
            }
            Update::Sort(args) => {
                let elem = self.array_target(line, target_ty)?;
                match self.array_closure_method(line, &current, elem, "sorted", args)? {
                    Some(sorted) => Ok(sorted),
                    None => Err(CheckError::at(
                        line,
                        "sort takes no argument or a comparison closure",
                    )),
                }
            }
            Update::Unique => {
                let elem = self.array_target(line, target_ty)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Unique,
                    elem,
                    args: vec![current],
                    ty: target_ty,
                })
            }
            Update::Within { index, inner } => {
                let elem = self.array_target(line, target_ty)?;
                let position = self.int_value(index)?;
                let held = self.temp(Ty::Int);
                let element = TExpr::ArrayOp {
                    op: ArrayOp::Get,
                    elem,
                    args: vec![current.clone(), TExpr::Local(held, Ty::Int)],
                    ty: elem,
                };
                let changed = self.updated(line, inner, elem, element)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Set,
                    elem,
                    args: vec![
                        current,
                        TExpr::Bind {
                            local: held,
                            init: Box::new(position),
                        },
                        changed,
                    ],
                    ty: target_ty,
                })
            }
            Update::Remove(args) => {
                let elem = self.array_target(line, target_ty)?;
                let usage = "remove takes 'at:' with a position";
                let [at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if at.label() != Some("at") {
                    return Err(CheckError::at(line, usage));
                }
                let position = self.int_value(at.value())?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Remove,
                    elem,
                    args: vec![current, position],
                    ty: target_ty,
                })
            }
            Update::RemoveLast(args) => {
                let elem = self.array_target(line, target_ty)?;
                if !args.is_empty() {
                    return Err(CheckError::at(line, "removeLast takes no arguments"));
                }
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::RemoveLast,
                    elem,
                    args: vec![current],
                    ty: target_ty,
                })
            }
            Update::Element { index, op, value } => {
                let elem = self.array_target(line, target_ty)?;
                let position = self.int_value(index)?;
                let held = self.temp(Ty::Int);
                self.expected = Some(elem);
                let rhs = self.value(value)?;
                let element = TExpr::ArrayOp {
                    op: ArrayOp::Get,
                    elem,
                    args: vec![current.clone(), TExpr::Local(held, Ty::Int)],
                    ty: elem,
                };
                let stored = self.assigned_value(line, elem, element, *op, rhs)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Set,
                    elem,
                    args: vec![
                        current,
                        TExpr::Bind {
                            local: held,
                            init: Box::new(position),
                        },
                        stored,
                    ],
                    ty: target_ty,
                })
            }
        }
    }

    fn array_target(&self, line: u32, ty: Ty) -> CResult<Ty> {
        self.sigs
            .array_element(ty)
            .ok_or_else(|| CheckError::at(line, format!("{} is not an array", self.name_of(ty))))
    }

    fn assign_variable(&mut self, line: u32, name: &str, update: &Update) -> CResult<TStmt> {
        let binding = match self.lookup(name, line) {
            Ok(binding) => binding,
            Err(error) => {
                return match self.implicit_member(line, name) {
                    Some((receiver, _, _)) => {
                        self.assign_through(line, "self", receiver, name, update)
                    }
                    None => Err(error),
                };
            }
        };
        if !binding.mutable {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        let current = TExpr::Local(binding.local, binding.ty);
        let new_value = self.updated(line, update, binding.ty, current)?;
        Ok(TStmt::Assign {
            local: binding.local,
            value: new_value,
        })
    }

    fn assign_member(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        if let ExprKind::Ident(var) = base.kind()
            && let Ok(binding) = self.lookup(var, line)
        {
            return self.assign_through(line, var, binding, name, update);
        }
        self.assign_nested(line, base, name, update)
    }

    fn assign_nested(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        let path = self.assignable_path(line, base)?;
        self.assign_at(line, path, name, update)
    }

    fn assign_at(
        &mut self,
        line: u32,
        path: AssignPath,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        let container = path.value.ty();
        let (index, field) = self.member_of(line, container, name)?;
        let initializing = path.root == "self" && self.init_self.is_some();
        if !field.is_mutable() && !initializing {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        if !path.crossed_class && !container.is_class() && !path.root_mutable {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot assign to a member of '{}': it is a constant",
                    path.root
                ),
            ));
        }
        let field_ty = field.ty();
        let current = TExpr::Field {
            base: Box::new(path.value.clone()),
            index,
            ty: field_ty,
        };
        let new_value = self.updated(line, update, field_ty, current)?;
        Ok(TStmt::AssignPath {
            base: path.value,
            index,
            value: new_value,
        })
    }

    fn default_member_update(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        update: &Update,
    ) -> CResult<Option<Vec<TStmt>>> {
        let mut names = vec![name];
        let mut cursor = base;
        let (dict, index, default) = loop {
            match cursor.kind() {
                ExprKind::Member { base: inner, name } => {
                    names.push(name);
                    cursor = inner;
                }
                ExprKind::IndexDefault {
                    base,
                    index,
                    default,
                } => break (base, index, default),
                _ => return Ok(None),
            }
        };
        let Ok(table) = self.value(dict) else {
            return Ok(None);
        };
        let Some((key, stored)) = self
            .sigs
            .table_parts(table.ty())
            .filter(|_| !self.sigs.is_set(table.ty()))
        else {
            return Ok(None);
        };
        let mut stmts = self.update_stmts(line, dict, &Update::EnsureKey(index, Some(default)))?;
        self.expected = Some(key);
        let wanted = self.value(index)?;
        let wanted = self.coerce(line, key, wanted)?;
        let table = self.value(dict)?;
        let at = self.temp(Ty::Int);
        stmts.push(TStmt::Let {
            local: at,
            init: table_op(
                DictOp::Find,
                key,
                stored,
                vec![table.clone(), wanted],
                Ty::Int,
            ),
        });
        let mut path = AssignPath {
            value: table_op(
                DictOp::Value,
                key,
                stored,
                vec![table, local(at, Ty::Int)],
                stored,
            ),
            root: "a dictionary entry".to_string(),
            root_mutable: true,
            crossed_class: stored.is_class(),
        };
        let Some((last, rest)) = names.split_first() else {
            return Ok(None);
        };
        for hop_name in rest.iter().rev() {
            path = self.hop(line, path, hop_name)?;
        }
        stmts.push(self.assign_at(line, path, last, update)?);
        Ok(Some(stmts))
    }

    fn chain_root(
        &mut self,
        line: u32,
        subject: &Expr,
    ) -> CResult<Option<(TExpr, Vec<TStmt>, AssignPath)>> {
        match subject.kind() {
            ExprKind::Index { base, index } => {
                let Ok(table) = self.value(base) else {
                    return Ok(None);
                };
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(table.ty())
                    .filter(|_| !self.sigs.is_set(table.ty()))
                else {
                    return Ok(None);
                };
                self.expected = Some(key);
                let wanted = self.value(index)?;
                let wanted = self.coerce(line, key, wanted)?;
                let guard = compare(
                    BinOp::Ge,
                    table_op(
                        DictOp::Find,
                        key,
                        stored,
                        vec![table, wanted.clone()],
                        Ty::Int,
                    ),
                    TExpr::Int(0),
                );
                let mut prelude = self.update_stmts(line, base, &Update::EnsureKey(index, None))?;
                let table = self.value(base)?;
                let at = self.temp(Ty::Int);
                prelude.push(TStmt::Let {
                    local: at,
                    init: table_op(
                        DictOp::Find,
                        key,
                        stored,
                        vec![table.clone(), wanted],
                        Ty::Int,
                    ),
                });
                let value = table_op(
                    DictOp::Value,
                    key,
                    stored,
                    vec![table, local(at, Ty::Int)],
                    stored,
                );
                Ok(Some((
                    guard,
                    prelude,
                    AssignPath {
                        value,
                        root: "a dictionary entry".to_string(),
                        root_mutable: true,
                        crossed_class: stored.is_class(),
                    },
                )))
            }
            ExprKind::Ident(_) | ExprKind::Member { .. } => {
                let path = self.assignable_path(line, subject)?;
                let Some(inner) = self.sigs.unwrapped(path.value.ty()) else {
                    return Ok(None);
                };
                let guard = compare(
                    BinOp::Ne,
                    TExpr::Field {
                        base: Box::new(path.value.clone()),
                        index: 0,
                        ty: Ty::Int,
                    },
                    TExpr::Int(NONE_CASE as i64),
                );
                let value = TExpr::Field {
                    base: Box::new(path.value),
                    index: 1,
                    ty: inner,
                };
                Ok(Some((
                    guard,
                    Vec::new(),
                    AssignPath {
                        value,
                        root: path.root,
                        root_mutable: path.root_mutable,
                        crossed_class: path.crossed_class,
                    },
                )))
            }
            _ => Ok(None),
        }
    }

    fn chain_update(
        &mut self,
        line: u32,
        subject: &Expr,
        link: &Expr,
        kind: ChainKind,
    ) -> CResult<Option<TStmt>> {
        let mut names = Vec::new();
        let call = match &kind {
            ChainKind::Assign { .. } => {
                if !chain_names(link, &mut names) || names.is_empty() {
                    return Ok(None);
                }
                None
            }
            ChainKind::Call { name, args } => {
                let ExprKind::MemberCall { base, .. } = link.kind() else {
                    return Ok(None);
                };
                if !collection_mutator(name) || !chain_names(base, &mut names) {
                    return Ok(None);
                }
                Some((*name, *args))
            }
        };
        if names.is_empty() {
            let (Some((name, args)), ExprKind::Index { base, index }) = (call, subject.kind())
            else {
                return Ok(None);
            };
            let Ok(table) = self.value(base) else {
                return Ok(None);
            };
            let Some((key, stored)) = self
                .sigs
                .table_parts(table.ty())
                .filter(|_| !self.sigs.is_set(table.ty()))
            else {
                return Ok(None);
            };
            let set = self.sigs.is_set(stored);
            let Some(update) = collection_statement_update(name, args, set) else {
                return Ok(None);
            };
            self.expected = Some(key);
            let wanted = self.value(index)?;
            let wanted = self.coerce(line, key, wanted)?;
            let guard = compare(
                BinOp::Ge,
                table_op(DictOp::Find, key, stored, vec![table, wanted], Ty::Int),
                TExpr::Int(0),
            );
            let changed = self.update_stmts(
                line,
                base,
                &Update::Default {
                    key: index,
                    default: None,
                    inner: &update,
                },
            )?;
            return Ok(Some(TStmt::If {
                cond: guard,
                then_body: changed,
                else_body: Vec::new(),
            }));
        }
        let Some((guard, mut body, mut path)) = self.chain_root(line, subject)? else {
            return Ok(None);
        };
        let Some((last, hops)) = names.split_last() else {
            return Ok(None);
        };
        for name in hops {
            path = self.hop(line, path, name)?;
        }
        let changed = match (kind, call) {
            (ChainKind::Assign { op, value }, _) => {
                self.assign_at(line, path, last, &Update::Assign { op, value })?
            }
            (ChainKind::Call { .. }, Some((name, args))) => {
                let (_, field) = self.member_of(line, path.value.ty(), last)?;
                let field_ty = field.ty();
                let set = self.sigs.is_set(field_ty);
                let is_collection = self.sigs.array_element(field_ty).is_some()
                    || self.sigs.table_parts(field_ty).is_some();
                let Some(update) = collection_statement_update(name, args, set) else {
                    return Ok(None);
                };
                if !is_collection {
                    return Ok(None);
                }
                self.assign_at(line, path, last, &update)?
            }
            _ => return Ok(None),
        };
        body.push(changed);
        Ok(Some(TStmt::If {
            cond: guard,
            then_body: body,
            else_body: Vec::new(),
        }))
    }

    fn assignable_path(&mut self, line: u32, expr: &Expr) -> CResult<AssignPath> {
        match expr.kind() {
            ExprKind::Ident(name) => match self.lookup(name, line) {
                Ok(binding) => Ok(AssignPath {
                    value: TExpr::Local(binding.local, binding.ty),
                    root: name.clone(),
                    root_mutable: binding.mutable,
                    crossed_class: false,
                }),
                Err(error) => match self.implicit_member(line, name) {
                    Some((receiver, _, _)) => {
                        let root = AssignPath {
                            value: TExpr::Local(receiver.local, receiver.ty),
                            root: "self".to_string(),
                            root_mutable: receiver.mutable,
                            crossed_class: false,
                        };
                        self.hop(line, root, name)
                    }
                    None => Err(error),
                },
            },
            ExprKind::Member { base, name } => {
                let path = self.assignable_path(line, base)?;
                self.hop(line, path, name)
            }
            ExprKind::Index { base, index } => {
                let array = self.value(base)?;
                let elem = self.array_target(line, array.ty())?;
                let position = self.int_value(index)?;
                Ok(AssignPath {
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Get,
                        elem,
                        args: vec![array, position],
                        ty: elem,
                    },
                    root: "an array element".to_string(),
                    root_mutable: true,
                    crossed_class: elem.is_class(),
                })
            }
            _ => Err(CheckError::at(
                line,
                "only a member of a variable can be assigned",
            )),
        }
    }

    fn hop(&self, line: u32, path: AssignPath, name: &str) -> CResult<AssignPath> {
        let container = path.value.ty();
        let (index, field) = self.member_of(line, container, name)?;
        if field.is_unowned() || field.is_weak() {
            return Err(CheckError::at(
                line,
                format!("cannot assign through the unowned or weak member '{name}'"),
            ));
        }
        let member_ty = field.ty();
        let initializing = path.root == "self" && self.init_self.is_some();
        if !member_ty.is_class() && !field.is_mutable() && !initializing {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        Ok(AssignPath {
            value: TExpr::Field {
                base: Box::new(path.value),
                index,
                ty: member_ty,
            },
            crossed_class: path.crossed_class || container.is_class(),
            root: path.root,
            root_mutable: path.root_mutable,
        })
    }

    fn implicit_member(&self, line: u32, name: &str) -> Option<(Binding, usize, FieldSig)> {
        let receiver = self.lookup("self", line).ok()?;
        let (index, field) = self.member_of(line, receiver.ty, name).ok()?;
        Some((receiver, index, field))
    }

    fn assign_through(
        &mut self,
        line: u32,
        var: &str,
        binding: Binding,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        if !binding.mutable && !binding.ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("cannot assign to a member of '{var}': it is a constant"),
            ));
        }
        let (index, field) = self.member_of(line, binding.ty, name)?;
        let initializing = var == "self" && self.init_self.is_some();
        if !field.is_mutable() && !initializing {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        let field_ty = field.ty();
        let current = TExpr::Field {
            base: Box::new(TExpr::Local(binding.local, binding.ty)),
            index,
            ty: field_ty,
        };
        let new_value = self.updated(line, update, field_ty, current)?;
        Ok(TStmt::AssignField {
            local: binding.local,
            index,
            value: new_value,
        })
    }

    fn assigned_value(
        &self,
        line: u32,
        target_ty: Ty,
        current: TExpr,
        op: Option<BinOp>,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        match op {
            None => self.coerce(line, target_ty, rhs),
            Some(BinOp::Add) if self.sigs.array_element(target_ty).is_some() => {
                self.expect(line, target_ty, rhs.ty())?;
                let elem = self.array_target(line, target_ty)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Concat,
                    elem,
                    args: vec![current, rhs],
                    ty: target_ty,
                })
            }
            Some(BinOp::Add) if target_ty == Ty::Str => {
                self.expect(line, Ty::Str, rhs.ty())?;
                Ok(TExpr::StrOp {
                    op: StrOp::Concat,
                    args: vec![current, rhs],
                })
            }
            Some(op) => {
                self.expect(line, Ty::Int, target_ty)?;
                self.expect(line, Ty::Int, rhs.ty())?;
                Ok(TExpr::Binary {
                    op,
                    lhs: Box::new(current),
                    rhs: Box::new(rhs),
                })
            }
        }
    }

    fn member_of(&self, line: u32, ty: Ty, name: &str) -> CResult<(usize, FieldSig)> {
        let position;
        let name = match self.sigs.tuple_labels(ty) {
            Some(labels) => match labels.iter().position(|l| l.as_deref() == Some(name)) {
                Some(index) => {
                    position = index.to_string();
                    position.as_str()
                }
                None => name,
            },
            None => name,
        };
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return Err(CheckError::at(
                line,
                format!("a value of type {} has no members", self.name_of(ty)),
            ));
        };
        if self.sigs.enum_of(ty).is_some() {
            return Err(CheckError::at(
                line,
                format!("a value of type {} has no members", self.name_of(ty)),
            ));
        }
        let sig = self
            .sigs
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
        sig.field(name)
            .map(|(index, field)| (index, field.clone()))
            .ok_or_else(|| CheckError::at(line, format!("'{}' has no member '{name}'", sig.name())))
    }

    fn return_stmt(&mut self, line: u32, value: Option<&Expr>) -> CResult<TStmt> {
        if let Some(local) = self.init_self {
            return match value {
                None => Ok(TStmt::Return(Some(TExpr::Local(local, self.ret)))),
                Some(_) => Err(CheckError::at(
                    line,
                    "an initializer does not return a value",
                )),
            };
        }
        if let Some(cell_self) = self.cell_self {
            return self.return_writing_back(line, value, cell_self);
        }
        match (value, self.ret) {
            (None, Ty::Void) => Ok(TStmt::Return(None)),
            (None, _) => Err(CheckError::at(line, "this function must return a value")),
            (Some(expr), ret) => {
                self.expected = Some(ret);
                let value = self.value(expr)?;
                if ret == Ty::Void && value.ty() != Ty::Void {
                    return Err(CheckError::at(
                        line,
                        "this function does not return a value",
                    ));
                }
                let value = self.coerce(line, ret, value)?;
                Ok(TStmt::Return(Some(value)))
            }
        }
    }

    fn return_writing_back(
        &mut self,
        line: u32,
        value: Option<&Expr>,
        cell_self: CellSelf,
    ) -> CResult<TStmt> {
        let mut body = Vec::new();
        let result = match (value, self.ret) {
            (None, Ty::Void) => None,
            (None, _) => return Err(CheckError::at(line, "this function must return a value")),
            (Some(_), Ty::Void) => {
                return Err(CheckError::at(
                    line,
                    "this function does not return a value",
                ));
            }
            (Some(expr), ret) => {
                self.expected = Some(ret);
                let value = self.value(expr)?;
                let value = self.coerce(line, ret, value)?;
                let local = LocalId::new(self.locals.len());
                self.locals.push(ret);
                body.push(TStmt::Let { local, init: value });
                Some(TExpr::Local(local, ret))
            }
        };
        body.push(cell_self.write_back());
        body.push(TStmt::Return(result));
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: body,
            else_body: Vec::new(),
        })
    }

    fn for_stmt(&mut self, line: u32, var: &str, iter: &Expr, body: &[Stmt]) -> CResult<TStmt> {
        let ExprKind::Range { lo, hi, inclusive } = iter.kind() else {
            let text = self.value(iter)?;
            if let Some(elem) = self.sigs.array_element(text.ty()) {
                return self.for_elements(line, var, text, elem, body);
            }
            if self.is_lazy(text.ty()) {
                self.scopes.push(HashMap::new());
                let lowered = self.lazy_for(line, var, text, body);
                self.scopes.pop();
                return lowered;
            }
            if let Some((key, value)) = self.sigs.table_parts(text.ty()) {
                if !self.sigs.is_set(text.ty()) {
                    return Err(CheckError::at(
                        line,
                        "iterate a dictionary with 'for (key, value) in'",
                    ));
                }
                return self.for_table(line, text, key, value, var, None, body);
            }
            if text.ty() != Ty::Str {
                return Err(CheckError::at(
                    line,
                    "a for loop iterates over a range, a string or an array",
                ));
            }
            return self.for_characters(line, var, text, body);
        };
        let lo = self.int_value(lo)?;
        let hi = self.int_value(hi)?;
        self.scopes.push(HashMap::new());
        let result = self.declare(line, var, Ty::Int, false).and_then(|local| {
            let body = self.in_target(TargetKind::Loop, |cx| cx.block(body))?;
            Ok(TStmt::ForRange {
                local,
                lo,
                hi,
                inclusive: *inclusive,
                body,
            })
        });
        self.scopes.pop();
        result
    }

    fn array_method(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        elem: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        if let Some(call) = self.array_closure_method(line, &receiver, elem, name, args)? {
            return Ok(call);
        }
        if let Some(call) = self.array_library_method(line, &receiver, name, args)? {
            return Ok(call);
        }
        if name == "enumerated" {
            if !args.is_empty() {
                return Err(CheckError::at(line, "enumerated takes no arguments"));
            }
            let tuple = self.sigs.tuple_of_labeled(
                vec![Ty::Int, elem],
                &[Some("offset".to_string()), Some("element".to_string())],
                line,
            )?;
            let ret = self.sigs.array_of(tuple, line)?;
            return Ok(TExpr::Call {
                callee: ENUMERATED.to_string(),
                type_args: vec![receiver.ty()],
                args: vec![receiver],
                ret,
            });
        }
        match name {
            "contains" => {
                let [arg] = args else {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                }
                self.expected = Some(elem);
                let value = self.value(arg.value())?;
                let value = self.coerce(line, elem, value)?;
                let ty = receiver.ty();
                self.equality_of(line, elem, TExpr::Zero(elem), TExpr::Zero(elem))?;
                Ok(TExpr::Call {
                    callee: CONTAINS.to_string(),
                    type_args: vec![ty],
                    args: vec![receiver, value],
                    ret: Ty::Bool,
                })
            }
            "joined" => self.array_joined(line, receiver, args),
            "removeLast" | "popLast" | "remove" => {
                self.array_taking(line, base, receiver, elem, name, args)
            }
            "append" | "insert" | "removeAll" => Err(CheckError::at(
                line,
                format!("'{name}' changes the array: write it as a statement of its own"),
            )),
            _ => Err(CheckError::at(
                line,
                format!("{} has no method '{name}'", self.name_of(receiver.ty())),
            )),
        }
    }

    fn callable(
        &mut self,
        line: u32,
        arg: &Arg,
        params: Vec<Ty>,
        ret: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        if let ExprKind::Closure(closure) = arg.value().kind() {
            return self.closure_value(line, closure, Some(params), ret);
        }
        self.expected = ret.map(|r| sigs.func_ty(params.clone(), r));
        let value = self.value(arg.value())?;
        let Some((got_params, got_ret)) = sigs.func_parts(value.ty()) else {
            return Err(CheckError::at(
                line,
                format!(
                    "expected a function, but found {}",
                    self.name_of(value.ty())
                ),
            ));
        };
        if got_params != params || ret.is_some_and(|r| r != got_ret) {
            let shown = sigs.func_ty(params, ret.unwrap_or(got_ret));
            return Err(CheckError::at(
                line,
                format!(
                    "expected {}, but found {}",
                    self.name_of(shown),
                    self.name_of(value.ty())
                ),
            ));
        }
        Ok(value)
    }

    fn array_closure_method(
        &mut self,
        line: u32,
        receiver: &TExpr,
        elem: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let array = receiver.ty();
        let closure_arg = |arg: &Arg, label: &str| {
            arg.label() == Some(label)
                || (arg.label().is_none() && matches!(arg.value().kind(), ExprKind::Closure(_)))
        };
        let operation = match (name, args) {
            ("map", [_]) => Some(HofOp::Map),
            ("filter", [_]) => Some(HofOp::Filter),
            ("forEach", [_]) => Some(HofOp::ForEach),
            ("allSatisfy", [_]) => Some(HofOp::AllSatisfy),
            ("reduce", [_, _]) => Some(HofOp::Reduce),
            ("contains", [arg]) if closure_arg(arg, "where") => Some(HofOp::ContainsWhere),
            ("first", [arg]) if closure_arg(arg, "where") => Some(HofOp::FirstWhere),
            ("firstIndex", [arg]) if closure_arg(arg, "where") => Some(HofOp::FirstIndexWhere),
            ("sorted", [arg]) if closure_arg(arg, "by") => Some(HofOp::SortedBy),
            ("sorted", []) => Some(HofOp::Sorted),
            ("compactMap", [_]) => Some(HofOp::CompactMap),
            ("flatMap", [_]) => Some(HofOp::FlatMap),
            ("count", [arg]) if closure_arg(arg, "where") => Some(HofOp::CountWhere),
            ("min", [arg]) if closure_arg(arg, "by") => Some(HofOp::MinBy),
            ("max", [arg]) if closure_arg(arg, "by") => Some(HofOp::MaxBy),
            ("min", []) => Some(HofOp::Min),
            ("max", []) => Some(HofOp::Max),
            _ => None,
        };
        let Some(op) = operation else {
            return Ok(None);
        };
        let usage = format!("'{name}' takes a closure");
        let unlabeled_only = matches!(
            op,
            HofOp::Map
                | HofOp::Filter
                | HofOp::ForEach
                | HofOp::AllSatisfy
                | HofOp::CompactMap
                | HofOp::FlatMap
        );
        if unlabeled_only && args.iter().any(|a| a.label().is_some()) {
            return Err(CheckError::at(line, usage));
        }
        let (extra, closure_at) = match op {
            HofOp::Reduce if args[0].label() == Some("into") => {
                let initial = self.value(args[0].value())?;
                (Some(initial), 1)
            }
            HofOp::Reduce => {
                if args[0].label().is_some() || args[1].label().is_some() {
                    return Err(CheckError::at(
                        line,
                        "reduce takes an initial value and a closure",
                    ));
                }
                let initial = self.value(args[0].value())?;
                (Some(initial), 1)
            }
            _ => (None, 0),
        };
        let (callable_args, ret): (Vec<Ty>, Option<Ty>) = match op {
            HofOp::Map => (vec![elem], None),
            HofOp::Filter
            | HofOp::ContainsWhere
            | HofOp::FirstWhere
            | HofOp::FirstIndexWhere
            | HofOp::AllSatisfy => (vec![elem], Some(Ty::Bool)),
            HofOp::ForEach => (vec![elem], Some(Ty::Void)),
            HofOp::CompactMap | HofOp::FlatMap => (vec![elem], None),
            HofOp::CountWhere => (vec![elem], Some(Ty::Bool)),
            HofOp::SortedBy | HofOp::MinBy | HofOp::MaxBy => (vec![elem, elem], Some(Ty::Bool)),
            HofOp::Reduce => {
                let initial = extra.as_ref().map_or(Ty::Void, TExpr::ty);
                (vec![initial, elem], Some(initial))
            }
            HofOp::Sorted | HofOp::Min | HofOp::Max => (Vec::new(), None),
        };
        if matches!(op, HofOp::Sorted | HofOp::Min | HofOp::Max) {
            if !matches!(elem, Ty::Int | Ty::Char | Ty::Str) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "{name}() needs elements that can be ordered, but {} cannot: use {name}(by:)",
                        self.name_of(elem)
                    ),
                ));
            }
            let ret = if op == HofOp::Sorted {
                array
            } else {
                sigs.optional_of(elem)?
            };
            return Ok(Some(TExpr::Call {
                callee: op.callee().to_string(),
                type_args: vec![array],
                args: vec![receiver.clone()],
                ret,
            }));
        }
        let function = if op == HofOp::Reduce && args[0].label() == Some("into") {
            let ExprKind::Closure(closure) = args[1].value().kind() else {
                return Err(CheckError::at(
                    line,
                    "reduce(into:) takes a closure that changes its first parameter",
                ));
            };
            let initial = extra.as_ref().map_or(Ty::Void, TExpr::ty);
            self.closure_into(line, closure, initial, elem)?
        } else {
            self.callable(line, &args[closure_at], callable_args, ret)?
        };
        let function_ty = function.ty();
        let Some((_, result)) = sigs.func_parts(function_ty) else {
            return Err(CheckError::at(line, "internal error: not a function"));
        };
        let ret = match op {
            HofOp::Map => {
                if result == Ty::Void {
                    return Err(CheckError::at(
                        line,
                        "map needs a closure that returns a value",
                    ));
                }
                sigs.array_of(result, line)?
            }
            HofOp::Filter | HofOp::SortedBy => array,
            HofOp::Reduce => result,
            HofOp::ForEach => Ty::Void,
            HofOp::ContainsWhere | HofOp::AllSatisfy => Ty::Bool,
            HofOp::FirstWhere | HofOp::MinBy | HofOp::MaxBy => sigs.optional_of(elem)?,
            HofOp::FirstIndexWhere => sigs.optional_of(Ty::Int)?,
            HofOp::Sorted | HofOp::Min | HofOp::Max => array,
            HofOp::CompactMap => {
                let Some(inner) = sigs.unwrapped(result) else {
                    return Err(CheckError::at(
                        line,
                        "compactMap needs a closure that returns an optional",
                    ));
                };
                sigs.array_of(inner, line)?
            }
            HofOp::FlatMap => {
                if sigs.array_element(result).is_none() {
                    return Err(CheckError::at(
                        line,
                        "flatMap needs a closure that returns an array",
                    ));
                }
                result
            }
            HofOp::CountWhere => Ty::Int,
        };
        let mut arguments = vec![receiver.clone()];
        arguments.extend(extra);
        arguments.push(function);
        Ok(Some(TExpr::Call {
            callee: op.callee().to_string(),
            type_args: vec![array, function_ty],
            args: arguments,
            ret,
        }))
    }

    fn array_taking(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        elem: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let ty = receiver.ty();
        let get = |array: TExpr, position: TExpr| TExpr::ArrayOp {
            op: ArrayOp::Get,
            elem,
            args: vec![array, position],
            ty: elem,
        };
        match name {
            "remove" => {
                let usage = "remove takes 'at:' with a position";
                let [at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if at.label() != Some("at") {
                    return Err(CheckError::at(line, usage));
                }
                let position = self.int_value(at.value())?;
                let held = self.temp(Ty::Int);
                let value = get(
                    receiver,
                    TExpr::Bind {
                        local: held,
                        init: Box::new(position),
                    },
                );
                let after = self.update_stmts(line, base, &Update::Remove(args))?;
                Ok(TExpr::Then {
                    value: Box::new(value),
                    after,
                })
            }
            _ => {
                if !args.is_empty() {
                    return Err(CheckError::at(line, format!("{name} takes no arguments")));
                }
                let held = self.temp(ty);
                let last = TExpr::Binary {
                    op: BinOp::Sub,
                    lhs: Box::new(array_count(held, ty)),
                    rhs: Box::new(TExpr::Int(1)),
                };
                let bound = TExpr::Bind {
                    local: held,
                    init: Box::new(receiver),
                };
                let removal = self.update_stmts(line, base, &Update::RemoveLast(args))?;
                if name == "removeLast" {
                    return Ok(TExpr::Then {
                        value: Box::new(get(bound, last)),
                        after: removal,
                    });
                }
                let optional = self.sigs.optional_of(elem)?;
                let empty = TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(TExpr::Field {
                        base: Box::new(bound),
                        index: ARRAY_COUNT,
                        ty: Ty::Int,
                    }),
                    rhs: Box::new(TExpr::Int(0)),
                };
                let value = TExpr::Select {
                    cond: Box::new(empty),
                    then: Box::new(self.none_of(optional)),
                    otherwise: Box::new(TExpr::StructInit {
                        ty: optional,
                        args: vec![
                            TExpr::Int(SOME_CASE as i64),
                            get(TExpr::Local(held, ty), last),
                        ],
                    }),
                    ty: optional,
                };
                let present = TExpr::Binary {
                    op: BinOp::Ne,
                    lhs: Box::new(TExpr::Field {
                        base: Box::new(self.value(base)?),
                        index: ARRAY_COUNT,
                        ty: Ty::Int,
                    }),
                    rhs: Box::new(TExpr::Int(0)),
                };
                Ok(TExpr::Then {
                    value: Box::new(value),
                    after: vec![TStmt::If {
                        cond: present,
                        then_body: removal,
                        else_body: Vec::new(),
                    }],
                })
            }
        }
    }

    fn array_end(&mut self, array: TExpr, elem: Ty, first: bool) -> CResult<TExpr> {
        let optional = self.sigs.optional_of(elem)?;
        let ty = array.ty();
        let held = self.temp(ty);
        let position = if first {
            TExpr::Int(0)
        } else {
            TExpr::Binary {
                op: BinOp::Sub,
                lhs: Box::new(array_count(held, ty)),
                rhs: Box::new(TExpr::Int(1)),
            }
        };
        Ok(TExpr::Select {
            cond: Box::new(TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(TExpr::Bind {
                        local: held,
                        init: Box::new(array),
                    }),
                    index: ARRAY_COUNT,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(0)),
            }),
            then: Box::new(self.none_of(optional)),
            otherwise: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![
                    TExpr::Int(SOME_CASE as i64),
                    TExpr::ArrayOp {
                        op: ArrayOp::Get,
                        elem,
                        args: vec![TExpr::Local(held, ty), position],
                        ty: elem,
                    },
                ],
            }),
            ty: optional,
        })
    }

    fn child(&self, name: String, ret: Ty) -> FnCx<'a> {
        FnCx {
            sigs: self.sigs,
            scope: self.scope.clone(),
            expected: None,
            ret,
            locals: Vec::new(),
            scopes: vec![HashMap::new(), HashMap::new()],
            init_self: None,
            cell_self: None,
            cell_call: CellCall::default(),
            super_initialized: false,
            raw_assign: false,
            init_only: false,
            chain_values: Vec::new(),
            targets: Vec::new(),
            pending_label: None,
            bounds: self.bounds.clone(),
            name,
            owner: self.owner.clone(),
            counter: Rc::clone(&self.counter),
            captured: Vec::new(),
            environment: Vec::new(),
            labels: HashMap::new(),
            hoisted: Vec::new(),
            templates: self.templates.clone(),
            globals: Vec::new(),
            inout_params: Vec::new(),
            inout_after: Vec::new(),
            thrown: None,
            try_depth: 0,
            prelude: Vec::new(),
            handlers: Vec::new(),
            rewrites: self.rewrites.clone(),
            extra_bounds: self.extra_bounds.clone(),
            defers: Vec::new(),
        }
    }

    fn generic_identity(&self) -> Vec<Ty> {
        let count = self
            .scope
            .iter()
            .filter_map(|(_, ty)| match ty {
                Ty::Param(index) => Some(index + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        if count == 0 {
            vec![Ty::Int]
        } else {
            (0..count).map(Ty::Param).collect()
        }
    }

    fn next_closure_name(&self) -> String {
        let number = self.counter.get();
        self.counter.set(number + 1);
        format!("{}.$closure{}", self.owner, number)
    }

    #[allow(clippy::too_many_arguments)]
    fn lift(
        &mut self,
        line: u32,
        names: &[String],
        parameters: &[(String, Ty)],
        ret: Ty,
        self_name: Option<(&str, Ty)>,
        listed: &[ListedCapture],
        body: impl FnOnce(&mut FnCx<'a>) -> CResult<Vec<TStmt>>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let name = self.next_closure_name();
        let mut cx = self.child(name.clone(), ret);
        cx.declare(line, "$env", Ty::Int, false)?;
        for (param, ty) in parameters {
            cx.declare(line, param, *ty, false)?;
        }
        let mut candidates: Vec<String> = names.to_vec();
        self.extend_with_template_names(&mut candidates);
        if !candidates.iter().any(|n| n == "self") {
            candidates.push("self".to_string());
        }
        let mut captures = Vec::new();
        let mut handled: Vec<&str> = Vec::new();
        for entry in listed {
            if entry.init.is_none() && !entry.copy && entry.kind == EnvKind::Strong {
                continue;
            }
            handled.push(entry.name.as_str());
            let (value, value_ty) = match &entry.init {
                Some(init) => (init.clone(), init.ty()),
                None => {
                    let outer = self.lookup(&entry.name, line)?;
                    (TExpr::Local(outer.local, outer.ty), outer.ty)
                }
            };
            let weakly = entry.kind != EnvKind::Strong;
            if weakly && !matches!(value_ty, Ty::Class(_)) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{}' cannot be captured weakly or unowned: it is {}, not a class instance",
                        entry.name,
                        self.name_of(value_ty)
                    ),
                ));
            }
            let (inner_ty, cell) = match entry.kind {
                EnvKind::Strong => (
                    value_ty,
                    sigs.construct(sigs.cell_of(value_ty), vec![value]),
                ),
                EnvKind::Weak => {
                    let optional = sigs.optional_of(value_ty)?;
                    let wrapped = TExpr::StructInit {
                        ty: optional,
                        args: vec![TExpr::Int(SOME_CASE as i64), value],
                    };
                    (
                        optional,
                        sigs.construct(sigs.weak_cell_of(value_ty), vec![wrapped]),
                    )
                }
                EnvKind::Unowned => (
                    value_ty,
                    sigs.construct(sigs.unowned_cell_of(value_ty), vec![value]),
                ),
            };
            let inner = cx.declare(line, &entry.name, inner_ty, false)?;
            cx.environment.push((inner, captures.len(), entry.kind));
            captures.push(cell);
        }
        for candidate in &candidates {
            if parameters.iter().any(|(p, _)| p == candidate)
                || handled.contains(&candidate.as_str())
            {
                continue;
            }
            if self_name.is_some_and(|(own, _)| own == candidate) {
                continue;
            }
            let Ok(outer) = self.lookup(candidate, line) else {
                continue;
            };
            if self.globals.iter().any(|(local, _)| *local == outer.local) {
                if !cx.scopes[0].contains_key(candidate.as_str()) {
                    cx.declare_global(candidate, outer.ty, outer.mutable)?;
                }
                continue;
            }
            let inherited = self
                .environment
                .iter()
                .find(|(l, _, _)| *l == outer.local)
                .map(|(_, _, kind)| *kind);
            let kind = inherited.unwrap_or(EnvKind::Strong);
            let mutable = outer.mutable && kind == EnvKind::Strong;
            let inner = cx.declare(line, candidate, outer.ty, mutable)?;
            cx.environment.push((inner, captures.len(), kind));
            if inherited.is_none() && !self.captured.contains(&outer.local) {
                self.captured.push(outer.local);
            }
            captures.push(TExpr::Capture(outer.local, outer.ty));
        }
        let mut prologue = Vec::new();
        if let Some((own, ty)) = self_name {
            let local = cx.declare(line, own, ty, false)?;
            prologue.push(TStmt::Let {
                local,
                init: TExpr::Local(LocalId::new(0), ty),
            });
        }
        let mut statements = body(&mut cx)?;
        statements.splice(0..0, prologue);
        let param_types: Vec<Ty> = parameters.iter().map(|(_, ty)| *ty).collect();
        let typed = TFunc::new(
            name.clone(),
            1 + parameters.len(),
            cx.ret,
            cx.locals.clone(),
            statements,
        );
        let lowered = crate::capture::lower(
            &typed,
            &cx.captured,
            &cx.environment,
            &cx.globals,
            &[],
            sigs,
        );
        sigs.register_closure(name.clone(), Rc::new(lowered));
        let ty = sigs.func_ty(param_types.clone(), cx.ret);
        Ok(TExpr::Closure {
            func: name,
            type_args: self.generic_identity(),
            captures,
            params: param_types,
            ret: cx.ret,
            ty,
            drop: String::new(),
        })
    }

    fn capture_list(&mut self, line: u32, closure: &ClosureExpr) -> CResult<Vec<ListedCapture>> {
        let mut listed = Vec::new();
        for entry in closure.captures() {
            let kind = match entry.kind() {
                CaptureKind::Weak => EnvKind::Weak,
                CaptureKind::Unowned => EnvKind::Unowned,
                CaptureKind::Strong => EnvKind::Strong,
            };
            let init = match entry.value() {
                Some(expr) => {
                    self.expected = None;
                    Some(self.value(expr)?)
                }
                None => {
                    if self.lookup(entry.name(), line).is_err() {
                        return Err(CheckError::at(
                            line,
                            format!("cannot find '{}' in scope", entry.name()),
                        ));
                    }
                    None
                }
            };
            listed.push(ListedCapture {
                name: entry.name().to_string(),
                kind,
                copy: entry.name() != "self",
                init,
            });
        }
        Ok(listed)
    }

    fn function_reference(
        &mut self,
        line: u32,
        name: &str,
        expected: Option<Ty>,
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let names: Vec<&String> = if sigs.overloads(name).is_empty() {
            sigs.function_name(name).into_iter().collect()
        } else {
            sigs.overloads(name).iter().collect()
        };
        let wanted = expected
            .map(|ty| sigs.unwrapped(ty).unwrap_or(ty))
            .and_then(|ty| sigs.func_parts(ty));
        let candidates: Vec<(&String, &FuncSig)> = names
            .into_iter()
            .filter_map(|candidate| Some((candidate, sigs.func(candidate)?)))
            .filter(|(_, sig)| {
                !sig.has_receiver()
                    && sig.params().iter().all(|param| !param.is_inout())
                    && match &wanted {
                        Some((params, ret)) => {
                            sig.params().len() == params.len()
                                && (!sig.generics().is_empty()
                                    || (sig.ret() == *ret
                                        && sig
                                            .params()
                                            .iter()
                                            .zip(params)
                                            .all(|(p, w)| p.ty() == *w)))
                        }
                        None => sig.generics().is_empty(),
                    }
            })
            .collect();
        let (callee, sig) = match candidates.as_slice() {
            [] if sigs.function_name(name).is_some() || !sigs.overloads(name).is_empty() => {
                return Err(CheckError::at(
                    line,
                    format!("no function '{name}' has the type that is expected here"),
                ));
            }
            [] => return Ok(None),
            [only] => *only,
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("ambiguous use of '{name}' as a value"),
                ));
            }
        };
        let (params, ret) = match wanted {
            Some(found) => found,
            None => (sig.params().iter().map(ParamSig::ty).collect(), sig.ret()),
        };
        let args: Vec<Arg> = sig
            .params()
            .iter()
            .enumerate()
            .map(|(index, param)| {
                Arg::new(
                    param.label().map(str::to_string),
                    Expr::new(line, ExprKind::Ident(format!("${index}"))),
                )
            })
            .collect();
        let call = Expr::new(
            line,
            ExprKind::Call {
                callee: callee.clone(),
                args,
            },
        );
        let closure = ClosureExpr::new(None, None, vec![Stmt::new(line, StmtKind::Expr(call))]);
        self.closure_value(line, &closure, Some(params), Some(ret))
            .map(Some)
    }

    fn closure_value(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        expected_params: Option<Vec<Ty>>,
        expected_ret: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        if let (Some(list), Some(tys)) = (closure.params(), &expected_params)
            && list.len() != tys.len()
        {
            return Err(CheckError::at(
                line,
                format!(
                    "this closure takes {} parameter(s), but {} are expected",
                    list.len(),
                    tys.len()
                ),
            ));
        }
        let mut parameters: Vec<(String, Ty)> = Vec::new();
        match closure.params() {
            Some(list) => {
                for (index, param) in list.iter().enumerate() {
                    let ty = match param.ty() {
                        Some(annotation) => sigs.resolve_type(annotation, &self.scope, line)?,
                        None => expected_params
                            .as_ref()
                            .and_then(|tys| tys.get(index).copied())
                            .ok_or_else(|| {
                                CheckError::at(
                                    line,
                                    format!(
                                        "cannot infer the type of '{}': write it in the closure",
                                        param.name()
                                    ),
                                )
                            })?,
                    };
                    parameters.push((param.name().to_string(), ty));
                }
            }
            None => {
                for (index, ty) in expected_params.iter().flatten().enumerate() {
                    parameters.push((format!("${index}"), *ty));
                }
            }
        }
        if let Some(tys) = &expected_params
            && tys.len() != parameters.len()
        {
            return Err(CheckError::at(
                line,
                format!(
                    "this closure takes {} parameter(s), but {} are expected",
                    parameters.len(),
                    tys.len()
                ),
            ));
        }
        let annotated = match closure.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Some(Ty::Void),
            Some(tr) => Some(sigs.resolve_type(tr, &self.scope, line)?),
            None => expected_ret,
        };
        let names = crate::free::names_in(closure.body());
        let statements = closure.body();
        let single = match statements {
            [only] => match only.kind() {
                StmtKind::Expr(expr) => Some(expr),
                _ => None,
            },
            _ => None,
        };
        let ret = annotated.unwrap_or(Ty::Void);
        if annotated.is_none() && single.is_none() && !statements.is_empty() {
            return Err(CheckError::at(
                line,
                "cannot infer the result of this closure: write '-> Type' after its parameters",
            ));
        }
        let listed = self.capture_list(line, closure)?;
        self.lift(line, &names, &parameters, ret, None, &listed, move |cx| {
            let mut body: Vec<TStmt> = Vec::new();
            if annotated.is_none() {
                if let Some(expr) = single {
                    let value = cx.expr(expr)?;
                    if value.ty() == Ty::Void {
                        body.push(TStmt::Eval(value));
                    } else {
                        cx.ret = value.ty();
                        body.push(TStmt::Return(Some(value)));
                    }
                }
                return Ok(body);
            }
            let returns_value = ret != Ty::Void;
            let last_is_value = returns_value
                && matches!(statements.last().map(Stmt::kind), Some(StmtKind::Expr(_)));
            if last_is_value {
                let (init, last) = statements.split_at(statements.len() - 1);
                body = cx.block(init)?;
                if let Some(StmtKind::Expr(expr)) = last.first().map(Stmt::kind) {
                    cx.expected = Some(ret);
                    let value = cx.value(expr)?;
                    let value = cx.coerce(line, ret, value)?;
                    body.push(TStmt::Return(Some(value)));
                }
            } else {
                body = cx.block(statements)?;
                if returns_value && !always_returns(statements) {
                    return Err(CheckError::at(
                        line,
                        "this closure must return a value on every path",
                    ));
                }
            }
            Ok(body)
        })
    }

    fn closure_into(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        accumulator: Ty,
        elem: Ty,
    ) -> CResult<TExpr> {
        let (first, second) = match closure.params() {
            Some([a, b]) => (a.name().to_string(), b.name().to_string()),
            None => ("$0".to_string(), "$1".to_string()),
            Some(_) => {
                return Err(CheckError::at(
                    line,
                    "reduce(into:) takes a closure with two parameters",
                ));
            }
        };
        let names = crate::free::names_in(closure.body());
        let parameters = vec![(first.clone(), accumulator), (second, elem)];
        let statements = closure.body();
        let listed = self.capture_list(line, closure)?;
        self.lift(
            line,
            &names,
            &parameters,
            accumulator,
            None,
            &listed,
            move |cx| {
                let copy = LocalId::new(cx.locals.len());
                cx.locals.push(accumulator);
                if let Some(scope) = cx.scopes.last_mut() {
                    scope.insert(
                        first.clone(),
                        Binding {
                            local: copy,
                            ty: accumulator,
                            mutable: true,
                        },
                    );
                }
                let mut body = vec![TStmt::Let {
                    local: copy,
                    init: TExpr::Local(LocalId::new(1), accumulator),
                }];
                body.extend(cx.block(statements)?);
                body.push(TStmt::Return(Some(TExpr::Local(copy, accumulator))));
                Ok(body)
            },
        )
    }

    fn local_signature(&self, line: u32, func: &FuncDecl) -> CResult<LocalSignature> {
        let sigs = self.sigs;
        let mut parameters = Vec::new();
        let mut labels = Vec::new();
        for param in func.params() {
            if param.is_inout() || param.is_variadic() {
                return Err(CheckError::at(
                    line,
                    "a local function cannot have an inout or a variadic parameter yet",
                ));
            }
            let ty = sigs.resolve_type(param.ty(), &self.scope, line)?;
            parameters.push((param.name().to_string(), ty));
            labels.push(param.label().map(str::to_string));
        }
        let ret = match func.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Ty::Void,
            Some(tr) => sigs.resolve_type(tr, &self.scope, line)?,
            None => Ty::Void,
        };
        Ok((parameters, labels, ret))
    }

    fn local_function(&mut self, line: u32, func: &FuncDecl) -> CResult<TStmt> {
        if !func.generics().is_empty() {
            return Ok(TStmt::Block(Vec::new()));
        }
        let (parameters, labels, ret) = self.local_signature(line, func)?;
        let (closure, own_ty) = self.lift_local_function(line, func, &parameters, ret)?;
        let hoisted = self
            .scopes
            .last()
            .and_then(|scope| scope.get(func.name()))
            .map(|binding| binding.local)
            .filter(|local| self.hoisted.contains(local));
        if let Some(local) = hoisted {
            return Ok(TStmt::Assign {
                local,
                value: closure,
            });
        }
        let local = self.declare(line, func.name(), own_ty, false)?;
        self.labels.insert(local, labels);
        Ok(TStmt::Let {
            local,
            init: closure,
        })
    }

    fn lift_local_function(
        &mut self,
        line: u32,
        func: &FuncDecl,
        parameters: &[(String, Ty)],
        ret: Ty,
    ) -> CResult<(TExpr, Ty)> {
        let sigs = self.sigs;
        let own_ty = sigs.func_ty(parameters.iter().map(|(_, ty)| *ty).collect(), ret);
        let names = crate::free::names_in(func.body());
        let body = func.body();
        let closure = self.lift(
            line,
            &names,
            parameters,
            ret,
            Some((func.name(), own_ty)),
            &[],
            |cx| {
                let statements = cx.block(body)?;
                if ret != Ty::Void && !always_returns(body) {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "function '{}' must return a value on every path",
                            func.name()
                        ),
                    ));
                }
                Ok(statements)
            },
        )?;
        Ok((closure, own_ty))
    }

    fn extend_with_template_names(&self, names: &mut Vec<String>) {
        let mut index = 0;
        while index < names.len() {
            let name = names[index].clone();
            index += 1;
            if let Some((_, template)) = self.templates.iter().rev().find(|(n, _)| *n == name) {
                for inner in crate::free::names_in(template.body()) {
                    if !names.contains(&inner) {
                        names.push(inner);
                    }
                }
            }
        }
    }

    fn template_call(
        &mut self,
        line: u32,
        func: Rc<FuncDecl>,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let name = func.name().to_string();
        let outer: Vec<String> = {
            let mut found: Vec<(usize, String)> = self
                .scope
                .iter()
                .filter_map(|(n, ty)| match ty {
                    Ty::Param(index) => Some((*index, n.clone())),
                    _ => None,
                })
                .collect();
            found.sort_by_key(|(index, _)| *index);
            found.dedup_by_key(|(index, _)| *index);
            found.into_iter().map(|(_, n)| n).collect()
        };
        let count = outer.len();
        let mut pattern_scope = self.scope.clone();
        pattern_scope.retain(|(n, _)| !func.generics().contains(n));
        for (index, generic) in func.generics().iter().enumerate() {
            pattern_scope.push((generic.clone(), Ty::Param(count + index)));
        }
        let mut params = Vec::new();
        for param in func.params() {
            params.push(ParamSig::new(
                param.label().map(str::to_string),
                sigs.resolve_type(param.ty(), &pattern_scope, line)?,
            ));
        }
        let ret = match func.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Ty::Void,
            Some(tr) => sigs.resolve_type(tr, &pattern_scope, line)?,
            None => Ty::Void,
        };
        let mut generics = outer.clone();
        generics.extend(func.generics().iter().cloned());
        let mut bounds: Vec<Vec<String>> = vec![Vec::new(); count];
        bounds.extend((0..func.generics().len()).map(|i| sigs.expanded_bound(func.bound(i))));
        let sig = FuncSig::new(generics.clone(), bounds, params, ret);
        if args.len() != sig.params().len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' takes {} argument(s), but {} were given",
                    sig.params().len(),
                    args.len()
                ),
            ));
        }
        let checked = self.check_values(line, &sig, sig.params(), args, Vec::new())?;
        let mut prebound: Vec<Option<Ty>> = (0..count).map(|i| Some(Ty::Param(i))).collect();
        prebound.resize(generics.len(), None);
        let type_args = match explicit {
            Some(given) => {
                let mut all: Vec<Ty> = (0..count).map(Ty::Param).collect();
                all.extend(self.explicit_args(line, &name, func.generics().len(), given)?);
                all
            }
            None => {
                let patterns: Vec<Ty> = sig.params().iter().map(ParamSig::ty).collect();
                let context = expected.map(|e| (sig.ret(), e));
                self.infer_from(
                    prebound, line, &name, &generics, &patterns, &checked, context,
                )?
            }
        };
        if let Some((ty, protocol)) =
            sigs.unsatisfied_bound(sig.bounds(), &type_args, &self.bounds, &self.extra_bounds)
        {
            return Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{name}'",
                    self.name_of(ty)
                ),
            ));
        }
        let saved = self.scope.clone();
        self.scope.retain(|(n, _)| !func.generics().contains(n));
        for (generic, ty) in func.generics().iter().zip(&type_args[count..]) {
            self.scope.push((generic.clone(), *ty));
        }
        let instance = self.template_instance(line, &func, checked);
        self.scope = saved;
        instance
    }

    fn template_instance(
        &mut self,
        line: u32,
        func: &FuncDecl,
        checked: Vec<TExpr>,
    ) -> CResult<TExpr> {
        let (parameters, _, ret) = self.local_signature(line, func)?;
        let mut args = Vec::with_capacity(checked.len());
        for ((_, wanted), value) in parameters.iter().zip(checked) {
            args.push(self.coerce(line, *wanted, value)?);
        }
        let (closure, _) = self.lift_local_function(line, func, &parameters, ret)?;
        Ok(TExpr::CallValue {
            params: parameters.iter().map(|(_, ty)| *ty).collect(),
            func: Box::new(closure),
            args,
            ret,
        })
    }

    fn call_value(
        &mut self,
        line: u32,
        callee: &str,
        binding: Binding,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let labels = self.labels.get(&binding.local).cloned();
        let target = TExpr::Local(binding.local, binding.ty);
        self.apply_value(line, callee, target, labels, args)
    }

    fn apply_value(
        &mut self,
        line: u32,
        callee: &str,
        target: TExpr,
        labels: Option<Vec<Option<String>>>,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let Some((params, ret)) = sigs.func_parts(target.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} is not a function", self.name_of(target.ty())),
            ));
        };
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{callee}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut checked = Vec::with_capacity(args.len());
        for (index, (arg, param)) in args.iter().zip(&params).enumerate() {
            let wanted = labels
                .as_ref()
                .and_then(|l| l.get(index).cloned())
                .unwrap_or(None);
            self.expect_label(line, arg, wanted.as_deref())?;
            self.expected = Some(*param);
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, *param, value)?);
        }
        Ok(TExpr::CallValue {
            func: Box::new(target),
            args: checked,
            params,
            ret,
        })
    }

    fn tuple_literal(
        &mut self,
        line: u32,
        items: &[Expr],
        labels: &[Option<String>],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let hint = expected
            .and_then(|ty| self.sigs.tuple_elements(ty))
            .filter(|elements| elements.len() == items.len());
        let mut final_labels = labels.to_vec();
        if hint.is_some()
            && let Some(wanted) = expected.and_then(|ty| self.sigs.tuple_labels(ty))
        {
            for (written, declared) in labels.iter().zip(&wanted) {
                if let (Some(a), Some(b)) = (written, declared)
                    && a != b
                {
                    return Err(CheckError::at(
                        line,
                        format!("the tuple label '{a}' does not match the expected label '{b}'"),
                    ));
                }
            }
            final_labels = wanted;
        }
        let mut values = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            self.expected = hint.as_ref().map(|h| h[index]);
            let mut value = self.value(item)?;
            if let Some(h) = &hint {
                value = self.coerce(item.line(), h[index], value)?;
            }
            values.push(value);
        }
        let ty = self.sigs.tuple_of_labeled(
            values.iter().map(TExpr::ty).collect(),
            &final_labels,
            line,
        )?;
        Ok(TExpr::StructInit { ty, args: values })
    }

    fn assign_tuple(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ExprKind::Tuple(targets, _) = target.kind() else {
            return Ok(());
        };
        if op.is_some() {
            return Err(CheckError::at(
                line,
                "a tuple can only be assigned with '=', not with a compound operator",
            ));
        }
        let held = self.value(value)?;
        let Some(elements) = self.sigs.tuple_elements(held.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} is not a tuple", self.name_of(held.ty())),
            ));
        };
        if elements.len() != targets.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "this assigns {} element(s), but the tuple has {}",
                    targets.len(),
                    elements.len()
                ),
            ));
        }
        let name = format!("$assign{}", self.locals.len());
        let local = self.declare(line, &name, held.ty(), false)?;
        out.push(TStmt::Let { local, init: held });
        for (index, place) in targets.iter().enumerate() {
            if matches!(place.kind(), ExprKind::Ident(n) if n == "_") {
                continue;
            }
            let part = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(Expr::new(line, ExprKind::Ident(name.clone()))),
                    name: index.to_string(),
                },
            );
            out.push(self.assign(line, place, None, &part)?);
        }
        Ok(())
    }

    fn let_tuple(
        &mut self,
        line: u32,
        names: &[Option<String>],
        mutable: bool,
        init: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let value = self.value(init)?;
        let Some(elements) = self.sigs.tuple_elements(value.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} is not a tuple", self.name_of(value.ty())),
            ));
        };
        if elements.len() != names.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "this pattern names {} element(s), but the tuple has {}",
                    names.len(),
                    elements.len()
                ),
            ));
        }
        let ty = value.ty();
        let held = self.temp(ty);
        out.push(TStmt::Let {
            local: held,
            init: value,
        });
        for (index, (name, element)) in names.iter().zip(&elements).enumerate() {
            let Some(name) = name else { continue };
            let local = self.declare(line, name, *element, mutable)?;
            out.push(TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(held, ty)),
                    index,
                    ty: *element,
                },
            });
        }
        Ok(())
    }

    fn array_literal(&mut self, line: u32, items: &[Expr], expected: Option<Ty>) -> CResult<TExpr> {
        if let Some(ty) = expected
            && self.sigs.is_set(ty)
        {
            return self.set_literal(line, items, ty);
        }
        let mut element = expected.and_then(|ty| self.sigs.array_element(ty));
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            self.expected = element;
            let mut value = self.value(item)?;
            match element {
                Some(ty) => value = self.coerce(item.line(), ty, value)?,
                None => element = Some(value.ty()),
            }
            values.push(value);
        }
        let Some(element) = element else {
            return Err(CheckError::at(
                line,
                "an empty array needs a type from its context, such as 'let x: [Int] = []'",
            ));
        };
        let ty = self.sigs.array_of(element, line)?;
        let count = i64::try_from(values.len()).unwrap_or(i64::MAX);
        let buffer = TExpr::ArrayOp {
            op: ArrayOp::Buffer,
            elem: element,
            args: values,
            ty: Ty::Int,
        };
        Ok(self
            .sigs
            .construct(ty, vec![TExpr::Int(count), TExpr::Int(count), buffer]))
    }

    fn has_subscript_accessor(&mut self, ty: Ty, name: &str) -> bool {
        let sigs = self.sigs;
        if sigs.resolve_method(ty, name).is_some()
            || sigs.extension_method(ty, name, &self.bounds).is_some()
        {
            return true;
        }
        let bound = self.bound_of(ty);
        self.property_requirement(ty, name)
            || !sigs
                .method_candidates(ty, name, &bound, &self.bounds)
                .is_empty()
    }

    fn takes_user_subscript(&mut self, ty: Ty, index: &Expr) -> bool {
        let sigs = self.sigs;
        let builtin =
            ty == Ty::Str || sigs.array_element(ty).is_some() || sigs.table_parts(ty).is_some();
        let labeled = matches!(index.kind(), ExprKind::Tuple(_, labels) if labels.iter().any(Option::is_some));
        (!builtin || labeled) && self.has_subscript_accessor(ty, "$get_subscript")
    }

    fn subscript_arguments(index: &Expr) -> Vec<Arg> {
        match index.kind() {
            ExprKind::Tuple(items, _) if items.is_empty() => Vec::new(),
            ExprKind::Tuple(items, labels) => items
                .iter()
                .zip(labels)
                .map(|(item, label)| Arg::new(label.clone(), item.clone()))
                .collect(),
            _ => vec![Arg::new(None, index.clone())],
        }
    }

    fn subscript_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Index { base, index } = target.kind() else {
            return Ok(None);
        };
        if let Some(getter) = self.static_getter(base, "subscript") {
            let setter = getter.replace(".$sget_", ".$sset_");
            if self.sigs.func(&setter).is_none() {
                return Err(CheckError::at(
                    line,
                    "cannot assign through a static subscript: it is get-only",
                ));
            }
            let new_value = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(target.clone()),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let mut args = Self::subscript_arguments(index);
            args.push(Arg::new(None, new_value));
            let call = self.call(line, &setter, &args, None)?;
            return Ok(Some(TStmt::Eval(call)));
        }
        let Ok(subject) = self.value(base) else {
            return Ok(None);
        };
        if !self.takes_user_subscript(subject.ty(), index) {
            return Ok(None);
        }
        if !self.has_subscript_accessor(subject.ty(), "$set_subscript") {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot assign through the subscript of {}: it is get-only",
                    self.name_of(subject.ty())
                ),
            ));
        }
        let new_value = match op {
            None => value.clone(),
            Some(op) => Expr::new(
                line,
                ExprKind::Binary {
                    op,
                    lhs: Box::new(target.clone()),
                    rhs: Box::new(value.clone()),
                },
            ),
        };
        let mut args = Self::subscript_arguments(index);
        args.push(Arg::new(None, new_value));
        let call = Expr::new(
            line,
            ExprKind::MemberCall {
                base: base.clone(),
                name: "$set_subscript".to_string(),
                args,
            },
        );
        self.expr_stmt(&call).map(Some)
    }

    fn subscript(&mut self, line: u32, base: &Expr, index: &Expr) -> CResult<TExpr> {
        if let Some(getter) = self.static_getter(base, "subscript") {
            let args = Self::subscript_arguments(index);
            return self.call(line, &getter, &args, None);
        }
        let array = self.value(base)?;
        if self.takes_user_subscript(array.ty(), index) {
            let args = Self::subscript_arguments(index);
            return self.method_call(line, base, "$get_subscript", &args, None, None);
        }
        if array.ty() == Ty::Str {
            return self.string_subscript(array, index);
        }
        if let Some((key, value)) = self.sigs.table_parts(array.ty())
            && !self.sigs.is_set(array.ty())
        {
            return self.lookup_entry(line, array, key, value, index, None);
        }
        let Some(elem) = self.sigs.array_element(array.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} cannot be subscripted", self.name_of(array.ty())),
            ));
        };
        let position = self.int_value(index)?;
        Ok(TExpr::ArrayOp {
            op: ArrayOp::Get,
            elem,
            args: vec![array, position],
            ty: elem,
        })
    }

    fn dict_literal(
        &mut self,
        line: u32,
        pairs: &[(Expr, Expr)],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let hint = expected
            .and_then(|ty| self.sigs.table_parts(ty))
            .filter(|_| expected.is_some_and(|ty| !self.sigs.is_set(ty)));
        let mut key = hint.map(|(key, _)| key);
        let mut value = hint.map(|(_, value)| value);
        let mut entries = Vec::with_capacity(pairs.len());
        for (key_expr, value_expr) in pairs {
            self.expected = key;
            let mut k = self.value(key_expr)?;
            match key {
                Some(ty) => k = self.coerce(key_expr.line(), ty, k)?,
                None => key = Some(k.ty()),
            }
            self.expected = value;
            let mut v = self.value(value_expr)?;
            match value {
                Some(ty) => v = self.coerce(value_expr.line(), ty, v)?,
                None => value = Some(v.ty()),
            }
            entries.push((k, v));
        }
        let (Some(key), Some(value)) = (key, value) else {
            return Err(CheckError::at(
                line,
                "an empty dictionary needs a type from its context, such as 'let x: [String: Int] = [:]'",
            ));
        };
        let ty = self.sigs.dictionary_of(key, value, line)?;
        let mut table = empty_table(self.sigs, ty);
        for (k, v) in entries {
            table = table_op(DictOp::Set, key, value, vec![table, k, v], ty);
        }
        Ok(table)
    }

    fn set_literal(&mut self, line: u32, items: &[Expr], ty: Ty) -> CResult<TExpr> {
        let (element, _) = self
            .sigs
            .table_parts(ty)
            .ok_or_else(|| CheckError::at(line, "internal error: not a set"))?;
        let mut table = empty_table(self.sigs, ty);
        for item in items {
            self.expected = Some(element);
            let value = self.value(item)?;
            let value = self.coerce(item.line(), element, value)?;
            table = table_op(DictOp::Set, element, Ty::Void, vec![table, value], ty);
        }
        Ok(table)
    }

    fn lookup_entry(
        &mut self,
        line: u32,
        table: TExpr,
        key: Ty,
        value: Ty,
        key_expr: &Expr,
        default: Option<&Expr>,
    ) -> CResult<TExpr> {
        self.expected = Some(key);
        let wanted = self.value(key_expr)?;
        let wanted = self.coerce(line, key, wanted)?;
        let ty = table.ty();
        let held = self.temp(ty);
        let at = self.temp(Ty::Int);
        let found = table_op(
            DictOp::Find,
            key,
            value,
            vec![
                TExpr::Bind {
                    local: held,
                    init: Box::new(table),
                },
                wanted,
            ],
            Ty::Int,
        );
        let missing = compare(
            BinOp::Lt,
            TExpr::Bind {
                local: at,
                init: Box::new(found),
            },
            TExpr::Int(0),
        );
        let stored = table_op(
            DictOp::Value,
            key,
            value,
            vec![local(held, ty), local(at, Ty::Int)],
            value,
        );
        match default {
            None => {
                let optional = self.sigs.optional_of(value)?;
                Ok(TExpr::Select {
                    cond: Box::new(missing),
                    then: Box::new(self.none_of(optional)),
                    otherwise: Box::new(TExpr::StructInit {
                        ty: optional,
                        args: vec![TExpr::Int(SOME_CASE as i64), stored],
                    }),
                    ty: optional,
                })
            }
            Some(default) => {
                self.expected = Some(value);
                let fallback = self.value(default)?;
                let fallback = self.coerce(line, value, fallback)?;
                Ok(TExpr::Select {
                    cond: Box::new(missing),
                    then: Box::new(fallback),
                    otherwise: Box::new(stored),
                    ty: value,
                })
            }
        }
    }

    fn for_pair(
        &mut self,
        line: u32,
        key_name: &str,
        value_name: &str,
        iter: &Expr,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let table = self.value(iter)?;
        if let Some(element) = self.sigs.array_element(table.ty())
            && let Some(parts) = self.sigs.tuple_elements(element)
            && parts.len() == 2
        {
            return self.for_tuples(line, key_name, value_name, table, element, &parts, body);
        }
        match self.sigs.table_parts(table.ty()) {
            Some((key, value)) if !self.sigs.is_set(table.ty()) => {
                self.for_table(line, table, key, value, key_name, Some(value_name), body)
            }
            _ => Err(CheckError::at(
                line,
                "a loop over (a, b) needs a dictionary or an array of pairs",
            )),
        }
    }

    fn is_lazy(&self, ty: Ty) -> bool {
        self.sigs.is_instance_of(ty, LAZY_SEQUENCE)
    }

    fn library_call(
        &mut self,
        line: u32,
        callee: &str,
        shown: &str,
        mut leading: Vec<TExpr>,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let sig = sigs
            .func(callee)
            .ok_or_else(|| CheckError::at(line, "internal error: the library source is missing"))?;
        let params = &sig.params()[leading.len()..];
        let implicit = params.len() == 1 && args.is_empty() && callee.ends_with("DropFirst")
            || params.len() == 1 && args.is_empty() && callee.ends_with("DropLast");
        if implicit {
            leading.push(TExpr::Int(1));
            return self.finish_call(line, callee, sig, leading, None, None);
        }
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{shown}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let checked = self.check_values(line, sig, params, args, leading)?;
        self.finish_call(line, callee, sig, checked, None, None)
    }

    fn array_library_method(
        &mut self,
        line: u32,
        receiver: &TExpr,
        name: &str,
        args: &[Arg],
    ) -> CResult<Option<TExpr>> {
        let label = args.first().and_then(Arg::label);
        let callee = match (name, label) {
            ("prefix", None) => "_arrayPrefix",
            ("prefix", Some("while")) => "_arrayPrefixWhile",
            ("suffix", None) => "_arraySuffix",
            ("dropFirst", None) => "_arrayDropFirst",
            ("dropLast", None) => "_arrayDropLast",
            ("reversed", None) => "_arrayReversed",
            ("drop", Some("while")) => "_arrayDropWhile",
            _ => return Ok(None),
        };
        self.library_call(line, callee, name, vec![receiver.clone()], args)
            .map(Some)
    }

    fn lazy_of(&mut self, line: u32, base: &Expr) -> CResult<TExpr> {
        let source = if matches!(base.kind(), ExprKind::Range { .. }) {
            self.sequence_array(line, base)?
        } else {
            let value = self.value(base)?;
            match self.array_of_value(line, value.clone())? {
                Some(array) => array,
                None => return self.field_of(line, value, "lazy"),
            }
        };
        self.library_call(line, "_lazyArray", "lazy", vec![source], &[])
    }

    fn array_of_value(&mut self, line: u32, value: TExpr) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let ty = value.ty();
        if sigs.array_element(ty).is_some() {
            return Ok(Some(value));
        }
        if ty == Ty::Str {
            return Ok(Some(TExpr::Call {
                callee: CHARACTERS.to_string(),
                type_args: vec![Ty::Str],
                args: vec![value],
                ret: sigs.array_of(Ty::Char, line)?,
            }));
        }
        if let Some((key, entry)) = sigs.table_parts(ty) {
            let (callee, element) = if sigs.is_set(ty) {
                (KEYS, key)
            } else {
                (ENTRIES, sigs.tuple_of(vec![key, entry], line)?)
            };
            return Ok(Some(TExpr::Call {
                callee: callee.to_string(),
                type_args: vec![ty],
                args: vec![value],
                ret: sigs.array_of(element, line)?,
            }));
        }
        Ok(None)
    }

    fn lazy_for(&mut self, line: u32, var: &str, sequence: TExpr, body: &[Stmt]) -> CResult<TStmt> {
        let held = self.declare(line, "$sequence", sequence.ty(), false)?;
        let iterator = Expr::new(
            line,
            ExprKind::MemberCall {
                base: Box::new(Expr::new(line, ExprKind::Ident("$sequence".to_string()))),
                name: "make".to_string(),
                args: Vec::new(),
            },
        );
        let next = Expr::new(
            line,
            ExprKind::Apply {
                func: Box::new(Expr::new(line, ExprKind::Ident("$iterator".to_string()))),
                args: Vec::new(),
            },
        );
        let rewritten = [
            Stmt::new(
                line,
                StmtKind::Let {
                    name: "$iterator".to_string(),
                    mutable: false,
                    ty: None,
                    init: Some(iterator),
                },
            ),
            Stmt::new(
                line,
                StmtKind::WhileConds {
                    conditions: vec![Condition::Let {
                        name: var.to_string(),
                        mutable: false,
                        value: next,
                    }],
                    body: body.to_vec(),
                },
            ),
        ];
        let mut lowered = vec![TStmt::Let {
            local: held,
            init: sequence,
        }];
        for stmt in &rewritten {
            self.lower_stmt(stmt, &mut lowered)?;
        }
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: lowered,
            else_body: Vec::new(),
        })
    }

    fn sequence_array(&mut self, line: u32, expr: &Expr) -> CResult<TExpr> {
        let sigs = self.sigs;
        let converted = |callee: &str, source: TExpr, element: Ty| -> CResult<TExpr> {
            Ok(TExpr::Call {
                callee: callee.to_string(),
                type_args: vec![source.ty()],
                args: vec![source],
                ret: sigs.array_of(element, line)?,
            })
        };
        if let ExprKind::Range { lo, hi, inclusive } = expr.kind() {
            let lo = self.int_value(lo)?;
            let mut hi = self.int_value(hi)?;
            if *inclusive {
                hi = compare(BinOp::Add, hi, TExpr::Int(1));
            }
            return Ok(TExpr::Call {
                callee: RANGE.to_string(),
                type_args: vec![Ty::Int],
                args: vec![lo, hi],
                ret: sigs.array_of(Ty::Int, line)?,
            });
        }
        let value = self.value(expr)?;
        let ty = value.ty();
        if sigs.array_element(ty).is_some() {
            return Ok(value);
        }
        if ty == Ty::Str {
            return Ok(TExpr::Call {
                callee: CHARACTERS.to_string(),
                type_args: vec![Ty::Str],
                args: vec![value],
                ret: sigs.array_of(Ty::Char, line)?,
            });
        }
        if let Some((key, entry)) = sigs.table_parts(ty) {
            if sigs.is_set(ty) {
                return converted(KEYS, value, key);
            }
            let pair = sigs.tuple_of(vec![key, entry], line)?;
            return converted(ENTRIES, value, pair);
        }
        Err(CheckError::at(line, "zip takes two sequences"))
    }

    #[allow(clippy::too_many_arguments)]
    fn zip_call(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let sigs = self.sigs;
        let [left, right] = args else {
            return Err(CheckError::at(line, "zip takes two sequences"));
        };
        if left.label().is_some() || right.label().is_some() {
            return Err(CheckError::at(line, "zip takes two unlabeled sequences"));
        }
        let first = self.sequence_array(line, left.value())?;
        let second = self.sequence_array(line, right.value())?;
        let (Some(a), Some(b)) = (
            sigs.array_element(first.ty()),
            sigs.array_element(second.ty()),
        ) else {
            return Err(CheckError::at(line, "zip takes two sequences"));
        };
        let tuple = sigs.tuple_of(vec![a, b], line)?;
        let ret = sigs.array_of(tuple, line)?;
        Ok(TExpr::Call {
            callee: ZIP.to_string(),
            type_args: vec![first.ty(), second.ty()],
            args: vec![first, second],
            ret,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn for_tuples(
        &mut self,
        line: u32,
        first_name: &str,
        second_name: &str,
        array: TExpr,
        element: Ty,
        parts: &[Ty],
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let array_ty = array.ty();
        let held = self.temp(array_ty);
        let position = self.temp(Ty::Int);
        let item = self.temp(element);
        self.scopes.push(HashMap::new());
        let result = self
            .declare(line, first_name, parts[0], false)
            .and_then(|first| {
                let second = self.declare(line, second_name, parts[1], false)?;
                let mut stmts = vec![
                    TStmt::Let {
                        local: item,
                        init: TExpr::ArrayOp {
                            op: ArrayOp::Get,
                            elem: element,
                            args: vec![
                                TExpr::Local(held, array_ty),
                                TExpr::Local(position, Ty::Int),
                            ],
                            ty: element,
                        },
                    },
                    TStmt::Let {
                        local: first,
                        init: TExpr::Field {
                            base: Box::new(TExpr::Local(item, element)),
                            index: 0,
                            ty: parts[0],
                        },
                    },
                    TStmt::Let {
                        local: second,
                        init: TExpr::Field {
                            base: Box::new(TExpr::Local(item, element)),
                            index: 1,
                            ty: parts[1],
                        },
                    },
                    step(position),
                ];
                stmts.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
                Ok(TStmt::While {
                    cond: compare(
                        BinOp::Lt,
                        local(position, Ty::Int),
                        array_count(held, array_ty),
                    ),
                    body: stmts,
                })
            });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: array,
                },
                TStmt::Let {
                    local: position,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn for_table(
        &mut self,
        line: u32,
        table: TExpr,
        key: Ty,
        value: Ty,
        key_name: &str,
        value_name: Option<&str>,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let ty = table.ty();
        let held = self.temp(ty);
        let position = self.temp(Ty::Int);
        let index = self.temp(Ty::Int);
        self.scopes.push(HashMap::new());
        let result = self
            .declare(line, key_name, key, false)
            .and_then(|key_local| {
                let value_local = match value_name {
                    Some(name) => Some(self.declare(line, name, value, false)?),
                    None => None,
                };
                let entry = |op: DictOp, ty_of: Ty| {
                    table_op(
                        op,
                        key,
                        value,
                        vec![local(held, ty), local(index, Ty::Int)],
                        ty_of,
                    )
                };
                let mut inner = vec![TStmt::Let {
                    local: key_local,
                    init: entry(DictOp::Key, key),
                }];
                if let Some(value_local) = value_local {
                    inner.push(TStmt::Let {
                        local: value_local,
                        init: entry(DictOp::Value, value),
                    });
                }
                inner.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
                Ok(TStmt::While {
                    cond: compare(
                        BinOp::Lt,
                        local(position, Ty::Int),
                        TExpr::Field {
                            base: Box::new(local(held, ty)),
                            index: DICT_USED,
                            ty: Ty::Int,
                        },
                    ),
                    body: vec![
                        TStmt::Let {
                            local: index,
                            init: local(position, Ty::Int),
                        },
                        step(position),
                        TStmt::If {
                            cond: entry(DictOp::Live, Ty::Bool),
                            then_body: inner,
                            else_body: Vec::new(),
                        },
                    ],
                })
            });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: table,
                },
                TStmt::Let {
                    local: position,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    fn collection_init(
        &mut self,
        line: u32,
        name: &str,
        explicit: Option<&[TypeRef]>,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let declared = match explicit {
            Some(list) if !list.is_empty() => Some(sigs.resolve_type(
                &TypeRef::new(name.to_string(), list.to_vec()),
                &self.scope,
                line,
            )?),
            _ => None,
        };
        let fits = |ty: Ty| match name {
            SET => sigs.is_set(ty),
            DICTIONARY => sigs.table_parts(ty).is_some() && !sigs.is_set(ty),
            _ => sigs.array_element(ty).is_some(),
        };
        let contextual = declared.or_else(|| expected.filter(|ty| fits(*ty)));
        let unlabeled = |arg: &Arg| arg.label().is_none();
        match (name, args) {
            (DICTIONARY, []) => {
                let ty = contextual.ok_or_else(|| {
                    CheckError::at(
                        line,
                        "Dictionary needs its key and value types, such as '[String: Int]()'",
                    )
                })?;
                Ok(empty_table(sigs, ty))
            }
            (DICTIONARY, [pairs]) if pairs.label() == Some("uniqueKeysWithValues") => {
                let hint = contextual
                    .and_then(|ty| sigs.table_parts(ty))
                    .map(|(key, value)| sigs.tuple_of(vec![key, value], line))
                    .transpose()?
                    .map(|tuple| sigs.array_of(tuple, line))
                    .transpose()?;
                self.expected = hint;
                let source = self.value(pairs.value())?;
                let parts = sigs
                    .array_element(source.ty())
                    .and_then(|element| sigs.tuple_elements(element))
                    .filter(|parts| parts.len() == 2);
                let Some(parts) = parts else {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "uniqueKeysWithValues needs an array of pairs, but found {}",
                            self.name_of(source.ty())
                        ),
                    ));
                };
                let ret = sigs.dictionary_of(parts[0], parts[1], line)?;
                Ok(TExpr::Call {
                    callee: FROM_PAIRS.to_string(),
                    type_args: vec![source.ty()],
                    args: vec![source],
                    ret,
                })
            }
            (DICTIONARY, [grouping, by])
                if grouping.label() == Some("grouping") && by.label() == Some("by") =>
            {
                self.expected = None;
                let source = self.value(grouping.value())?;
                let Some(element) = sigs.array_element(source.ty()) else {
                    return Err(CheckError::at(
                        line,
                        format!("cannot group {}", self.name_of(source.ty())),
                    ));
                };
                let function = self.callable(line, by, vec![element], None)?;
                let function_ty = function.ty();
                let Some((_, key)) = sigs.func_parts(function_ty) else {
                    return Err(CheckError::at(line, "internal error: not a function"));
                };
                let groups = sigs.array_of(element, line)?;
                let ret = sigs.dictionary_of(key, groups, line)?;
                Ok(TExpr::Call {
                    callee: EntryOp::Grouping.callee().to_string(),
                    type_args: vec![source.ty(), function_ty],
                    args: vec![source, function],
                    ret,
                })
            }
            (DICTIONARY, _) => Err(CheckError::at(
                line,
                "Dictionary takes no arguments, or 'grouping:' and 'by:'",
            )),
            (SET, []) => {
                let ty = contextual.ok_or_else(|| {
                    CheckError::at(line, "Set needs its element type, such as 'Set<Int>()'")
                })?;
                Ok(empty_table(sigs, ty))
            }
            (ARRAY, []) => {
                let ty = contextual.ok_or_else(|| {
                    CheckError::at(line, "Array needs its element type, such as '[Int]()'")
                })?;
                let element = self.array_target(line, ty)?;
                Ok(empty_array(sigs, ty, element))
            }
            (SET | ARRAY, [arg]) if unlabeled(arg) => {
                let hint = contextual.and_then(|ty| match name {
                    SET => sigs.table_parts(ty).map(|(element, _)| element),
                    _ => sigs.array_element(ty),
                });
                self.expected = match hint {
                    Some(element) => Some(sigs.array_of(element, line)?),
                    None => None,
                };
                let source = self.value(arg.value())?;
                self.collection_from(line, name, source, contextual)
            }
            (ARRAY, [value, count])
                if unlabeled(value)
                    || (value.label() == Some("repeating") && count.label() == Some("count")) =>
            {
                if value.label() != Some("repeating") || count.label() != Some("count") {
                    return Err(CheckError::at(
                        line,
                        "Array takes 'repeating:' and 'count:'",
                    ));
                }
                let hint = contextual.and_then(|ty| sigs.array_element(ty));
                self.expected = hint;
                let mut fill = self.value(value.value())?;
                let element = match hint {
                    Some(element) => {
                        fill = self.coerce(line, element, fill)?;
                        element
                    }
                    None => fill.ty(),
                };
                let ty = sigs.array_of(element, line)?;
                let total = self.int_value(count.value())?;
                Ok(TExpr::Call {
                    callee: REPEATING.to_string(),
                    type_args: vec![ty],
                    args: vec![fill, total],
                    ret: ty,
                })
            }
            (SET, _) => Err(CheckError::at(
                line,
                "Set takes one sequence of its elements",
            )),
            _ => Err(CheckError::at(
                line,
                "Array takes a set or an array, or 'repeating:' and 'count:'",
            )),
        }
    }

    fn collection_from(
        &mut self,
        line: u32,
        name: &str,
        source: TExpr,
        contextual: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let source = if self.is_lazy(source.ty()) {
            self.library_call(line, "_lazyToArray", name, vec![source], &[])?
        } else {
            source
        };
        let ty = source.ty();
        if name == SET {
            if sigs.is_set(ty) {
                return self.coerce(line, contextual.unwrap_or(ty), source);
            }
            let Some(element) = sigs.array_element(ty) else {
                return Err(CheckError::at(
                    line,
                    format!("Set cannot be built from {}", self.name_of(ty)),
                ));
            };
            let set = sigs.set_of(element, line)?;
            let built = TExpr::Call {
                callee: TO_SET.to_string(),
                type_args: vec![ty],
                args: vec![source],
                ret: set,
            };
            return self.coerce(line, contextual.unwrap_or(set), built);
        }
        if sigs.array_element(ty).is_some() {
            return self.coerce(line, contextual.unwrap_or(ty), source);
        }
        if let Some((element, _)) = sigs.table_parts(ty).filter(|_| sigs.is_set(ty)) {
            let array = sigs.array_of(element, line)?;
            let listing = TExpr::Call {
                callee: KEYS.to_string(),
                type_args: vec![ty],
                args: vec![source],
                ret: array,
            };
            return self.coerce(line, contextual.unwrap_or(array), listing);
        }
        Err(CheckError::at(
            line,
            format!("Array cannot be built from {}", self.name_of(ty)),
        ))
    }

    fn set_operand(
        &mut self,
        line: u32,
        name: &str,
        label: Option<&str>,
        ty: Ty,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let usage = match label {
            Some(label) => format!("'{name}' takes one set with the label '{label}:'"),
            None => format!("'{name}' takes one unlabeled set"),
        };
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label() != label {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(ty);
        let other = self.value(arg.value())?;
        self.coerce(line, ty, other)
    }

    fn is_entry_closure(&self, name: &str, args: &[Arg]) -> bool {
        match (name, args) {
            ("mapValues" | "filter" | "forEach" | "allSatisfy", [_]) => true,
            ("contains", [arg]) => {
                arg.label() == Some("where") || matches!(arg.value().kind(), ExprKind::Closure(_))
            }
            _ => false,
        }
    }

    fn dictionary_closure(
        &mut self,
        line: u32,
        receiver: TExpr,
        key: Ty,
        value: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let table = receiver.ty();
        let (op, params, expected_ret) = match name {
            "mapValues" => (EntryOp::MapValues, vec![value], None),
            "filter" => (EntryOp::Filter, vec![key, value], Some(Ty::Bool)),
            "forEach" => (EntryOp::ForEach, vec![key, value], Some(Ty::Void)),
            "allSatisfy" => (EntryOp::AllSatisfy, vec![key, value], Some(Ty::Bool)),
            _ => (EntryOp::ContainsWhere, vec![key, value], Some(Ty::Bool)),
        };
        if name != "contains" && args[0].label().is_some() {
            return Err(CheckError::at(line, format!("'{name}' takes a closure")));
        }
        let function = self.callable(line, &args[0], params, expected_ret)?;
        let function_ty = function.ty();
        let Some((_, result)) = sigs.func_parts(function_ty) else {
            return Err(CheckError::at(line, "internal error: not a function"));
        };
        let ret = match op {
            EntryOp::MapValues => {
                if result == Ty::Void {
                    return Err(CheckError::at(
                        line,
                        "mapValues needs a closure that returns a value",
                    ));
                }
                sigs.dictionary_of(key, result, line)?
            }
            EntryOp::Filter => table,
            EntryOp::ForEach => Ty::Void,
            _ => Ty::Bool,
        };
        Ok(TExpr::Call {
            callee: op.callee().to_string(),
            type_args: vec![table, function_ty],
            args: vec![receiver, function],
            ret,
        })
    }

    fn set_closure_name(&self, name: &str, args: &[Arg]) -> bool {
        match (name, args) {
            ("map" | "filter" | "forEach" | "allSatisfy" | "compactMap" | "flatMap", [_])
            | ("reduce", [_, _]) => true,
            ("sorted" | "min" | "max", []) => true,
            ("sorted" | "min" | "max", [arg]) => {
                arg.label() == Some("by") || matches!(arg.value().kind(), ExprKind::Closure(_))
            }
            ("count", [arg]) => arg.label() == Some("where"),
            ("contains" | "first", [arg]) => {
                arg.label() == Some("where") || matches!(arg.value().kind(), ExprKind::Closure(_))
            }
            _ => false,
        }
    }

    fn set_closure(
        &mut self,
        line: u32,
        receiver: TExpr,
        element: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let set = receiver.ty();
        let array = sigs.array_of(element, line)?;
        let listing = TExpr::Call {
            callee: KEYS.to_string(),
            type_args: vec![set],
            args: vec![receiver],
            ret: array,
        };
        let Some(call) = self.array_closure_method(line, &listing, element, name, args)? else {
            return Err(CheckError::at(
                line,
                format!("{} has no method '{name}'", self.name_of(set)),
            ));
        };
        if name == "filter" {
            return Ok(TExpr::Call {
                callee: TO_SET.to_string(),
                type_args: vec![array],
                args: vec![call],
                ret: set,
            });
        }
        Ok(call)
    }

    fn table_method(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        names: (Ty, Ty),
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let (key, value) = names;
        let ty = receiver.ty();
        let set = self.sigs.is_set(ty);
        match (set, name) {
            (false, "mapValues" | "filter" | "forEach" | "allSatisfy")
            | (false, "contains" | "first")
                if self.is_entry_closure(name, args) =>
            {
                self.dictionary_closure(line, receiver, key, value, name, args)
            }
            (true, _) if self.set_closure_name(name, args) => {
                self.set_closure(line, receiver, key, name, args)
            }
            (true, "union" | "intersection" | "subtracting" | "symmetricDifference") => {
                let op = match name {
                    "union" => SetOp::Union,
                    "intersection" => SetOp::Intersection,
                    "subtracting" => SetOp::Subtracting,
                    _ => SetOp::Symmetric,
                };
                let other = self.set_operand(line, name, None, ty, args)?;
                Ok(TExpr::Call {
                    callee: op.callee().to_string(),
                    type_args: vec![ty],
                    args: vec![receiver, other],
                    ret: ty,
                })
            }
            (
                true,
                "isSubset" | "isSuperset" | "isStrictSubset" | "isStrictSuperset" | "isDisjoint",
            ) => {
                let label = if name == "isDisjoint" { "with" } else { "of" };
                let other = self.set_operand(line, name, Some(label), ty, args)?;
                let (op, arguments) = match name {
                    "isSubset" => (SetOp::Subset, vec![receiver, other]),
                    "isSuperset" => (SetOp::Subset, vec![other, receiver]),
                    "isStrictSubset" => (SetOp::StrictSubset, vec![receiver, other]),
                    "isStrictSuperset" => (SetOp::StrictSubset, vec![other, receiver]),
                    _ => (SetOp::Disjoint, vec![receiver, other]),
                };
                Ok(TExpr::Call {
                    callee: op.callee().to_string(),
                    type_args: vec![ty],
                    args: arguments,
                    ret: Ty::Bool,
                })
            }
            (true, "contains") => {
                let [arg] = args else {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                }
                self.expected = Some(key);
                let wanted = self.value(arg.value())?;
                let wanted = self.coerce(line, key, wanted)?;
                Ok(compare(
                    BinOp::Ge,
                    table_op(DictOp::Find, key, value, vec![receiver, wanted], Ty::Int),
                    TExpr::Int(0),
                ))
            }
            (false, "removeValue") => {
                let usage = "removeValue takes the label 'forKey:'";
                let [arg] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if arg.label() != Some("forKey") {
                    return Err(CheckError::at(line, usage));
                }
                let found = self.lookup_entry(line, receiver, key, value, arg.value(), None)?;
                let nil = Expr::new(line, ExprKind::Nil);
                let after = self.update_stmts(
                    line,
                    base,
                    &Update::Entry {
                        key: arg.value(),
                        default: None,
                        op: None,
                        value: &nil,
                    },
                )?;
                Ok(TExpr::Then {
                    value: Box::new(found),
                    after,
                })
            }
            (false, "updateValue") => {
                let usage = "updateValue takes a value and the label 'forKey:'";
                let [new, at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if new.label().is_some() || at.label() != Some("forKey") {
                    return Err(CheckError::at(line, usage));
                }
                let found = self.lookup_entry(line, receiver, key, value, at.value(), None)?;
                let after = self.update_stmts(
                    line,
                    base,
                    &Update::Entry {
                        key: at.value(),
                        default: None,
                        op: None,
                        value: new.value(),
                    },
                )?;
                Ok(TExpr::Then {
                    value: Box::new(found),
                    after,
                })
            }
            (
                _,
                "insert"
                | "remove"
                | "removeAll"
                | "formUnion"
                | "formIntersection"
                | "subtract"
                | "formSymmetricDifference",
            ) => Err(CheckError::at(
                line,
                format!("'{name}' changes the collection: write it as a statement of its own"),
            )),
            _ => Err(CheckError::at(
                line,
                format!("{} has no method '{name}'", self.name_of(ty)),
            )),
        }
    }

    fn for_elements(
        &mut self,
        line: u32,
        var: &str,
        array: TExpr,
        elem: Ty,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let array_ty = array.ty();
        let held = self.temp(array_ty);
        let position = self.temp(Ty::Int);
        let count = |held: LocalId| TExpr::Field {
            base: Box::new(TExpr::Local(held, array_ty)),
            index: ARRAY_COUNT,
            ty: Ty::Int,
        };
        self.scopes.push(HashMap::new());
        let result = self.declare(line, var, elem, false).and_then(|local| {
            let mut stmts = vec![
                TStmt::Let {
                    local,
                    init: TExpr::ArrayOp {
                        op: ArrayOp::Get,
                        elem,
                        args: vec![
                            TExpr::Local(held, array_ty),
                            TExpr::Local(position, Ty::Int),
                        ],
                        ty: elem,
                    },
                },
                TStmt::Assign {
                    local: position,
                    value: TExpr::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(TExpr::Local(position, Ty::Int)),
                        rhs: Box::new(TExpr::Int(1)),
                    },
                },
            ];
            stmts.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
            Ok(TStmt::While {
                cond: TExpr::Binary {
                    op: BinOp::Lt,
                    lhs: Box::new(TExpr::Local(position, Ty::Int)),
                    rhs: Box::new(count(held)),
                },
                body: stmts,
            })
        });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: array,
                },
                TStmt::Let {
                    local: position,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    fn for_characters(
        &mut self,
        line: u32,
        var: &str,
        text: TExpr,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let held = self.temp(Ty::Str);
        let offset = self.temp(Ty::Int);
        self.scopes.push(HashMap::new());
        let result = self.declare(line, var, Ty::Char, false).and_then(|local| {
            let mut stmts = vec![
                TStmt::Let {
                    local,
                    init: TExpr::StrOp {
                        op: StrOp::CharAt,
                        args: vec![TExpr::Local(held, Ty::Str), TExpr::Local(offset, Ty::Int)],
                    },
                },
                TStmt::Assign {
                    local: offset,
                    value: TExpr::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(TExpr::Local(offset, Ty::Int)),
                        rhs: Box::new(TExpr::StrOp {
                            op: StrOp::CharWidth,
                            args: vec![TExpr::Local(local, Ty::Char)],
                        }),
                    },
                },
            ];
            stmts.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
            Ok(TStmt::While {
                cond: TExpr::Binary {
                    op: BinOp::Lt,
                    lhs: Box::new(TExpr::Local(offset, Ty::Int)),
                    rhs: Box::new(TExpr::StrOp {
                        op: StrOp::Count,
                        args: vec![TExpr::Local(held, Ty::Str)],
                    }),
                },
                body: stmts,
            })
        });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: text,
                },
                TStmt::Let {
                    local: offset,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    fn character_literal(line: u32, text: &str) -> CResult<TExpr> {
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(TExpr::Char(u32::from(c))),
            _ => Err(CheckError::at(
                line,
                "a Character literal must hold exactly one character",
            )),
        }
    }

    fn character_conversion(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage = "Character takes exactly one unlabeled argument";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Char);
        let value = self.value(arg.value())?;
        match value.ty() {
            Ty::Char => Ok(value),
            Ty::Int => Ok(TExpr::StrOp {
                op: StrOp::CharFromInt,
                args: vec![value],
            }),
            Ty::Str => Ok(TExpr::StrOp {
                op: StrOp::CharFromString,
                args: vec![value],
            }),
            other => Err(CheckError::at(
                line,
                format!(
                    "cannot convert a value of type {} to Character",
                    self.name_of(other)
                ),
            )),
        }
    }

    fn character_property(&mut self, line: u32, base: TExpr, name: &str) -> CResult<TExpr> {
        let value = TExpr::StrOp {
            op: StrOp::CharValue,
            args: vec![base],
        };
        let ranges: &[(i64, i64)] = match name {
            "unicodeValue" => return Ok(value),
            "isLetter" => &[(65, 90), (97, 122)],
            "isNumber" => &[(48, 57)],
            "isUppercase" => &[(65, 90)],
            "isLowercase" => &[(97, 122)],
            "isWhitespace" => &[(9, 13), (32, 32)],
            "isPunctuation" => &[(33, 47), (58, 64), (91, 96), (123, 126)],
            "isASCII" => &[(0, 127)],
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("Character has no member '{name}'"),
                ));
            }
        };
        let held = self.temp(Ty::Int);
        let mut source = Some(value);
        let mut any: Option<TExpr> = None;
        for (low, high) in ranges {
            let operand = match source.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, Ty::Int),
            };
            let inside = TExpr::Binary {
                op: BinOp::And,
                lhs: Box::new(TExpr::Binary {
                    op: BinOp::Ge,
                    lhs: Box::new(operand),
                    rhs: Box::new(TExpr::Int(*low)),
                }),
                rhs: Box::new(TExpr::Binary {
                    op: BinOp::Le,
                    lhs: Box::new(TExpr::Local(held, Ty::Int)),
                    rhs: Box::new(TExpr::Int(*high)),
                }),
            };
            any = Some(match any {
                None => inside,
                Some(before) => TExpr::Binary {
                    op: BinOp::Or,
                    lhs: Box::new(before),
                    rhs: Box::new(inside),
                },
            });
        }
        Ok(any.unwrap_or(TExpr::Bool(false)))
    }

    fn expr_stmt(&mut self, expr: &Expr) -> CResult<TStmt> {
        if let ExprKind::MemberCall { base, name, args } = expr.kind()
            && self.is_swift_module(base)
        {
            if name == PRINT {
                return self.print(expr.line(), args);
            }
            let call = Expr::new(
                expr.line(),
                ExprKind::Call {
                    callee: name.clone(),
                    args: args.clone(),
                },
            );
            return self.expr_stmt(&call);
        }
        if let ExprKind::Try { kind, expr: inner } = expr.kind() {
            if *kind == TryKind::Optional {
                return Ok(TStmt::Eval(self.expr(expr)?));
            }
            self.try_depth += 1;
            if *kind == TryKind::Force {
                self.handlers.push(Handler::Force);
            }
            let checked = self.expr_stmt(inner);
            if *kind == TryKind::Force {
                self.handlers.pop();
            }
            self.try_depth -= 1;
            return checked;
        }
        let member_call = match expr.kind() {
            ExprKind::MemberCall { base, name, args } => Some((base, name, args, None)),
            ExprKind::GenericMemberCall {
                base,
                name,
                type_args,
                args,
            } => Some((base, name, args, Some(type_args.as_slice()))),
            _ => None,
        };
        if let ExprKind::MemberCall { base, name, args } = expr.kind()
            && matches!(
                name.as_str(),
                "append"
                    | "insert"
                    | "remove"
                    | "removeLast"
                    | "removeAll"
                    | "sort"
                    | "formUnion"
                    | "formIntersection"
                    | "subtract"
                    | "formSymmetricDifference"
            )
            && let Ok(subject) = self.value(base)
            && (self.sigs.array_element(subject.ty()).is_some()
                || self.sigs.table_parts(subject.ty()).is_some())
        {
            let set = self.sigs.is_set(subject.ty());
            let table = self.sigs.table_parts(subject.ty()).is_some();
            let update = match name.as_str() {
                "append" => Update::Append(args),
                "insert" if set => Update::SetInsert(args),
                "insert" => Update::Insert(args),
                "remove" if set => Update::SetRemove(args),
                "remove" => Update::Remove(args),
                "removeAll" => Update::RemoveAll(args),
                "sort" => Update::Sort(args),
                "formUnion" => Update::Algebra(SetOp::Union, name, args),
                "formIntersection" => Update::Algebra(SetOp::Intersection, name, args),
                "subtract" => Update::Algebra(SetOp::Subtracting, name, args),
                "formSymmetricDifference" => Update::Algebra(SetOp::Symmetric, name, args),
                _ => Update::RemoveLast(args),
            };
            if !(table && !set && !matches!(update, Update::RemoveAll(_))) {
                return self.update(expr.line(), base, &update);
            }
        }
        if let Some((base, name, args, explicit)) = member_call {
            let nodes = Self::path_below(base);
            if let Some((at, back)) = self.computed_in_path(&nodes, true)
                && self.is_mutating_call(base, name)
            {
                let line = expr.line();
                let stmts = self.written_back(line, &nodes, at, back, |cx, rewritten| {
                    let call = match explicit {
                        Some(type_args) => Expr::new(
                            line,
                            ExprKind::GenericMemberCall {
                                base: Box::new(rewritten.clone()),
                                name: name.clone(),
                                type_args: type_args.to_vec(),
                                args: args.clone(),
                            },
                        ),
                        None => Expr::new(
                            line,
                            ExprKind::MemberCall {
                                base: Box::new(rewritten.clone()),
                                name: name.clone(),
                                args: args.clone(),
                            },
                        ),
                    };
                    Ok(vec![cx.expr_stmt(&call)?])
                })?;
                return Ok(TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: stmts,
                    else_body: Vec::new(),
                });
            }
        }
        if let Some((base, name, args, explicit)) = member_call
            && self.enum_target(base).is_none()
        {
            let call = self.with_inout_writes(|cx| {
                cx.method_call(expr.line(), base, name, args, None, explicit)
            })?;
            return Ok(TStmt::Eval(self.unwrap_thrown(expr.line(), call)?));
        }
        let ExprKind::Call { callee, args } = expr.kind() else {
            return Err(CheckError::at(
                expr.line(),
                "the value of this expression is unused",
            ));
        };
        if callee == PRINT {
            if self.sigs.func(PRINT).is_none() && self.sigs.overloads(PRINT).is_empty() {
                return self.print(expr.line(), args);
            }
            let attempt = self.with_inout_writes(|cx| cx.call(expr.line(), callee, args, None));
            return match attempt {
                Ok(call) => Ok(TStmt::Eval(self.unwrap_thrown(expr.line(), call)?)),
                Err(own) => self.print(expr.line(), args).map_err(|_| own),
            };
        }
        if callee == FATAL_ERROR {
            return Self::fatal_error(expr.line(), args);
        }
        if matches!(callee.as_str(), "assert" | "precondition") && self.sigs.func(callee).is_none()
        {
            return self.assertion(expr.line(), callee, args);
        }
        let call = self.with_inout_writes(|cx| cx.call(expr.line(), callee, args, None))?;
        Ok(TStmt::Eval(self.unwrap_thrown(expr.line(), call)?))
    }

    fn is_mutating_call(&mut self, base: &Expr, name: &str) -> bool {
        let Ok(subject) = self.value(base) else {
            return false;
        };
        let ty = subject.ty();
        if self.sigs.array_element(ty).is_some() || self.sigs.table_parts(ty).is_some() {
            return matches!(
                name,
                "append"
                    | "insert"
                    | "remove"
                    | "removeLast"
                    | "removeAll"
                    | "popLast"
                    | "sort"
                    | "formUnion"
                    | "formIntersection"
                    | "subtract"
                    | "formSymmetricDifference"
            );
        }
        self.sigs
            .resolve_method(ty, name)
            .and_then(|qualified| self.sigs.func(&qualified))
            .is_some_and(FuncSig::is_mutating)
    }

    fn assertion(&mut self, line: u32, name: &str, args: &[Arg]) -> CResult<TStmt> {
        let usage = format!("{name} takes a condition and an optional message");
        let (condition, message) = match args {
            [condition] if condition.label().is_none() => (condition, None),
            [condition, message] if condition.label().is_none() && message.label().is_none() => {
                (condition, Some(message))
            }
            _ => return Err(CheckError::at(line, usage)),
        };
        self.expected = Some(Ty::Bool);
        let holds = self.value(condition.value())?;
        self.expect(line, Ty::Bool, holds.ty())?;
        let failure = match message {
            Some(message) => {
                self.expected = Some(Ty::Str);
                let text = self.value(message.value())?;
                self.expect(line, Ty::Str, text.ty())?;
                TStmt::FatalText(text)
            }
            None => TStmt::Fatal("Assertion failed\n".to_string()),
        };
        Ok(TStmt::If {
            cond: TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(holds),
            },
            then_body: vec![failure],
            else_body: Vec::new(),
        })
    }

    fn fatal_error(line: u32, args: &[Arg]) -> CResult<TStmt> {
        let usage = "fatalError takes no argument or one unlabeled string literal";
        let text = match args {
            [] => "Fatal error\n".to_string(),
            [arg] if arg.label().is_none() => match arg.value().kind() {
                ExprKind::Str(text) if !text.contains('\0') => format!("Fatal error: {text}\n"),
                ExprKind::Str(_) => {
                    return Err(CheckError::at(
                        line,
                        "a string literal cannot contain a NUL character",
                    ));
                }
                ExprKind::Int(_) | ExprKind::Bool(_) => {
                    return Err(CheckError::at(line, usage));
                }
                _ => {
                    return Err(CheckError::at(
                        line,
                        "the message of fatalError must be a string literal",
                    ));
                }
            },
            _ => return Err(CheckError::at(line, usage)),
        };
        Ok(TStmt::Fatal(text))
    }

    fn string_conversion(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage = "String takes exactly one unlabeled argument";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        let value = self.value(arg.value())?;
        self.text_of(line, value)
    }

    fn text_of(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        match value.ty() {
            Ty::Str => Ok(value),
            Ty::Char => Ok(TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![value],
            }),
            Ty::Int => Ok(TExpr::StrOp {
                op: StrOp::FromInt,
                args: vec![value],
            }),
            Ty::Bool => Ok(TExpr::Select {
                cond: Box::new(value),
                then: Box::new(TExpr::Str("true".to_string())),
                otherwise: Box::new(TExpr::Str("false".to_string())),
                ty: Ty::Str,
            }),
            Ty::Void => Ok(TExpr::Then {
                value: Box::new(TExpr::Str("()".to_string())),
                after: vec![TStmt::Eval(value)],
            }),
            Ty::Enum(_) if !self.is_describable(value.ty()) => Ok(self.enum_name(value)),
            other if self.sigs.meta_target(other).is_some() => Ok(self.meta_text(value)),
            other if self.sigs.tuple_elements(other).is_some() => self.tuple_text(line, value),
            other if self.sigs.array_element(other).is_some() => Ok(self.array_text(value)),
            other if self.is_describable(other) => self.description_of(line, value),
            other => Err(CheckError::at(
                line,
                format!(
                    "cannot convert a value of type {} to String",
                    self.name_of(other)
                ),
            )),
        }
    }

    fn is_describable(&self, ty: Ty) -> bool {
        self.sigs.conforms(ty, CUSTOM_STRING_CONVERTIBLE)
    }

    fn description_of(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let text = self.field_of(line, value, "description")?;
        self.expect(line, Ty::Str, text.ty())?;
        Ok(text)
    }

    fn metatype_operand(&mut self, base: &Expr) -> Option<Ty> {
        let held = self.value(base).ok()?;
        self.sigs.meta_target(held.ty())
    }

    fn dynamic_init(
        &mut self,
        line: u32,
        target: Ty,
        protocol: &str,
        meta: TExpr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let own = [protocol.to_string()];
        let found = sigs.init_requirements(&own).into_iter().find(|(_, r)| {
            r.params().len() == args.len()
                && r.params()
                    .iter()
                    .zip(args)
                    .all(|(param, arg)| param.label() == arg.label())
        });
        let Some((owner, requirement)) = found else {
            return Err(CheckError::at(
                line,
                format!(
                    "{} has no initializer requirement for these arguments",
                    self.name_of(target)
                ),
            ));
        };
        let (owner, requirement) = (owner.name().to_string(), requirement.clone());
        let desc_name = self.fresh_name("$desc");
        let desc = self.declare(line, &desc_name, Ty::Int, false)?;
        self.prelude.push(TStmt::Let {
            local: desc,
            init: TExpr::Field {
                base: Box::new(meta),
                index: 0,
                ty: Ty::Int,
            },
        });
        let mut locals = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(requirement.params()) {
            self.expected = Some(param.ty());
            let value = self.value(arg.value())?;
            let value = self.coerce(line, param.ty(), value)?;
            let name = self.fresh_name("$arg");
            let local = self.declare(line, &name, param.ty(), false)?;
            self.prelude.push(TStmt::Let { local, init: value });
            locals.push(TExpr::Local(local, param.ty()));
        }
        let result_name = self.fresh_name("$made");
        let result = self.declare(line, &result_name, target, true)?;
        self.prelude.push(TStmt::Let {
            local: result,
            init: TExpr::Zero(target),
        });
        let mut chain = vec![TStmt::Fatal(
            "Fatal error: no initializer for this metatype\n".to_string(),
        )];
        let conformers = sigs.existential_conformers(protocol)?;
        for conformer in conformers.into_iter().rev() {
            let (key, ty, boxed) = match conformer {
                crate::sigs::Conformer::Class(ty) => (ty, ty, None),
                crate::sigs::Conformer::Boxed { value, boxed } => (boxed, value, Some(boxed)),
            };
            let made = TExpr::Witness {
                protocol: owner.clone(),
                method: requirement.name().to_string(),
                self_ty: ty,
                args: locals.clone(),
                ret: ty,
            };
            let made = match boxed {
                Some(boxed) => sigs.construct(boxed, vec![made]),
                None => made,
            };
            chain = vec![TStmt::If {
                cond: TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(TExpr::Local(desc, Ty::Int)),
                    rhs: Box::new(TExpr::ClassDesc(key)),
                },
                then_body: vec![TStmt::Assign {
                    local: result,
                    value: made,
                }],
                else_body: chain,
            }];
        }
        self.prelude.extend(chain);
        Ok(TExpr::Local(result, target))
    }

    #[inline(never)]
    fn is_swift_module(&self, base: &Expr) -> bool {
        matches!(base.kind(), ExprKind::Ident(n) if n == "Swift" && self.lookup(n, base.line()).is_err())
    }

    #[inline(never)]
    fn is_type_init(&mut self, line: u32, base: &Expr) -> bool {
        matches!(self.type_operand(line, base), Some(Ok(ty)) if self.sigs.owner_name(ty).is_some())
    }

    #[inline(never)]
    fn type_init_call(&mut self, line: u32, base: &Expr, args: &[Arg]) -> CResult<TExpr> {
        let Some(Ok(ty)) = self.type_operand(line, base) else {
            return Err(CheckError::at(line, "internal error: not a type name"));
        };
        self.meta_init_of(line, ty, args)
    }

    #[inline(never)]
    fn apply_expr(
        &mut self,
        line: u32,
        func: &Expr,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let target = self.value(func)?;
        if self.sigs.func_parts(target.ty()).is_none() && self.has_call_as_function(target.ty()) {
            return self.method_call(line, func, CALL_AS_FUNCTION, args, expected, None);
        }
        self.apply_value(line, "function", target, None, args)
    }

    fn has_call_as_function(&self, ty: Ty) -> bool {
        let sigs = self.sigs;
        sigs.resolve_method(ty, CALL_AS_FUNCTION).is_some()
            || (sigs.is_overloaded_method(CALL_AS_FUNCTION)
                && !sigs
                    .method_candidates(ty, CALL_AS_FUNCTION, &self.bound_of(ty), &self.bounds)
                    .is_empty())
    }

    fn meta_init_of(&mut self, line: u32, target: Ty, args: &[Arg]) -> CResult<TExpr> {
        match self.sigs.owner_name(target) {
            Some(owner) if self.sigs.type_arguments(target).is_empty() => {
                self.call(line, &owner, args, Some(target))
            }
            _ => Err(CheckError::at(
                line,
                format!(
                    "'.init' needs a type without type arguments from its context, but found {}",
                    self.name_of(target)
                ),
            )),
        }
    }

    fn meta_init(
        &mut self,
        line: u32,
        target: Ty,
        meta: TExpr,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if target.is_param_like() {
            return self.param_init(line, target, args);
        }
        let sigs = self.sigs;
        if let Some(protocol) = sigs.existential_protocol(target) {
            return self.dynamic_init(line, target, &protocol, meta, args);
        }
        match sigs.owner_name(target) {
            Some(owner) if sigs.type_arguments(target).is_empty() => {
                self.call(line, &owner, args, expected)
            }
            _ => Err(CheckError::at(
                line,
                format!(
                    "'init' through a metatype of {} is not supported",
                    self.name_of(target)
                ),
            )),
        }
    }

    fn meta_text(&self, value: TExpr) -> TExpr {
        TExpr::DescName(Box::new(TExpr::Field {
            base: Box::new(value),
            index: 0,
            ty: Ty::Int,
        }))
    }

    fn meta_value(&self, line: u32, target: Ty) -> CResult<TExpr> {
        if self.sigs.existential_protocol(target).is_some() {
            return Err(CheckError::at(
                line,
                format!(
                    "the metatype of the protocol {} is not supported",
                    self.name_of(target)
                ),
            ));
        }
        self.meta_with(line, target, TExpr::ClassDesc(target))
    }

    fn meta_with(&self, line: u32, target: Ty, desc: TExpr) -> CResult<TExpr> {
        let ty = self
            .sigs
            .meta_of(target)
            .map_err(|e| CheckError::at(line, e.message()))?;
        Ok(TExpr::StructInit {
            ty,
            args: vec![desc],
        })
    }

    fn type_operand(&mut self, line: u32, expr: &Expr) -> Option<CResult<Ty>> {
        let written = match expr.kind() {
            ExprKind::Ident(name) => {
                if self.lookup(name, line).is_ok() {
                    return None;
                }
                TypeRef::from(name.as_str())
            }
            ExprKind::Member { .. } => TypeRef::from(self.type_path(expr)?.as_str()),
            _ => crate::parser::expr_as_type(expr)?,
        };
        Some(self.sigs.resolve_type(&written, &self.scope, line))
    }

    fn element_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let quote = |text: TExpr| {
            text_op(
                StrOp::Concat,
                vec![
                    text_op(StrOp::Concat, vec![TExpr::Str("\"".to_string()), text]),
                    TExpr::Str("\"".to_string()),
                ],
            )
        };
        match value.ty() {
            Ty::Str => Ok(quote(value)),
            Ty::Char => Ok(quote(text_op(StrOp::FromChar, vec![value]))),
            _ => self.text_of(line, value),
        }
    }

    fn array_text(&self, value: TExpr) -> TExpr {
        TExpr::Call {
            callee: ARRAY_TEXT.to_string(),
            type_args: vec![value.ty()],
            args: vec![value],
            ret: Ty::Str,
        }
    }

    fn tuple_text(&mut self, line: u32, value: TExpr) -> CResult<TExpr> {
        let ty = value.ty();
        let Some(elements) = self.sigs.tuple_elements(ty) else {
            return Err(CheckError::at(line, "internal error: not a tuple"));
        };
        let labels = self.sigs.tuple_labels(ty).unwrap_or_default();
        let held = self.temp(ty);
        let mut source = Some(value);
        let concat = |left: TExpr, right: TExpr| text_op(StrOp::Concat, vec![left, right]);
        let literal = |text: &str| TExpr::Str(text.to_string());
        let mut text = literal("(");
        for (index, element) in elements.iter().enumerate() {
            if index > 0 {
                text = concat(text, literal(", "));
            }
            if let Some(Some(label)) = labels.get(index) {
                text = concat(text, literal(&format!("{label}: ")));
            }
            let base = match source.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            };
            let field = TExpr::Field {
                base: Box::new(base),
                index,
                ty: *element,
            };
            let shown = match *element {
                Ty::Int => text_op(StrOp::FromInt, vec![field]),
                Ty::Bool => TExpr::Select {
                    cond: Box::new(field),
                    then: Box::new(literal("true")),
                    otherwise: Box::new(literal("false")),
                    ty: Ty::Str,
                },
                Ty::Str => concat(concat(literal("\""), field), literal("\"")),
                Ty::Char => concat(
                    concat(literal("\""), text_op(StrOp::FromChar, vec![field])),
                    literal("\""),
                ),
                Ty::Enum(_) if !self.is_describable(*element) => self.enum_name(field),
                other if self.sigs.tuple_elements(other).is_some() => {
                    self.tuple_text(line, field)?
                }
                other if self.sigs.array_element(other).is_some() => self.array_text(field),
                other if self.is_describable(other) => self.description_of(line, field)?,
                other => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "cannot print a tuple that holds a value of type {}",
                            self.name_of(other)
                        ),
                    ));
                }
            };
            text = concat(text, shown);
        }
        Ok(concat(text, literal(")")))
    }

    fn enum_name(&mut self, value: TExpr) -> TExpr {
        let ty = value.ty();
        let names: Vec<String> = self
            .sigs
            .enum_of(ty)
            .map(|sig| sig.cases().iter().map(|c| c.name().to_string()).collect())
            .unwrap_or_default();
        let held = self.temp(ty);
        let mut subject = Some(value);
        let mut conditions: Vec<(TExpr, String)> = Vec::new();
        for (index, name) in names.iter().enumerate().take(names.len().saturating_sub(1)) {
            let lhs = match subject.take() {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            };
            conditions.push((
                TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(lhs),
                    rhs: Box::new(TExpr::EnumCase { ty, index }),
                },
                name.clone(),
            ));
        }
        let mut result = TExpr::Str(names.last().cloned().unwrap_or_default());
        for (condition, name) in conditions.into_iter().rev() {
            result = TExpr::Select {
                cond: Box::new(condition),
                then: Box::new(TExpr::Str(name)),
                otherwise: Box::new(result),
                ty: Ty::Str,
            };
        }
        result
    }

    fn string_end(&mut self, text: TExpr, first: bool) -> TExpr {
        let optional = self.sigs.optional_of(Ty::Char).unwrap_or(Ty::Int);
        let held = self.temp(Ty::Str);
        let source = TExpr::Local(held, Ty::Str);
        let character = if first {
            TExpr::StrOp {
                op: StrOp::CharAt,
                args: vec![source, TExpr::Int(0)],
            }
        } else {
            TExpr::StrOp {
                op: StrOp::LastChar,
                args: vec![source],
            }
        };
        TExpr::Select {
            cond: Box::new(TExpr::StrOp {
                op: StrOp::IsEmpty,
                args: vec![TExpr::Bind {
                    local: held,
                    init: Box::new(text),
                }],
            }),
            then: Box::new(self.none_of(optional)),
            otherwise: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![TExpr::Int(SOME_CASE as i64), character],
            }),
            ty: optional,
        }
    }

    fn character_method(
        &mut self,
        line: u32,
        receiver: TExpr,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let op = match name {
            "uppercased" => StrOp::Uppercased,
            "lowercased" => StrOp::Lowercased,
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("Character has no method '{name}'"),
                ));
            }
        };
        if !args.is_empty() {
            return Err(CheckError::at(line, format!("'{name}' takes no arguments")));
        }
        Ok(TExpr::StrOp {
            op,
            args: vec![TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![receiver],
            }],
        })
    }

    fn string_method(
        &mut self,
        line: u32,
        receiver: TExpr,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let whole = match name {
            "reversed" => Some(StrOp::Reversed),
            "uppercased" => Some(StrOp::Uppercased),
            "lowercased" => Some(StrOp::Lowercased),
            "trimmed" => Some(StrOp::Trimmed),
            _ => None,
        };
        if let Some(op) = whole {
            if !args.is_empty() {
                return Err(CheckError::at(line, format!("'{name}' takes no arguments")));
            }
            return Ok(TExpr::StrOp {
                op,
                args: vec![receiver],
            });
        }
        if args.first().and_then(Arg::label) == Some("while") {
            let callee = match name {
                "prefix" => Some("_stringPrefixWhile"),
                "drop" => Some("_stringDropWhile"),
                _ => None,
            };
            if let Some(callee) = callee {
                return self.library_call(line, callee, name, vec![receiver], args);
            }
        }
        if name == "replacingOccurrences" {
            return self.string_replacement(line, receiver, args);
        }
        if name == "firstIndex" {
            return self.string_first_index(line, receiver, args);
        }
        if matches!(name, "index" | "distance") {
            return self.string_index_method(line, name, args);
        }
        if name == "split" {
            return self.string_split(line, receiver, args);
        }
        let counted = match name {
            "prefix" => Some(StrOp::Prefix),
            "suffix" => Some(StrOp::Suffix),
            "dropFirst" => Some(StrOp::DropFirst),
            "dropLast" => Some(StrOp::DropLast),
            _ => None,
        };
        if let Some(op) = counted {
            let usage = format!("'{name}' takes exactly one unlabeled argument");
            let [arg] = args else {
                return Err(CheckError::at(line, usage));
            };
            if arg.label().is_some() {
                return Err(CheckError::at(line, usage));
            }
            self.expected = Some(Ty::Int);
            let value = self.value(arg.value())?;
            self.expect(line, Ty::Int, value.ty())?;
            return Ok(TExpr::StrOp {
                op,
                args: vec![receiver, value],
            });
        }
        let op = match name {
            "hasPrefix" => StrOp::HasPrefix,
            "hasSuffix" => StrOp::HasSuffix,
            "contains" => StrOp::Contains,
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("String has no method '{name}'"),
                ));
            }
        };
        let usage = format!("'{name}' takes exactly one unlabeled argument");
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Str);
        let mut value = self.value(arg.value())?;
        if op == StrOp::Contains && value.ty() == Ty::Char {
            value = TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![value],
            };
        }
        self.expect(line, Ty::Str, value.ty())?;
        Ok(TExpr::StrOp {
            op,
            args: vec![receiver, value],
        })
    }

    fn string_split(&mut self, line: u32, receiver: TExpr, args: &[Arg]) -> CResult<TExpr> {
        let usage = "'split' takes the label 'separator:'";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label() != Some("separator") {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Str);
        let mut separator = self.value(arg.value())?;
        if separator.ty() == Ty::Char {
            separator = text_op(StrOp::FromChar, vec![separator]);
        }
        self.expect(line, Ty::Str, separator.ty())?;
        let parts = self.sigs.array_of(Ty::Str, line)?;
        Ok(TExpr::Call {
            callee: SPLIT.to_string(),
            type_args: vec![Ty::Str],
            args: vec![receiver, separator],
            ret: parts,
        })
    }

    fn array_joined(&mut self, line: u32, receiver: TExpr, args: &[Arg]) -> CResult<TExpr> {
        let separator = match args {
            [] => TExpr::Str(String::new()),
            [arg] if arg.label() == Some("separator") => {
                self.expected = Some(Ty::Str);
                let value = self.value(arg.value())?;
                self.expect(line, Ty::Str, value.ty())?;
                value
            }
            _ => {
                return Err(CheckError::at(
                    line,
                    "'joined' takes no argument or the label 'separator:'",
                ));
            }
        };
        let strings = self.sigs.array_of(Ty::Str, line)?;
        if receiver.ty() != strings {
            return Err(CheckError::at(
                line,
                format!(
                    "'joined' needs an array of String, but found {}",
                    self.name_of(receiver.ty())
                ),
            ));
        }
        Ok(TExpr::Call {
            callee: JOINED.to_string(),
            type_args: vec![Ty::Str],
            args: vec![receiver, separator],
            ret: Ty::Str,
        })
    }

    fn string_position(&self, offset: TExpr) -> CResult<TExpr> {
        let ty = self.sigs.string_index()?;
        Ok(self.sigs.construct(ty, vec![offset]))
    }

    fn string_offset(&mut self, expr: &Expr) -> CResult<TExpr> {
        let value = self.value(expr)?;
        if value.ty() == self.sigs.string_index()? {
            return Ok(TExpr::Field {
                base: Box::new(value),
                index: 0,
                ty: Ty::Int,
            });
        }
        self.expect(expr.line(), Ty::Int, value.ty())?;
        Ok(value)
    }

    fn string_index_method(&mut self, line: u32, name: &str, args: &[Arg]) -> CResult<TExpr> {
        let usage = "'index' takes 'after:', 'before:' or an index and 'offsetBy:'; 'distance' takes 'from:' and 'to:'";
        let labels: Vec<Option<&str>> = args.iter().map(Arg::label).collect();
        let index = self.sigs.string_index()?;
        let offset = |cx: &mut Self, arg: &Arg| -> CResult<TExpr> {
            cx.expected = Some(index);
            let value = cx.value(arg.value())?;
            cx.expect(line, index, value.ty())?;
            Ok(TExpr::Field {
                base: Box::new(value),
                index: 0,
                ty: Ty::Int,
            })
        };
        match (name, labels.as_slice()) {
            ("index", [Some("after")]) => {
                let at = offset(self, &args[0])?;
                self.string_position(compare(BinOp::Add, at, TExpr::Int(1)))
            }
            ("index", [Some("before")]) => {
                let at = offset(self, &args[0])?;
                self.string_position(compare(BinOp::Sub, at, TExpr::Int(1)))
            }
            ("index", [None, Some("offsetBy")]) => {
                let at = offset(self, &args[0])?;
                let by = self.int_value(args[1].value())?;
                self.string_position(compare(BinOp::Add, at, by))
            }
            ("distance", [Some("from"), Some("to")]) => {
                let from = offset(self, &args[0])?;
                let to = offset(self, &args[1])?;
                Ok(compare(BinOp::Sub, to, from))
            }
            _ => Err(CheckError::at(line, usage)),
        }
    }

    fn string_subscript(&mut self, text: TExpr, index: &Expr) -> CResult<TExpr> {
        if let ExprKind::Range { lo, hi, inclusive } = index.kind() {
            let low = self.string_offset(lo)?;
            let mut high = self.string_offset(hi)?;
            if *inclusive {
                high = compare(BinOp::Add, high, TExpr::Int(1));
            }
            return Ok(text_op(StrOp::ScalarSlice, vec![text, low, high]));
        }
        let position = self.string_offset(index)?;
        Ok(text_op(StrOp::ScalarAt, vec![text, position]))
    }

    fn string_replacement(&mut self, line: u32, receiver: TExpr, args: &[Arg]) -> CResult<TExpr> {
        let usage = "'replacingOccurrences' takes the labels 'of:' and 'with:'";
        let [target, replacement] = args else {
            return Err(CheckError::at(line, usage));
        };
        if target.label() != Some("of") || replacement.label() != Some("with") {
            return Err(CheckError::at(line, usage));
        }
        let mut values = vec![receiver];
        for arg in [target, replacement] {
            self.expected = Some(Ty::Str);
            let value = self.value(arg.value())?;
            self.expect(line, Ty::Str, value.ty())?;
            values.push(value);
        }
        Ok(TExpr::StrOp {
            op: StrOp::Replace,
            args: values,
        })
    }

    fn string_first_index(&mut self, line: u32, receiver: TExpr, args: &[Arg]) -> CResult<TExpr> {
        let usage = "'firstIndex' takes the label 'of:'";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label() != Some("of") {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(Ty::Char);
        let needle = self.value(arg.value())?;
        self.expect(line, Ty::Char, needle.ty())?;
        let optional = self.sigs.optional_of(self.sigs.string_index()?)?;
        let text = self.temp(Ty::Str);
        let at = self.temp(Ty::Int);
        let found = TExpr::Bind {
            local: at,
            init: Box::new(TExpr::StrOp {
                op: StrOp::ByteIndex,
                args: vec![
                    TExpr::Bind {
                        local: text,
                        init: Box::new(receiver),
                    },
                    TExpr::StrOp {
                        op: StrOp::FromChar,
                        args: vec![needle],
                    },
                ],
            }),
        };
        Ok(TExpr::Select {
            cond: Box::new(TExpr::Binary {
                op: BinOp::Lt,
                lhs: Box::new(found),
                rhs: Box::new(TExpr::Int(0)),
            }),
            then: Box::new(self.none_of(optional)),
            otherwise: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![
                    TExpr::Int(SOME_CASE as i64),
                    self.string_position(TExpr::StrOp {
                        op: StrOp::ScalarCount,
                        args: vec![TExpr::Local(text, Ty::Str), TExpr::Local(at, Ty::Int)],
                    })?,
                ],
            }),
            ty: optional,
        })
    }

    fn print_enum(&mut self, value: TExpr) -> TStmt {
        let ty = value.ty();
        let names: Vec<String> = self
            .sigs
            .enum_of(ty)
            .map(|sig| sig.cases().iter().map(|c| c.name().to_string()).collect())
            .unwrap_or_default();
        let held = self.temp(ty);
        let shown = |name: &str| TStmt::Print(TExpr::Str(name.to_string()));
        let mut chain = vec![names.last().map_or_else(|| shown(""), |last| shown(last))];
        for (index, name) in names.iter().enumerate().rev().skip(1) {
            chain = vec![TStmt::If {
                cond: TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(TExpr::Local(held, ty)),
                    rhs: Box::new(TExpr::EnumCase { ty, index }),
                },
                then_body: vec![shown(name)],
                else_body: chain,
            }];
        }
        let mut body = vec![TStmt::Let {
            local: held,
            init: value,
        }];
        body.extend(chain);
        TStmt::If {
            cond: TExpr::Bool(true),
            then_body: body,
            else_body: Vec::new(),
        }
    }

    fn print(&mut self, line: u32, args: &[Arg]) -> CResult<TStmt> {
        let usage = "print takes values, then the labels 'separator:' and 'terminator:' once each";
        let items = args.iter().take_while(|a| a.label().is_none()).count();
        let labeled = &args[items..];
        let mut separator = None;
        let mut terminator = None;
        for arg in labeled {
            let slot = match arg.label() {
                Some("separator") => &mut separator,
                Some("terminator") => &mut terminator,
                _ => return Err(CheckError::at(line, usage)),
            };
            if slot.replace(arg.value()).is_some() {
                return Err(CheckError::at(line, usage));
            }
        }
        if labeled.is_empty() && items == 1 {
            return self.print_one(line, args[0].value());
        }
        self.print_many(line, &args[..items], separator, terminator)
    }

    fn print_many(
        &mut self,
        line: u32,
        items: &[Arg],
        separator: Option<&Expr>,
        terminator: Option<&Expr>,
    ) -> CResult<TStmt> {
        let mut texts = Vec::with_capacity(items.len());
        for item in items {
            let value = self.value(item.value())?;
            if !matches!(
                value.ty(),
                Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) | Ty::Void
            ) && self.sigs.tuple_elements(value.ty()).is_none()
                && self.sigs.array_element(value.ty()).is_none()
                && !self.is_describable(value.ty())
            {
                return Err(CheckError::at(
                    line,
                    format!("cannot print a value of type {}", self.name_of(value.ty())),
                ));
            }
            texts.push(self.text_of(line, value)?);
        }
        let mut out = Vec::new();
        let separator = match separator {
            Some(expr) if items.len() > 1 => Some(self.print_text_operand(line, expr, &mut out)?),
            _ => None,
        };
        let terminator = match terminator {
            Some(expr) => Some(self.print_text_operand(line, expr, &mut out)?),
            None => None,
        };
        let count = texts.len();
        for (index, text) in texts.into_iter().enumerate() {
            if index > 0 {
                out.push(TStmt::PrintPart(
                    separator
                        .clone()
                        .unwrap_or_else(|| TExpr::Str(" ".to_string())),
                ));
            }
            let last = index + 1 == count;
            out.push(if last && terminator.is_none() {
                TStmt::Print(text)
            } else {
                TStmt::PrintPart(text)
            });
        }
        match terminator {
            Some(text) => out.push(TStmt::PrintPart(text)),
            None if count == 0 => out.push(TStmt::Print(TExpr::Str(String::new()))),
            None => {}
        }
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: out,
            else_body: Vec::new(),
        })
    }

    fn print_text_operand(
        &mut self,
        line: u32,
        expr: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<TExpr> {
        self.expected = Some(Ty::Str);
        let value = self.value(expr)?;
        self.expect(line, Ty::Str, value.ty())?;
        if matches!(value, TExpr::Str(_)) {
            return Ok(value);
        }
        let held = self.declare(
            line,
            &format!("$print{}", self.locals.len()),
            Ty::Str,
            false,
        )?;
        out.push(TStmt::Let {
            local: held,
            init: value,
        });
        Ok(TExpr::Local(held, Ty::Str))
    }

    fn print_one(&mut self, line: u32, expr: &Expr) -> CResult<TStmt> {
        let arg_value = expr;
        let value = self.value(arg_value)?;
        if matches!(value.ty(), Ty::Enum(_)) && !self.is_describable(value.ty()) {
            return Ok(self.print_enum(value));
        }
        if value.ty() == Ty::Char {
            return Ok(TStmt::Print(TExpr::StrOp {
                op: StrOp::FromChar,
                args: vec![value],
            }));
        }
        if value.ty() == Ty::Void {
            return Ok(TStmt::Print(self.text_of(line, value)?));
        }
        if self.sigs.tuple_elements(value.ty()).is_some() {
            return Ok(TStmt::Print(self.tuple_text(line, value)?));
        }
        if self.sigs.meta_target(value.ty()).is_some() {
            return Ok(TStmt::Print(self.meta_text(value)));
        }
        if self.sigs.array_element(value.ty()).is_some() {
            return Ok(TStmt::Print(self.text_of(line, value)?));
        }
        if self.is_describable(value.ty()) {
            return Ok(TStmt::Print(self.description_of(line, value)?));
        }
        if !matches!(value.ty(), Ty::Int | Ty::Bool | Ty::Str) {
            return Err(CheckError::at(
                line,
                format!("cannot print a value of type {}", self.name_of(value.ty())),
            ));
        }
        Ok(TStmt::Print(value))
    }

    fn condition(&mut self, expr: &Expr) -> CResult<TExpr> {
        let cond = self.value(expr)?;
        self.expect(expr.line(), Ty::Bool, cond.ty())?;
        Ok(cond)
    }

    fn int_value(&mut self, expr: &Expr) -> CResult<TExpr> {
        let value = self.value(expr)?;
        self.expect(expr.line(), Ty::Int, value.ty())?;
        Ok(value)
    }

    fn value(&mut self, expr: &Expr) -> CResult<TExpr> {
        self.expr(expr)
    }

    fn expr(&mut self, expr: &Expr) -> CResult<TExpr> {
        let is_call = matches!(
            expr.kind(),
            ExprKind::Call { .. }
                | ExprKind::MemberCall { .. }
                | ExprKind::GenericCall { .. }
                | ExprKind::GenericMemberCall { .. }
                | ExprKind::Apply { .. }
        );
        if !is_call {
            return self.expr_kind(expr);
        }
        let checked = self.with_inout_writes(|cx| cx.expr_kind(expr))?;
        self.unwrap_thrown(expr.line(), checked)
    }

    fn with_inout_writes(
        &mut self,
        call: impl FnOnce(&mut Self) -> CResult<TExpr>,
    ) -> CResult<TExpr> {
        let outer = std::mem::take(&mut self.inout_after);
        let result = call(self);
        let after = std::mem::replace(&mut self.inout_after, outer);
        let result = result?;
        if after.is_empty() {
            return Ok(result);
        }
        Ok(TExpr::Then {
            value: Box::new(result),
            after,
        })
    }

    fn expr_kind(&mut self, expr: &Expr) -> CResult<TExpr> {
        let line = expr.line();
        let expected = self.expected.take();
        match expr.kind() {
            ExprKind::Try {
                kind: TryKind::Propagate,
                expr: inner,
            } => {
                self.try_depth += 1;
                self.expected = expected;
                let checked = self.expr(inner);
                self.try_depth -= 1;
                checked
            }
            ExprKind::Try {
                kind: TryKind::Force,
                expr: inner,
            } => {
                self.try_depth += 1;
                self.handlers.push(Handler::Force);
                self.expected = expected;
                let checked = self.expr(inner);
                self.handlers.pop();
                self.try_depth -= 1;
                checked
            }
            ExprKind::Try {
                kind: TryKind::Optional,
                expr: inner,
            } => self.try_optional(line, inner, expected),
            ExprKind::Nil => match expected {
                Some(ty) if self.sigs.unwrapped(ty).is_some() => Ok(self.none_of(ty)),
                Some(ty) => Err(CheckError::at(
                    line,
                    format!("nil cannot be a value of type {}", self.name_of(ty)),
                )),
                None => Err(CheckError::at(
                    line,
                    "nil needs a type from its context, such as 'let x: Int? = nil'",
                )),
            },
            ExprKind::InOut(_) => Err(CheckError::at(
                line,
                "'&' can only be written on an argument that is passed to an inout parameter",
            )),
            ExprKind::Unwrap(inner) => {
                let base = self.value(inner)?;
                let ty = self.sigs.unwrapped(base.ty()).ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!(
                            "'!' needs an optional, but found {}",
                            self.name_of(base.ty())
                        ),
                    )
                })?;
                Ok(TExpr::Unwrap {
                    base: Box::new(base),
                    ty,
                })
            }
            ExprKind::Binary { op, lhs, rhs }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (matches!(lhs.kind(), ExprKind::Nil)
                        || matches!(rhs.kind(), ExprKind::Nil)) =>
            {
                self.nil_comparison(line, *op, lhs, rhs)
            }
            ExprKind::Int(n) => Ok(TExpr::Int(*n)),
            ExprKind::Bool(b) => Ok(TExpr::Bool(*b)),
            ExprKind::Str(text)
                if expected
                    .is_some_and(|t| t == Ty::Char || self.sigs.unwrapped(t) == Some(Ty::Char)) =>
            {
                Self::character_literal(line, text)
            }
            ExprKind::Str(text) if text.contains('\0') => Err(CheckError::at(
                line,
                "a string literal cannot contain a NUL character",
            )),
            ExprKind::Str(text) => Ok(TExpr::Str(text.clone())),
            ExprKind::Ident(name) => match self.lookup(name, line) {
                Ok(binding) => Ok(TExpr::Local(binding.local, binding.ty)),
                Err(error) => match self.implicit_member(line, name) {
                    None if let Some(read) = self.implicit_computed_read(line, name)? => Ok(read),
                    None if self.sigs.func(&format!("$gget_{name}")).is_some() => {
                        self.call(line, &format!("$gget_{name}"), &[], expected)
                    }
                    None if let Some(reference) =
                        self.function_reference(line, name, expected)? =>
                    {
                        Ok(reference)
                    }
                    Some((receiver, index, field)) => Ok(TExpr::Field {
                        base: Box::new(TExpr::Local(receiver.local, receiver.ty)),
                        index,
                        ty: field.ty(),
                    }),
                    None => Err(error),
                },
            },
            ExprKind::Unary { op, expr: operand } => {
                let operand = self.value(operand)?;
                let symbol = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                    UnaryOp::BitNot => "~",
                };
                if let Some(function) = self.sigs.operator_function(symbol, &[operand.ty()]) {
                    let function = function.to_string();
                    return self.operator_call(line, &function, vec![operand], expected);
                }
                let wanted = match op {
                    UnaryOp::Neg => Ty::Int,
                    UnaryOp::Not => Ty::Bool,
                    UnaryOp::BitNot => Ty::Int,
                };
                self.expect(line, wanted, operand.ty())?;
                Ok(TExpr::Unary {
                    op: *op,
                    expr: Box::new(operand),
                })
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let implicit = |e: &Expr| {
                    matches!(e.kind(), ExprKind::ImplicitMember { .. } | ExprKind::Str(_))
                };
                let literal = |e: &Expr| {
                    matches!(
                        e.kind(),
                        ExprKind::ArrayLiteral(_) | ExprKind::DictLiteral(_)
                    )
                };
                let comparing = matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge
                );
                let (lhs, rhs) = if comparing && implicit(lhs) && !implicit(rhs) {
                    let rhs = self.value(rhs)?;
                    self.expected = Some(rhs.ty());
                    (self.value(lhs)?, rhs)
                } else {
                    let lhs = self.value(lhs)?;
                    if (comparing && implicit(rhs))
                        || ((comparing || *op == BinOp::Add) && literal(rhs))
                    {
                        self.expected = Some(lhs.ty());
                    }
                    let short_circuit = matches!(op, BinOp::And | BinOp::Or);
                    let rhs = if short_circuit {
                        self.branch_value(rhs)?
                    } else {
                        self.value(rhs)?
                    };
                    (lhs, rhs)
                };
                if !matches!(op, BinOp::Is | BinOp::IsNot | BinOp::And | BinOp::Or)
                    && let Some(function) = self
                        .sigs
                        .operator_function(op.symbol(), &[lhs.ty(), rhs.ty()])
                {
                    let function = function.to_string();
                    return self.operator_call(line, &function, vec![lhs, rhs], expected);
                }
                if *op == BinOp::Ne
                    && let Some(function) = self.sigs.operator_function("==", &[lhs.ty(), rhs.ty()])
                {
                    let function = function.to_string();
                    let equal = self.operator_call(line, &function, vec![lhs, rhs], None)?;
                    return Ok(TExpr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(equal),
                    });
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && self.sigs.meta_target(lhs.ty()).is_some()
                    && self.sigs.meta_target(rhs.ty()).is_some()
                {
                    let word = |value: TExpr| TExpr::Field {
                        base: Box::new(value),
                        index: 0,
                        ty: Ty::Int,
                    };
                    return Ok(TExpr::Binary {
                        op: *op,
                        lhs: Box::new(word(lhs)),
                        rhs: Box::new(word(rhs)),
                    });
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (self.sigs.unwrapped(lhs.ty()).is_some()
                        || self.sigs.unwrapped(rhs.ty()).is_some())
                {
                    let target = if self.sigs.unwrapped(lhs.ty()).is_some() {
                        lhs.ty()
                    } else {
                        rhs.ty()
                    };
                    let lhs = self.coerce(line, target, lhs)?;
                    let rhs = self.coerce(line, target, rhs)?;
                    return self.optional_equality(line, *op, lhs, rhs);
                }
                if lhs.ty().is_param_like()
                    && matches!(
                        op,
                        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge
                    )
                {
                    let ty = lhs.ty();
                    return self.parameter_operator(line, *op, ty, lhs, rhs);
                }
                if *op == BinOp::Add
                    && let Some(elem) = self.sigs.array_element(lhs.ty())
                {
                    self.expect(line, lhs.ty(), rhs.ty())?;
                    let ty = lhs.ty();
                    return Ok(TExpr::ArrayOp {
                        op: ArrayOp::Concat,
                        elem,
                        args: vec![lhs, rhs],
                        ty,
                    });
                }
                if matches!(op, BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge)
                    && lhs.ty() == self.sigs.string_index()?
                {
                    self.expect(line, lhs.ty(), rhs.ty())?;
                    let offset = |value: TExpr| TExpr::Field {
                        base: Box::new(value),
                        index: 0,
                        ty: Ty::Int,
                    };
                    return Ok(TExpr::Binary {
                        op: *op,
                        lhs: Box::new(offset(lhs)),
                        rhs: Box::new(offset(rhs)),
                    });
                }
                if *op == BinOp::Add && lhs.ty() == Ty::Str {
                    self.expect(line, Ty::Str, rhs.ty())?;
                    return Ok(TExpr::StrOp {
                        op: StrOp::Concat,
                        args: vec![lhs, rhs],
                    });
                }
                let rhs = if matches!(op, BinOp::Eq | BinOp::Ne)
                    && self.sigs.tuple_elements(lhs.ty()).is_some()
                    && self.sigs.tuple_elements(rhs.ty()).is_some()
                    && lhs.ty() != rhs.ty()
                {
                    self.coerce(line, lhs.ty(), rhs)?
                } else {
                    rhs
                };
                self.operands(line, *op, lhs.ty(), rhs.ty())?;
                if matches!(op, BinOp::Eq | BinOp::Ne) && lhs.ty().is_struct() {
                    return self.struct_equality(line, *op, lhs, rhs);
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (self.sigs.array_element(lhs.ty()).is_some()
                        || self.sigs.table_parts(lhs.ty()).is_some())
                {
                    return self.array_equality(line, *op, lhs, rhs);
                }
                Ok(TExpr::Binary {
                    op: *op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                })
            }
            ExprKind::Call { callee, .. } if callee == PRINT => {
                Err(CheckError::at(line, "print does not produce a value"))
            }
            ExprKind::Call { callee, .. } if callee == FATAL_ERROR => Err(CheckError::at(
                line,
                "fatalError does not produce a value: write it as a statement",
            )),
            ExprKind::Call { callee, .. }
                if matches!(callee.as_str(), "assert" | "precondition")
                    && self.sigs.func(callee).is_none() =>
            {
                Err(CheckError::at(
                    line,
                    format!("{callee} does not produce a value: write it as a statement"),
                ))
            }
            ExprKind::Call { callee, args } => self.call(line, callee, args, expected),
            ExprKind::GenericCall {
                callee,
                type_args,
                args,
            } => self.generic_call(line, callee, type_args, args, expected),
            ExprKind::GenericName { name, .. } => Err(CheckError::at(
                line,
                format!("'{name}' with type arguments is not a value"),
            )),
            ExprKind::ImplicitMember { name, args } => {
                self.implicit_member_value(line, name, args.as_deref(), expected)
            }
            ExprKind::Member { base, name } if self.static_getter(base, name).is_some() => {
                let getter = self.static_getter(base, name).unwrap_or_default();
                self.call(line, &getter, &[], expected)
            }
            ExprKind::Member { base, name }
                if name != "self" && self.enum_target(base).is_some() =>
            {
                self.enum_case(line, base, name, expected)
            }
            ExprKind::MemberCall { base, name, args } if self.enum_target(base).is_some() => {
                self.enum_construct(line, base, name, args, expected)
            }
            ExprKind::MemberCall { base, name, args }
                if self.nested_type_of(base, name).is_some() =>
            {
                let qualified = self.nested_type_of(base, name).unwrap_or_default();
                self.call(line, &qualified, args, expected)
            }
            ExprKind::MemberCall { base, name, args }
                if name == "init" && self.metatype_operand(base).is_some() =>
            {
                let meta = self.value(base)?;
                let target = self.sigs.meta_target(meta.ty()).unwrap_or(Ty::Void);
                self.meta_init(line, target, meta, args, expected)
            }
            ExprKind::MemberCall { base, name, args }
                if name == "init" && self.is_type_init(line, base) =>
            {
                self.type_init_call(line, base, args)
            }
            ExprKind::MemberCall { base, name, args } if self.is_swift_module(base) => {
                self.call(line, name, args, expected)
            }
            ExprKind::MemberCall { base, name, args } => {
                self.method_call(line, base, name, args, expected, None)
            }
            ExprKind::GenericMemberCall {
                base,
                name,
                type_args,
                args,
            } if self.nested_type_of(base, name).is_some() => {
                let qualified = self.nested_type_of(base, name).unwrap_or_default();
                self.generic_call(line, &qualified, type_args, args, expected)
            }
            ExprKind::GenericMemberCall {
                base,
                name,
                type_args,
                args,
            } => self.method_call(line, base, name, args, expected, Some(type_args)),
            ExprKind::Member { base, name } if name == "self" => {
                match self.type_operand(line, base) {
                    Some(target) => self.meta_value(line, target?),
                    None => self.value(base),
                }
            }
            ExprKind::Member { base, name } if name == "lazy" => self.lazy_of(line, base),
            ExprKind::Member { base, name } if self.is_super(base) => {
                self.super_member_read(line, name)
            }
            ExprKind::Member { base, name } => {
                let base = self.value(base)?;
                self.field_of(line, base, name)
            }
            ExprKind::Coalesce { lhs, rhs } => self.coalesce(line, lhs, rhs),
            ExprKind::Ternary {
                cond,
                then,
                otherwise,
            } => self.ternary(line, cond, then, otherwise, expected),
            ExprKind::Cast {
                expr,
                ty,
                forced,
                checked,
            } => self.cast(line, expr, ty, *forced, *checked),
            ExprKind::Coerce { expr, ty } => self.coercion(line, expr, ty),
            ExprKind::OptionalChain { subject, link } => {
                let (held, value, payload) = self.optional_chain(line, subject)?;
                let condition = Self::is_some(held, value);
                self.chain_values.push(payload);
                let access = self.value(link);
                self.chain_values.pop();
                self.chain_result(condition, access?)
            }
            ExprKind::ChainValue => {
                self.chain_values.last().cloned().ok_or_else(|| {
                    CheckError::at(line, "internal error: no optional chain is open")
                })
            }
            ExprKind::Range { .. } => Err(CheckError::at(
                line,
                "a range can only be used in a for loop",
            )),
            ExprKind::ArrayLiteral(items) => self.array_literal(line, items, expected),
            ExprKind::DictLiteral(pairs) => self.dict_literal(line, pairs, expected),
            ExprKind::Tuple(items, _) if items.is_empty() => Ok(TExpr::Zero(Ty::Void)),
            ExprKind::Tuple(items, labels) => self.tuple_literal(line, items, labels, expected),
            ExprKind::Apply { func, args } => self.apply_expr(line, func, args, expected),
            ExprKind::Closure(closure) => {
                let target = expected.map(|ty| self.sigs.unwrapped(ty).unwrap_or(ty));
                let parts = target.and_then(|ty| self.sigs.func_parts(ty));
                let (params, ret) = match parts {
                    Some((params, ret)) => (Some(params), Some(ret)),
                    None => (None, None),
                };
                self.closure_value(line, closure, params, ret)
            }
            ExprKind::TypeCall { ty, args } => {
                self.collection_init(line, ty.name(), Some(ty.args()), args, expected)
            }
            ExprKind::IndexDefault {
                base,
                index,
                default,
            } => {
                let table = self.value(base)?;
                match self.sigs.table_parts(table.ty()) {
                    Some((key, value)) if !self.sigs.is_set(table.ty()) => {
                        self.lookup_entry(line, table, key, value, index, Some(default))
                    }
                    _ => Err(CheckError::at(
                        line,
                        format!(
                            "{} has no subscript with 'default:'",
                            self.name_of(table.ty())
                        ),
                    )),
                }
            }
            ExprKind::Index { base, index } => self.subscript(line, base, index),
        }
    }

    fn static_method_target(
        &self,
        base: &Expr,
        name: &str,
    ) -> Option<(String, Option<Vec<TypeRef>>)> {
        let (path, args) = match base.kind() {
            ExprKind::GenericName {
                name: written,
                type_args,
            } => (written.clone(), Some(type_args.clone())),
            _ => (self.type_path(base)?, None),
        };
        let owner = self.sigs.qualify(&path, &self.scope).unwrap_or(path);
        let qualified = format!("{owner}.$sfn_{name}");
        self.sigs.func(&qualified).map(|_| (qualified, args))
    }

    fn method_call(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        if let Some((qualified, written)) = self.static_method_target(base, name) {
            return self.call_with(
                line,
                &qualified,
                args,
                expected,
                written.as_deref().or(explicit),
            );
        }
        let sigs = self.sigs;
        let picked;
        let name = if sigs.is_overloaded_method(name) {
            let ty = if self.is_super(base) {
                self.super_receiver(line)?.1
            } else {
                self.value(base)?.ty()
            };
            match self.method_member(line, ty, name, args)? {
                Some(member) => {
                    picked = member;
                    picked.as_str()
                }
                None => name,
            }
        } else {
            name
        };
        let (receiver, lookup_ty, dispatching) = if self.is_super(base) {
            let (receiver, parent) = self.super_receiver(line)?;
            (receiver, parent, false)
        } else {
            let receiver = self.value(base)?;
            let ty = receiver.ty();
            if let Ok((_, field)) = self.member_of(line, ty, name)
                && sigs.func_parts(field.ty()).is_some()
            {
                let function = self.field_of(line, receiver, name)?;
                return self.apply_value(line, name, function, None, args);
            }
            let extended = (matches!(ty, Ty::Char | Ty::Str)
                || sigs.array_element(ty).is_some()
                || sigs.table_parts(ty).is_some())
                && sigs.resolve_method(ty, name).is_some();
            if ty == Ty::Char && !extended {
                return self.character_method(line, receiver, name, args);
            }
            if ty == Ty::Str && !extended {
                if explicit.is_some() {
                    return Err(CheckError::at(
                        line,
                        "a method of String takes no explicit type arguments",
                    ));
                }
                return self.string_method(line, receiver, name, args);
            }
            if let Some(elem) = sigs.array_element(ty).filter(|_| !extended) {
                return self.array_method(line, base, receiver, elem, name, args);
            }
            if let Some(parts) = sigs.table_parts(ty).filter(|_| !extended) {
                return self.table_method(line, base, receiver, parts, name, args);
            }
            let requirement_call = matches!(ty, Ty::Param(_) | Ty::Assoc(_))
                || sigs.existential_protocol(ty).is_some();
            if requirement_call && explicit.is_some() {
                return Err(CheckError::at(
                    line,
                    "a protocol requirement takes no explicit type arguments",
                ));
            }
            if matches!(ty, Ty::Param(_) | Ty::Assoc(_)) {
                let bound = self.bound_of(ty);
                if sigs.find_requirement(&bound, name).is_some() {
                    return self.witness_call(line, base, receiver, ty, name, args);
                }
            }
            if let Some(protocol) = sigs.existential_protocol(ty) {
                return self.dispatch_call(line, receiver, &protocol, name, args);
            }
            (receiver, ty, true)
        };
        let renamed = if self.is_lazy(lookup_ty) {
            match (name, args.first().and_then(Arg::label)) {
                ("prefix", Some("while")) => Some("prefixWhile"),
                ("drop", Some("while")) => Some("dropWhile"),
                ("first", Some("where")) => Some("firstWhere"),
                ("contains", Some("where")) => Some("containsWhere"),
                _ => None,
            }
        } else {
            None
        };
        let name = renamed.unwrap_or(name);
        let owner = sigs
            .owner_name(lookup_ty)
            .unwrap_or_else(|| self.name_of(lookup_ty));
        let own_method = sigs.resolve_method(lookup_ty, name);
        let via_extension = own_method.is_none();
        let qualified = own_method
            .or_else(|| sigs.extension_method(lookup_ty, name, &self.bounds))
            .ok_or_else(|| {
                if sigs.owner_name(lookup_ty).is_none() && !lookup_ty.is_param_like() {
                    CheckError::at(
                        line,
                        format!("a value of type {} has no methods", self.name_of(lookup_ty)),
                    )
                } else if lookup_ty.is_param_like() {
                    CheckError::at(
                        line,
                        format!(
                            "'{name}' is not a requirement of the constraints of {}",
                            self.name_of(lookup_ty)
                        ),
                    )
                } else {
                    CheckError::at(line, format!("'{owner}' has no method '{name}'"))
                }
            })?;
        let sig = sigs
            .func(&qualified)
            .ok_or_else(|| CheckError::at(line, format!("'{owner}' has no method '{name}'")))?;
        if sig.is_mutating() && !self.is_mutable_variable(base) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot call the mutating method '{name}' on a constant or a temporary value"
                ),
            ));
        }
        let cell = sigs
            .cell_enum(sig.params()[0].ty())
            .map(|_| sig.params()[0].ty());
        let receiver = match cell {
            Some(cell_ty) => self.enum_cell_receiver(line, base, receiver, cell_ty)?,
            None => receiver,
        };
        let params = &sig.params()[1..];
        let args = &complete_arguments(params, args)[..];
        if args.len() != params.len() {
            return Err(argument_count_error(line, &qualified, params.len(), args));
        }
        let checked = self.check_values(line, sig, params, args, vec![receiver])?;
        let explicit = match explicit {
            Some(given) => {
                let mut all = if via_extension {
                    vec![lookup_ty]
                } else {
                    sigs.type_arguments(lookup_ty)
                };
                let own = sig.generics().len().saturating_sub(all.len());
                all.extend(self.explicit_args(line, &qualified, own, given)?);
                Some(all)
            }
            None => None,
        };
        let call = self.finish_call(line, &qualified, sig, checked, expected, explicit)?;
        let slot =
            if dispatching && lookup_ty.is_class() && sigs.is_overridden_below(lookup_ty, name) {
                sigs.vtable_slot(lookup_ty, name)
            } else {
                None
            };
        Ok(match (call, slot) {
            (TExpr::Call { args, ret, .. }, Some(slot)) => TExpr::VCall { slot, args, ret },
            (other, _) => other,
        })
    }

    fn is_super_init(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::MemberCall { base, name, .. } if name == "init" && self.is_super(base)
        )
    }

    fn super_init(&mut self, line: u32, expr: &Expr, out: &mut Vec<TStmt>) -> CResult<()> {
        let ExprKind::MemberCall { args, .. } = expr.kind() else {
            return Err(CheckError::at(
                line,
                "internal error: not a super.init call",
            ));
        };
        let Some(target) = self.init_self else {
            return Err(CheckError::at(
                line,
                "'super.init' can only be called from an initializer",
            ));
        };
        let (_, parent) = self.super_receiver(line)?;
        if std::mem::replace(&mut self.super_initialized, true) {
            return Err(CheckError::at(line, "'super.init' is called twice"));
        }
        let sigs = self.sigs;
        let parent_name = sigs.owner_name(parent).unwrap_or_default();
        let built = self.call(line, &parent_name, args, Some(parent))?;
        self.expect(line, parent, built.ty())?;
        let Ty::Class(parent_id) = parent else {
            return Err(CheckError::at(
                line,
                "internal error: a superclass is a class",
            ));
        };
        self.adopt_members(line, target, parent_id, built, out)
    }

    fn adopt_members(
        &mut self,
        line: u32,
        target: LocalId,
        source_id: StructId,
        built: TExpr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let source = built.ty();
        let layout = self
            .sigs
            .struct_sig(source_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown class layout"))?;
        let temporary = LocalId::new(self.locals.len());
        self.locals.push(source);
        out.push(TStmt::Let {
            local: temporary,
            init: built,
        });
        for (index, field) in layout.members() {
            out.push(TStmt::AssignField {
                local: target,
                index,
                value: TExpr::Moved(Box::new(TExpr::Field {
                    base: Box::new(TExpr::Local(temporary, source)),
                    index,
                    ty: field.ty(),
                })),
            });
        }
        out.push(TStmt::Free(TExpr::Local(temporary, source)));
        Ok(())
    }

    fn is_self_init(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::MemberCall { base, name, .. }
                if name == "init"
                    && matches!(base.kind(), ExprKind::Ident(n) if n == "self")
                    && self.lookup("self", base.line()).is_ok()
        )
    }

    fn self_init(&mut self, line: u32, expr: &Expr, out: &mut Vec<TStmt>) -> CResult<()> {
        let ExprKind::MemberCall { args, .. } = expr.kind() else {
            return Err(CheckError::at(line, "internal error: not a self.init call"));
        };
        let Some(target) = self.init_self else {
            return Err(CheckError::at(
                line,
                "'self.init' can only be called from an initializer",
            ));
        };
        let ty = self.locals[target.index()];
        let owner = self
            .sigs
            .owner_name(ty)
            .ok_or_else(|| CheckError::at(line, "internal error: an initializer needs a type"))?;
        let built = self.call(line, &owner, args, None)?;
        if let TExpr::Call { callee, .. } = &built
            && *callee == self.name
        {
            return Err(CheckError::at(
                line,
                "an initializer cannot delegate to itself",
            ));
        }
        self.expect(line, ty, built.ty())?;
        match ty {
            Ty::Class(id) => self.adopt_members(line, target, id, built, out),
            _ => {
                out.push(TStmt::Assign {
                    local: target,
                    value: built,
                });
                Ok(())
            }
        }
    }

    fn super_member_read(&mut self, line: u32, name: &str) -> CResult<TExpr> {
        let (receiver, parent) = self.super_receiver(line)?;
        let getter = format!("$get_{name}");
        if self.sigs.resolve_method(parent, &getter).is_some() {
            let call = Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(Expr::new(line, ExprKind::Ident(SUPER.to_string()))),
                    name: getter,
                    args: Vec::new(),
                },
            );
            return self.value(&call);
        }
        let (index, field) = self.member_of(line, receiver.ty(), name)?;
        Ok(TExpr::Field {
            base: Box::new(receiver),
            index,
            ty: field.ty(),
        })
    }

    fn super_member_assign(
        &mut self,
        line: u32,
        target: &Expr,
        name: &str,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<TStmt> {
        let (_, parent) = self.super_receiver(line)?;
        let setter = format!("$set_{name}");
        if let ExprKind::Member { base, .. } = target.kind()
            && self.sigs.resolve_method(parent, &setter).is_some()
        {
            let new_value = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(target.clone()),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let call = Expr::new(
                line,
                ExprKind::MemberCall {
                    base: base.clone(),
                    name: setter,
                    args: vec![Arg::new(None, new_value)],
                },
            );
            return self.expr_stmt(&call);
        }
        let own = Expr::new(
            line,
            ExprKind::Member {
                base: Box::new(Expr::new(line, ExprKind::Ident("self".to_string()))),
                name: name.to_string(),
            },
        );
        let saved = std::mem::replace(&mut self.raw_assign, true);
        let stored = self.assign(line, &own, op, value);
        self.raw_assign = saved;
        stored
    }

    fn in_accessor(&self, prefix: &str, name: &str) -> bool {
        self.name
            .rsplit('.')
            .next()
            .is_some_and(|last| last.strip_prefix(prefix) == Some(name))
    }

    fn own_stored_member(&self, ty: Ty, name: &str) -> bool {
        let sigs = self.sigs;
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return false;
        };
        let inherited = match sigs.superclass(ty) {
            Some(Ty::Class(parent)) => sigs.struct_sig(parent).map_or(0, |s| s.members().count()),
            _ => 0,
        };
        sigs.struct_sig(id).is_some_and(|sig| {
            sig.members()
                .skip(inherited)
                .any(|(_, field)| field.name() == name)
        })
    }

    fn stores_directly(&self, base: &Expr, ty: Ty, prefix: &str, name: &str) -> bool {
        let accessor = format!("$get_{name}");
        if self.sigs.stored_property(ty, &accessor).is_none() {
            return false;
        }
        let is_self = matches!(base.kind(), ExprKind::Ident(n) if n == "self");
        self.in_accessor(prefix, name)
            || (is_self && self.init_self.is_some() && self.own_stored_member(ty, name))
    }

    fn is_super(&self, base: &Expr) -> bool {
        matches!(base.kind(), ExprKind::Ident(name) if name == SUPER && self.lookup(name, base.line()).is_err())
    }

    fn super_receiver(&self, line: u32) -> CResult<(TExpr, Ty)> {
        let binding = self.lookup("self", line).map_err(|_| {
            CheckError::at(line, "'super' can only be used inside a method of a class")
        })?;
        let parent = self.sigs.superclass(binding.ty).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'super' needs a superclass, but {} has none",
                    self.name_of(binding.ty)
                ),
            )
        })?;
        Ok((TExpr::Local(binding.local, binding.ty), parent))
    }

    fn enum_cell_receiver(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        cell_ty: Ty,
    ) -> CResult<TExpr> {
        let ExprKind::Ident(name) = base.kind() else {
            return Err(CheckError::at(
                line,
                "internal error: a cell needs a variable",
            ));
        };
        if !self.cell_call.allowed || self.cell_call.pending.is_some() {
            return Err(CheckError::at(
                line,
                "a mutating method of an enum must be called as a statement of its own, once per statement",
            ));
        }
        let binding = self.lookup(name, line)?;
        let cell = LocalId::new(self.locals.len());
        self.locals.push(cell_ty);
        let before = TStmt::Let {
            local: cell,
            init: TExpr::StructInit {
                ty: cell_ty,
                args: vec![receiver],
            },
        };
        let after = TStmt::Assign {
            local: binding.local,
            value: TExpr::Field {
                base: Box::new(TExpr::Local(cell, cell_ty)),
                index: 0,
                ty: binding.ty,
            },
        };
        self.cell_call.pending = Some((before, after));
        Ok(TExpr::Local(cell, cell_ty))
    }

    fn is_mutable_variable(&mut self, base: &Expr) -> bool {
        match base.kind() {
            ExprKind::Ident(name) => self
                .lookup(name, base.line())
                .is_ok_and(|binding| binding.mutable),
            ExprKind::Member { base: owner, .. } => {
                let through_class = !matches!(owner.kind(), ExprKind::ChainValue)
                    && self.value(owner).is_ok_and(|owner| owner.ty().is_class());
                through_class || self.is_mutable_variable(owner)
            }
            _ => false,
        }
    }

    fn alias_callee(&self, callee: &str, explicit: Option<&[TypeRef]>) -> Option<TypeRef> {
        if !self.sigs.has_aliases() || self.lookup(callee, 0).is_ok() {
            return None;
        }
        self.sigs
            .alias_target(callee, &self.scope, explicit.unwrap_or(&[]))
    }

    fn qualified_type(&self, name: &str) -> Option<String> {
        if !self.sigs.has_nested_types() || self.lookup(name, 0).is_ok() {
            return None;
        }
        self.sigs.qualify(name, &self.scope)
    }

    fn type_path(&self, expr: &Expr) -> Option<String> {
        match expr.kind() {
            ExprKind::Ident(name) if self.lookup(name, expr.line()).is_err() => Some(name.clone()),
            ExprKind::Member { base, name } => Some(format!("{}.{name}", self.type_path(base)?)),
            _ => None,
        }
    }

    fn nested_type_of(&self, base: &Expr, name: &str) -> Option<String> {
        if !self.sigs.has_nested_types() {
            return None;
        }
        let path = self.type_path(base)?;
        self.sigs.qualify(&format!("{path}.{name}"), &self.scope)
    }

    fn enum_target<'e>(&self, base: &'e Expr) -> Option<EnumTarget<'e>> {
        match base.kind() {
            ExprKind::Ident(name) if self.lookup(name, base.line()).is_err() => {
                let name = match self.alias_callee(name, None) {
                    Some(target) if target.args().is_empty() => target.name().to_string(),
                    _ => self.qualified_type(name).unwrap_or_else(|| name.clone()),
                };
                self.sigs.enum_def(&name).map(|def| EnumTarget {
                    def,
                    explicit: None,
                    name,
                })
            }
            ExprKind::GenericName { name, type_args } => {
                let name = self.qualified_type(name).unwrap_or_else(|| name.clone());
                self.sigs.enum_def(&name).map(|def| EnumTarget {
                    def,
                    explicit: Some(type_args.as_slice()),
                    name,
                })
            }
            ExprKind::Member { base: outer, name } => {
                let qualified = self.nested_type_of(outer, name)?;
                self.sigs.enum_def(&qualified).map(|def| EnumTarget {
                    def,
                    explicit: None,
                    name: qualified,
                })
            }
            _ => None,
        }
    }

    fn explicit_args(
        &self,
        line: u32,
        name: &str,
        expected: usize,
        given: &[TypeRef],
    ) -> CResult<Vec<Ty>> {
        if given.len() != expected {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' expects {expected} type argument(s), but {} were given",
                    given.len()
                ),
            ));
        }
        given
            .iter()
            .map(|tr| self.sigs.resolve_type(tr, &self.scope, line))
            .collect()
    }

    fn infer(
        &self,
        line: u32,
        owner: &str,
        generics: &[String],
        patterns: &[Ty],
        values: &[TExpr],
        context: Option<(Ty, Ty)>,
    ) -> CResult<Vec<Ty>> {
        let bound = vec![None; generics.len()];
        self.infer_from(bound, line, owner, generics, patterns, values, context)
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_from(
        &self,
        mut bound: Vec<Option<Ty>>,
        line: u32,
        owner: &str,
        generics: &[String],
        patterns: &[Ty],
        values: &[TExpr],
        context: Option<(Ty, Ty)>,
    ) -> CResult<Vec<Ty>> {
        let mut pending: Vec<(usize, Ty)> = Vec::new();
        for (index, slot) in bound.iter_mut().enumerate() {
            if let Some(ty) = *slot
                && !matches!(ty, Ty::Param(_))
                && self.sigs.has_param(ty)
            {
                pending.push((index, ty));
                *slot = None;
            }
        }
        if let Some((result, expected)) = context {
            let mut attempt = bound.clone();
            if self.sigs.unify(result, expected, &mut attempt) {
                bound = attempt;
            }
        }
        let callee_scope = scope_of(generics);
        for (pattern, value) in patterns.iter().zip(values) {
            if !self.sigs.has_param(*pattern) {
                continue;
            }
            let mut candidate = *pattern;
            let mut unified = false;
            loop {
                let mut attempt = bound.clone();
                if self.sigs.unify(candidate, value.ty(), &mut attempt) {
                    bound = attempt;
                    unified = true;
                    break;
                }
                match self.sigs.unwrapped(candidate) {
                    Some(inner) => candidate = inner,
                    None => break,
                }
            }
            if !unified {
                let wanted = match pattern {
                    Ty::Param(index) => bound.get(*index).copied().flatten().unwrap_or(*pattern),
                    other => *other,
                };
                let shown = if wanted == *pattern {
                    self.sigs.display(wanted, &callee_scope)
                } else {
                    self.name_of(wanted)
                };
                return Err(CheckError::at(
                    line,
                    format!("expected {shown}, but found {}", self.name_of(value.ty())),
                ));
            }
        }
        for _ in 0..pending.len() {
            let args: Vec<Ty> = bound
                .iter()
                .enumerate()
                .map(|(index, ty)| ty.unwrap_or(Ty::Param(index)))
                .collect();
            for (index, ty) in &pending {
                if bound[*index].is_none() {
                    let resolved = self.sigs.subst(*ty, &args, &[], line)?;
                    if !self.sigs.has_param(resolved) {
                        bound[*index] = Some(resolved);
                    }
                }
            }
        }
        bound
            .into_iter()
            .zip(generics)
            .map(|(ty, name)| {
                ty.ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!("cannot infer the type parameter '{name}' of '{owner}'"),
                    )
                })
            })
            .collect()
    }

    fn implicit_member_value(
        &mut self,
        line: u32,
        name: &str,
        args: Option<&[Arg]>,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let Some(context) = expected else {
            return Err(CheckError::at(
                line,
                format!("'.{name}' needs a type from its context"),
            ));
        };
        let inner = sigs.unwrapped(context);
        if name == "init" {
            let target = inner.unwrap_or(context);
            let built = self.meta_init_of(line, target, args.unwrap_or(&[]))?;
            return self.coerce(line, context, built);
        }
        let enum_ty = inner.unwrap_or(context);
        let own_case = matches!(name, "none" | "some");
        let wrapped_case = sigs
            .enum_of(enum_ty)
            .filter(|sig| inner.is_none() || (!own_case && sig.case_index(name).is_some()));
        let Some(sig) = wrapped_case else {
            return match (inner, name, args) {
                (Some(_), "none", None) => Ok(self.none_of(context)),
                (Some(payload), "some", Some([arg])) if arg.label().is_none() => {
                    self.expected = Some(payload);
                    let value = self.value(arg.value())?;
                    self.coerce(line, context, value)
                }
                _ => Err(CheckError::at(
                    line,
                    format!(
                        "'.{name}' needs an enum type from its context, but found {}",
                        self.name_of(context)
                    ),
                )),
            };
        };
        let target = EnumTarget {
            def: sigs
                .enum_def(sig.base_name())
                .ok_or_else(|| CheckError::at(line, "internal error: an enum has no definition"))?,
            explicit: None,
            name: sig.base_name().to_string(),
        };
        let built = match args {
            Some(args) => self.enum_construct_of(line, target, name, args, Some(enum_ty))?,
            None => self.enum_case_of(line, target, name, Some(enum_ty))?,
        };
        self.coerce(line, context, built)
    }

    fn enum_case(
        &self,
        line: u32,
        base: &Expr,
        name: &str,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let Some(target) = self.enum_target(base) else {
            return Err(CheckError::at(line, "internal error: not an enum name"));
        };
        self.enum_case_of(line, target, name, expected)
    }

    fn enum_case_of(
        &self,
        line: u32,
        target: EnumTarget<'_>,
        name: &str,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let EnumTarget {
            def,
            explicit,
            name: base_name,
        } = target;
        let sigs = self.sigs;
        let generics = sigs.enum_generics(def);
        let args = match (generics.is_empty(), explicit) {
            (true, None) => Vec::new(),
            (_, Some(given)) => self.explicit_args(line, &base_name, generics.len(), given)?,
            (false, None) => {
                let identity: Vec<Ty> = (0..generics.len()).map(Ty::Param).collect();
                let pattern = sigs.instantiate_enum(def, identity, &scope_of(generics), line)?;
                let context = expected.map(|e| (sigs.enum_ty(pattern), e));
                self.infer(line, &base_name, generics, &[], &[], context)
                    .map_err(|_| {
                        CheckError::at(
                            line,
                            format!(
                                "cannot infer the type parameters of '{base_name}'; write '{base_name}<...>.{name}'"
                            ),
                        )
                    })?
            }
        };
        let id = sigs.instantiate_enum(def, args, &self.scope, line)?;
        let sig = sigs
            .enum_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown enum"))?;
        let index = sig.case_index(name).ok_or_else(|| {
            CheckError::at(line, format!("'{}' has no case '{name}'", sig.name()))
        })?;
        if !sig.cases()[index].payload().is_empty() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}.{name}' carries values and must be called with them",
                    sig.name()
                ),
            ));
        }
        let ty = sigs.enum_ty(id);
        if sig.has_payload() {
            Ok(TExpr::StructInit {
                ty,
                args: self.pad_payload(ty, vec![TExpr::Int(index as i64)]),
            })
        } else {
            Ok(TExpr::EnumCase { ty, index })
        }
    }

    fn enum_construct(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let Some(target) = self.enum_target(base) else {
            return Err(CheckError::at(line, "internal error: not an enum name"));
        };
        self.enum_construct_of(line, target, name, args, expected)
    }

    fn enum_construct_of(
        &mut self,
        line: u32,
        target: EnumTarget<'_>,
        name: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let EnumTarget {
            def,
            explicit,
            name: base_name,
        } = target;
        let sigs = self.sigs;
        let generics = sigs.enum_generics(def);
        let inferring = !generics.is_empty() && explicit.is_none();
        let pattern_id = if inferring {
            let identity: Vec<Ty> = (0..generics.len()).map(Ty::Param).collect();
            sigs.instantiate_enum(def, identity, &scope_of(generics), line)?
        } else {
            let given = explicit.unwrap_or(&[]);
            let type_args = self.explicit_args(line, &base_name, generics.len(), given)?;
            sigs.instantiate_enum(def, type_args, &self.scope, line)?
        };
        let pattern_sig = sigs
            .enum_sig(pattern_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown enum"))?;
        let index = pattern_sig
            .case_index(name)
            .ok_or_else(|| CheckError::at(line, format!("'{base_name}' has no case '{name}'")))?;
        let payload = pattern_sig.cases()[index].payload().to_vec();
        if args.len() != payload.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}.{name}' takes {} value(s), but {} were given",
                    pattern_sig.name(),
                    payload.len(),
                    args.len()
                ),
            ));
        }
        let labels = pattern_sig.cases()[index].labels().to_vec();
        let mut values = Vec::with_capacity(args.len());
        for ((arg, wanted), label) in args.iter().zip(&payload).zip(&labels) {
            self.expect_label(line, arg, label.as_deref())?;
            if !inferring {
                self.expected = Some(*wanted);
            }
            values.push(self.value(arg.value())?);
        }
        let id = if inferring {
            let context = expected.map(|e| (sigs.enum_ty(pattern_id), e));
            let type_args = self.infer(line, &base_name, generics, &payload, &values, context)?;
            sigs.instantiate_enum(def, type_args, &self.scope, line)?
        } else {
            let mut coerced = Vec::with_capacity(values.len());
            for (value, expected) in values.into_iter().zip(&payload) {
                coerced.push(self.coerce(line, *expected, value)?);
            }
            values = coerced;
            pattern_id
        };
        let ty = sigs.enum_ty(id);
        let placed = sigs
            .enum_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown enum"))?
            .cases()[index]
            .slots()
            .to_vec();
        let mut args = self.pad_payload(ty, vec![TExpr::Int(index as i64)]);
        for (value, slot) in values.into_iter().zip(placed) {
            args[slot] = value;
        }
        Ok(TExpr::StructInit { ty, args })
    }

    fn nil_comparison(&mut self, line: u32, op: BinOp, lhs: &Expr, rhs: &Expr) -> CResult<TExpr> {
        let subject = if matches!(rhs.kind(), ExprKind::Nil) {
            lhs
        } else {
            rhs
        };
        if matches!(subject.kind(), ExprKind::Nil) {
            return Err(CheckError::at(line, "nil cannot be compared with nil"));
        }
        let value = self.value(subject)?;
        if self.sigs.unwrapped(value.ty()).is_none() {
            return Err(CheckError::at(
                line,
                format!(
                    "a value of type {} is not an optional, so it cannot be compared with nil",
                    self.name_of(value.ty())
                ),
            ));
        }
        Ok(TExpr::Binary {
            op,
            lhs: Box::new(TExpr::Field {
                base: Box::new(value),
                index: 0,
                ty: Ty::Int,
            }),
            rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
        })
    }

    fn dispatch_call(
        &mut self,
        line: u32,
        receiver: TExpr,
        protocol: &str,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let own = [protocol.to_string()];
        let (protocol, requirement) = sigs
            .protocol_closure(&own)
            .into_iter()
            .find_map(|owner| Some((owner, sigs.protocol(owner)?.requirement(name)?)))
            .ok_or_else(|| {
                CheckError::at(
                    line,
                    format!("'{name}' is not a requirement of the protocol '{protocol}'"),
                )
            })?;
        if requirement.is_mutating() {
            return Err(CheckError::at(
                line,
                format!(
                    "the mutating requirement '{name}' cannot be called through a value of the protocol '{protocol}'"
                ),
            ));
        }
        let params = requirement.params();
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut checked = vec![receiver];
        for (arg, param) in args.iter().zip(params) {
            self.expect_label(line, arg, param.label())?;
            self.expected = Some(param.ty());
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, param.ty(), value)?);
        }
        Ok(TExpr::Dispatch {
            protocol: protocol.to_string(),
            method: name.to_string(),
            args: checked,
            ret: requirement.ret(),
        })
    }

    fn witness_call(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        ty: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let (protocol, requirement) = sigs.find_requirement(&bound, name).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'{name}' is not a requirement of the constraints of {}",
                    self.name_of(ty)
                ),
            )
        })?;
        if requirement.is_mutating() && !self.is_mutable_variable(base) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot call the mutating method '{name}' on a constant or a temporary value"
                ),
            ));
        }
        let params = requirement.params();
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut checked = vec![receiver];
        for (arg, param) in args.iter().zip(params) {
            self.expect_label(line, arg, param.label())?;
            let wanted = sigs.subst_with(param.ty(), &[ty], &self.scope, &self.rewrites, line)?;
            if !sigs.has_param(wanted) {
                self.expected = Some(wanted);
            }
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, wanted, value)?);
        }
        let ret = sigs.subst_with(requirement.ret(), &[ty], &self.scope, &self.rewrites, line)?;
        Ok(TExpr::Witness {
            protocol: protocol.name().to_string(),
            method: name.to_string(),
            self_ty: ty,
            args: checked,
            ret,
        })
    }

    fn param_init(&mut self, line: u32, ty: Ty, args: &[Arg]) -> CResult<TExpr> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let found = sigs.init_requirements(&bound).into_iter().find(|(_, r)| {
            r.params().len() == args.len()
                && r.params()
                    .iter()
                    .zip(args)
                    .all(|(param, arg)| param.label() == arg.label())
        });
        let Some((protocol, requirement)) = found else {
            return Err(CheckError::at(
                line,
                format!(
                    "{} has no initializer requirement for these arguments: constrain it to a protocol that declares one",
                    self.name_of(ty)
                ),
            ));
        };
        let mut checked = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(requirement.params()) {
            let wanted = sigs.subst_with(param.ty(), &[ty], &self.scope, &self.rewrites, line)?;
            if !sigs.has_param(wanted) {
                self.expected = Some(wanted);
            }
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, wanted, value)?);
        }
        Ok(TExpr::Witness {
            protocol: protocol.name().to_string(),
            method: requirement.name().to_string(),
            self_ty: ty,
            args: checked,
            ret: ty,
        })
    }

    fn parameter_operator(
        &mut self,
        line: u32,
        op: BinOp,
        ty: Ty,
        lhs: TExpr,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        let bound = self.bound_of(ty);
        let (protocol, method) = match op {
            BinOp::Eq | BinOp::Ne => (EQUATABLE, "=="),
            BinOp::Lt => (COMPARABLE, "<"),
            BinOp::Gt => (COMPARABLE, ">"),
            BinOp::Le => (COMPARABLE, "<="),
            BinOp::Ge => (COMPARABLE, ">="),
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("the operator is not supported for {}", self.name_of(ty)),
                ));
            }
        };
        if !bound_includes(&bound, protocol) {
            return Err(CheckError::at(
                line,
                format!(
                    "{} needs the constraint '{protocol}' to be used with this operator",
                    self.name_of(ty)
                ),
            ));
        }
        self.expect(line, ty, rhs.ty())?;
        let witness = TExpr::Witness {
            protocol: protocol.to_string(),
            method: method.to_string(),
            self_ty: ty,
            args: vec![lhs, rhs],
            ret: Ty::Bool,
        };
        Ok(if op == BinOp::Ne {
            TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(witness),
            }
        } else {
            witness
        })
    }

    fn struct_equality(&mut self, line: u32, op: BinOp, lhs: TExpr, rhs: TExpr) -> CResult<TExpr> {
        let ty = lhs.ty();
        let leaves = self.sigs.equality_leaves(line, ty)?;
        let left = self.temp(ty);
        let right = self.temp(ty);
        let mut operands = Some((lhs, rhs));
        let mut all: Option<TExpr> = None;
        for path in &leaves {
            let (left_root, right_root) = match operands.take() {
                Some((lhs, rhs)) => (
                    TExpr::Bind {
                        local: left,
                        init: Box::new(lhs),
                    },
                    TExpr::Bind {
                        local: right,
                        init: Box::new(rhs),
                    },
                ),
                None => (TExpr::Local(left, ty), TExpr::Local(right, ty)),
            };
            let reach = |root: TExpr| {
                path.iter().fold(root, |base, (index, ty)| TExpr::Field {
                    base: Box::new(base),
                    index: *index,
                    ty: *ty,
                })
            };
            let leaf = path.last().map_or(ty, |(_, ty)| *ty);
            let same = self.equality_of(line, leaf, reach(left_root), reach(right_root))?;
            all = Some(match all {
                None => same,
                Some(before) => TExpr::Binary {
                    op: BinOp::And,
                    lhs: Box::new(before),
                    rhs: Box::new(same),
                },
            });
        }
        let all = all.unwrap_or(TExpr::Bool(true));
        Ok(if op == BinOp::Ne {
            TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(all),
            }
        } else {
            all
        })
    }

    fn equality_of(&mut self, line: u32, ty: Ty, lhs: TExpr, rhs: TExpr) -> CResult<TExpr> {
        match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) => Ok(TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            }),
            Ty::Param(_) | Ty::Assoc(_) => self.parameter_operator(line, BinOp::Eq, ty, lhs, rhs),
            _ if self.sigs.array_element(ty).is_some() || self.sigs.table_parts(ty).is_some() => {
                self.array_equality(line, BinOp::Eq, lhs, rhs)
            }
            _ if self.sigs.unwrapped(ty).is_some() => {
                self.optional_equality(line, BinOp::Eq, lhs, rhs)
            }
            Ty::Struct(_) if self.sigs.enum_of(ty).is_none() => {
                self.struct_equality(line, BinOp::Eq, lhs, rhs)
            }
            other => Err(CheckError::at(
                line,
                format!("equality is not supported for {}", self.name_of(other)),
            )),
        }
    }

    fn array_equality(&mut self, line: u32, op: BinOp, lhs: TExpr, rhs: TExpr) -> CResult<TExpr> {
        let ty = lhs.ty();
        if let Some(elem) = self.sigs.array_element(ty) {
            self.equality_of(line, elem, TExpr::Zero(elem), TExpr::Zero(elem))?;
        }
        if let Some((_, value)) = self.sigs.table_parts(ty)
            && value != Ty::Void
        {
            self.equality_of(line, value, TExpr::Zero(value), TExpr::Zero(value))?;
        }
        let equal = TExpr::Call {
            callee: EQUAL.to_string(),
            type_args: vec![ty],
            args: vec![lhs, rhs],
            ret: Ty::Bool,
        };
        Ok(if op == BinOp::Ne {
            TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(equal),
            }
        } else {
            equal
        })
    }

    fn optional_equality(
        &mut self,
        line: u32,
        op: BinOp,
        lhs: TExpr,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        let ty = lhs.ty();
        let Some(inner) = self.sigs.unwrapped(ty) else {
            return Err(CheckError::at(line, "internal error: not an optional"));
        };
        let left = self.temp(ty);
        let right = self.temp(ty);
        let tag = |held: LocalId, source: Option<TExpr>| TExpr::Field {
            base: Box::new(match source {
                Some(value) => TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                },
                None => TExpr::Local(held, ty),
            }),
            index: 0,
            ty: Ty::Int,
        };
        let payload = |held: LocalId| TExpr::Field {
            base: Box::new(TExpr::Local(held, ty)),
            index: 1,
            ty: inner,
        };
        let same_tag = TExpr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(tag(left, Some(lhs))),
            rhs: Box::new(tag(right, Some(rhs))),
        };
        let is_none = TExpr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(tag(left, None)),
            rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
        };
        let values = self.equality_of(line, inner, payload(left), payload(right))?;
        let equal = TExpr::Binary {
            op: BinOp::And,
            lhs: Box::new(same_tag),
            rhs: Box::new(TExpr::Binary {
                op: BinOp::Or,
                lhs: Box::new(is_none),
                rhs: Box::new(values),
            }),
        };
        Ok(if op == BinOp::Ne {
            TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(equal),
            }
        } else {
            equal
        })
    }

    fn operands(&self, line: u32, op: BinOp, lhs: Ty, rhs: Ty) -> CResult<()> {
        match op {
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge if lhs == Ty::Str => {
                self.expect(line, Ty::Str, rhs)
            }
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge if lhs == Ty::Char => {
                self.expect(line, Ty::Char, rhs)
            }
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::Div
            | BinOp::Rem
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::Lt
            | BinOp::Gt
            | BinOp::Le
            | BinOp::Ge => {
                self.expect(line, Ty::Int, lhs)?;
                self.expect(line, Ty::Int, rhs)
            }
            BinOp::Eq | BinOp::Ne => {
                self.expect(line, lhs, rhs)?;
                let comparable =
                    matches!(lhs, Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_))
                        || self.sigs.array_element(lhs).is_some()
                        || self.sigs.table_parts(lhs).is_some()
                        || (lhs.is_struct() && self.sigs.enum_of(lhs).is_none());
                if comparable {
                    Ok(())
                } else {
                    Err(CheckError::at(
                        line,
                        format!("equality is not supported for {} yet", self.name_of(lhs)),
                    ))
                }
            }
            BinOp::Is | BinOp::IsNot => {
                if lhs.is_class()
                    && rhs.is_class()
                    && (self.sigs.is_subclass(lhs, rhs) || self.sigs.is_subclass(rhs, lhs))
                {
                    Ok(())
                } else {
                    Err(CheckError::at(
                        line,
                        "'===' and '!==' compare instances of related classes",
                    ))
                }
            }
            BinOp::And | BinOp::Or => {
                self.expect(line, Ty::Bool, lhs)?;
                self.expect(line, Ty::Bool, rhs)
            }
        }
    }

    fn call(
        &mut self,
        line: u32,
        callee: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        self.call_with(line, callee, args, expected, None)
    }

    fn call_with(
        &mut self,
        line: u32,
        callee: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        if let Some(op) = operator_of_call(callee) {
            return self.custom_operator(line, &op, args, expected);
        }
        if explicit.is_none()
            && self.lookup(callee, line).is_err()
            && self.sigs.alias_generic_count(callee, &self.scope) > 0
        {
            return Err(CheckError::at(
                line,
                format!("the type alias '{callee}' needs its type arguments: write {callee}<...>"),
            ));
        }
        if let Some(target) = self.alias_callee(callee, explicit) {
            let type_args = target.args().to_vec();
            let explicit = (!type_args.is_empty()).then_some(type_args.as_slice());
            return self.call_with(line, target.name(), args, expected, explicit);
        }
        if explicit.is_none()
            && self.lookup(callee, line).is_err()
            && let Some(ty) = self
                .scope
                .iter()
                .rev()
                .find(|(name, _)| name == callee)
                .map(|(_, ty)| *ty)
                .filter(|ty| ty.is_param_like())
        {
            return self.param_init(line, ty, args);
        }
        if matches!(callee, ARRAY | DICTIONARY | SET) {
            return self.collection_init(line, callee, explicit, args, expected);
        }
        if callee == "type"
            && explicit.is_none()
            && self.lookup(callee, line).is_err()
            && self.sigs.func(callee).is_none()
        {
            let [arg] = args else {
                return Err(CheckError::at(line, "type(of:) takes one value"));
            };
            if arg.label() != Some("of") {
                return Err(CheckError::at(
                    line,
                    "type(of:) takes one value labeled 'of'",
                ));
            }
            let held = self.value(arg.value())?;
            let ty = held.ty();
            if ty.is_class() && !self.sigs.has_param(ty) {
                let desc = TExpr::Field {
                    base: Box::new(held),
                    index: DESC_SLOT,
                    ty: Ty::Int,
                };
                return self.meta_with(line, ty, desc);
            }
            return self.meta_value(line, ty);
        }
        if callee == "zip" && self.lookup(callee, line).is_err() && self.sigs.func(callee).is_none()
        {
            return self.zip_call(line, args);
        }
        if let Ok(binding) = self.lookup(callee, line)
            && self.sigs.func_parts(binding.ty).is_some()
        {
            return self.call_value(line, callee, binding, args);
        }
        if let Ok(binding) = self.lookup(callee, line)
            && self.has_call_as_function(binding.ty)
        {
            let base = Expr::new(line, ExprKind::Ident(callee.to_string()));
            return self.method_call(line, &base, CALL_AS_FUNCTION, args, expected, None);
        }
        if explicit.is_none()
            && !self.init_only
            && self.lookup(callee, line).is_err()
            && self
                .sigs
                .func(&format!("{callee}.{CALL_AS_FUNCTION}"))
                .is_some()
            && let Some((last, init_args)) = args.split_last()
            && last.label().is_none()
            && matches!(last.value().kind(), ExprKind::Closure(_))
        {
            let saved = std::mem::replace(&mut self.init_only, true);
            let attempt = self.call_with(line, callee, args, expected, None);
            self.init_only = saved;
            if attempt.is_ok() {
                return attempt;
            }
            let made = Expr::new(
                line,
                ExprKind::Call {
                    callee: callee.to_string(),
                    args: init_args.to_vec(),
                },
            );
            return self.method_call(
                line,
                &made,
                CALL_AS_FUNCTION,
                std::slice::from_ref(last),
                expected,
                None,
            );
        }
        if let Some((_, template)) = self.templates.iter().rev().find(|(n, _)| n == callee) {
            let template = Rc::clone(template);
            return self.template_call(line, template, args, expected, explicit);
        }
        if callee == "String" {
            return self.string_conversion(line, args);
        }
        if callee == "Character" {
            return self.character_conversion(line, args);
        }
        let sigs = self.sigs;
        let type_callee = self.qualified_type(callee);
        let callee = type_callee.as_deref().unwrap_or(callee);
        if let Some(receiver) = self.lookup("self", line).ok()
            && (sigs.resolve_method(receiver.ty, callee).is_some()
                || (sigs.is_overloaded_method(callee)
                    && !sigs
                        .method_candidates(
                            receiver.ty,
                            callee,
                            &self.bound_of(receiver.ty),
                            &self.bounds,
                        )
                        .is_empty())
                || sigs
                    .extension_method(receiver.ty, callee, &self.bounds)
                    .is_some()
                || (receiver.ty.is_param_like()
                    && sigs
                        .find_requirement(&self.bound_of(receiver.ty), callee)
                        .is_some()))
        {
            let base = Expr::new(line, ExprKind::Ident("self".to_string()));
            return self.method_call(line, &base, callee, args, expected, explicit);
        }
        let is_type = sigs.struct_def(callee).is_some() || sigs.enum_def(callee).is_some();
        if is_type && sigs.has_init(callee) {
            return self.init_call(line, callee, args, expected, explicit);
        }
        if let Some(def) = sigs.struct_def(callee) {
            return self.struct_init(line, def, None, args, expected);
        }
        if !sigs.overloads(callee).is_empty() {
            return self.overload_call(line, callee, args, expected, explicit);
        }
        let sig = sigs
            .func(callee)
            .ok_or_else(|| CheckError::at(line, format!("cannot find function '{callee}'")))?;
        let checked = self.check_arguments(line, callee, sig, args)?;
        let explicit = match explicit {
            Some(given) => Some(self.explicit_args(line, callee, sig.generics().len(), given)?),
            None => None,
        };
        self.finish_call(line, callee, sig, checked, expected, explicit)
    }

    fn custom_operator(
        &mut self,
        line: u32,
        op: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if let Some(first) = args.first() {
            let lhs_ty = self.value(first.value())?.ty();
            if let Some(function) = self.sigs.inout_operator_function(op, lhs_ty, args.len()) {
                let function = function.to_string();
                let mut passed: Vec<Arg> = args.to_vec();
                passed[0] = Arg::new(
                    None,
                    Expr::new(line, ExprKind::InOut(Box::new(first.value().clone()))),
                );
                return self.call_with(line, &function, &passed, expected, None);
            }
        }
        let mut operands = Vec::with_capacity(args.len());
        for arg in args {
            operands.push(self.value(arg.value())?);
        }
        let types: Vec<Ty> = operands.iter().map(TExpr::ty).collect();
        let Some(function) = self.sigs.operator_function(op, &types) else {
            let names: Vec<String> = types.iter().map(|ty| self.name_of(*ty)).collect();
            return Err(CheckError::at(
                line,
                format!(
                    "no operator '{op}' for operands of type {}",
                    names.join(" and ")
                ),
            ));
        };
        let function = function.to_string();
        self.operator_call(line, &function, operands, expected)
    }

    fn operator_call(
        &self,
        line: u32,
        function: &str,
        args: Vec<TExpr>,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sig = self.sigs.func(function).ok_or_else(|| {
            CheckError::at(
                line,
                format!("internal error: no operator function '{function}'"),
            )
        })?;
        self.finish_call(line, function, sig, args, expected, None)
    }

    fn check_arguments(
        &mut self,
        line: u32,
        callee: &str,
        sig: &FuncSig,
        args: &[Arg],
    ) -> CResult<Vec<TExpr>> {
        let args = &complete_arguments(sig.params(), args)[..];
        if args.len() != sig.params().len() {
            return Err(argument_count_error(line, callee, sig.params().len(), args));
        }
        self.check_values(line, sig, sig.params(), args, Vec::new())
    }

    fn inout_argument(&mut self, line: u32, expr: &Expr) -> CResult<TExpr> {
        let sigs = self.sigs;
        let ExprKind::InOut(target) = expr.kind() else {
            return Err(CheckError::at(
                line,
                "an inout argument needs '&' before the variable",
            ));
        };
        let read = self.value(target)?;
        let ty = read.ty();
        let cell = sigs.cell_of(ty);
        let held = self.temp(cell);
        let copy = TExpr::Bind {
            local: held,
            init: Box::new(sigs.construct(cell, vec![read])),
        };
        let name = format!("$inout{}", self.locals.len());
        let result = self.declare(line, &name, ty, false)?;
        let written = Expr::new(line, ExprKind::Ident(name));
        let update = Update::Assign {
            op: None,
            value: &written,
        };
        let stores = self.update_stmts(line, target, &update)?;
        self.inout_after.push(TStmt::Let {
            local: result,
            init: TExpr::Field {
                base: Box::new(TExpr::Local(held, cell)),
                index: crate::tir::HEADER_SLOTS,
                ty,
            },
        });
        self.inout_after.extend(stores);
        Ok(copy)
    }

    fn check_values(
        &mut self,
        line: u32,
        sig: &FuncSig,
        params: &[ParamSig],
        args: &[Arg],
        prefix: Vec<TExpr>,
    ) -> CResult<Vec<TExpr>> {
        let sigs = self.sigs;
        let mut checked: Vec<Option<TExpr>> = prefix.into_iter().map(Some).collect();
        let offset = checked.len();
        let mut deferred = Vec::new();
        for (index, (arg, param)) in args.iter().zip(params).enumerate() {
            self.expect_label(line, arg, param.label())?;
            if param.is_inout() {
                let value = self.inout_argument(line, arg.value())?;
                checked.push(Some(value));
                continue;
            }
            if matches!(arg.value().kind(), ExprKind::InOut(_)) {
                return Err(CheckError::at(
                    line,
                    "'&' was written, but this parameter is not an inout parameter",
                ));
            }
            let closure_param = sigs.func_parts(param.ty()).is_some() && sigs.has_param(param.ty());
            if closure_param && matches!(arg.value().kind(), ExprKind::Closure(_)) {
                deferred.push(index);
                checked.push(None);
                continue;
            }
            if !sigs.has_param(param.ty()) {
                self.expected = Some(param.ty());
            }
            checked.push(Some(self.value(arg.value())?));
        }
        if !deferred.is_empty() {
            let patterns: Vec<Ty> = sig.params().iter().map(ParamSig::ty).collect();
            let mut bound: Vec<Option<Ty>> = vec![None; sig.generics().len()];
            for (pattern, value) in patterns.iter().zip(&checked) {
                if let Some(value) = value {
                    let mut attempt = bound.clone();
                    if sigs.unify(*pattern, value.ty(), &mut attempt) {
                        bound = attempt;
                    }
                }
            }
            for index in deferred {
                let ExprKind::Closure(closure) = args[index].value().kind() else {
                    continue;
                };
                let pattern = params[index].ty();
                let Some((pattern_params, pattern_ret)) = sigs.func_parts(pattern) else {
                    continue;
                };
                let known: Option<Vec<Ty>> = pattern_params
                    .iter()
                    .map(|p| sigs.subst_known(*p, &bound))
                    .collect();
                let ret = sigs.subst_known(pattern_ret, &bound);
                let value = self.closure_value(line, closure, known, ret)?;
                checked[offset + index] = Some(value);
            }
        }
        Ok(checked.into_iter().flatten().collect())
    }

    fn init_call(
        &mut self,
        line: u32,
        owner: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let names = sigs.initializers(owner);
        let candidates: Vec<&String> = if names.len() == 1 {
            names.iter().collect()
        } else {
            names
                .iter()
                .filter(|name| {
                    sigs.func(name).is_some_and(|sig| {
                        let completed = complete_arguments(sig.params(), args);
                        completed.len() == sig.params().len()
                            && sig
                                .params()
                                .iter()
                                .zip(completed.iter())
                                .all(|(param, arg)| param.label() == arg.label())
                    })
                })
                .collect()
        };
        let exact: Vec<&String> = candidates
            .iter()
            .copied()
            .filter(|name| {
                sigs.func(name)
                    .is_some_and(|sig| sig.params().len() == args.len())
            })
            .collect();
        let candidates = if exact.is_empty() { candidates } else { exact };
        let (name, checked) = match candidates.as_slice() {
            [] => return Err(self.no_initializer(line, owner)),
            [only] => {
                let sig = sigs
                    .func(only)
                    .ok_or_else(|| CheckError::at(line, "internal error: unknown initializer"))?;
                (
                    (*only).clone(),
                    self.check_arguments(line, only, sig, args)?,
                )
            }
            several => self.choose_initializer(line, owner, several, args)?,
        };
        let sig = sigs
            .func(&name)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown initializer"))?;
        let explicit = match explicit {
            Some(given) => {
                let owned = sigs.owner_generics(owner).min(sig.generics().len());
                Some(self.explicit_args(line, owner, owned, given)?)
            }
            None => None,
        };
        self.finish_call(line, &name, sig, checked, expected, explicit)
    }

    fn no_initializer(&self, line: u32, owner: &str) -> CheckError {
        let prefix = format!("{owner}.");
        let choices: Vec<&str> = self
            .sigs
            .initializers(owner)
            .iter()
            .map(|name| name.strip_prefix(&prefix).unwrap_or(name))
            .collect();
        CheckError::at(
            line,
            format!(
                "no initializer of '{owner}' takes these arguments; the choices are {}",
                choices.join(", ")
            ),
        )
    }

    fn choose_initializer(
        &mut self,
        line: u32,
        owner: &str,
        candidates: &[&String],
        args: &[Arg],
    ) -> CResult<(String, Vec<TExpr>)> {
        let sigs = self.sigs;
        let cands: Vec<Cand> = candidates
            .iter()
            .filter_map(|name| {
                let sig = sigs.func(name)?;
                Some(Cand {
                    name,
                    params: sig.params(),
                    generics: sig.generics().len(),
                })
            })
            .collect();
        match self.best_candidate(&cands, args)? {
            Choice::Chosen(name, checked) => Ok((name, checked)),
            Choice::Tied => Err(CheckError::at(
                line,
                format!("ambiguous use of an initializer of '{owner}'"),
            )),
            Choice::Nothing => Err(self.no_initializer(line, owner)),
        }
    }

    fn best_candidate(&mut self, candidates: &[Cand], args: &[Arg]) -> CResult<Choice> {
        let sigs = self.sigs;
        let mut checked = Vec::with_capacity(args.len());
        for (position, arg) in args.iter().enumerate() {
            let wanted: Vec<Ty> = candidates
                .iter()
                .filter_map(|cand| cand.params.get(position))
                .map(ParamSig::ty)
                .collect();
            if let Some(first) = wanted.first()
                && wanted.iter().all(|ty| ty == first)
                && !sigs.has_param(*first)
            {
                self.expected = Some(*first);
            }
            checked.push(self.value(arg.value())?);
        }
        let mut best: Option<(usize, &str)> = None;
        let mut tied = false;
        for cand in candidates {
            let Some(score) = self.candidate_score(cand.params, cand.generics, &checked) else {
                continue;
            };
            match best {
                Some((top, _)) if score < top => {}
                Some((top, _)) if score == top => tied = true,
                _ => {
                    best = Some((score, cand.name));
                    tied = false;
                }
            }
        }
        Ok(match best {
            None => Choice::Nothing,
            Some(_) if tied => Choice::Tied,
            Some((_, name)) => Choice::Chosen(name.to_string(), checked),
        })
    }

    fn method_member(
        &mut self,
        line: u32,
        ty: Ty,
        base: &str,
        args: &[Arg],
    ) -> CResult<Option<String>> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let found = sigs.method_candidates(ty, base, &bound, &self.bounds);
        let by_labels: Vec<Cand> = found
            .iter()
            .filter(|cand| {
                let completed = complete_arguments(cand.params(), args);
                completed.len() == cand.params().len()
                    && cand
                        .params()
                        .iter()
                        .zip(completed.iter())
                        .all(|(param, arg)| param.label() == arg.label())
            })
            .map(|cand| Cand {
                name: cand.member(),
                params: cand.params(),
                generics: cand.generics(),
            })
            .collect();
        let exact: Vec<Cand> = by_labels
            .iter()
            .filter(|cand| cand.params.len() == args.len())
            .map(|cand| Cand {
                name: cand.name,
                params: cand.params,
                generics: cand.generics,
            })
            .collect();
        match (by_labels.as_slice(), exact.as_slice()) {
            (_, _) if found.is_empty() => Ok(None),
            ([], _) => Err(self.no_overload_among(line, base, &found)),
            ([only], _) => Ok(Some(only.name.to_string())),
            (_, []) => Err(self.no_overload_among(line, base, &found)),
            (_, several) => match self.best_candidate(several, args)? {
                Choice::Chosen(name, _) => Ok(Some(name)),
                Choice::Tied => Err(CheckError::at(line, format!("ambiguous use of '{base}'"))),
                Choice::Nothing => Err(self.no_overload_among(line, base, &found)),
            },
        }
    }

    fn no_overload_among(&self, line: u32, base: &str, found: &[MethodCandidate]) -> CheckError {
        let choices: Vec<&str> = found
            .iter()
            .map(|cand| cand.member().strip_prefix(base).unwrap_or(cand.member()))
            .collect();
        CheckError::at(
            line,
            format!(
                "no overload of '{base}' takes these arguments; the choices are {}",
                choices.join(", ")
            ),
        )
    }

    fn overload_call(
        &mut self,
        line: u32,
        base: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let by_labels: Vec<&String> = sigs
            .overloads(base)
            .iter()
            .filter(|name| {
                sigs.func(name).is_some_and(|sig| {
                    let completed = complete_arguments(sig.params(), args);
                    completed.len() == sig.params().len()
                        && sig
                            .params()
                            .iter()
                            .zip(completed.iter())
                            .all(|(param, arg)| param.label() == arg.label())
                })
            })
            .collect();
        let exact: Vec<&String> = by_labels
            .iter()
            .copied()
            .filter(|name| {
                sigs.func(name)
                    .is_some_and(|sig| sig.params().len() == args.len())
            })
            .collect();
        let (name, checked) = match (by_labels.as_slice(), exact.as_slice()) {
            ([], _) => return Err(self.no_overload(line, base)),
            ([only], _) => {
                let sig = sigs
                    .func(only)
                    .ok_or_else(|| CheckError::at(line, "internal error: unknown overload"))?;
                (
                    (*only).clone(),
                    self.check_arguments(line, only, sig, args)?,
                )
            }
            (_, []) => return Err(self.no_overload(line, base)),
            (_, several) => match self.best_candidate(&cands_of(sigs, several), args)? {
                Choice::Chosen(name, checked) => (name, checked),
                Choice::Tied => {
                    return Err(CheckError::at(line, format!("ambiguous use of '{base}'")));
                }
                Choice::Nothing => return Err(self.no_overload(line, base)),
            },
        };
        let sig = sigs
            .func(&name)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown overload"))?;
        let explicit = match explicit {
            Some(given) => Some(self.explicit_args(line, &name, sig.generics().len(), given)?),
            None => None,
        };
        self.finish_call(line, &name, sig, checked, expected, explicit)
    }

    fn no_overload(&self, line: u32, base: &str) -> CheckError {
        let choices: Vec<&str> = self
            .sigs
            .overloads(base)
            .iter()
            .map(|name| name.strip_prefix(base).unwrap_or(name))
            .collect();
        CheckError::at(
            line,
            format!(
                "no overload of '{base}' takes these arguments; the choices are {}",
                choices.join(", ")
            ),
        )
    }

    fn candidate_score(
        &self,
        params: &[ParamSig],
        generics: usize,
        values: &[TExpr],
    ) -> Option<usize> {
        let sigs = self.sigs;
        let mut bound: Vec<Option<Ty>> = vec![None; generics.max(8)];
        let mut score = 0;
        for (param, value) in params.iter().zip(values) {
            let found = value.ty();
            if param.ty() == found {
                score += 3;
            } else if sigs.has_param(param.ty()) {
                if !sigs.unify(param.ty(), found, &mut bound) {
                    return None;
                }
                score += if matches!(param.ty(), Ty::Param(_)) {
                    1
                } else {
                    2
                };
            } else if !self.convertible(param.ty(), found) {
                return None;
            }
        }
        Some(score)
    }

    fn expect_label(&self, line: u32, arg: &Arg, label: Option<&str>) -> CResult<()> {
        if arg.label() == label {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                format!(
                    "argument label {:?} does not match the expected label {:?}",
                    arg.label(),
                    label
                ),
            ))
        }
    }

    fn finish_call(
        &self,
        line: u32,
        callee: &str,
        sig: &FuncSig,
        checked: Vec<TExpr>,
        expected: Option<Ty>,
        explicit: Option<Vec<Ty>>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let patterns: Vec<Ty> = sig.params().iter().map(ParamSig::ty).collect();
        let inout = sig.params().iter().any(ParamSig::is_inout);
        let type_args = if sig.generics().is_empty() {
            Vec::new()
        } else if let Some(given) = explicit
            .clone()
            .filter(|given| given.len() == sig.generics().len())
        {
            given
        } else {
            let mut preset = sig.preset();
            for (slot, ty) in preset.iter_mut().zip(explicit.iter().flatten()) {
                *slot = Some(*ty);
            }
            let context = expected.map(|e| (sig.ret(), e));
            let seen: Vec<TExpr>;
            let values = if inout {
                seen = sig
                    .params()
                    .iter()
                    .zip(&checked)
                    .map(
                        |(p, v)| match sigs.cell_value(v.ty()).filter(|_| p.is_inout()) {
                            Some(ty) => TExpr::Zero(ty),
                            None => v.clone(),
                        },
                    )
                    .collect();
                &seen
            } else {
                &checked
            };
            self.infer_from(
                preset,
                line,
                callee,
                sig.generics(),
                &patterns,
                values,
                context,
            )?
        };
        if let Some((ty, protocol)) =
            sigs.unsatisfied_bound(sig.bounds(), &type_args, &self.bounds, &self.extra_bounds)
        {
            return Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{callee}'",
                    self.name_of(ty)
                ),
            ));
        }
        if let Some(message) =
            sigs.unsatisfied_projection(sig, &type_args, &self.bounds, &self.extra_bounds)
        {
            return Err(CheckError::at(
                line,
                format!("{message}, required by '{callee}'"),
            ));
        }
        let mut args = Vec::with_capacity(checked.len());
        for ((pattern, param), value) in patterns.iter().zip(sig.params()).zip(checked) {
            let wanted =
                sigs.subst_with(*pattern, &type_args, &self.scope, &self.rewrites, line)?;
            if param.is_inout() {
                let held = sigs.cell_value(value.ty()).unwrap_or(value.ty());
                self.expect(line, wanted, held)?;
                args.push(value);
            } else {
                args.push(self.coerce(line, wanted, value)?);
            }
        }
        let ret = sigs.subst_with(sig.ret(), &type_args, &self.scope, &self.rewrites, line)?;
        Ok(TExpr::Call {
            callee: callee.to_string(),
            type_args,
            args,
            ret,
        })
    }

    fn generic_call(
        &mut self,
        line: u32,
        callee: &str,
        type_args: &[TypeRef],
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if let Some(target) = self.alias_callee(callee, Some(type_args)) {
            let inner = target.args().to_vec();
            return self.call_with(line, target.name(), args, expected, Some(inner.as_slice()));
        }
        if matches!(callee, ARRAY | DICTIONARY | SET) {
            return self.collection_init(line, callee, Some(type_args), args, expected);
        }
        let type_callee = self.qualified_type(callee);
        let callee = type_callee.as_deref().unwrap_or(callee);
        let is_type =
            self.sigs.struct_def(callee).is_some() || self.sigs.enum_def(callee).is_some();
        let completed = self
            .sigs
            .with_outer_arguments(callee, type_args, &self.scope);
        let type_args = completed.as_deref().unwrap_or(type_args);
        if is_type && self.sigs.has_init(callee) {
            return self.init_call(line, callee, args, None, Some(type_args));
        }
        match self.sigs.struct_def(callee) {
            Some(def) => self.struct_init(line, def, Some(type_args), args, None),
            None => self.call_with(line, callee, args, expected, Some(type_args)),
        }
    }

    fn inherited_init(
        &mut self,
        line: u32,
        ty: Ty,
        base_name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let (Some(parent), Ty::Class(id)) = (sigs.superclass(ty), ty) else {
            return Err(CheckError::at(
                line,
                "internal error: a class has a superclass",
            ));
        };
        let Ty::Class(parent_id) = parent else {
            return Err(CheckError::at(
                line,
                "internal error: a superclass is a class",
            ));
        };
        let parent_name = sigs.owner_name(parent).unwrap_or_default();
        let built = self.call(line, &parent_name, args, Some(parent))?;
        self.expect(line, parent, built.ty())?;
        let layout = sigs
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown class layout"))?;
        let parent_layout = sigs
            .struct_sig(parent_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown class layout"))?;
        let held = self.temp(parent);
        let mut built = Some(built);
        let mut values = Vec::new();
        let inherited = parent_layout.members().count();
        for (position, (index, field)) in layout.members().enumerate() {
            if position < inherited {
                let base = match built.take() {
                    Some(init) => TExpr::Bind {
                        local: held,
                        init: Box::new(init),
                    },
                    None => TExpr::Local(held, parent),
                };
                values.push(TExpr::Moved(Box::new(TExpr::Field {
                    base: Box::new(base),
                    index,
                    ty: field.ty(),
                })));
                continue;
            }
            let Some(default) = sigs.field_default(base_name, field.name()) else {
                return Err(CheckError::at(
                    line,
                    "internal error: a member has no default",
                ));
            };
            self.expected = Some(field.ty());
            let value = self.value(default)?;
            values.push(self.coerce(line, field.ty(), value)?);
        }
        let made = sigs.construct(ty, values);
        Ok(match built {
            Some(init) => TExpr::Then {
                value: Box::new(made),
                after: vec![TStmt::Eval(init)],
            },
            None => TExpr::Then {
                value: Box::new(made),
                after: vec![TStmt::Free(TExpr::Local(held, parent))],
            },
        })
    }

    fn struct_init(
        &mut self,
        line: u32,
        def: usize,
        explicit: Option<&[TypeRef]>,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let generics = sigs.struct_generics(def);
        let base_name = sigs.struct_sig_of_def(def).unwrap_or_default();
        let inferring = !generics.is_empty() && explicit.is_none();
        let pattern_id = if inferring {
            let identity: Vec<Ty> = (0..generics.len()).map(Ty::Param).collect();
            sigs.instantiate_struct(def, identity, &scope_of(generics), line)?
        } else {
            let type_args =
                self.explicit_args(line, &base_name, generics.len(), explicit.unwrap_or(&[]))?;
            sigs.instantiate_struct(def, type_args, &self.scope, line)?
        };
        let sig = sigs
            .struct_sig(pattern_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
        let members: Vec<&FieldSig> = sig.members().map(|(_, f)| f).collect();
        if let Some(parent) = sigs.inherited_init_owner(sigs.struct_ty(def, pattern_id)) {
            let own_values_given = !inferring
                && members
                    .iter()
                    .skip(sigs.inherited_member_count(sigs.struct_ty(def, pattern_id)))
                    .all(|field| sigs.field_default(&base_name, field.name()).is_some());
            if !own_values_given {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{base_name}' must declare an initializer because its superclass '{parent}' does"
                    ),
                ));
            }
            return self.inherited_init(line, sigs.struct_ty(def, pattern_id), &base_name, args);
        }
        let defaults = sigs.has_field_defaults(&base_name);
        if inferring
            && members.iter().any(|field| {
                sigs.field_default(&base_name, field.name())
                    .is_some_and(|value| !matches!(value.kind(), ExprKind::Nil))
            })
        {
            return Err(CheckError::at(
                line,
                "a member with a default value is not supported in a generic type yet",
            ));
        }
        if args.len() != members.len() && !defaults {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}' takes {} member(s), but {} were given",
                    sig.name(),
                    members.len(),
                    args.len()
                ),
            ));
        }
        let mut values = Vec::with_capacity(members.len());
        let mut omitted = Vec::new();
        let mut given = args.iter().peekable();
        for (position, field) in members.iter().enumerate() {
            let wanted = given
                .peek()
                .is_some_and(|a| a.label() == Some(field.name()));
            let default = sigs.field_default(&base_name, field.name());
            let value = match (wanted, default) {
                (true, _) => given.next().map(Arg::value),
                (false, Some(default)) => Some(default),
                (false, None) => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "expected the label '{}' here, in the order the members are declared",
                            field.name()
                        ),
                    ));
                }
            };
            let Some(value) = value else { continue };
            if inferring && !wanted {
                omitted.push(position);
                continue;
            }
            if !inferring {
                self.expected = Some(field.ty());
            }
            let mut value = self.value(value)?;
            if !inferring {
                value = self.coerce(line, field.ty(), value)?;
            }
            values.push(value);
        }
        if let Some(extra) = given.next() {
            return Err(CheckError::at(
                line,
                match extra.label() {
                    Some(label) => format!(
                        "'{label}' is not a member that can be given here, in the order the members are declared"
                    ),
                    None => format!("'{}' takes labeled values", sig.name()),
                },
            ));
        }
        let id = if inferring {
            let patterns: Vec<Ty> = members
                .iter()
                .enumerate()
                .filter(|(position, _)| !omitted.contains(position))
                .map(|(_, f)| f.ty())
                .collect();
            let context = expected.map(|e| (sigs.struct_ty(def, pattern_id), e));
            let type_args = self.infer(line, &base_name, generics, &patterns, &values, context)?;
            sigs.instantiate_struct(def, type_args, &self.scope, line)?
        } else {
            pattern_id
        };
        if !omitted.is_empty() {
            let concrete = sigs
                .struct_sig(id)
                .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
            let types: Vec<Ty> = concrete.members().map(|(_, f)| f.ty()).collect();
            for position in omitted {
                self.expected = Some(types[position]);
                let nil = self.value(&Expr::new(line, ExprKind::Nil))?;
                values.insert(position, self.coerce(line, types[position], nil)?);
            }
        }
        Ok(sigs.construct(sigs.struct_ty(def, id), values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Decl;
    use crate::items::split_items;
    use crate::lexer::lex;
    use crate::parser::parse_item;

    fn check_all(src: &str) -> Result<Vec<TFunc>, CheckError> {
        let tokens = lex(src).unwrap();
        let decls: Vec<Decl> = crate::ast::disambiguate_overloads(
            split_items(&tokens)
                .unwrap()
                .iter()
                .map(|item| parse_item(item.tokens()).unwrap())
                .collect(),
        );
        let sigs = Signatures::collect(&decls)?;
        decls
            .iter()
            .filter_map(|d| match d {
                Decl::Func(f) => Some(f),
                _ => None,
            })
            .map(|f| check_func(f, &sigs))
            .collect()
    }

    fn check_members(src: &str) -> Result<Vec<TFunc>, CheckError> {
        let tokens = lex(src).unwrap();
        let decls: Vec<Decl> = crate::ast::disambiguate_overloads(
            split_items(&tokens)
                .unwrap()
                .iter()
                .map(
                    |item| match (parse_item(item.tokens()).unwrap(), item.owner()) {
                        (Decl::Func(func), Some(owner)) => Decl::Func(func.with_owner(owner)),
                        (decl, _) => decl,
                    },
                )
                .collect(),
        );
        let sigs = Signatures::collect(&decls)?;
        decls
            .iter()
            .filter_map(|d| match d {
                Decl::Func(f) => Some(f),
                _ => None,
            })
            .map(|f| check_func(f, &sigs))
            .collect()
    }

    fn check_main(body: &str) -> Result<TFunc, CheckError> {
        check_all(&format!("func main() {{\n{body}\n}}")).map(|mut funcs| funcs.remove(0))
    }

    fn members_rejected_at(src: &str) -> (u32, String) {
        let err = check_members(src).unwrap_err();
        (err.line(), err.message().to_string())
    }

    fn rejected_at(src: &str) -> (u32, String) {
        let err = check_all(src).unwrap_err();
        (err.line(), err.message().to_string())
    }

    fn main_rejected_at(body: &str) -> (u32, String) {
        rejected_at(&format!("func main() {{\n{body}\n}}"))
    }

    #[test]
    fn an_optional_var_member_may_be_left_out_of_the_memberwise_initializer() {
        check_all(
            "class Node {\n  var value: Int\n  var next: Node?\n  weak var back: Node?\n}\nstruct P { var x: Int?\n var y: Int }\nfunc main() {\n  let n = Node(value: 1)\n  let m = Node(value: 2, next: n)\n  let p = P(y: 3)\n  let q = P(x: 1, y: 2)\n}",
        )
        .unwrap();
    }

    #[test]
    fn an_optional_let_member_must_be_given_to_the_memberwise_initializer() {
        let (line, message) = rejected_at(
            "struct P { let x: Int?\n var y: Int }\nfunc main() {\n  let p = P(y: 3)\n}",
        );
        assert_eq!(line, 4);
        assert!(message.contains("takes 2 member(s)"), "{message}");
    }

    #[test]
    fn an_optional_var_member_of_a_generic_type_is_inferred_without_its_value() {
        check_all(
            "class Box<T> {\n  var value: T\n  var next: Box<T>?\n}\nclass Cell<T> {\n  var next: Cell<T>?\n  var value: T\n}\nfunc main() {\n  let a = Box(value: 1)\n  let b = Box(value: 2, next: a)\n  let c = Cell(value: \"s\")\n}",
        )
        .unwrap();
    }

    #[test]
    fn an_optional_var_member_of_a_generic_type_only_taking_its_own_type_cannot_be_inferred() {
        let (line, _) = rejected_at(
            "class Box<T> {\n  var next: Box<T>?\n}\nfunc main() {\n  let a = Box()\n}",
        );
        assert_eq!(line, 5);
    }

    #[test]
    fn bitwise_operators_work_on_integers() {
        check_main(
            "var a = 12\nlet b = a & 10\nlet c = a | 3\nlet d = a ^ 5\nlet e = ~a\nlet f = a << 2\nlet g = a >> 1\na &= 6\na |= 1\na ^= 3\na <<= 1\na >>= 1\nprint(b + c + d + e + f + g + a)",
        )
        .unwrap();
    }

    #[test]
    fn bitwise_operators_reject_operands_that_are_not_integers() {
        for body in [
            "let x = true & false",
            "let x = 1 | true",
            "let x = ~true",
            "let x = \"a\" << 1",
            "var x = 1\nx <<= true",
        ] {
            let (line, message) = main_rejected_at(body);
            assert!(line >= 2, "{body}");
            assert!(
                message.contains("Int") || message.contains("Bool"),
                "{message}"
            );
        }
    }

    #[test]
    fn an_operator_function_may_define_a_bitwise_operator_for_a_struct() {
        check_all(
            "struct F { var bits: Int }\nfunc |(l: F, r: F) -> F { return F(bits: l.bits | r.bits) }\nprefix func ~(f: F) -> F { return F(bits: ~f.bits) }\nfunc main() {\nlet f = F(bits: 1) | F(bits: 2)\nprint((~f).bits)\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_bitwise_operator_is_a_function_where_a_closure_is_expected() {
        check_main("let xs = [1, 2, 3]\nprint(xs.reduce(0, |))\nprint(xs.reduce(7, &))\nprint(xs.reduce(0, ^))")
            .unwrap();
    }

    #[test]
    fn an_operator_function_defines_a_binary_operator_for_a_struct() {
        let funcs = check_all(
            "struct V { var a: Int }\nfunc +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) + V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_prefix_operator_function_defines_a_unary_operator_for_a_struct() {
        let funcs = check_all(
            "struct V { var a: Int }\nprefix func -(v: V) -> V { return V(a: -v.a) }\nprefix func !(v: V) -> Bool { return v.a == 0 }\nfunc main() {\nlet v = -V(a: 1)\nprint(v.a)\nif !v { print(1) }\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_prefix_operator_function_does_not_define_the_binary_operator() {
        let (line, _) = rejected_at(
            "struct V { var a: Int }\nprefix func -(v: V) -> V { return V(a: -v.a) }\nfunc main() {\nlet v = V(a: 1) - V(a: 2)\nprint(v.a)\n}",
        );
        assert_eq!(line, 4);
    }

    #[test]
    fn a_static_operator_function_in_a_struct_defines_the_operator_for_it() {
        let funcs = check_all(
            "struct V {\nvar a: Int\nstatic func +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nstatic func ==(l: Self, r: Self) -> Bool { return l.a == r.a }\n}\nfunc main() {\nlet v = V(a: 1) + V(a: 2)\nprint(v == V(a: 3))\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_static_operator_function_in_an_extension_defines_the_operator() {
        let funcs = check_all(
            "struct V { var a: Int }\nextension V {\nstatic func -(l: V, r: V) -> V { return V(a: l.a - r.a) }\n}\nfunc main() {\nlet v = V(a: 5) - V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn not_equal_follows_from_an_equal_operator_function() {
        let funcs = check_all(
            "struct V { var a: Int }\nfunc ==(l: V, r: V) -> Bool { return l.a % 10 == r.a % 10 }\nfunc main() {\nprint(V(a: 1) != V(a: 11))\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_custom_infix_operator_function_applies_to_operands_of_its_types() {
        let funcs = check_all(
            "struct V { var a: Int }\ninfix operator <+>\nfunc <+>(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) <+> V(a: 2) <+> V(a: 3)\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_custom_prefix_operator_function_applies_to_an_operand_of_its_type() {
        let funcs = check_all(
            "struct V { var a: Int }\nprefix operator !!\nprefix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(!!V(a: 4) + 1)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_custom_operator_without_a_function_for_the_operand_types_is_rejected() {
        let (line, message) = rejected_at(
            "struct V { var a: Int }\ninfix operator <+>\nfunc <+>(l: V, r: V) -> V { return l }\nfunc main() {\nlet v = V(a: 1) <+> 2\nprint(v.a)\n}",
        );
        assert_eq!(line, 5);
        assert!(message.contains("<+>"), "{message}");
    }

    #[test]
    fn an_operator_function_may_take_its_left_operand_inout() {
        let funcs = check_all(
            "struct V { var a: Int }\ninfix operator <+>=\nfunc <+>=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nvar v = V(a: 1)\nv <+>= V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_compound_assignment_calls_the_inout_operator_function_of_that_name() {
        let funcs = check_all(
            "struct V { var a: Int }\nfunc +=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nvar v = V(a: 1)\nv += V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn an_inout_operand_must_be_a_variable() {
        let (line, _) = rejected_at(
            "struct V { var a: Int }\ninfix operator <+>=\nfunc <+>=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nV(a: 1) <+>= V(a: 2)\n}",
        );
        assert_eq!(line, 5);
    }

    #[test]
    fn any_holds_values_and_casts_back_to_their_type() {
        let funcs = check_main(
            "let a: Any = 42\nlet b: [Any] = [1, true, \"s\"]\nif let n = a as? Int { print(n) }\nprint(a as! Int)\nprint(a is String)\nprint(b.count)",
        )
        .unwrap();
        assert_eq!(funcs.name(), "main");
    }

    #[test]
    fn a_value_that_is_not_any_cannot_be_cast_to_a_value_type() {
        let (line, _) = main_rejected_at("let a = 42\nprint(a as? String)");
        assert_eq!(line, 3);
    }

    #[test]
    fn a_composition_of_an_unknown_protocol_is_rejected() {
        let (_, message) = rejected_at("func f(_ x: Nope & Other) { }\nfunc main() { }");
        assert!(message.contains("Nope"), "{message}");
    }

    const FAILING: &str = "enum Oops: Error { case bad\ncase worse(Int) }\n";

    fn failing(rest: &str) -> String {
        format!("{FAILING}{rest}")
    }

    #[test]
    fn a_throwing_function_throws_and_is_called_with_try() {
        let funcs = check_all(&failing(
            "func f(_ n: Int) throws -> Int {\nif n < 0 { throw Oops.bad }\nreturn n\n}\nfunc g() throws -> Int {\nlet a = try f(1)\nreturn try f(a) + 1\n}\nfunc main() { }",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "g"));
    }

    #[test]
    fn a_throwing_function_without_a_result_may_end_without_return() {
        let funcs = check_all(&failing(
            "func f() throws { throw Oops.worse(3) }\nfunc g() throws {\ntry f()\nprint(1)\n}\nfunc main() { }",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "g"));
    }

    #[test]
    fn a_call_that_can_throw_needs_try() {
        let (line, message) = rejected_at(&failing(
            "func f() throws -> Int { return 1 }\nfunc g() throws -> Int {\nreturn f()\n}\nfunc main() { }",
        ));
        assert_eq!(line, 5);
        assert!(message.contains("try"), "{message}");
    }

    #[test]
    fn throw_is_only_allowed_in_a_throwing_function() {
        let (line, _) = rejected_at(&failing("func f() {\nthrow Oops.bad\n}\nfunc main() { }"));
        assert_eq!(line, 4);
    }

    #[test]
    fn a_thrown_value_must_conform_to_error() {
        let (_, message) = rejected_at("func f() throws {\nthrow 5\n}\nfunc main() { }");
        assert!(message.contains("Error"), "{message}");
    }

    #[test]
    fn a_throwing_function_with_a_result_must_return_on_every_path() {
        let (line, _) = rejected_at(&failing(
            "func f(_ n: Int) throws -> Int {\nif n > 0 { return 1 }\n}\nfunc main() { }",
        ));
        assert_eq!(line, 3);
    }

    #[test]
    fn try_cannot_appear_on_the_right_of_a_short_circuit_operator() {
        let (_, message) = rejected_at(&failing(
            "func f() throws -> Bool { return true }\nfunc g() throws -> Bool {\nreturn true && (try f())\n}\nfunc main() { }",
        ));
        assert!(message.contains("try"), "{message}");
    }

    const RISKY: &str =
        "func f(_ n: Int) throws -> Int {\nif n < 0 { throw Oops.worse(n) }\nreturn n\n}\n";

    fn risky(main_body: &str) -> String {
        failing(&format!("{RISKY}func main() {{\n{main_body}\n}}"))
    }

    #[test]
    fn do_catch_handles_every_error_so_a_plain_function_may_use_try() {
        let funcs = check_all(&risky(
            "do {\nlet a = try f(1)\nprint(a)\n} catch Oops.worse(let n) {\nprint(n)\n} catch {\nprint(error is Oops)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn catch_may_bind_and_cast_the_error() {
        let funcs = check_all(&risky(
            "do {\nprint(try f(1))\n} catch let e as Oops {\nprint(1)\n} catch is Oops {\nprint(2)\n} catch let other {\nprint(3)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_catch_that_is_not_exhaustive_needs_a_throwing_function() {
        let (_, message) = rejected_at(&risky(
            "do {\nprint(try f(1))\n} catch Oops.bad {\nprint(1)\n}",
        ));
        assert!(message.contains("throw"), "{message}");
    }

    #[test]
    fn a_catch_that_is_not_exhaustive_is_fine_in_a_throwing_function() {
        let funcs = check_all(&failing(
            "func g() throws {\ndo {\nprint(try f2(1))\n} catch Oops.bad {\nprint(1)\n}\n}\nfunc f2(_ n: Int) throws -> Int { return n }\nfunc main() { }",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "g"));
    }

    #[test]
    fn break_inside_do_leaves_the_enclosing_loop() {
        let funcs = check_all(&risky(
            "while true {\ndo {\nprint(try f(1))\nbreak\n} catch {\ncontinue\n}\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn try_question_mark_gives_an_optional_and_try_bang_a_value() {
        let funcs = check_all(&risky(
            "let a: Int? = try? f(1)\nlet b: Int = try! f(2)\nprint(a == nil)\nprint(b)",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn try_question_mark_does_not_nest_an_optional() {
        let funcs = check_all(&failing(
            "func g(_ n: Int) throws -> Int? { return n }\nfunc main() {\nlet a: Int? = try? g(1)\nprint(a == nil)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    fn deferred_runs(src: &str, message: &str) -> usize {
        let funcs = check_all(src).unwrap();
        let body = format!("{:?}", funcs.iter().find(|f| f.name() == "main").unwrap());
        body.matches(&format!("Fatal error: {message}")).count()
    }

    #[test]
    fn a_deferred_block_runs_at_the_end_of_its_scope() {
        let runs = deferred_runs(
            "func main() {\ndefer { fatalError(\"d\") }\nprint(1)\n}",
            "d",
        );
        assert_eq!(runs, 1);
    }

    #[test]
    fn a_deferred_block_runs_before_every_return() {
        let runs = deferred_runs(
            "func f(_ c: Bool) -> Int {\ndefer { fatalError(\"d\") }\nif c { return 1 }\nreturn 2\n}\nfunc main() { }",
            "d",
        );
        assert_eq!(runs, 0, "main has none");
        let funcs = check_all(
            "func f(_ c: Bool) -> Int {\ndefer { fatalError(\"d\") }\nif c { return 1 }\nreturn 2\n}\nfunc main() { }",
        )
        .unwrap();
        let body = format!("{:?}", funcs.iter().find(|f| f.name() == "f").unwrap());
        assert_eq!(body.matches("Fatal error: d").count(), 2);
    }

    #[test]
    fn deferred_blocks_run_in_reverse_order() {
        let funcs = check_all(
            "func main() {\ndefer { fatalError(\"first\") }\ndefer { fatalError(\"second\") }\nprint(1)\n}",
        )
        .unwrap();
        let body = format!("{funcs:?}");
        let first = body.find("Fatal error: first").unwrap();
        let second = body.find("Fatal error: second").unwrap();
        assert!(second < first);
    }

    #[test]
    fn a_deferred_block_runs_when_break_or_continue_leaves_its_scope() {
        let runs = deferred_runs(
            "func main() {\nwhile true {\ndefer { fatalError(\"d\") }\nif 1 > 2 { continue }\nbreak\n}\n}",
            "d",
        );
        assert_eq!(runs, 2);
    }

    #[test]
    fn a_deferred_block_runs_when_try_leaves_the_function() {
        let funcs = check_all(&failing(
            "func f() throws -> Int { return 1 }\nfunc g() throws -> Int {\ndefer { fatalError(\"d\") }\nreturn try f()\n}\nfunc main() { }",
        ))
        .unwrap();
        let body = format!("{:?}", funcs.iter().find(|f| f.name() == "g").unwrap());
        assert_eq!(body.matches("Fatal error: d").count(), 2);
    }

    const BAGS: &str = "protocol Holder { associatedtype Item }\nstruct IntBag: Holder { typealias Item = Int }\nstruct TextBag: Holder { typealias Item = String }\nstruct NestBag: Holder { typealias Item = IntBag }\n";

    fn bags(rest: &str) -> String {
        format!("{BAGS}{rest}")
    }

    #[test]
    fn a_same_type_requirement_on_an_associated_type_makes_it_that_type() {
        let funcs = check_all(&bags(
            "func f<H: Holder>(_ h: H, _ x: H.Item) -> Int where H.Item == Int {\nreturn x + 1\n}\nfunc main() {\nprint(f(IntBag(), 3))\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "f"));
    }

    #[test]
    fn a_same_type_requirement_must_hold_for_the_type_argument() {
        let (line, message) = rejected_at(&bags(
            "func f<H: Holder>(_ h: H, _ x: H.Item) -> Int where H.Item == Int {\nreturn x + 1\n}\nfunc main() {\nprint(f(TextBag(), 3))\n}",
        ));
        assert_eq!(line, 9);
        assert!(message.contains("associated type"), "{message}");
    }

    #[test]
    fn a_conformance_requirement_on_an_associated_type_enables_its_operators() {
        let funcs = check_all(&bags(
            "func same<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Bool where H.Item: Equatable {\nreturn x == y\n}\nfunc main() {\nprint(same(IntBag(), 1, 1))\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "same"));
    }

    #[test]
    fn a_conformance_requirement_on_an_associated_type_must_hold_for_the_type_argument() {
        let (_, message) = rejected_at(&bags(
            "struct Plain { var n: Int }\nstruct PlainBag: Holder { typealias Item = Plain }\nfunc same<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Bool where H.Item: Equatable {\nreturn x == y\n}\nfunc main() {\nprint(same(PlainBag(), Plain(n: 1), Plain(n: 1)))\n}",
        ));
        assert!(message.contains("Equatable"), "{message}");
    }

    #[test]
    fn without_the_requirement_an_associated_type_has_no_operators() {
        let (_, message) = rejected_at(&bags(
            "func same<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Bool {\nreturn x == y\n}\nfunc main() { }",
        ));
        assert!(
            message.contains("Equatable") || message.contains("constraint"),
            "{message}"
        );
    }

    #[test]
    fn two_associated_types_may_be_required_to_be_the_same() {
        let funcs = check_all(&bags(
            "func both<A: Holder, B: Holder>(_ a: A, _ b: B, _ x: A.Item, _ y: B.Item) -> Bool where A.Item == B.Item, A.Item: Equatable {\nreturn x == y\n}\nfunc main() {\nprint(both(IntBag(), IntBag(), 1, 1))\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "both"));
    }

    #[test]
    fn an_associated_type_of_an_associated_type_may_be_constrained() {
        let funcs = check_all(&bags(
            "protocol Wrap { associatedtype Inner: Holder }\nstruct W: Wrap { typealias Inner = IntBag }\nfunc f<T: Wrap>(_ w: T, _ x: T.Inner.Item) -> Int where T.Inner.Item == Int {\nreturn x\n}\nfunc main() {\nprint(f(W(), 2))\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "f"));
    }

    const BOXES: &str = "struct Box<T> { var v: T }\nprotocol Marker { }\nstruct M: Marker { var n: Int }\nstruct Plain { var n: Int }\n";

    fn boxes(rest: &str) -> String {
        format!("{BOXES}{rest}")
    }

    #[test]
    fn a_generic_operator_function_applies_to_every_instance_it_matches() {
        let funcs = check_all(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc main() {\nlet x = Box(v: 1) + Box(v: 2)\nlet y = Box(v: true) + Box(v: false)\nprint(x.v)\nprint(y.v)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_generic_operator_function_infers_its_result_from_the_operands() {
        let funcs = check_all(&boxes(
            "func +<T>(a: T, b: Box<T>) -> T { return a }\nfunc main() {\nlet x: Int = 1 + Box(v: 2)\nprint(x)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_generic_operator_function_needs_operands_that_agree_on_its_type_parameter() {
        let (line, _) = rejected_at(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc main() {\nlet x = Box(v: 1) + Box(v: true)\nprint(x.v)\n}",
        ));
        assert_eq!(line, 7);
    }

    #[test]
    fn a_generic_operator_function_may_constrain_its_type_parameter() {
        let funcs = check_all(&boxes(
            "infix operator &&&\nfunc &&&<T: Marker>(a: T, b: T) -> T { return a }\nfunc main() {\nlet m = M(n: 1) &&& M(n: 2)\nprint(m.n)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
        let (_, message) = rejected_at(&boxes(
            "infix operator &&&\nfunc &&&<T: Marker>(a: T, b: T) -> T { return a }\nfunc main() {\nlet m = Plain(n: 1) &&& Plain(n: 2)\nprint(m.n)\n}",
        ));
        assert!(message.contains("Marker"), "{message}");
    }

    #[test]
    fn an_exact_operator_function_is_preferred_to_a_generic_one() {
        let funcs = check_all(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc +(a: Box<Int>, b: Box<Int>) -> Int { return 7 }\nfunc main() {\nlet n: Int = Box(v: 1) + Box(v: 2)\nlet b = Box(v: true) + Box(v: false)\nprint(n)\nprint(b.v)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_generic_prefix_operator_function_and_a_generic_compound_assignment_work() {
        let funcs = check_all(&boxes(
            "prefix func -<T>(a: Box<T>) -> T { return a.v }\nfunc +=<T>(a: inout Box<T>, b: Box<T>) { a = b }\nfunc main() {\nlet x = Box(v: 4)\nprint(-x)\nvar y = Box(v: 1)\ny += Box(v: 2)\nprint(y.v)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_generic_operator_function_may_be_used_inside_a_generic_function() {
        let funcs = check_all(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc twice<U>(_ a: Box<U>) -> Box<U> {\nreturn a + a\n}\nfunc main() {\nprint(twice(Box(v: 3)).v)\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "twice"));
    }

    #[test]
    fn a_postfix_operator_function_may_change_its_operand() {
        let funcs = check_all(
            "struct V { var a: Int }\npostfix operator ++\npostfix func ++(v: inout V) { v = V(a: v.a + 1) }\nfunc main() {\nvar v = V(a: 1)\nv++\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_postfix_operator_function_may_produce_a_value() {
        let funcs = check_all(
            "struct V { var a: Int }\npostfix operator !!\npostfix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(V(a: 3)!! + 1)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_prefix_and_a_postfix_operator_of_one_symbol_are_different_functions() {
        let funcs = check_all(
            "struct V { var a: Int }\nprefix operator ~~\npostfix operator ~~\nprefix func ~~(v: V) -> Int { return 1 }\npostfix func ~~(v: V) -> Bool { return true }\nfunc main() {\nlet n: Int = ~~V(a: 0)\nlet b: Bool = V(a: 0)~~\nprint(n)\nprint(b)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_postfix_operator_without_a_function_for_the_operand_is_rejected() {
        let (_, message) = rejected_at(
            "struct V { var a: Int }\npostfix operator !!\npostfix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(5!!)\n}",
        );
        assert!(message.contains("!!"), "{message}");
    }

    #[test]
    fn an_operator_of_a_custom_group_calls_its_function() {
        let funcs = check_all(
            "struct V { var a: Int }\nprecedencegroup Pow {\n  associativity: right\n  higherThan: MultiplicationPrecedence\n}\ninfix operator **: Pow\nfunc **(l: V, r: V) -> V { return V(a: l.a * r.a) }\nfunc main() {\nlet v = V(a: 2) ** V(a: 3) ** V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_nested_type_is_named_through_its_owner_and_inside_it() {
        let funcs = check_all(
            "struct Outer {\nstruct Inner { var x: Int }\nvar i: Inner\n}\nfunc main() {\nlet o = Outer(i: Outer.Inner(x: 1))\nlet j: Outer.Inner = o.i\nprint(j.x)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_nested_type_is_not_visible_outside_its_owner_by_its_short_name() {
        let (_, message) = rejected_at(
            "struct Outer {\nstruct Inner { var x: Int }\nvar i: Inner\n}\nfunc main() {\nlet j = Inner(x: 1)\nprint(j.x)\n}",
        );
        assert!(message.contains("Inner"), "{message}");
    }

    #[test]
    fn a_nested_enum_has_cases_that_are_named_through_the_owner() {
        let funcs = check_all(
            "struct Outer {\nenum Mode { case fast\ncase slow }\nvar m: Mode\n}\nfunc main() {\nlet o = Outer(m: .fast)\nlet p = Outer(m: Outer.Mode.slow)\nswitch o.m {\ncase .fast: print(1)\ncase .slow: print(2)\n}\nprint(p.m == Outer.Mode.slow)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn types_nested_in_each_other_and_in_an_extension_are_found() {
        let funcs = check_all(
            "struct A {\nstruct B {\nstruct C { var n: Int }\nvar c: C\n}\nvar b: B\n}\nextension A {\nstruct D { var d: B }\n}\nfunc main() {\nlet a = A(b: A.B(c: A.B.C(n: 5)))\nlet d = A.D(d: a.b)\nprint(d.d.c.n)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_nested_type_hides_a_top_level_type_of_the_same_name_inside_its_owner() {
        let funcs = check_all(
            "struct Item { var top: Int }\nstruct Bag {\nstruct Item { var inner: Int }\nvar item: Item\n}\nfunc main() {\nlet b = Bag(item: Bag.Item(inner: 1))\nlet t = Item(top: 2)\nprint(b.item.inner + t.top)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_type_declared_in_a_function_is_local_to_it() {
        let funcs = check_all(
            "func work() -> Int {\nstruct Point { var x: Int }\nenum Axis { case h\ncase v }\nlet p = Point(x: 4)\nlet a = Axis.h\nif a == .h { return p.x }\nreturn 0\n}\nfunc main() {\nprint(work())\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "work"));
        let (_, message) = rejected_at(
            "func work() {\nstruct Point { var x: Int }\nprint(Point(x: 1).x)\n}\nfunc main() {\nlet p = Point(x: 1)\nprint(p.x)\n}",
        );
        assert!(message.contains("Point"), "{message}");
    }

    #[test]
    fn a_type_nested_in_a_generic_type_takes_the_type_parameters_of_its_owner() {
        let funcs = check_all(
            "struct Box<T> {\nstruct Tag { var n: T }\nvar v: T\nvar t: Tag\n}\nfunc main() {\nlet b = Box<Int>(v: 1, t: Box<Int>.Tag(n: 2))\nprint(b.t.n)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
        let (_, message) = rejected_at(
            "struct Box<T> {\nstruct Tag { var n: Int }\nvar v: T\n}\nfunc main() {\nlet t = Box.Tag(n: 2)\nprint(t.n)\n}",
        );
        assert!(
            message.contains("Tag") || message.contains("type argument"),
            "{message}"
        );
    }

    #[test]
    fn the_empty_tuple_is_a_type_and_a_value_everywhere() {
        let funcs = check_all(
            "struct S { var d: ()\nvar n: Int }\nclass H<E> { }\nfunc take(_ d: ()) { }\nfunc give() -> () { return () }\nfunc pass() -> Void { return give() }\nfunc main() {\nvar x = ()\nx = ()\nlet u: Void = x\ntake(u)\ntake(())\nlet s = S(d: (), n: 1)\nlet h = H<()>()\nlet h2: H<Void> = h\nlet g: (Int) -> () = { (n: Int) in print(n) }\ng(1)\nprint(s.n)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_function_that_returns_the_empty_tuple_cannot_return_another_value() {
        let (line, _) = rejected_at("func f() -> () {\nreturn 1\n}\nfunc main() { }");
        assert_eq!(line, 2);
    }

    #[test]
    fn the_empty_tuple_is_not_an_integer() {
        let (_, message) = rejected_at("func main() {\nlet x: Int = ()\n}");
        assert!(message.contains("expected Int"), "{message}");
    }

    #[test]
    fn a_top_level_type_alias_names_a_type_in_every_position() {
        let funcs = check_all(
            "typealias Interval = (lo: Int, hi: Int)\ntypealias Count = Int\ntypealias Callback = (Int) -> ()\nstruct Wrap { var span: Interval\nvar n: Count }\nfunc width(_ i: Interval) -> Count { return i.hi - i.lo }\nfunc main() {\nlet i: Interval = (lo: 1, hi: 5)\nlet w = Wrap(span: i, n: width(i))\nlet f: Callback = { (n: Int) in print(n) }\nf(w.n)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_generic_type_alias_substitutes_its_arguments() {
        let funcs = check_all(
            "typealias Pair<T> = (T, T)\ntypealias Maker<T, U> = (T) -> U\nstruct Box<T> { var v: T }\ntypealias IntBox = Box<Int>\ntypealias Boxed<T> = Box<Pair<T>>\nfunc swap<T>(_ p: Pair<T>) -> Pair<T> { return (p.1, p.0) }\nfunc main() {\nlet p: Pair<Int> = (1, 2)\nlet q = swap(p)\nlet f: Maker<Int, Bool> = { (n: Int) in n > 0 }\nlet b = IntBox(v: 3)\nlet c: Boxed<String> = Boxed<String>(v: (\"a\", \"b\"))\nprint(q.0)\nprint(f(1))\nprint(b.v)\nprint(c.v.1)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_type_alias_to_a_struct_or_an_enum_builds_values_of_it() {
        let funcs = check_all(
            "struct Point { var x: Int }\nenum Mode { case on\ncase off }\ntypealias P = Point\ntypealias M = Mode\nfunc main() {\nlet p = P(x: 1)\nlet m: M = M.on\nlet n = M.off\nswitch m {\ncase .on: print(p.x)\ncase .off: print(0)\n}\nprint(n == M.off)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_generic_type_alias_used_as_a_constructor_needs_its_type_arguments() {
        let (_, message) = rejected_at(
            "struct Box<T> { var v: T }\ntypealias B<T> = Box<T>\nfunc main() {\nlet b = B(v: 1)\n}",
        );
        assert!(message.contains("type arguments"), "{message}");
    }

    #[test]
    fn a_type_alias_needs_the_right_number_of_type_arguments() {
        let (_, message) =
            rejected_at("typealias Pair<T> = (T, T)\nfunc f(_ p: Pair) { }\nfunc main() { }");
        assert!(message.contains("Pair"), "{message}");
    }

    #[test]
    fn a_type_alias_cannot_refer_to_itself_or_to_a_name_in_use() {
        let (_, cycle) = rejected_at("typealias A = B\ntypealias B = A\nfunc main() { }");
        assert!(cycle.contains("itself"), "{cycle}");
        let (_, clash) = rejected_at("struct S { var x: Int }\ntypealias S = Int\nfunc main() { }");
        assert!(clash.contains("already"), "{clash}");
        let (_, twice) = rejected_at("typealias A = Int\ntypealias A = Bool\nfunc main() { }");
        assert!(twice.contains("duplicate"), "{twice}");
    }

    #[test]
    fn a_type_alias_declared_in_a_function_is_local_to_it() {
        let funcs = check_all(
            "func work() -> Int {\ntypealias Pt = (x: Int, y: Int)\nlet p: Pt = (x: 1, y: 2)\nreturn p.x + p.y\n}\nfunc main() {\nprint(work())\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "work"));
        let (_, message) = rejected_at(
            "func work() {\ntypealias Pt = (Int, Int)\n}\nfunc main() {\nlet p: Pt = (1, 2)\n}",
        );
        assert!(message.contains("Pt"), "{message}");
    }

    #[test]
    fn a_local_type_alias_may_name_a_local_type() {
        let funcs = check_all(
            "func work() -> Int {\nstruct Point { var x: Int }\ntypealias P = Point\nlet p = P(x: 4)\nreturn p.x\n}\nfunc main() {\nprint(work())\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "work"));
    }

    #[test]
    fn assert_and_precondition_take_a_condition_and_an_optional_message() {
        let funcs = check_all(
            "func main() {\nlet n = 3\nassert(n > 0)\nassert(n == 3, \"n was \\(n)\")\nprecondition(n < 10, \"too big\")\nprecondition(true)\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn assert_checks_its_condition_and_stops_with_the_message() {
        let funcs = check_all("func main() {\nassert(1 > 2, \"nope\")\n}").unwrap();
        let text = format!("{funcs:?}");
        assert!(text.contains("FatalText"), "{text}");
    }

    #[test]
    fn the_condition_of_assert_must_be_a_boolean_and_its_message_a_string() {
        let (line, message) = rejected_at("func main() {\nassert(1)\n}");
        assert_eq!(line, 2);
        assert!(message.contains("Bool"), "{message}");
        let (_, message) = rejected_at("func main() {\nassert(true, 5)\n}");
        assert!(message.contains("String"), "{message}");
        assert!(check_all("func main() {\nassert()\n}").is_err());
        assert!(check_all("func main() {\nassert(true, \"a\", \"b\")\n}").is_err());
    }

    #[test]
    fn assert_is_a_statement_and_a_user_function_of_that_name_wins() {
        let (_, message) = rejected_at("func main() {\nlet a = assert(true)\n}");
        assert!(message.contains("statement"), "{message}");
        let funcs = check_all(
            "func assert(_ ok: Bool, _ code: Int) { print(code) }\nfunc main() {\nassert(true, 4)\n}",
        )
        .unwrap();
        assert!(!format!("{funcs:?}").contains("FatalText"));
    }

    const ZOO: &str = "class Animal { var legs: Int }\nclass Dog: Animal { var name: Int }\nclass Cat: Animal { var lives: Int }\n";

    fn zoo(rest: &str) -> String {
        format!("{ZOO}{rest}")
    }

    #[test]
    fn a_switch_may_test_the_class_of_an_instance_with_is() {
        let funcs = check_all(&zoo(
            "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\ncase is Cat, is Animal: print(2)\ndefault: print(3)\n}\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_switch_may_bind_the_instance_cast_to_a_class() {
        let funcs = check_all(&zoo(
            "func main() {\nlet a: Animal = Cat(legs: 4, lives: 9)\nswitch a {\ncase let d as Dog: print(d.name)\ncase var c as Cat where c.lives > 3:\nc = Cat(legs: 1, lives: 1)\nprint(c.lives)\ndefault: print(0)\n}\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_switch_over_any_tests_value_types() {
        let funcs = check_all(
            "func main() {\nlet a: Any = 42\nswitch a {\ncase let n as Int: print(n + 1)\ncase is String: print(2)\ndefault: print(3)\n}\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_switch_over_types_needs_a_default_and_cannot_mix_other_cases() {
        let (_, message) = rejected_at(&zoo(
            "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\n}\n}",
        ));
        assert!(message.contains("default"), "{message}");
        let funcs = check_all(&zoo(
            "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\ncase is Animal: print(2)\n}\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
        let (_, message) = rejected_at(&zoo(
            "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\ncase 1: print(2)\ndefault: print(3)\n}\n}",
        ));
        assert!(!message.is_empty());
    }

    #[test]
    fn if_case_and_guard_case_may_test_a_type() {
        let funcs = check_all(&zoo(
            "func kind(_ a: Animal) -> Int {\nguard case let d as Dog = a else { return 0 }\nreturn d.name\n}\nfunc main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nif case is Dog = a { print(1) } else { print(2) }\nif case let c as Cat = a { print(c.lives) }\nprint(kind(a))\n}",
        ))
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "kind"));
    }

    #[test]
    fn a_pattern_may_bind_a_payload_to_a_variable() {
        let funcs = check_all(
            "enum Shape { case circle(Int)\ncase rect(Int, Int) }\nfunc main() {\nlet s = Shape.circle(2)\nswitch s {\ncase .circle(var r):\nr += 1\nprint(r)\ncase var .rect(w, h):\nw += h\nprint(w)\n}\nif case .circle(var r) = s { r = 5\nprint(r) }\n}",
        )
        .unwrap();
        assert!(funcs.iter().any(|f| f.name() == "main"));
    }

    #[test]
    fn a_payload_bound_with_let_cannot_be_changed() {
        let (_, message) = rejected_at(
            "enum Shape { case circle(Int) }\nfunc main() {\nlet s = Shape.circle(2)\nswitch s {\ncase .circle(let r):\nr += 1\n}\n}",
        );
        assert!(
            message.contains("constant") || message.contains("let"),
            "{message}"
        );
    }

    #[test]
    fn a_binary_operator_without_an_operator_function_for_the_operands_is_rejected() {
        let (line, _) = rejected_at(
            "struct V { var a: Int }\nstruct W { var a: Int }\nfunc +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) + W(a: 2)\nprint(v.a)\n}",
        );
        assert_eq!(line, 5);
    }

    #[test]
    fn well_typed_arithmetic_and_variables_are_accepted() {
        let func = check_main("var a = 1\nlet b: Int = a * 2\na += b\nprint(a - -b)").unwrap();
        assert_eq!(func.name(), "main");
        assert_eq!(func.locals(), [Ty::Int, Ty::Int]);
    }

    #[test]
    fn a_declared_type_must_match_the_initializer() {
        assert_eq!(main_rejected_at("let a: Int = true").0, 2);
    }

    #[test]
    fn using_an_undefined_variable_names_it() {
        let (line, message) = main_rejected_at("print(1)\nprint(missing)");
        assert_eq!(line, 3);
        assert!(message.contains("missing"), "{message}");
    }

    #[test]
    fn a_let_binding_cannot_be_assigned() {
        assert_eq!(main_rejected_at("let a = 1\na = 2").0, 3);
    }

    #[test]
    fn a_loop_variable_cannot_be_assigned() {
        assert!(check_main("for k in 0..<3 { k = 1 }").is_err());
    }

    #[test]
    fn a_variable_must_be_initialized_where_it_is_declared() {
        assert!(check_main("var c: Int").is_err());
    }

    #[test]
    fn conditions_must_be_booleans() {
        assert!(check_main("if 1 { }").is_err());
        assert!(check_main("while 1 { }").is_err());
    }

    #[test]
    fn arithmetic_requires_integer_operands() {
        assert!(check_main("print(1 + true)").is_err());
        assert!(check_main("print(-true)").is_err());
        assert!(check_main("print(!1)").is_err());
    }

    #[test]
    fn equality_requires_operands_of_the_same_type() {
        assert!(check_main("print(1 == true)").is_err());
        assert!(check_main("print(true == false)").is_ok());
    }

    #[test]
    fn logical_operators_require_boolean_operands() {
        assert!(check_main("print(1 && true)").is_err());
        assert!(check_main("print(true || 1)").is_err());
    }

    #[test]
    fn a_function_with_a_result_must_return_on_every_path() {
        assert!(check_all("func f() -> Int { }").is_err());
        assert!(check_all("func f(_ a: Int) -> Int { if a > 0 { return 1 } }").is_err());
        assert!(
            check_all("func f(_ a: Int) -> Int { if a > 0 { return 1 } else { return 2 } }")
                .is_ok()
        );
        assert!(check_all("func f() -> Int { return 1 }").is_ok());
    }

    #[test]
    fn a_missing_return_is_reported_at_the_function() {
        assert_eq!(rejected_at("\nfunc f() -> Int {\n}").0, 2);
    }

    #[test]
    fn returned_values_must_match_the_declared_result() {
        assert!(check_all("func f() -> Int { return true }").is_err());
        assert!(check_all("func f() { return 1 }").is_err());
        assert!(check_all("func f() -> Int { return }").is_err());
    }

    #[test]
    fn call_arguments_must_match_labels_count_and_types() {
        let decl = "func add(_ a: Int, to b: Int) -> Int { return a + b }\n";
        let ok = format!("{decl}func main() {{ print(add(1, to: 2)) }}");
        assert!(check_all(&ok).is_ok());
        for bad in [
            "add(1, 2)",
            "add(1, by: 2)",
            "add(a: 1, to: 2)",
            "add(1)",
            "add(1, to: true)",
        ] {
            let src = format!("{decl}func main() {{ print({bad}) }}");
            assert!(check_all(&src).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn functions_may_be_called_before_they_are_declared() {
        assert!(
            check_all("func main() { print(later()) }\nfunc later() -> Int { return 1 }").is_ok()
        );
    }

    #[test]
    fn two_functions_with_the_same_labels_and_types_are_a_duplicate() {
        assert!(check_all("func f() { }\nfunc f() { }").is_err());
        assert!(check_all("func f(_ a: Int) { }\nfunc f(_ b: Int) { }").is_err());
    }

    #[test]
    fn a_function_may_be_overloaded_by_its_argument_labels() {
        check_all(
            "func f(_ a: Int) -> Int { return a }\nfunc f(by a: Int) -> Int { return a }\nfunc f(_ a: Int, _ b: Int) -> Int { return a + b }\nfunc main() {\n  print(f(1))\n  print(f(by: 2))\n  print(f(1, 2))\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_function_may_be_overloaded_by_its_parameter_types() {
        check_all(
            "func f(_ a: Int) -> Int { return a }\nfunc f(_ a: String) -> String { return a }\nfunc main() {\n  let n: Int = f(1)\n  let s: String = f(\"a\")\n}",
        )
        .unwrap();
    }

    #[test]
    fn an_overloaded_call_picks_the_exact_type_over_a_conversion() {
        check_all(
            "class C { }\nfunc f(_ a: Any) -> Int { return 1 }\nfunc f(_ c: C) -> Bool { return true }\nfunc main() {\n  let b: Bool = f(C())\n  let n: Int = f(3)\n}",
        )
        .unwrap();
    }

    #[test]
    fn an_overloaded_call_that_matches_no_candidate_is_rejected() {
        let (_, message) = rejected_at(
            "func f(_ a: Int) { }\nfunc f(_ a: String) { }\nfunc main() {\n  f(true)\n}",
        );
        assert!(message.contains("no overload of 'f'"), "{message}");
    }

    #[test]
    fn an_overloaded_call_that_fits_several_candidates_equally_is_ambiguous() {
        let (_, message) = rejected_at(
            "func f(_ a: Int, _ b: Any) { }\nfunc f(_ a: Any, _ b: Int) { }\nfunc main() {\n  f(1, 2)\n}",
        );
        assert!(message.contains("ambiguous use of 'f'"), "{message}");
    }

    #[test]
    fn an_overloaded_call_that_leaves_out_defaulted_arguments_of_several_candidates_is_rejected() {
        let (_, message) = rejected_at(
            "func f(_ a: Int, b: Int = 1) { }\nfunc f(_ a: String, b: Int = 1) { }\nfunc main() {\n  f(1)\n}",
        );
        assert!(message.contains("no overload of 'f'"), "{message}");
    }

    #[test]
    fn a_function_name_is_a_value_of_its_function_type() {
        check_all(
            "func double(_ x: Int) -> Int { return x * 2 }\nfunc show(_ x: Int) { print(x) }\nfunc apply(_ f: (Int) -> Int, _ x: Int) -> Int { return f(x) }\nfunc main() {\n  let f = double\n  let g: (Int) -> Int = double\n  let h: (Int) -> () = show\n  print(apply(double, 3))\n  print(f(1) + g(2))\n  h(4)\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_function_name_keeps_its_argument_labels_when_it_is_called_through_the_value() {
        check_all(
            "func sub(_ a: Int, by b: Int) -> Int { return a - b }\nfunc main() {\n  let f: (Int, Int) -> Int = sub\n  print(f(5, 2))\n}",
        )
        .unwrap();
    }

    #[test]
    fn an_overloaded_function_name_is_chosen_by_the_expected_function_type() {
        check_all(
            "func f(_ a: Int) -> Int { return a }\nfunc f(_ a: String) -> String { return a }\nfunc main() {\n  let g: (String) -> String = f\n  let h: (Int) -> Int = f\n  print(g(\"a\"))\n  print(h(1))\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_function_name_without_a_matching_expected_type_is_rejected() {
        let (_, message) = main_rejected_at("let g: (String) -> String = id\n");
        assert!(message.contains("cannot find"), "{message}");
        let (_, message) = rejected_at(
            "func id(_ a: Int) -> Int { return a }\nfunc main() {\n  let g: (String) -> String = id\n}",
        );
        assert!(
            message.contains("has the type that is expected"),
            "{message}"
        );
        let (_, message) = rejected_at(
            "func f(_ a: Int) -> Int { return a }\nfunc f(_ a: String) -> String { return a }\nfunc main() {\n  let g = f\n}",
        );
        assert!(
            message.contains("ambiguous use of 'f' as a value"),
            "{message}"
        );
    }

    #[test]
    fn a_generic_function_name_takes_its_type_from_the_expected_type() {
        check_all(
            "func id<T>(_ a: T) -> T { return a }\nfunc main() {\n  let g: (Int) -> Int = id\n  print(g(1))\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_method_may_be_overloaded_by_its_labels_and_parameter_types() {
        check_members(
            "struct S {\n  func f(_ a: Int) -> Int { return a }\n  func f(_ a: String) -> String { return a }\n  func f(by a: Int) -> Bool { return true }\n  func g() -> Int { return f(1) }\n}\nfunc main() {\n  let s = S()\n  let a: Int = s.f(1)\n  let b: String = s.f(\"x\")\n  let c: Bool = s.f(by: 2)\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_mutating_method_may_be_overloaded() {
        check_members(
            "struct S {\n  var n: Int\n  mutating func add(_ a: Int) { n += a }\n  mutating func add(_ a: String) { n += 1 }\n}\nfunc main() {\n  var s = S(n: 0)\n  s.add(2)\n  s.add(\"x\")\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_subclass_overrides_one_overload_of_a_method() {
        check_members(
            "class A {\n  func f(_ a: Int) -> Int { return 1 }\n  func f(_ a: String) -> Int { return 2 }\n}\nclass B: A {\n  override func f(_ a: Int) -> Int { return 3 }\n}\nfunc main() {\n  let a: A = B()\n  let n: Int = a.f(1)\n  let m: Int = a.f(\"s\")\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_protocol_may_require_overloads_that_a_type_and_a_bound_use() {
        check_members(
            "protocol P {\n  func put(_ a: Int) -> Int\n  func put(_ a: String) -> String\n}\nstruct S: P {\n  func put(_ a: Int) -> Int { return a }\n  func put(_ a: String) -> String { return a }\n}\nfunc use<T: P>(_ t: T) -> String { return t.put(\"a\") }\nfunc main() {\n  let n: Int = S().put(1)\n  let m: String = use(S())\n  let p: P = S()\n  let k: Int = p.put(2)\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_method_in_an_extension_may_be_overloaded() {
        check_members(
            "struct S { }\nextension S {\n  func f(_ a: Int) -> Int { return a }\n  func f(_ a: Bool) -> Bool { return a }\n}\nfunc main() {\n  let n: Int = S().f(1)\n  let b: Bool = S().f(true)\n}",
        )
        .unwrap();
    }

    #[test]
    fn a_method_call_that_fits_no_overload_is_rejected() {
        let (_, message) = members_rejected_at(
            "struct S {\n  func f(_ a: Int) { }\n  func f(_ a: String) { }\n}\nfunc main() {\n  S().f(true)\n}",
        );
        assert!(message.contains("no overload of 'f'"), "{message}");
    }

    #[test]
    fn overloaded_generic_functions_are_resolved_by_their_labels() {
        check_all(
            "func id<T>(_ a: T) -> T { return a }\nfunc id<T>(twice a: T) -> T { return a }\nfunc main() {\n  let n: Int = id(1)\n  let m: Int = id(twice: 2)\n}",
        )
        .unwrap();
    }

    #[test]
    fn unknown_type_names_are_rejected() {
        assert!(check_all("func f(_ a: Foo) { }").is_err());
        assert!(check_all("func f() -> Foo { }").is_err());
        assert!(check_main("let a: Foo = 1").is_err());
    }

    #[test]
    fn redeclaring_a_name_in_the_same_scope_is_rejected_but_shadowing_is_allowed() {
        assert!(check_main("let a = 1\nlet a = 2").is_err());
        assert!(check_main("let a = 1\nif true { let a = true\nprint(a) }\nprint(a)").is_ok());
    }

    #[test]
    fn a_variable_goes_out_of_scope_at_the_end_of_its_block() {
        assert!(check_main("if true { let a = 1 }\nprint(a)").is_err());
    }

    #[test]
    fn for_requires_a_range_of_integers() {
        assert!(check_main("for k in true { }").is_err());
        assert!(check_main("for k in 0..<true { }").is_err());
        assert!(check_main("for k in 0...3 { print(k) }").is_ok());
    }

    #[test]
    fn string_literals_have_the_type_string() {
        assert!(check_main("let s: String = \"a\"\nprint(s)").is_ok());
        assert!(check_main("let s: String = 1").is_err());
        assert!(check_main("let n: Int = \"a\"").is_err());
    }

    #[test]
    fn strings_can_be_compared_and_concatenated() {
        assert!(check_main("print(\"a\" == \"b\")").is_ok());
        assert!(check_main("print(\"a\" != \"b\")").is_ok());
        assert!(check_main("print(\"a\" < \"b\")").is_ok());
        assert!(check_main("print(\"a\" < 1)").is_err());
        assert!(check_main("print(\"a\" + \"b\")").is_ok());
        assert!(check_main("print(\"a\" * \"b\")").is_err());
    }

    #[test]
    fn string_literals_cannot_contain_a_nul_character() {
        assert!(check_main("print(\"a\\0b\")").is_err());
    }

    const POINT: &str = "struct P { var x: Int; let tag: Int }\n";

    fn check_with_point(body: &str) -> Result<TFunc, CheckError> {
        check_all(&format!("{POINT}func main() {{\n{body}\n}}")).map(|mut funcs| funcs.remove(0))
    }

    #[test]
    fn a_struct_is_built_and_read_through_its_members() {
        assert!(check_with_point("let p = P(x: 1, tag: 2)\nprint(p.x + p.tag)").is_ok());
    }

    #[test]
    fn the_memberwise_initializer_needs_every_label_in_declaration_order() {
        for bad in [
            "P(tag: 2, x: 1)",
            "P(x: 1)",
            "P(1, 2)",
            "P(x: 1, tag: true)",
            "P(x: 1, tag: 2, z: 3)",
        ] {
            assert!(
                check_with_point(&format!("let p = {bad}")).is_err(),
                "{bad} should be rejected"
            );
        }
    }

    #[test]
    fn reading_an_unknown_member_names_it() {
        let err = check_with_point("let p = P(x: 1, tag: 2)\nprint(p.nope)").unwrap_err();
        assert!(err.message().contains("nope"), "{}", err.message());
    }

    #[test]
    fn a_member_can_only_be_read_from_a_struct() {
        assert!(check_main("let a = 1\nprint(a.x)").is_err());
    }

    #[test]
    fn members_can_be_assigned_only_on_var_structs_and_var_fields() {
        assert!(check_with_point("var p = P(x: 1, tag: 2)\np.x = 3\np.x += 1").is_ok());
        assert!(check_with_point("let p = P(x: 1, tag: 2)\np.x = 3").is_err());
        assert!(check_with_point("var p = P(x: 1, tag: 2)\np.tag = 3").is_err());
        assert!(check_with_point("var p = P(x: 1, tag: 2)\np.x = true").is_err());
    }

    #[test]
    fn a_struct_parameter_cannot_be_mutated() {
        assert!(check_all(&format!("{POINT}func f(_ p: P) {{ p.x = 1 }}")).is_err());
    }

    #[test]
    fn structs_are_valid_parameter_result_and_annotation_types() {
        let src = format!(
            "{POINT}func f(_ p: P) -> P {{ return p }}\nfunc main() {{ let q: P = f(P(x: 1, tag: 2))\nprint(q.x) }}"
        );
        assert!(check_all(&src).is_ok());
    }

    #[test]
    fn structs_can_be_compared_but_not_printed_as_a_whole() {
        assert!(check_with_point("let a = P(x: 1, tag: 2)\nprint(a == a)").is_ok());
        assert!(check_with_point("print(P(x: 1, tag: 2))").is_err());
    }

    #[test]
    fn a_struct_name_cannot_be_reused() {
        assert!(check_all("struct P { var x: Int }\nstruct P { var y: Int }").is_err());
        assert!(check_all("struct P { var x: Int }\nfunc P() { }").is_err());
    }

    #[test]
    fn struct_fields_must_have_a_supported_type() {
        assert!(check_all("struct Q { var a: Int }\nstruct P { var q: Q }").is_ok());
        assert!(check_all("struct P { var a: Foo }").is_err());
        assert!(check_all("struct P { var a: Int; var a: Int }").is_err());
    }

    #[test]
    fn calling_an_unknown_function_is_rejected_at_its_line() {
        let (line, message) = main_rejected_at("nope(1)");
        assert_eq!(line, 2);
        assert!(message.contains("nope"), "{message}");
    }

    #[test]
    fn print_takes_values_then_the_separator_and_terminator_labels() {
        assert!(check_main("print()").is_ok());
        assert!(check_main("print(1, 2)").is_ok());
        assert!(check_main("print(1, separator: \"-\", terminator: \"\")").is_ok());
        assert!(check_main("print(x: 1)").is_err());
        assert!(check_main("print(separator: \"-\", 1)").is_err());
        assert!(check_main("print(1, terminator: \"a\", terminator: \"b\")").is_err());
    }

    #[test]
    fn a_call_that_returns_void_gives_a_value_of_the_empty_tuple_type() {
        assert!(
            check_all("func f() { }\nfunc main() { let a = f()\nlet b: Void = a\nlet c: () = b }")
                .is_ok()
        );
        assert!(check_all("func f() { }\nfunc main() { let a: Int = f() }").is_err());
        assert!(check_all("func f() { }\nfunc main() { let a = f() + 1 }").is_err());
        assert!(check_main("let a = print(1)").is_err());
    }

    #[test]
    fn an_expression_whose_value_is_unused_is_rejected() {
        assert!(check_main("1 + 2").is_err());
    }

    const COLOR: &str = "enum Color { case red, green, blue }\n";

    fn with_color(body: &str) -> String {
        format!("{COLOR}func main() {{\n{body}\n}}")
    }

    #[test]
    fn an_enum_case_has_the_type_of_its_enum() {
        let funcs = check_all(&with_color("let c = Color.green\nlet d: Color = c")).unwrap();
        let [Ty::Enum(first), Ty::Enum(second)] = funcs[0].locals() else {
            panic!("expected two enum locals");
        };
        assert_eq!(first, second);
    }

    #[test]
    fn an_unknown_enum_case_is_rejected_with_its_line() {
        let (line, message) = rejected_at(&with_color("let c = Color.pink"));
        assert_eq!(line, 3);
        assert!(message.contains("no case 'pink'"), "{message}");
    }

    #[test]
    fn enum_values_of_one_enum_can_be_compared() {
        assert!(check_all(&with_color("print(Color.red == Color.blue)")).is_ok());
    }

    #[test]
    fn enum_values_of_different_enums_cannot_be_compared() {
        let source = format!(
            "enum Size {{ case big }}\n{}",
            with_color("print(Color.red == Size.big)")
        );
        assert!(check_all(&source).is_err());
    }

    #[test]
    fn an_enum_without_payloads_can_be_printed() {
        assert!(check_all(&with_color("print(Color.red)")).is_ok());
    }

    #[test]
    fn a_local_variable_shadows_an_enum_of_the_same_name() {
        let source = "struct P { var red: Int }\nenum P2 { case a }\nfunc main() { let P2 = P(red: 1)\nprint(P2.red) }";
        assert!(check_all(source).is_ok());
    }

    #[test]
    fn a_switch_covering_every_case_needs_no_default() {
        let body =
            "let c = Color.red\nswitch c {\ncase .red: print(1)\ncase .green, .blue: print(2)\n}";
        assert!(check_all(&with_color(body)).is_ok());
    }

    #[test]
    fn a_switch_missing_a_case_is_rejected_and_names_it() {
        let body = "let c = Color.red\nswitch c {\ncase .red: print(1)\ncase .green: print(2)\n}";
        let (line, message) = rejected_at(&with_color(body));
        assert_eq!(line, 4);
        assert!(message.contains("missing case 'blue'"), "{message}");
    }

    #[test]
    fn a_default_makes_a_partial_switch_exhaustive() {
        let body = "let c = Color.red\nswitch c {\ncase .red: print(1)\ndefault: print(2)\n}";
        assert!(check_all(&with_color(body)).is_ok());
    }

    #[test]
    fn a_default_before_the_last_case_is_rejected() {
        let body = "let c = Color.red\nswitch c {\ndefault: print(2)\ncase .red: print(1)\n}";
        assert!(check_all(&with_color(body)).is_err());
    }

    #[test]
    fn a_pattern_of_another_enum_or_an_unknown_case_is_rejected() {
        let other = "let c = Color.red\nswitch c {\ncase Size.big: print(1)\ndefault: print(2)\n}";
        assert!(check_all(&format!("enum Size {{ case big }}\n{}", with_color(other))).is_err());
        let unknown = "let c = Color.red\nswitch c {\ncase .pink: print(1)\ndefault: print(2)\n}";
        assert!(check_all(&with_color(unknown)).is_err());
    }

    #[test]
    fn switching_on_a_struct_is_rejected() {
        let src = "struct P { var x: Int }\nfunc main() {\nlet p = P(x: 1)\nswitch p {\ndefault: print(2)\n}\n}";
        assert!(check_all(src).is_err());
    }

    #[test]
    fn a_switch_without_cases_is_rejected() {
        assert!(check_all(&with_color("switch Color.red {\n}")).is_err());
    }

    #[test]
    fn a_function_returning_from_every_case_of_a_switch_needs_no_final_return() {
        let source = format!(
            "{COLOR}func number(_ c: Color) -> Int {{\nswitch c {{\ncase .red: return 1\ncase .green: return 2\ncase .blue: return 3\n}}\n}}"
        );
        assert!(check_all(&source).is_ok());
    }

    #[test]
    fn a_function_whose_switch_leaves_a_case_without_return_is_rejected() {
        let source = format!(
            "{COLOR}func number(_ c: Color) -> Int {{\nswitch c {{\ncase .red: return 1\ndefault: print(0)\n}}\n}}"
        );
        assert!(check_all(&source).is_err());
    }

    #[test]
    fn a_struct_may_have_an_enum_field() {
        let source = format!(
            "{COLOR}struct Pixel {{ var color: Color }}\nfunc main() {{ let p = Pixel(color: Color.blue)\nprint(p.color == Color.blue) }}"
        );
        assert!(check_all(&source).is_ok());
    }

    #[test]
    fn an_enum_cannot_share_a_name_with_another_type_or_a_function() {
        assert!(check_all("enum A { case x }\nstruct A { var y: Int }").is_err());
        assert!(check_all("enum A { case x }\nfunc A() { }").is_err());
        assert!(check_all("enum A { case x }\nenum A { case y }").is_err());
    }

    #[test]
    fn an_enum_cannot_repeat_a_case() {
        assert!(check_all("enum A { case x, x }").is_err());
    }

    const SHAPE: &str =
        "enum Shape { case circle(Int), rect(Int, Int), label(String, Bool), empty }\n";

    fn with_shape(body: &str) -> String {
        format!("{SHAPE}func main() {{\n{body}\n}}")
    }

    #[test]
    fn a_payload_case_is_built_by_calling_it_with_its_values() {
        let funcs = check_all(&with_shape(
            "let a = Shape.circle(1)\nlet b = Shape.rect(2, 3)\nlet c = Shape.label(\"x\", true)\nlet d = Shape.empty",
        ))
        .unwrap();
        let types = funcs[0].locals();
        assert!(types.iter().all(|t| *t == types[0]));
        assert!(types[0].is_struct());
    }

    #[test]
    fn a_payload_case_with_the_wrong_values_is_rejected() {
        assert!(check_all(&with_shape("let a = Shape.circle(true)")).is_err());
        assert!(check_all(&with_shape("let a = Shape.rect(1)")).is_err());
        assert!(check_all(&with_shape("let a = Shape.circle(x: 1)")).is_err());
    }

    #[test]
    fn a_case_that_carries_values_cannot_be_used_without_them() {
        let (_, message) = rejected_at(&with_shape("let a = Shape.circle"));
        assert!(message.contains("must be called"), "{message}");
    }

    #[test]
    fn calling_a_case_that_carries_nothing_is_rejected() {
        assert!(check_all(&with_shape("let a = Shape.empty(1)")).is_err());
    }

    #[test]
    fn a_member_call_on_something_other_than_an_enum_is_rejected() {
        assert!(check_all(&with_shape("let a = 1\nlet b = a.foo(2)")).is_err());
    }

    #[test]
    fn a_payload_enum_value_has_no_members_and_cannot_be_compared_or_printed() {
        assert!(check_all(&with_shape("let a = Shape.circle(1)\nprint(a.tag)")).is_err());
        assert!(check_all(&with_shape("let a = Shape.circle(1)\nprint(a == a)")).is_err());
        assert!(check_all(&with_shape("print(Shape.empty)")).is_err());
    }

    #[test]
    fn a_pattern_binds_the_payload_values_with_their_types() {
        let body = "switch Shape.rect(1, 2) {\ncase .circle(let r): print(r)\ncase .rect(let w, _): print(w)\ncase .label(let t, let b): print(t)\nprint(b)\ncase .empty: print(0)\n}";
        assert!(check_all(&with_shape(body)).is_ok());
    }

    #[test]
    fn a_bound_value_is_not_visible_outside_its_case() {
        let body = "switch Shape.circle(1) {\ncase .circle(let r): print(r)\ndefault: print(r)\n}";
        assert!(check_all(&with_shape(body)).is_err());
    }

    #[test]
    fn a_pattern_must_bind_every_value_or_none() {
        let few = "switch Shape.rect(1, 2) {\ncase .rect(let w): print(w)\ndefault: print(0)\n}";
        assert!(check_all(&with_shape(few)).is_err());
        let none = "switch Shape.rect(1, 2) {\ncase .rect: print(1)\ndefault: print(0)\n}";
        assert!(check_all(&with_shape(none)).is_ok());
    }

    #[test]
    fn a_case_with_bindings_must_have_a_single_pattern() {
        let body = "switch Shape.rect(1, 2) {\ncase .circle(let r), .empty: print(r)\ndefault: print(0)\n}";
        assert!(check_all(&with_shape(body)).is_err());
    }

    #[test]
    fn a_payload_switch_must_still_be_exhaustive() {
        let body = "switch Shape.empty {\ncase .circle: print(1)\ncase .rect: print(2)\ncase .empty: print(3)\n}";
        let (_, message) = rejected_at(&with_shape(body));
        assert!(message.contains("missing case 'label'"), "{message}");
    }

    #[test]
    fn a_payload_can_be_a_struct_or_an_enum_that_carries_values() {
        assert!(check_all("struct P { var x: Int }\nenum E { case a(P) }").is_ok());
        assert!(check_all("enum A { case x(Int) }\nenum B { case y(A) }").is_ok());
        assert!(check_all("enum E { case a(Missing) }").is_err());
    }

    #[test]
    fn payloads_at_the_same_position_must_agree_when_they_are_structs_or_classes() {
        let source = "struct P { var x: Int }\nstruct Q { var y: Int }\nenum E { case a(P)\n case b(Q) }\nfunc f(_ e: E) { }";
        assert!(check_all(source).is_err());
        let same = "struct P { var x: Int }\nenum E { case a(P)\n case b(P) }\nfunc f(_ e: E) { }";
        assert!(check_all(same).is_ok());
    }

    #[test]
    fn a_payload_may_be_an_enum_without_values() {
        assert!(check_all("enum Color { case red }\nenum E { case a(Color) }").is_ok());
    }

    #[test]
    fn a_struct_field_can_be_an_enum_that_carries_values() {
        let source = format!("{SHAPE}struct P {{ var s: Shape }}");
        assert!(check_all(&source).is_ok());
    }

    #[test]
    fn a_payload_enum_can_be_a_parameter_a_result_and_an_annotation() {
        let source = format!(
            "{SHAPE}func make() -> Shape {{ return Shape.circle(1) }}\nfunc use(_ s: Shape) {{ let t: Shape = s }}\nfunc main() {{ use(make()) }}"
        );
        assert!(check_all(&source).is_ok());
    }

    const BOX: &str = "struct Box<T> { var value: T }\n";
    const MAYBE: &str = "enum Maybe<T> { case some(T), none }\n";

    #[test]
    fn a_value_of_a_type_parameter_can_only_be_passed_around() {
        let source = "func keep<T>(_ a: T) -> T { let b = a\nreturn b }\nfunc main() { }";
        assert!(check_all(source).is_ok());
    }

    #[test]
    fn a_type_parameter_supports_no_operators_printing_or_literals() {
        for body in ["return a == b", "print(a)\nreturn true", "return a < b"] {
            let source = format!("func f<T>(_ a: T, _ b: T) -> Bool {{ {body} }}");
            assert!(check_all(&source).is_err(), "{body}");
        }
        assert!(check_all("func f<T>(_ a: T) -> Int { return a }").is_err());
        assert!(check_all("func f<T>(_ a: T) -> T { return 1 }").is_err());
    }

    #[test]
    fn an_uncalled_generic_function_is_still_checked() {
        let (line, _) = rejected_at("func f<T>(_ a: T) -> Int {\nreturn a\n}\nfunc main() { }");
        assert_eq!(line, 2);
    }

    #[test]
    fn calling_a_generic_function_infers_its_type_arguments_from_the_arguments() {
        let source =
            "func id<T>(_ x: T) -> T { return x }\nfunc main() { let a = id(1)\nlet b = id(true) }";
        let funcs = check_all(source).unwrap();
        assert_eq!(funcs[1].locals(), [Ty::Int, Ty::Bool]);
    }

    #[test]
    fn conflicting_arguments_for_one_type_parameter_are_rejected() {
        let source = "func same<T>(_ a: T, _ b: T) { }\nfunc main() { same(1, true) }";
        assert!(check_all(source).is_err());
    }

    #[test]
    fn a_type_parameter_that_no_argument_determines_is_reported() {
        let source = "func make<T>(_ n: Int) -> Int { return n }\nfunc main() { let a = make(1) }";
        let (_, message) = rejected_at(source);
        assert!(
            message.contains("cannot infer the type parameter 'T'"),
            "{message}"
        );
    }

    #[test]
    fn a_generic_function_takes_explicit_type_arguments() {
        let source = "func id<T>(_ x: T) -> T { return x }\nfunc main() { let a = id<Int>(1) }";
        assert!(check_all(source).is_ok());
        let mismatch =
            "func id<T>(_ x: T) -> T { return x }\nfunc main() { let a = id<Int>(true) }";
        assert!(check_all(mismatch).is_err());
    }

    #[test]
    fn a_generic_struct_infers_its_arguments_from_the_member_values() {
        let source = format!("{BOX}func main() {{ let b = Box(value: 1)\nlet c: Box<Int> = b }}");
        assert!(check_all(&source).is_ok());
    }

    #[test]
    fn type_argument_counts_and_targets_are_checked() {
        let too_many = format!("{BOX}func f(_ b: Box<Int, Int>) {{ }}");
        assert!(check_all(&too_many).is_err());
        let missing = format!("{BOX}func f(_ b: Box) {{ }}");
        assert!(check_all(&missing).is_err());
        assert!(check_all("func f(_ x: Int<Int>) { }").is_err());
        assert!(check_all("func f(_ x: Missing<Int>) { }").is_err());
    }

    #[test]
    fn a_generic_struct_can_hold_a_struct_through_its_type_argument() {
        let source = format!("{BOX}struct P {{ var x: Int }}\nfunc f(_ b: Box<P>) {{ }}");
        assert!(check_all(&source).is_ok());
    }

    #[test]
    fn a_generic_struct_cannot_contain_itself() {
        assert!(
            check_all("struct Node<T> { var next: Node<T> }\nfunc f(_ n: Node<Int>) { }").is_err()
        );
    }

    #[test]
    fn a_generic_enum_case_without_values_needs_a_type_from_its_context() {
        let bare = format!("{MAYBE}func main() {{ let m = Maybe.none }}");
        let (_, message) = rejected_at(&bare);
        assert!(message.contains("cannot infer"), "{message}");
        let annotated = format!("{MAYBE}func main() {{ let m: Maybe<Int> = Maybe.none }}");
        assert!(check_all(&annotated).is_ok());
        let returned = format!("{MAYBE}func f() -> Maybe<Int> {{ return Maybe.none }}");
        assert!(check_all(&returned).is_ok());
        let explicit = format!("{MAYBE}func main() {{ let m = Maybe<Int>.none }}");
        assert!(check_all(&explicit).is_ok());
    }

    #[test]
    fn a_generic_enum_infers_its_argument_from_the_payload() {
        let source =
            format!("{MAYBE}func main() {{ let m = Maybe.some(1)\nlet n: Maybe<Int> = m }}");
        assert!(check_all(&source).is_ok());
        let wrong = format!("{MAYBE}func main() {{ let m: Maybe<Bool> = Maybe.some(1) }}");
        assert!(check_all(&wrong).is_err());
    }

    #[test]
    fn instances_of_a_generic_type_with_different_arguments_are_different_types() {
        let source = format!("{BOX}func main() {{ let a: Box<Int> = Box(value: true) }}");
        assert!(check_all(&source).is_err());
    }

    #[test]
    fn a_switch_inside_a_generic_function_binds_values_of_the_type_parameter() {
        let source = format!(
            "{MAYBE}func get<T>(_ m: Maybe<T>, _ d: T) -> T {{\nswitch m {{\ncase .some(let v): return v\ncase .none: return d\n}}\n}}"
        );
        assert!(check_all(&source).is_ok());
    }
}
