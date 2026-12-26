use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn lower_stmt_inner(&mut self, stmt: &Stmt, out: &mut Vec<TStmt>) -> CResult<()> {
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
            StmtKind::Expr(expr) if self.is_delegation_with_try(expr) => {
                self.delegation_with_try(stmt.line(), expr, out)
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

    pub(super) fn if_let(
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

    pub(super) fn require_exit(&self, line: u32, else_body: &[Stmt]) -> CResult<()> {
        if always_exits(else_body) {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                "the 'else' body of a 'guard' must leave the scope: end every path with 'return', 'break' or 'continue'",
            ))
        }
    }

    pub(super) fn guard_let(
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

    pub(super) fn while_let(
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

    pub(super) fn chain_statements(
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

    fn unowned_local(&mut self, line: u32, declaration: &Stmt) -> CResult<TStmt> {
        let StmtKind::Let { name, init, .. } = declaration.kind() else {
            return Err(CheckError::at(line, "'unowned' applies to a variable"));
        };
        if init.is_none() {
            return Err(CheckError::at(
                line,
                format!("the 'unowned' variable '{name}' must be initialized where it is declared"),
            ));
        }
        let checked = self.stmt(declaration)?;
        let held = self.lookup(name, line)?;
        let held_class = self.sigs.unwrapped(held.ty).unwrap_or(held.ty);
        if !matches!(held_class, Ty::Class(_)) {
            return Err(CheckError::at(
                line,
                format!(
                    "'unowned' needs a class type, but '{name}' is {}",
                    self.name_of(held.ty)
                ),
            ));
        }
        self.unowned.push(held.local);
        Ok(checked)
    }

    pub(super) fn stmt(&mut self, stmt: &Stmt) -> CResult<TStmt> {
        let line = stmt.line();
        match stmt.kind() {
            StmtKind::Unowned(declaration) => self.unowned_local(line, declaration),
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
            StmtKind::ForPack { var, pack, body } => self.for_pack(line, var, pack, body),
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

    pub(super) fn return_stmt(&mut self, line: u32, value: Option<&Expr>) -> CResult<TStmt> {
        if let Some(local) = self.init_self {
            let built = self.locals[local.index()];
            let failable = built != self.ret && self.sigs.unwrapped(self.ret).is_some();
            return match value {
                None if failable => {
                    let made = self.coerce(line, self.ret, TExpr::Local(local, built))?;
                    Ok(TStmt::Return(Some(made)))
                }
                None => Ok(TStmt::Return(Some(TExpr::Local(local, self.ret)))),
                Some(expr) if failable && matches!(expr.kind(), ExprKind::Nil) => {
                    Ok(TStmt::Return(Some(self.none_of(self.ret))))
                }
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

    pub(super) fn return_writing_back(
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

    fn is_sequence(&self, ty: Ty) -> bool {
        match ty {
            Ty::Param(index) => self
                .bounds
                .get(index)
                .is_some_and(|have| bound_includes(have, SEQUENCE)),
            Ty::Assoc(_) => {
                bound_includes(&self.sigs.assoc_bounds(ty), SEQUENCE)
                    || self
                        .extra_bounds
                        .iter()
                        .any(|(held, bound)| *held == ty && bound_includes(bound, SEQUENCE))
            }
            other => {
                self.sigs
                    .existential_protocol(other)
                    .is_some_and(|name| matches!(name.as_str(), SEQUENCE | "Collection"))
                    || self.sigs.conforms_in(other, SEQUENCE, &self.bounds)
            }
        }
    }

    fn for_sequence(
        &mut self,
        line: u32,
        var: &str,
        iter: &Expr,
        body: &[Stmt],
        erased: bool,
    ) -> CResult<TStmt> {
        let at = |kind| Expr::new(line, kind);
        let iterator = "$iterator".to_string();
        let start = Stmt::new(
            line,
            StmtKind::Let {
                name: iterator.clone(),
                mutable: true,
                ty: None,
                init: Some(at(ExprKind::MemberCall {
                    base: Box::new(iter.clone()),
                    name: if erased {
                        "_anyIterator"
                    } else {
                        "makeIterator"
                    }
                    .to_string(),
                    args: Vec::new(),
                })),
            },
        );
        let walk = Stmt::new(
            line,
            StmtKind::WhileLet {
                name: var.to_string(),
                mutable: false,
                value: at(ExprKind::MemberCall {
                    base: Box::new(at(ExprKind::Ident(iterator))),
                    name: "next".to_string(),
                    args: Vec::new(),
                }),
                body: body.to_vec(),
            },
        );
        let lowered = self.block(&[start, walk])?;
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: lowered,
            else_body: Vec::new(),
        })
    }

    fn for_pack(&mut self, line: u32, var: &str, pack: &Expr, body: &[Stmt]) -> CResult<TStmt> {
        let pack = self.value(pack)?;
        let element = self
            .pack_parameters
            .iter()
            .find_map(|(index, element)| (pack.ty() == Ty::Param(*index)).then_some(*element));
        let Some(element) = element else {
            return Err(CheckError::at(line, "'repeat each' needs a parameter pack"));
        };
        if self.open_packs.contains(&element) {
            return Err(CheckError::at(
                line,
                "a pack cannot be iterated inside a loop over the same pack",
            ));
        }
        self.scopes.push(HashMap::new());
        self.open_packs.push(element);
        let result = self
            .declare(line, var, Ty::Param(element), false)
            .and_then(|local| {
                let body = self.in_target(TargetKind::Loop, |cx| cx.block(body))?;
                Ok(TStmt::ForPack {
                    pack,
                    element,
                    local,
                    locals_start: local.index(),
                    locals_end: self.locals.len(),
                    body,
                })
            });
        self.open_packs.pop();
        self.scopes.pop();
        result
    }

    pub(super) fn for_stmt(
        &mut self,
        line: u32,
        var: &str,
        iter: &Expr,
        body: &[Stmt],
    ) -> CResult<TStmt> {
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
                if self.is_sequence(text.ty()) {
                    let erased = self
                        .sigs
                        .existential_protocol(text.ty())
                        .is_some_and(|name| matches!(name.as_str(), SEQUENCE | "Collection"));
                    return self.for_sequence(line, var, iter, body, erased);
                }
                return Err(CheckError::at(
                    line,
                    "a for loop iterates over a range, a string, an array or a Sequence",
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
}
