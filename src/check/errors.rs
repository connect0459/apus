use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn fresh_name(&mut self, prefix: &str) -> String {
        let number = self.counter.get();
        self.counter.set(number + 1);
        format!("{prefix}{number}")
    }

    pub(super) fn make_case(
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

    pub(super) fn success_return(
        &mut self,
        line: u32,
        value: Option<TExpr>,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let payload = value.unwrap_or(TExpr::Bool(true));
        let success = self.make_case(line, self.ret, "success", vec![payload], out)?;
        self.return_after_defers(line, Some(success), out)
    }

    pub(super) fn throwing_return(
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

    pub(super) fn throw_stmt(
        &mut self,
        line: u32,
        value: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let error_ty = self.sigs.existential(ERROR, line)?;
        let thrown = self.value(value)?;
        let thrown = self.coerce(line, error_ty, thrown)?;
        let thrown = if thrown.ty() != error_ty && thrown.ty().is_class() {
            TExpr::Retag(Box::new(thrown), error_ty)
        } else {
            thrown
        };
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

    pub(super) fn do_stmt(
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

    pub(super) fn catch_chain(
        &mut self,
        line: u32,
        held: &str,
        catches: &[Catch],
    ) -> CResult<Vec<Stmt>> {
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

    pub(super) fn try_optional(
        &mut self,
        line: u32,
        inner: &Expr,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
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

    pub(super) fn unwrap_thrown(&mut self, line: u32, call: TExpr) -> CResult<TExpr> {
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
}
