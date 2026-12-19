use super::*;

impl Parser<'_> {
    pub(super) fn expr(&mut self) -> PResult<Expr> {
        let expr = self.ternary()?;
        self.check_depth(expr.depth())?;
        Ok(expr)
    }

    pub(super) fn ternary(&mut self) -> PResult<Expr> {
        let cond = self.binary(0)?;
        if !self.is_punct(TERNARY) {
            return Ok(cond);
        }
        self.pos += 1;
        self.enter()?;
        let branches = self.ternary_branches();
        self.leave();
        let (then, otherwise) = branches?;
        let line = cond.line();
        Ok(Expr::new(
            line,
            ExprKind::Ternary {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
        ))
    }

    pub(super) fn ternary_branches(&mut self) -> PResult<(Expr, Expr)> {
        let then = self.expr()?;
        self.expect_punct(":")?;
        let otherwise = self.expr()?;
        Ok((then, otherwise))
    }

    pub(super) fn operator_call(op: &str, operands: Vec<Expr>) -> Expr {
        let line = operands.first().map_or(0, Expr::line);
        Expr::new(
            line,
            ExprKind::Call {
                callee: operator_call_name(op),
                args: operands.into_iter().map(|e| Arg::new(None, e)).collect(),
            },
        )
    }

    pub(super) fn binary(&mut self, level: usize) -> PResult<Expr> {
        let Some(&Level { rank, kind }) = self.levels.get(level) else {
            return self.unary();
        };
        match kind {
            LevelKind::Coalesce => return self.coalesce(level),
            LevelKind::Cast => return self.cast(level),
            LevelKind::Range => return self.range(level),
            LevelKind::Ops(_) | LevelKind::Custom => {}
        }
        let mut lhs = self.binary(level + 1)?;
        loop {
            if let LevelKind::Ops(table) = kind
                && let Some(op) = self.binary_op_at(table)
            {
                self.pos += 1;
                let rhs = self.binary(level + 1)?;
                let line = lhs.line();
                lhs = Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    },
                );
                self.check_depth(lhs.depth())?;
                continue;
            }
            let Some(op) = self.custom_infix_at(rank) else {
                break;
            };
            self.pos += 1;
            let rhs = match op.assoc() {
                Assoc::Right => {
                    self.enter()?;
                    let rhs = self.binary(level);
                    self.leave();
                    rhs?
                }
                _ => self.binary(level + 1)?,
            };
            lhs = Self::operator_call(op.text(), vec![lhs, rhs]);
            self.check_depth(lhs.depth())?;
            if op.assoc() == Assoc::None && self.custom_infix_at(rank).is_some() {
                return self.fail(&format!(
                    "'{}' is non-associative: use parentheses to group the operators",
                    op.text()
                ));
            }
        }
        Ok(lhs)
    }

    pub(super) fn starts_operand(token: Option<&Token>) -> bool {
        match token {
            Some(Token::Ident(word)) => {
                !KEYWORDS.contains(&word.as_str())
                    || matches!(word.as_str(), "nil" | "true" | "false")
            }
            Some(
                Token::Int(_)
                | Token::Double(_)
                | Token::Str(_)
                | Token::Interp(_)
                | Token::Operator(_),
            ) => true,
            Some(Token::Punct(p)) => p == "(" || p == "[" || p == "-" || p == "!" || p == "~",
            None => false,
        }
    }

    pub(super) fn custom_infix_at(&self, rank: i32) -> Option<OperatorToken> {
        if !self.on_same_line() {
            return None;
        }
        let Some(Token::Operator(op)) = self.peek() else {
            return None;
        };
        let infix = op.is_infix()
            && op.rank() == rank
            && (!op.is_postfix() || Self::starts_operand(self.peek_at(1)));
        infix.then(|| op.clone())
    }

    pub(super) fn binary_op_at(&self, table: usize) -> Option<BinOp> {
        if !self.on_same_line() {
            return None;
        }
        BINARY_LEVELS[table]
            .iter()
            .find(|(p, _)| self.is_punct(p))
            .map(|(_, op)| *op)
    }

    pub(super) fn coalesce(&mut self, level: usize) -> PResult<Expr> {
        let lhs = self.binary(level + 1)?;
        if self.on_same_line() && self.is_punct("??") {
            self.pos += 1;
            self.enter()?;
            let rhs = self.coalesce(level);
            self.leave();
            let rhs = rhs?;
            let line = lhs.line();
            return Ok(Expr::new(
                line,
                ExprKind::Coalesce {
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
            ));
        }
        Ok(lhs)
    }

    pub(super) fn cast(&mut self, level: usize) -> PResult<Expr> {
        let mut lhs = self.binary(level + 1)?;
        while self.on_same_line() {
            let line = lhs.line();
            let (forced, checked) = if self.eat_keyword("is") {
                (false, false)
            } else if self.eat_keyword("as") {
                if self.eat_punct("?") {
                    (false, true)
                } else if self.eat_punct("!") {
                    (true, true)
                } else {
                    let ty = self.type_ref()?;
                    lhs = Expr::new(
                        line,
                        ExprKind::Coerce {
                            expr: Box::new(lhs),
                            ty,
                        },
                    );
                    self.check_depth(lhs.depth())?;
                    continue;
                }
            } else {
                break;
            };
            let ty = if self.is_punct("(") || self.is_punct("[") {
                self.type_ref()?
            } else {
                let name = self.name()?;
                let args = if self.is_punct("<") {
                    self.type_args()?
                } else {
                    Vec::new()
                };
                let mut ty = TypeRef::new(name, args);
                while self.eat_punct("?") {
                    ty = TypeRef::new("Optional".to_string(), vec![ty]);
                }
                ty
            };
            lhs = Expr::new(
                line,
                ExprKind::Cast {
                    expr: Box::new(lhs),
                    ty,
                    forced,
                    checked,
                },
            );
            self.check_depth(lhs.depth())?;
        }
        Ok(lhs)
    }

    pub(super) fn range_expr(&mut self) -> PResult<Expr> {
        let level = self
            .levels
            .iter()
            .position(|l| l.kind == LevelKind::Range)
            .unwrap_or(0);
        self.range(level)
    }

    pub(super) fn range(&mut self, level: usize) -> PResult<Expr> {
        let lo = self.binary(level + 1)?;
        let inclusive = if !self.on_same_line() {
            return Ok(lo);
        } else if self.is_punct("..<") {
            false
        } else if self.is_punct("...") {
            true
        } else {
            return Ok(lo);
        };
        self.pos += 1;
        let hi = self.binary(level + 1)?;
        let line = lo.line();
        Ok(Expr::new(
            line,
            ExprKind::Range {
                lo: Box::new(lo),
                hi: Box::new(hi),
                inclusive,
            },
        ))
    }

    pub(super) fn unary(&mut self) -> PResult<Expr> {
        let line = self.line();
        if self.eat_keyword("try") {
            let kind = if self.eat_punct("?") {
                TryKind::Optional
            } else if self.eat_punct("!") {
                TryKind::Force
            } else {
                TryKind::Propagate
            };
            self.enter()?;
            let operand = self.ternary();
            self.leave();
            return Ok(Expr::new(
                line,
                ExprKind::Try {
                    kind,
                    expr: Box::new(operand?),
                },
            ));
        }
        if self.is_punct("&")
            && !matches!(
                self.peek_at(1),
                Some(Token::Punct(next)) if next == ")" || next == ","
            )
        {
            self.pos += 1;
            self.enter()?;
            let operand = self.unary();
            self.leave();
            return Ok(Expr::new(line, ExprKind::InOut(Box::new(operand?))));
        }
        if let Some(Token::Operator(op)) = self.peek() {
            let op = op.clone();
            if !op.is_prefix() {
                return self.fail(&format!(
                    "'{}' is not declared as a prefix operator",
                    op.text()
                ));
            }
            self.pos += 1;
            self.enter()?;
            let operand = self.unary();
            self.leave();
            let mut call = Self::operator_call(op.text(), vec![operand?]);
            call = Expr::new(line, call.kind().clone());
            return Ok(call);
        }
        let alone = matches!(
            self.peek_at(1),
            Some(Token::Punct(next)) if next == ")" || next == ","
        );
        let op = if self.is_punct("-") && alone {
            None
        } else if self.is_punct("-") {
            Some(UnaryOp::Neg)
        } else if self.is_punct("!") {
            Some(UnaryOp::Not)
        } else if self.is_punct("~") {
            Some(UnaryOp::BitNot)
        } else {
            None
        };
        match op {
            Some(op) => {
                self.pos += 1;
                self.enter()?;
                let operand = self.unary();
                self.leave();
                let operand = operand?;
                Ok(Expr::new(
                    line,
                    ExprKind::Unary {
                        op,
                        expr: Box::new(operand),
                    },
                ))
            }
            None => self.postfix(),
        }
    }

    pub(super) fn postfix(&mut self) -> PResult<Expr> {
        let expr = self.primary()?;
        self.postfix_rest(expr)
    }
}
