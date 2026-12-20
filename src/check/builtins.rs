use super::*;

impl<'a> FnCx<'a> {
    fn append_contents(&mut self, line: u32, base: &Expr, source: &Expr) -> CResult<TStmt> {
        let element = "$element".to_string();
        let append = Expr::new(
            line,
            ExprKind::MemberCall {
                base: Box::new(base.clone()),
                name: "append".to_string(),
                args: vec![Arg::new(
                    None,
                    Expr::new(line, ExprKind::Ident(element.clone())),
                )],
            },
        );
        let walk = Stmt::new(
            line,
            StmtKind::For {
                var: element,
                iter: source.clone(),
                body: vec![Stmt::new(line, StmtKind::Expr(append))],
            },
        );
        let lowered = self.block(&[walk])?;
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: lowered,
            else_body: Vec::new(),
        })
    }

    pub(super) fn expr_stmt(&mut self, expr: &Expr) -> CResult<TStmt> {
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
            && name == "append"
            && let [arg] = args.as_slice()
            && arg.label() == Some("contentsOf")
            && let Ok(subject) = self.value(base)
            && self.sigs.array_element(subject.ty()).is_some()
        {
            return self.append_contents(expr.line(), base, arg.value());
        }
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
            if matches!(expr.kind(), ExprKind::Tuple(items, _) if items.is_empty())
                || matches!(expr.kind(), ExprKind::Apply { .. })
            {
                return Ok(TStmt::Eval(self.expr(expr)?));
            }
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
        if callee == FATAL_ERROR
            || (callee == PRECONDITION_FAILURE && self.sigs.func(callee).is_none())
        {
            return Self::fatal_error(expr.line(), args);
        }
        if matches!(callee.as_str(), "assert" | "precondition") && self.sigs.func(callee).is_none()
        {
            return self.assertion(expr.line(), callee, args);
        }
        let call = self.with_inout_writes(|cx| cx.call(expr.line(), callee, args, None))?;
        Ok(TStmt::Eval(self.unwrap_thrown(expr.line(), call)?))
    }

    pub(super) fn is_mutating_call(&mut self, base: &Expr, name: &str) -> bool {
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

    pub(super) fn assertion(&mut self, line: u32, name: &str, args: &[Arg]) -> CResult<TStmt> {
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

    pub(super) fn fatal_error(line: u32, args: &[Arg]) -> CResult<TStmt> {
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

    pub(super) fn print_enum(&mut self, value: TExpr) -> TStmt {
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

    pub(super) fn print(&mut self, line: u32, args: &[Arg]) -> CResult<TStmt> {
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

    pub(super) fn print_many(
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
                Ty::Int | Ty::Double | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) | Ty::Void
            ) && self.sigs.tuple_elements(value.ty()).is_none()
                && self.sigs.array_element(value.ty()).is_none()
                && !value.ty().is_param_like()
                && !self.is_describable(value.ty())
                && !self.shows_by_default(value.ty())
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

    pub(super) fn print_text_operand(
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

    pub(super) fn print_one(&mut self, line: u32, expr: &Expr) -> CResult<TStmt> {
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
        if matches!(value.ty(), Ty::Void | Ty::Double) {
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
        if self.shows_by_default(value.ty()) || value.ty().is_param_like() {
            return Ok(TStmt::Print(self.text_of(line, value)?));
        }
        if !matches!(value.ty(), Ty::Int | Ty::Bool | Ty::Str) {
            return Err(CheckError::at(
                line,
                format!("cannot print a value of type {}", self.name_of(value.ty())),
            ));
        }
        Ok(TStmt::Print(value))
    }
}
