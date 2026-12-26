use super::*;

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

pub fn show_function(sigs: &Signatures, ty: Ty, name: String, quoted: bool) -> CResult<TFunc> {
    let mut cx = synthetic_cx(sigs, &name, Ty::Str);
    let value = cx.declare(0, "value", ty, false)?;
    let held = TExpr::Local(value, ty);
    let text = if quoted {
        cx.element_text(0, held)?
    } else {
        cx.text_of(0, held)?
    };
    Ok(TFunc::new(
        name,
        1,
        Ty::Str,
        cx.locals,
        vec![TStmt::Return(Some(text))],
    ))
}

/// The text of a value that was of a type parameter. Only an instance of a class
/// can be of another type at run time than the type argument, so only it is shown
/// by its descriptor.
pub fn generic_text_function(
    sigs: &Signatures,
    ty: Ty,
    name: String,
    quoted: bool,
) -> CResult<TFunc> {
    if !(ty.is_class() && sigs.is_declared_struct(ty)) {
        return show_function(sigs, ty, name, quoted);
    }
    let mut cx = synthetic_cx(sigs, &name, Ty::Str);
    let value = cx.declare(0, "value", ty, false)?;
    let any = sigs.existential(ANY, 0)?;
    let held = TExpr::Retag(Box::new(TExpr::Local(value, ty)), any);
    let text = cx.dynamic_text(held, if quoted { SHOW_ELEMENT } else { SHOW });
    Ok(TFunc::new(
        name,
        1,
        Ty::Str,
        cx.locals,
        vec![TStmt::Return(Some(text))],
    ))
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
        None if qualified == SHOW || qualified == SHOW_ELEMENT => (Vec::new(), Ty::Str),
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
