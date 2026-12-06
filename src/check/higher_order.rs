use super::*;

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

pub(super) fn has_closure(op: HofOp) -> bool {
    !matches!(op, HofOp::Sorted | HofOp::Min | HofOp::Max)
}

pub(super) fn param_count(op: HofOp, func_ty: Option<Ty>) -> usize {
    let mut count = 1;
    if op == HofOp::Reduce {
        count += 1;
    }
    if func_ty.is_some() && has_closure(op) {
        count += 1;
    }
    count
}

pub(super) fn return_if_none(cond: TExpr, none: TExpr) -> TStmt {
    TStmt::If {
        cond,
        then_body: vec![TStmt::Return(Some(none))],
        else_body: Vec::new(),
    }
}

pub(super) fn sort_body(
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
