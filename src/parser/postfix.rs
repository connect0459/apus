use super::*;

impl Parser<'_> {
    pub(super) fn postfix_rest(&mut self, mut expr: Expr) -> PResult<Expr> {
        while self.on_same_line() {
            let line = expr.line();
            if let ExprKind::Ident(name) = expr.kind() {
                let name = name.clone();
                if let Some(type_args) = self.generic_name_args() {
                    expr = Expr::new(line, ExprKind::GenericName { name, type_args });
                    continue;
                }
            }
            if let Some(Token::Operator(op)) = self.peek()
                && op.is_postfix()
                && !(op.is_infix() && Self::starts_operand(self.peek_at(1)))
            {
                let key = format!("{POSTFIX_KEY}{}", op.text());
                self.pos += 1;
                expr = Self::operator_call(&key, vec![expr]);
                self.check_depth(expr.depth())?;
            } else if self.is_punct("!") {
                self.pos += 1;
                expr = Expr::new(line, ExprKind::Unwrap(Box::new(expr)));
            } else if self.is_punct("?")
                && matches!(
                    self.tokens.get(self.pos + 1).map(Spanned::token),
                    Some(Token::Punct(p)) if p == "." || p == "["
                )
            {
                self.pos += 1;
                self.enter()?;
                let link = self.postfix_rest(Expr::new(line, ExprKind::ChainValue));
                self.leave();
                return Ok(Expr::new(
                    line,
                    ExprKind::OptionalChain {
                        subject: Box::new(expr),
                        link: Box::new(link?),
                    },
                ));
            } else if self.is_punct("?")
                && matches!(
                    self.tokens.get(self.pos + 1).map(Spanned::token),
                    Some(Token::Punct(p)) if ASSIGN_OPS.iter().any(|(text, _)| text == p)
                )
            {
                self.pos += 1;
                return Ok(Expr::new(
                    line,
                    ExprKind::OptionalChain {
                        subject: Box::new(expr),
                        link: Box::new(Expr::new(line, ExprKind::ChainValue)),
                    },
                ));
            } else if self.eat_punct(".") {
                let name = if self.eat_keyword("init") {
                    "init".to_string()
                } else if let Some(Token::Int(position)) = self.peek() {
                    let text = position.to_string();
                    self.pos += 1;
                    text
                } else {
                    self.name()?
                };
                if name.starts_with(|c: char| c.is_uppercase())
                    && let ExprKind::GenericName {
                        name: outer,
                        type_args: outer_args,
                    } = expr.kind()
                {
                    let start = self.pos;
                    let own_args = if self.is_punct("<") && self.on_same_line() {
                        self.generic_name_args()
                    } else {
                        Some(Vec::new())
                    };
                    if let Some(own_args) = own_args {
                        let mut type_args = outer_args.clone();
                        type_args.extend(own_args);
                        expr = Expr::new(
                            line,
                            ExprKind::GenericName {
                                name: format!("{outer}.{name}"),
                                type_args,
                            },
                        );
                        continue;
                    }
                    self.pos = start;
                }
                if self.is_punct("<") && self.on_same_line() {
                    let start = self.pos;
                    if let Some(type_args) = self.generic_name_args()
                        && self.is_punct("(")
                    {
                        let args = self.args()?;
                        expr = Expr::new(
                            line,
                            ExprKind::GenericMemberCall {
                                base: Box::new(expr),
                                name,
                                type_args,
                                args,
                            },
                        );
                        self.check_depth(expr.depth())?;
                        continue;
                    }
                    self.pos = start;
                }
                expr = Expr::new(
                    line,
                    ExprKind::Member {
                        base: Box::new(expr),
                        name,
                    },
                );
            } else if self.is_punct("[") {
                self.pos += 1;
                self.enter()?;
                let parsed = self.subscript_arguments();
                self.leave();
                let (mut items, labels) = parsed?;
                self.expect_punct("]")?;
                let defaulted = items.len() == 2
                    && labels[0].is_none()
                    && labels[1].as_deref() == Some("default");
                if defaulted {
                    let default = items.remove(1);
                    let index = items.remove(0);
                    expr = Expr::new(
                        line,
                        ExprKind::IndexDefault {
                            base: Box::new(expr),
                            index: Box::new(index),
                            default: Box::new(default),
                        },
                    );
                    self.check_depth(expr.depth())?;
                    continue;
                }
                let index = if items.len() == 1 && labels[0].is_none() {
                    items.remove(0)
                } else {
                    Expr::new(line, ExprKind::Tuple(items, labels))
                };
                expr = Expr::new(
                    line,
                    ExprKind::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    },
                );
                self.check_depth(expr.depth())?;
            } else if self.is_punct("{") && !self.no_trailing && self.trailing_target(&expr) {
                let closure = self.closure_expr(self.line())?;
                let arg = Arg::new(None, closure);
                expr = match expr.into_kind() {
                    ExprKind::Member { base, name } => Expr::new(
                        line,
                        ExprKind::MemberCall {
                            base,
                            name,
                            args: vec![arg],
                        },
                    ),
                    ExprKind::Ident(callee) => Expr::new(
                        line,
                        ExprKind::Call {
                            callee,
                            args: vec![arg],
                        },
                    ),
                    ExprKind::Call { callee, mut args } => {
                        args.push(arg);
                        Expr::new(line, ExprKind::Call { callee, args })
                    }
                    ExprKind::ImplicitMember {
                        name,
                        args: Some(mut args),
                    } => {
                        args.push(arg);
                        Expr::new(
                            line,
                            ExprKind::ImplicitMember {
                                name,
                                args: Some(args),
                            },
                        )
                    }
                    ExprKind::MemberCall {
                        base,
                        name,
                        mut args,
                    } => {
                        args.push(arg);
                        Expr::new(line, ExprKind::MemberCall { base, name, args })
                    }
                    other => Expr::new(line, other),
                };
            } else if self.is_punct("(") {
                let args = self.args()?;
                if matches!(
                    expr.kind(),
                    ExprKind::ArrayLiteral(_) | ExprKind::DictLiteral(_)
                ) {
                    let Some(ty) = expr_as_type(&expr) else {
                        return self
                            .fail("only a named function or a collection type can be called");
                    };
                    expr = Expr::new(line, ExprKind::TypeCall { ty, args });
                    self.check_depth(expr.depth())?;
                    continue;
                }
                expr = match expr.into_kind() {
                    ExprKind::Member { base, name } => {
                        Expr::new(line, ExprKind::MemberCall { base, name, args })
                    }
                    ExprKind::GenericName { name, type_args } => Expr::new(
                        line,
                        ExprKind::GenericCall {
                            callee: name,
                            type_args,
                            args,
                        },
                    ),
                    ExprKind::Ident(callee) => Expr::new(line, ExprKind::Call { callee, args }),
                    other @ (ExprKind::Index { .. }
                    | ExprKind::Call { .. }
                    | ExprKind::MemberCall { .. }
                    | ExprKind::Apply { .. }
                    | ExprKind::Closure(_)
                    | ExprKind::Unwrap(_)) => Expr::new(
                        line,
                        ExprKind::Apply {
                            func: Box::new(Expr::new(line, other)),
                            args,
                        },
                    ),
                    _ => return self.fail("only a named function can be called"),
                };
            } else {
                break;
            }
            self.check_depth(expr.depth())?;
        }
        Ok(expr)
    }

    pub(super) fn trailing_target(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::Member { .. }
                | ExprKind::Ident(_)
                | ExprKind::Call { .. }
                | ExprKind::MemberCall { .. }
                | ExprKind::ImplicitMember { args: Some(_), .. }
        ) && self.on_same_line()
    }

    pub(super) fn generic_name_args(&mut self) -> Option<Vec<TypeRef>> {
        if !self.is_punct("<") {
            return None;
        }
        let start = self.pos;
        let parsed = self
            .type_args()
            .ok()
            .filter(|_| self.on_same_line() && (self.is_punct(".") || self.is_punct("(")));
        if parsed.is_none() {
            self.pos = start;
        }
        parsed
    }

    pub(super) fn subscript_arguments(&mut self) -> PResult<(Vec<Expr>, Vec<Option<String>>)> {
        let mut items = Vec::new();
        let mut labels = Vec::new();
        if self.is_punct("]") {
            return Ok((items, labels));
        }
        loop {
            let labeled = self.peek_word().is_some()
                && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
            if labeled {
                labels.push(self.peek_word().map(str::to_string));
                self.pos += 2;
            } else {
                labels.push(None);
            }
            items.push(self.expr()?);
            if !self.eat_punct(",") {
                return Ok((items, labels));
            }
        }
    }

    pub(super) fn tuple_label(&mut self) -> Option<String> {
        let labeled = self.peek_name().is_some()
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
        if !labeled {
            return None;
        }
        let label = self.peek_name().map(str::to_string);
        self.pos += 2;
        label
    }
}
