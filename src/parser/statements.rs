use super::*;

impl Parser<'_> {
    pub(super) fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.enter()?;
        self.depth += 1;
        self.check_depth(0)?;
        let stmts = self.block_statements();
        self.depth -= 1;
        self.leave();
        stmts
    }

    pub(super) fn block_statements(&mut self) -> PResult<Vec<Stmt>> {
        self.expect_punct("{")?;
        self.statements_until_close()
    }

    pub(super) fn statements_until_close(&mut self) -> PResult<Vec<Stmt>> {
        let mut stmts = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                return Ok(stmts);
            }
            if self.peek().is_none() {
                return self.fail("unterminated block, expected '}'");
            }
            self.push_statement(&mut stmts)?;
            self.end_of_statement()?;
        }
    }

    pub(super) fn push_statement(&mut self, out: &mut Vec<Stmt>) -> PResult<()> {
        let first = self.stmt()?;
        let StmtKind::Let {
            name,
            mutable,
            ty,
            init,
        } = first.kind()
        else {
            out.push(first);
            return Ok(());
        };
        if !(self.is_punct(",") && self.on_same_line()) {
            out.push(first);
            return Ok(());
        }
        let mutable = *mutable;
        let line = first.line();
        let mut declarators = vec![(name.clone(), ty.clone(), init.clone())];
        while self.eat_punct(",") {
            let name = self.name()?;
            let ty = if self.eat_punct(":") {
                Some(self.type_ref()?)
            } else {
                None
            };
            let init = if self.eat_punct("=") {
                Some(self.expr()?)
            } else {
                None
            };
            declarators.push((name, ty, init));
        }
        let mut shared: Option<TypeRef> = None;
        for (_, ty, init) in declarators.iter_mut().rev() {
            match (&*ty, &*init) {
                (Some(own), _) => shared = Some(own.clone()),
                (None, None) => *ty = shared.clone(),
                (None, Some(_)) => {}
            }
        }
        for (name, ty, init) in declarators {
            out.push(Stmt::new(
                line,
                StmtKind::Let {
                    name,
                    mutable,
                    ty,
                    init,
                },
            ));
        }
        Ok(())
    }

    pub(super) fn end_of_statement(&self) -> PResult<()> {
        let ended = self.is_punct(";")
            || self.is_punct("}")
            || self.peek().is_none()
            || !self.on_same_line()
            || self.previous_is_closing_brace();
        if ended {
            Ok(())
        } else {
            self.fail("expected a newline or ';' between statements")
        }
    }

    pub(super) fn do_kind(&mut self) -> PResult<StmtKind> {
        let body = self.block()?;
        let mut catches = Vec::new();
        while self.eat_keyword("catch") {
            let mut alternatives: Vec<(CatchKind, Option<Expr>)> = Vec::new();
            loop {
                let kind = if self.is_punct("{") || self.is_keyword("where") {
                    CatchKind::All(None)
                } else if self.eat_keyword("is") {
                    CatchKind::Is(self.type_ref()?, None)
                } else if (self.is_keyword("let") || self.is_keyword("var"))
                    && (matches!(self.peek_at(2), Some(Token::Punct(p)) if p == "." || p == "(")
                        || matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "."))
                {
                    let mutable = self.is_keyword("var");
                    self.pos += 1;
                    CatchKind::Case(self.pattern(Some(mutable))?)
                } else if self.eat_keyword("let") {
                    let name = self.name()?;
                    if self.eat_keyword("as") {
                        CatchKind::Is(self.type_ref()?, Some(name))
                    } else {
                        CatchKind::All(Some(name))
                    }
                } else {
                    let pattern = self.pattern(None)?;
                    if self.eat_keyword("as") {
                        let ty = self.name()?;
                        CatchKind::Case(pattern.with_type_name(ty))
                    } else {
                        CatchKind::Case(pattern)
                    }
                };
                let guard = if self.eat_keyword("where") {
                    Some(self.header_expr()?)
                } else {
                    None
                };
                alternatives.push((kind, guard));
                if !self.eat_punct(",") {
                    break;
                }
            }
            let body = self.block()?;
            for (kind, guard) in alternatives {
                let mut catch = Catch::new(kind, body.clone());
                if let Some(guard) = guard {
                    catch = catch.with_guard(guard);
                }
                catches.push(catch);
            }
        }
        Ok(StmtKind::Do { body, catches })
    }

    pub(super) fn stmt(&mut self) -> PResult<Stmt> {
        let line = self.line();
        let kind = if self.eat_keyword("func") {
            StmtKind::LocalFunc(Box::new(self.func_decl(line)?))
        } else if self.is_keyword("var") || self.is_keyword("let") {
            self.let_kind()?
        } else if self.starts_unowned_declaration() {
            self.unowned_kind(line)?
        } else if self.eat_keyword("if") {
            self.if_kind()?
        } else if self.eat_keyword("switch") {
            self.switch_kind()?
        } else if self.eat_keyword("guard") {
            let mut conditions = self.condition_list()?;
            self.expect_keyword("else")?;
            let else_body = self.block()?;
            match (conditions.len(), conditions.pop()) {
                (1, Some(Condition::Expr(cond))) => StmtKind::Guard { cond, else_body },
                (
                    1,
                    Some(Condition::Let {
                        name,
                        mutable,
                        value,
                    }),
                ) => StmtKind::GuardLet {
                    name,
                    mutable,
                    value,
                    else_body,
                },
                (_, last) => {
                    conditions.extend(last);
                    StmtKind::GuardConds {
                        conditions,
                        else_body,
                    }
                }
            }
        } else if self.eat_keyword("while") {
            let mut conditions = self.condition_list()?;
            let body = self.block()?;
            match (conditions.len(), conditions.pop()) {
                (1, Some(Condition::Expr(cond))) => StmtKind::While { cond, body },
                (
                    1,
                    Some(Condition::Let {
                        name,
                        mutable,
                        value,
                    }),
                ) => StmtKind::WhileLet {
                    name,
                    mutable,
                    value,
                    body,
                },
                (_, last) => {
                    conditions.extend(last);
                    StmtKind::WhileConds { conditions, body }
                }
            }
        } else if self.eat_keyword("for") {
            if self.eat_keyword("case") {
                let label = self.case_label()?;
                self.expect_keyword("in")?;
                let iter = self.header_expr()?;
                let body = self.filtered_block(line)?;
                let element = "$case".to_string();
                let matched = Stmt::new(
                    line,
                    StmtKind::IfCase {
                        label,
                        subject: Expr::new(line, ExprKind::Ident(element.clone())),
                        then_body: body,
                        else_body: None,
                    },
                );
                StmtKind::For {
                    var: element,
                    iter,
                    body: vec![matched],
                }
            } else if self.eat_punct("(") {
                let key = self.name()?;
                self.expect_punct(",")?;
                let value = self.name()?;
                self.expect_punct(")")?;
                self.expect_keyword("in")?;
                let iter = self.header_expr()?;
                let body = self.filtered_block(line)?;
                StmtKind::ForPair {
                    key,
                    value,
                    iter,
                    body,
                }
            } else {
                let var = self.name()?;
                self.expect_keyword("in")?;
                if self.is_keyword("repeat")
                    && matches!(self.peek_at(1), Some(Token::Ident(w)) if w == "each")
                {
                    self.pos += 2;
                    let pack = self.header_expr()?;
                    let body = self.filtered_block(line)?;
                    StmtKind::ForPack { var, pack, body }
                } else {
                    let iter = self.header_expr()?;
                    let body = self.filtered_block(line)?;
                    StmtKind::For { var, iter, body }
                }
            }
        } else if self.eat_keyword("break") {
            StmtKind::Break(self.jump_label())
        } else if self.eat_keyword("continue") {
            StmtKind::Continue(self.jump_label())
        } else if self.peek_name().is_some()
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":")
        {
            return self.labeled_stmt(line);
        } else if self.eat_keyword("throw") {
            StmtKind::Throw(self.expr()?)
        } else if self.eat_keyword("defer") {
            StmtKind::Defer(self.block()?)
        } else if self.eat_keyword("do") {
            self.do_kind()?
        } else if self.eat_keyword("return") {
            let has_value = self.on_same_line() && !self.is_punct("}") && !self.is_punct(";");
            StmtKind::Return(if has_value { Some(self.expr()?) } else { None })
        } else {
            self.expr_or_assign_kind()?
        };
        Ok(Stmt::new(line, kind))
    }

    pub(super) fn filtered_block(&mut self, line: u32) -> PResult<Vec<Stmt>> {
        if !self.eat_keyword("where") {
            return self.block();
        }
        let cond = self.header_expr()?;
        let body = self.block()?;
        Ok(vec![Stmt::new(
            line,
            StmtKind::If {
                cond,
                then_body: body,
                else_body: None,
            },
        )])
    }

    pub(super) fn jump_label(&mut self) -> Option<String> {
        if self.on_same_line() {
            self.name().ok()
        } else {
            None
        }
    }

    pub(super) fn labeled_stmt(&mut self, line: u32) -> PResult<Stmt> {
        let label = self.name()?;
        self.expect_punct(":")?;
        if !(self.is_keyword("while") || self.is_keyword("for") || self.is_keyword("switch")) {
            return self.fail("a label must precede a 'while', 'for' or 'switch' statement");
        }
        let stmt = self.stmt()?;
        Ok(Stmt::new(
            line,
            StmtKind::Labeled {
                label,
                stmt: Box::new(stmt),
            },
        ))
    }

    fn starts_unowned_declaration(&self) -> bool {
        self.is_keyword("unowned")
            && match self.tokens.get(self.pos + 1).map(|t| t.token()) {
                Some(Token::Ident(s)) => s == "var" || s == "let",
                Some(Token::Punct(s)) => s == "(",
                _ => false,
            }
    }

    pub(super) fn unowned_safety(&mut self) -> PResult<()> {
        if self.eat_punct("(") {
            if !(self.eat_keyword("unsafe") || self.eat_keyword("safe")) {
                return self.fail("expected 'safe' or 'unsafe' after 'unowned('");
            }
            self.expect_punct(")")?;
        }
        Ok(())
    }

    fn unowned_kind(&mut self, line: u32) -> PResult<StmtKind> {
        self.pos += 1;
        self.unowned_safety()?;
        if !(self.is_keyword("var") || self.is_keyword("let")) {
            return self.fail("expected 'var' or 'let' after 'unowned'");
        }
        let declaration = self.let_kind()?;
        Ok(StmtKind::Unowned(Box::new(Stmt::new(line, declaration))))
    }

    pub(super) fn let_kind(&mut self) -> PResult<StmtKind> {
        let mutable = self.is_keyword("var");
        self.pos += 1;
        if self.eat_punct("(") {
            let mut names = Vec::new();
            while !self.is_punct(")") {
                if !names.is_empty() {
                    self.expect_punct(",")?;
                }
                if self.is_keyword("_") {
                    self.pos += 1;
                    names.push(None);
                } else {
                    names.push(Some(self.name()?));
                }
            }
            self.expect_punct(")")?;
            if let [Some(name)] = names.as_slice() {
                let name = name.clone();
                self.expect_punct("=")?;
                let init = self.expr()?;
                return Ok(StmtKind::Let {
                    name,
                    mutable,
                    ty: None,
                    init: Some(init),
                });
            }
            if !(2..=MAX_TUPLE).contains(&names.len()) {
                return self.fail("a tuple pattern names two to five elements");
            }
            self.expect_punct("=")?;
            let init = self.expr()?;
            return Ok(StmtKind::LetTuple {
                names,
                mutable,
                init,
            });
        }
        let name = self.name()?;
        let ty = if self.eat_punct(":") {
            Some(self.type_ref()?)
        } else {
            None
        };
        let init = if self.eat_punct("=") {
            Some(self.expr()?)
        } else if mutable && ty.as_ref().is_some_and(|ty| ty.name() == "Optional") {
            Some(Expr::new(self.line(), ExprKind::Nil))
        } else {
            None
        };
        Ok(StmtKind::Let {
            name,
            mutable,
            ty,
            init,
        })
    }

    pub(super) fn condition(&mut self) -> PResult<Condition> {
        if self.eat_keyword("case") {
            let label = self.case_label()?;
            self.expect_punct("=")?;
            let subject = self.header_expr()?;
            return Ok(Condition::Case { label, subject });
        }
        if self.is_keyword("let") || self.is_keyword("var") {
            let mutable = self.is_keyword("var");
            self.pos += 1;
            let name = self.name()?;
            self.expect_punct("=")?;
            let value = self.header_expr()?;
            return Ok(Condition::Let {
                name,
                mutable,
                value,
            });
        }
        Ok(Condition::Expr(self.header_expr()?))
    }

    pub(super) fn condition_list(&mut self) -> PResult<Vec<Condition>> {
        let mut list = Vec::new();
        loop {
            let condition = self.condition()?;
            let is_case = matches!(condition, Condition::Case { .. });
            list.push(condition);
            if is_case && self.eat_keyword("where") {
                list.push(Condition::Expr(self.header_expr()?));
            }
            if !self.eat_punct(",") {
                return Ok(list);
            }
        }
    }

    pub(super) fn if_kind(&mut self) -> PResult<StmtKind> {
        let mut conditions = self.condition_list()?;
        let then_body = self.block()?;
        let else_body = if self.eat_keyword("else") {
            let line = self.line();
            if self.eat_keyword("if") {
                self.depth += 1;
                self.check_depth(0)?;
                let nested = self.if_kind();
                self.depth -= 1;
                Some(vec![Stmt::new(line, nested?)])
            } else {
                Some(self.block()?)
            }
        } else {
            None
        };
        Ok(match (conditions.len(), conditions.pop()) {
            (1, Some(Condition::Expr(cond))) => StmtKind::If {
                cond,
                then_body,
                else_body,
            },
            (
                1,
                Some(Condition::Let {
                    name,
                    mutable,
                    value,
                }),
            ) => StmtKind::IfLet {
                name,
                mutable,
                value,
                then_body,
                else_body,
            },
            (1, Some(Condition::Case { label, subject })) => StmtKind::IfCase {
                label,
                subject,
                then_body,
                else_body,
            },
            (_, last) => {
                conditions.extend(last);
                StmtKind::IfConds {
                    conditions,
                    then_body,
                    else_body,
                }
            }
        })
    }

    pub(super) fn expr_or_assign_kind(&mut self) -> PResult<StmtKind> {
        let target = self.expr()?;
        let op = ASSIGN_OPS
            .iter()
            .find(|(p, _)| self.on_same_line() && self.is_punct(p));
        let Some((_, op)) = op else {
            return Ok(StmtKind::Expr(target));
        };
        if !matches!(
            target.kind(),
            ExprKind::Ident(_)
                | ExprKind::Member { .. }
                | ExprKind::Index { .. }
                | ExprKind::IndexDefault { .. }
                | ExprKind::OptionalChain { .. }
                | ExprKind::Unwrap(_)
                | ExprKind::Tuple(..)
        ) {
            return self
                .fail("the left side of an assignment must be a variable, a member or an element");
        }
        self.pos += 1;
        let value = self.expr()?;
        Ok(StmtKind::Assign {
            target,
            op: *op,
            value,
        })
    }
}
