use super::*;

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
    } else if let Some(sig) = sigs.payload_enum(ty) {
        let tag = |side: LocalId| TExpr::Field {
            base: Box::new(local(side, ty)),
            index: 0,
            ty: Ty::Int,
        };
        let mut body = vec![return_if(compare(BinOp::Ne, tag(left), tag(right)), false)];
        for (case_index, case) in sig.cases().iter().enumerate() {
            let mut checks = Vec::new();
            for (position, element) in case.payload().iter().enumerate() {
                let field = |side: LocalId| TExpr::Field {
                    base: Box::new(local(side, ty)),
                    index: case.slots()[position],
                    ty: *element,
                };
                let same = cx.equality_of(0, *element, field(left), field(right))?;
                checks.push(return_if(
                    TExpr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(same),
                    },
                    false,
                ));
            }
            if !checks.is_empty() {
                body.push(TStmt::If {
                    cond: compare(
                        BinOp::Eq,
                        tag(left),
                        TExpr::Int(i64::try_from(case_index).unwrap_or(i64::MAX)),
                    ),
                    then_body: checks,
                    else_body: Vec::new(),
                });
            }
        }
        body.push(TStmt::Return(Some(TExpr::Bool(true))));
        body
    } else {
        let same = cx.equality_of(0, ty, TExpr::Local(left, ty), TExpr::Local(right, ty))?;
        vec![TStmt::Return(Some(same))]
    };
    Ok(TFunc::new(name, 2, Ty::Bool, cx.locals, body))
}

pub fn hash_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let mut cx = synthetic_cx(sigs, &name, Ty::Int);
    let subject = cx.declare(0, "subject", ty, false)?;
    let body = if sigs.custom_hash(ty).is_some() {
        cx.hash_through_hasher(None)?
    } else if matches!(ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_)) {
        vec![TStmt::Return(Some(hash_value(ty, local(subject, ty))))]
    } else if let Some(elem) = sigs.array_element(ty) {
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
    } else if let Some(sig) = sigs.payload_enum(ty) {
        let tag = TExpr::Field {
            base: Box::new(local(subject, ty)),
            index: 0,
            ty: Ty::Int,
        };
        let acc = cx.temp(Ty::Int);
        let mut body = vec![TStmt::Let {
            local: acc,
            init: mix(TExpr::Int(31), tag.clone()),
        }];
        for (case_index, case) in sig.cases().iter().enumerate() {
            if case.payload().is_empty() {
                continue;
            }
            let steps = case
                .payload()
                .iter()
                .enumerate()
                .map(|(position, element)| TStmt::Assign {
                    local: acc,
                    value: mix(
                        local(acc, Ty::Int),
                        hash_value(
                            *element,
                            TExpr::Field {
                                base: Box::new(local(subject, ty)),
                                index: case.slots()[position],
                                ty: *element,
                            },
                        ),
                    ),
                })
                .collect();
            body.push(TStmt::If {
                cond: compare(
                    BinOp::Eq,
                    tag.clone(),
                    TExpr::Int(i64::try_from(case_index).unwrap_or(i64::MAX)),
                ),
                then_body: steps,
                else_body: Vec::new(),
            });
        }
        body.push(TStmt::Return(Some(local(acc, Ty::Int))));
        body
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

pub fn combine_function(sigs: &Signatures, ty: Ty, name: String) -> CResult<TFunc> {
    let mut cx = synthetic_cx(sigs, &name, Ty::Int);
    let state = cx.declare(0, "state", Ty::Int, false)?;
    let subject = cx.declare(0, "subject", ty, false)?;
    let body = if sigs.custom_hash(ty).is_some() {
        cx.hash_through_hasher(Some("state"))?
    } else {
        vec![TStmt::Return(Some(mix(
            local(state, Ty::Int),
            hash_value(ty, local(subject, ty)),
        )))]
    };
    Ok(TFunc::new(name, 2, Ty::Int, cx.locals, body))
}

impl<'a> FnCx<'a> {
    fn hash_through_hasher(&mut self, seed: Option<&str>) -> CResult<Vec<TStmt>> {
        let ident = |name: &str| Expr::new(0, ExprKind::Ident(name.to_string()));
        let call = |base: &str, name: &str, args: Vec<Arg>| {
            Expr::new(
                0,
                ExprKind::MemberCall {
                    base: Box::new(ident(base)),
                    name: name.to_string(),
                    args,
                },
            )
        };
        let hasher = Expr::new(
            0,
            ExprKind::Call {
                callee: "Hasher".to_string(),
                args: Vec::new(),
            },
        );
        let into = Arg::new(
            Some("into".to_string()),
            Expr::new(0, ExprKind::InOut(Box::new(ident("$hasher")))),
        );
        let mut statements = vec![StmtKind::Let {
            name: "$hasher".to_string(),
            mutable: true,
            ty: None,
            init: Some(hasher),
        }];
        if let Some(seed) = seed {
            statements.push(StmtKind::Assign {
                target: Expr::new(
                    0,
                    ExprKind::Member {
                        base: Box::new(ident("$hasher")),
                        name: "state".to_string(),
                    },
                ),
                op: None,
                value: ident(seed),
            });
        }
        statements.push(StmtKind::Expr(call("subject", "hash", vec![into])));
        statements.push(StmtKind::Return(Some(call(
            "$hasher",
            "finalize",
            Vec::new(),
        ))));
        let mut body = Vec::new();
        for kind in statements {
            self.lower_stmt_inner(&Stmt::new(0, kind), &mut body)?;
        }
        Ok(body)
    }

    pub(super) fn struct_equality(
        &mut self,
        line: u32,
        op: BinOp,
        lhs: TExpr,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        let ty = lhs.ty();
        if self.sigs.payload_enum(ty).is_some() {
            let equal = self.equality_of(line, ty, lhs, rhs)?;
            return Ok(if op == BinOp::Ne {
                TExpr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(equal),
                }
            } else {
                equal
            });
        }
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

    pub(super) fn equality_of(
        &mut self,
        line: u32,
        ty: Ty,
        lhs: TExpr,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        if self.sigs.has_own_equality(ty)
            && let Some(function) = self.sigs.operator_function("==", &[ty, ty])
        {
            let function = function.to_string();
            return self.operator_call(line, &function, vec![lhs, rhs], None);
        }
        match ty {
            Ty::Int | Ty::Double | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) => {
                Ok(TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                })
            }
            Ty::Param(_) | Ty::Assoc(_) => self.parameter_operator(line, BinOp::Eq, ty, lhs, rhs),
            _ if self.sigs.array_element(ty).is_some() || self.sigs.table_parts(ty).is_some() => {
                self.array_equality(line, BinOp::Eq, lhs, rhs)
            }
            _ if self.sigs.unwrapped(ty).is_some() => {
                self.optional_equality(line, BinOp::Eq, lhs, rhs)
            }
            _ if self.sigs.payload_enum(ty).is_some() && self.sigs.equatable_value(ty) => {
                Ok(TExpr::Call {
                    callee: EQUAL.to_string(),
                    type_args: vec![ty],
                    args: vec![lhs, rhs],
                    ret: Ty::Bool,
                })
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

    pub(super) fn array_equality(
        &mut self,
        line: u32,
        op: BinOp,
        lhs: TExpr,
        rhs: TExpr,
    ) -> CResult<TExpr> {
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

    pub(super) fn optional_equality(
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
}
