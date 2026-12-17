use super::*;

pub(super) fn is_fatal_error(stmt: &StmtKind) -> bool {
    matches!(
        stmt,
        StmtKind::Expr(expr)
            if matches!(expr.kind(), ExprKind::Call { callee, .. } if callee == FATAL_ERROR || callee == PRECONDITION_FAILURE)
    )
}

pub(super) fn always_returns(stmts: &[Stmt]) -> bool {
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

pub(super) fn chain_branches(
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

pub(super) fn flag_branches(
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

pub(super) fn guarded(guard: TExpr, matched: LocalId, body: Vec<TStmt>) -> TStmt {
    TStmt::If {
        cond: guard,
        then_body: body,
        else_body: vec![TStmt::Assign {
            local: matched,
            value: TExpr::Bool(false),
        }],
    }
}

pub(super) fn always_exits(stmts: &[Stmt]) -> bool {
    exits(stmts, false, &[])
}

pub(super) fn exits(stmts: &[Stmt], in_switch: bool, inner_labels: &[String]) -> bool {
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
