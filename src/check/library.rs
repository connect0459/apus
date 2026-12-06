use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn is_lazy(&self, ty: Ty) -> bool {
        self.sigs.is_instance_of(ty, LAZY_SEQUENCE)
    }

    pub(super) fn library_call(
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

    pub(super) fn array_library_method(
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

    pub(super) fn lazy_of(&mut self, line: u32, base: &Expr) -> CResult<TExpr> {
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

    pub(super) fn array_of_value(&mut self, line: u32, value: TExpr) -> CResult<Option<TExpr>> {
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

    pub(super) fn lazy_for(
        &mut self,
        line: u32,
        var: &str,
        sequence: TExpr,
        body: &[Stmt],
    ) -> CResult<TStmt> {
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

    pub(super) fn sequence_array(&mut self, line: u32, expr: &Expr) -> CResult<TExpr> {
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
    pub(super) fn zip_call(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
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
    pub(super) fn for_tuples(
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
}
