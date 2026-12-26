use super::*;

pub(super) fn synthetic_cx<'a>(sigs: &'a Signatures, name: &str, ret: Ty) -> FnCx<'a> {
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
        unowned: Vec::new(),
        environment: Vec::new(),
        local_params: HashMap::new(),
        hoisted: Vec::new(),
        templates: Vec::new(),
        globals: Vec::new(),
        inout_params: Vec::new(),
        inout_after: Vec::new(),
        thrown: None,
        pack_parameters: Vec::new(),
        open_packs: Vec::new(),
        lenient_text: true,
        try_depth: 0,
        prelude: Vec::new(),
        handlers: Vec::new(),
        rewrites: Vec::new(),
        extra_bounds: Vec::new(),
        defers: Vec::new(),
    }
}

pub(super) fn array_count(array: LocalId, ty: Ty) -> TExpr {
    TExpr::Field {
        base: Box::new(TExpr::Local(array, ty)),
        index: ARRAY_COUNT,
        ty: Ty::Int,
    }
}

pub(super) fn array_get(array: LocalId, ty: Ty, position: LocalId, elem: Ty) -> TExpr {
    TExpr::ArrayOp {
        op: ArrayOp::Get,
        elem,
        args: vec![TExpr::Local(array, ty), TExpr::Local(position, Ty::Int)],
        ty: elem,
    }
}

pub(super) fn return_if(cond: TExpr, value: bool) -> TStmt {
    TStmt::If {
        cond,
        then_body: vec![TStmt::Return(Some(TExpr::Bool(value)))],
        else_body: Vec::new(),
    }
}

pub(super) fn step(position: LocalId) -> TStmt {
    TStmt::Assign {
        local: position,
        value: TExpr::Binary {
            op: BinOp::Add,
            lhs: Box::new(TExpr::Local(position, Ty::Int)),
            rhs: Box::new(TExpr::Int(1)),
        },
    }
}

pub(super) fn each_position(
    array: LocalId,
    ty: Ty,
    position: LocalId,
    body: Vec<TStmt>,
) -> Vec<TStmt> {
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

pub(super) fn local(id: LocalId, ty: Ty) -> TExpr {
    TExpr::Local(id, ty)
}

pub(super) fn compare(op: BinOp, lhs: TExpr, rhs: TExpr) -> TExpr {
    TExpr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

pub(super) fn text_op(op: StrOp, args: Vec<TExpr>) -> TExpr {
    TExpr::StrOp { op, args }
}

pub(super) fn table_op(op: DictOp, key: Ty, value: Ty, args: Vec<TExpr>, ty: Ty) -> TExpr {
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

pub(super) fn empty_table(sigs: &Signatures, ty: Ty) -> TExpr {
    sigs.construct(ty, vec![TExpr::Int(0); 5])
}

pub(super) fn empty_array(sigs: &Signatures, ty: Ty, elem: Ty) -> TExpr {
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

pub(super) fn hash_value(ty: Ty, expr: TExpr) -> TExpr {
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

pub(super) fn mix(acc: TExpr, value: TExpr) -> TExpr {
    TExpr::HashMix {
        acc: Box::new(acc),
        value: Box::new(value),
    }
}
