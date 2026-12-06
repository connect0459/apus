use super::*;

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

    pub(super) fn is_predicate(self) -> bool {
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

pub(super) fn grouping_function(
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

pub fn table_text_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let (key, value) = sigs.table_parts(ty).ok_or_else(|| {
        CheckError::at(0, "internal error: table text needs a dictionary or a set")
    })?;
    let is_set = sigs.is_set(ty);
    let mut cx = synthetic_cx(sigs, &name, Ty::Str);
    let table = cx.declare(0, "table", ty, false)?;
    let result = cx.temp(Ty::Str);
    let shown = cx.temp(Ty::Int);
    let position = cx.temp(Ty::Int);
    let append = |piece: TExpr| TStmt::Assign {
        local: result,
        value: text_op(StrOp::Concat, vec![local(result, Ty::Str), piece]),
    };
    let part = |op: DictOp, ty_of: Ty| {
        table_op(
            op,
            key,
            value,
            vec![local(table, ty), local(position, Ty::Int)],
            ty_of,
        )
    };
    let live = table_op(
        DictOp::Live,
        key,
        value,
        vec![local(table, ty), local(position, Ty::Int)],
        Ty::Bool,
    );
    let mut item = vec![TStmt::If {
        cond: compare(BinOp::Gt, local(shown, Ty::Int), TExpr::Int(0)),
        then_body: vec![append(TExpr::Str(", ".to_string()))],
        else_body: Vec::new(),
    }];
    item.push(append(cx.element_text(0, part(DictOp::Key, key))?));
    if !is_set {
        item.push(append(TExpr::Str(": ".to_string())));
        item.push(append(cx.element_text(0, part(DictOp::Value, value))?));
    }
    item.push(TStmt::Assign {
        local: shown,
        value: TExpr::Binary {
            op: BinOp::Add,
            lhs: Box::new(local(shown, Ty::Int)),
            rhs: Box::new(TExpr::Int(1)),
        },
    });
    let empty = if is_set { "]" } else { ":]" };
    let body = vec![
        TStmt::Let {
            local: result,
            init: TExpr::Str("[".to_string()),
        },
        TStmt::Let {
            local: shown,
            init: TExpr::Int(0),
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
                    then_body: item,
                    else_body: Vec::new(),
                },
                step(position),
            ],
        },
        TStmt::If {
            cond: compare(BinOp::Eq, local(shown, Ty::Int), TExpr::Int(0)),
            then_body: vec![append(TExpr::Str(empty.to_string()))],
            else_body: vec![append(TExpr::Str("]".to_string()))],
        },
        TStmt::Return(Some(local(result, Ty::Str))),
    ];
    Ok(TFunc::new(name, 1, Ty::Str, cx.locals, body))
}
