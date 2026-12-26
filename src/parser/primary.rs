use super::*;

type ClosureSignature = (Vec<ClosureParam>, Option<TypeRef>, bool);

impl Parser<'_> {
    pub(super) fn closure_signature(&mut self, allow_empty: bool) -> Option<ClosureSignature> {
        let start = self.pos;
        if allow_empty && self.eat_keyword("in") {
            return Some((Vec::new(), None, false));
        }
        let parsed = self.try_closure_signature();
        if parsed.is_none() {
            self.pos = start;
        }
        parsed
    }

    pub(super) fn try_closure_signature(&mut self) -> Option<ClosureSignature> {
        let mut params = Vec::new();
        let mut ret = None;
        let mut throwing = false;
        if self.eat_punct("(") {
            while !self.is_punct(")") {
                if !params.is_empty() && !self.eat_punct(",") {
                    return None;
                }
                let name = self.peek_name()?.to_string();
                self.pos += 1;
                let ty = if self.eat_punct(":") {
                    Some(self.parameter_type_ref().ok()?)
                } else {
                    None
                };
                params.push(ClosureParam::new(name, ty));
            }
            self.pos += 1;
            throwing = self.eat_keyword("throws");
            if self.eat_punct("->") {
                ret = Some(self.type_ref().ok()?);
            }
        } else {
            loop {
                let name = self.peek_name()?.to_string();
                self.pos += 1;
                params.push(ClosureParam::new(name, None));
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        self.eat_keyword("in").then_some((params, ret, throwing))
    }

    pub(super) fn capture_list(&mut self) -> Option<Vec<CaptureEntry>> {
        let start = self.pos;
        let parsed = self.try_capture_list();
        if parsed.is_none() {
            self.pos = start;
        }
        parsed
    }

    pub(super) fn try_capture_list(&mut self) -> Option<Vec<CaptureEntry>> {
        if !self.eat_punct("[") {
            return None;
        }
        let mut entries = Vec::new();
        loop {
            let kind = if self.eat_keyword("weak") {
                CaptureKind::Weak
            } else if self.eat_keyword("unowned") {
                CaptureKind::Unowned
            } else {
                CaptureKind::Strong
            };
            let name = match self.peek() {
                Some(Token::Ident(text)) => text.clone(),
                _ => return None,
            };
            self.pos += 1;
            let mut entry = CaptureEntry::new(name, kind);
            if self.eat_punct("=") {
                entry = entry.with_value(self.expr().ok()?);
            }
            entries.push(entry);
            if !self.eat_punct(",") {
                break;
            }
        }
        if !self.eat_punct("]") {
            return None;
        }
        let ahead_is_signature =
            self.is_keyword("in") || self.is_punct("(") || self.peek_name().is_some();
        ahead_is_signature.then_some(entries)
    }

    pub(super) fn closure_expr(&mut self, line: u32) -> PResult<Expr> {
        self.expect_punct("{")?;
        let captures = self.capture_list().unwrap_or_default();
        let had_captures = !captures.is_empty();
        let signature = self.closure_signature(had_captures);
        self.enter()?;
        self.depth += 1;
        self.check_depth(0)?;
        let before = std::mem::replace(&mut self.no_trailing, false);
        let body = self.statements_until_close();
        self.no_trailing = before;
        self.depth -= 1;
        self.leave();
        let body = body?;
        let (params, ret, throwing) = match signature {
            Some((params, ret, throwing)) => (Some(params), ret, throwing),
            None => (None, None, false),
        };
        Ok(Expr::new(
            line,
            ExprKind::Closure(Box::new(
                ClosureExpr::new(params, ret, body)
                    .with_captures(captures)
                    .with_throws(throwing),
            )),
        ))
    }

    pub(super) fn header_expr(&mut self) -> PResult<Expr> {
        let before = std::mem::replace(&mut self.no_trailing, true);
        let expr = self.expr();
        self.no_trailing = before;
        expr
    }

    pub(super) fn args(&mut self) -> PResult<Vec<Arg>> {
        self.enter()?;
        let before = std::mem::replace(&mut self.no_trailing, false);
        let args = self.argument_list();
        self.no_trailing = before;
        self.leave();
        args
    }

    pub(super) fn argument_list(&mut self) -> PResult<Vec<Arg>> {
        self.expect_punct("(")?;
        let mut args = Vec::new();
        while !self.is_punct(")") {
            if !args.is_empty() {
                self.expect_punct(",")?;
            }
            let labeled = self.peek_word().is_some()
                && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
            let label = if labeled {
                let l = self.peek_word().map(str::to_string).unwrap_or_default();
                self.pos += 1;
                self.expect_punct(":")?;
                Some(l)
            } else {
                None
            };
            args.push(Arg::new(label, self.expr()?));
        }
        self.expect_punct(")")?;
        Ok(args)
    }

    pub(super) fn interpolation(&mut self, line: u32, pieces: &[Piece]) -> PResult<Expr> {
        let mut joined: Option<Expr> = None;
        for piece in pieces {
            let part = match piece {
                Piece::Text(text) => Expr::new(line, ExprKind::Str(text.clone())),
                Piece::Code(code) => {
                    self.enter()?;
                    let mut inner = Parser {
                        tokens: code,
                        pos: 0,
                        header_only: self.header_only,
                        nesting: self.nesting,
                        depth: self.depth,
                        no_trailing: false,
                        levels: levels_for(code),
                        function_name: self.function_name.clone(),
                        protocol_aliases: self.protocol_aliases.clone(),
                        packs: Vec::new(),
                    };
                    let value = inner.expr();
                    self.leave();
                    let value = value?;
                    if inner.pos < code.len() {
                        return inner.fail("unexpected token in a string interpolation");
                    }
                    Expr::new(
                        line,
                        ExprKind::Call {
                            callee: "String".to_string(),
                            args: vec![Arg::new(Some("describing".to_string()), value)],
                        },
                    )
                }
            };
            joined = Some(match joined {
                None => part,
                Some(before) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(before),
                        rhs: Box::new(part),
                    },
                ),
            });
            if let Some(expr) = &joined {
                self.check_depth(expr.depth())?;
            }
        }
        Ok(joined.unwrap_or_else(|| Expr::new(line, ExprKind::Str(String::new()))))
    }

    pub(super) fn collection_literal(&mut self, line: u32) -> PResult<Expr> {
        if self.is_punct("]") {
            return Ok(Expr::new(line, ExprKind::ArrayLiteral(Vec::new())));
        }
        if self.eat_punct(":") {
            return Ok(Expr::new(line, ExprKind::DictLiteral(Vec::new())));
        }
        let first = self.expr()?;
        if self.eat_punct(":") {
            let mut pairs = vec![(first, self.expr()?)];
            while self.eat_punct(",") {
                if self.is_punct("]") {
                    break;
                }
                let key = self.expr()?;
                self.expect_punct(":")?;
                pairs.push((key, self.expr()?));
            }
            return Ok(Expr::new(line, ExprKind::DictLiteral(pairs)));
        }
        let mut items = vec![first];
        while self.eat_punct(",") {
            if self.is_punct("]") {
                break;
            }
            items.push(self.expr()?);
        }
        Ok(Expr::new(line, ExprKind::ArrayLiteral(items)))
    }

    pub(super) fn primary(&mut self) -> PResult<Expr> {
        let line = self.line();
        let kind = match self.peek() {
            Some(Token::Int(n)) => ExprKind::Int(*n),
            Some(Token::Double(x)) => ExprKind::Double(*x),
            Some(Token::Str(s)) => ExprKind::Str(s.clone()),
            Some(Token::Ident(s)) if s == "true" => ExprKind::Bool(true),
            Some(Token::Ident(s)) if s == "false" => ExprKind::Bool(false),
            Some(Token::Ident(s)) if s == "nil" => ExprKind::Nil,
            Some(Token::Ident(s)) if s == "#function" => ExprKind::Str(
                self.function_name
                    .clone()
                    .unwrap_or_else(|| "main".to_string()),
            ),
            Some(Token::Ident(s)) if !KEYWORDS.contains(&s.as_str()) => ExprKind::Ident(s.clone()),
            Some(Token::Punct(p)) if p == "." => {
                self.pos += 1;
                let name = if self.peek_word() == Some("init") {
                    self.pos += 1;
                    "init".to_string()
                } else {
                    self.name()?
                };
                let args = if self.is_punct("(") && self.on_same_line() {
                    Some(self.args()?)
                } else {
                    None
                };
                return Ok(Expr::new(line, ExprKind::ImplicitMember { name, args }));
            }
            Some(Token::Interp(pieces)) => {
                let pieces = pieces.clone();
                self.pos += 1;
                return self.interpolation(line, &pieces);
            }
            Some(Token::Punct(p)) if p == "{" => return self.closure_expr(line),
            Some(Token::Punct(p))
                if operator_function(p).is_some()
                    && matches!(self.peek_at(1), Some(Token::Punct(next)) if next == ")" || next == ",") =>
            {
                let Some(op) = operator_function(p) else {
                    return self.fail("expected an expression");
                };
                self.pos += 1;
                let operand = |index: &str| Expr::new(line, ExprKind::Ident(index.to_string()));
                let body = Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(operand("$0")),
                        rhs: Box::new(operand("$1")),
                    },
                );
                return Ok(Expr::new(
                    line,
                    ExprKind::Closure(Box::new(ClosureExpr::new(
                        None,
                        None,
                        vec![Stmt::new(line, StmtKind::Expr(body))],
                    ))),
                ));
            }
            Some(Token::Punct(p)) if p == "\\" => {
                self.pos += 1;
                return self.key_path(line);
            }
            Some(Token::Punct(p)) if p == "$" => {
                if let Some(Token::Int(n)) = self.peek_at(1) {
                    let name = format!("${n}");
                    self.pos += 2;
                    return Ok(Expr::new(line, ExprKind::Ident(name)));
                }
                return self.fail("expected an expression");
            }
            Some(Token::Punct(p)) if p == "[" => {
                self.pos += 1;
                self.enter()?;
                let literal = self.collection_literal(line);
                self.leave();
                let literal = literal?;
                self.expect_punct("]")?;
                return Ok(literal);
            }
            Some(Token::Punct(p))
                if p == "("
                    && matches!(self.peek_at(1), Some(Token::Punct(close)) if close == ")") =>
            {
                self.pos += 2;
                return Ok(Expr::new(line, ExprKind::Tuple(Vec::new(), Vec::new())));
            }
            Some(Token::Punct(p)) if p == "(" => {
                self.pos += 1;
                self.enter()?;
                let mut labels = Vec::new();
                let first_label = self.tuple_label();
                labels.push(first_label);
                let inner = self.expr();
                let mut rest = Vec::new();
                if inner.is_ok() {
                    while self.eat_punct(",") {
                        labels.push(self.tuple_label());
                        match self.expr() {
                            Ok(next) => rest.push(next),
                            Err(error) => {
                                self.leave();
                                return Err(error);
                            }
                        }
                    }
                }
                self.leave();
                let inner = inner?;
                self.expect_punct(")")?;
                if rest.is_empty() && labels[0].is_none() {
                    return Ok(inner);
                }
                if rest.is_empty() {
                    return self.fail("a tuple has at least two elements");
                }
                if rest.len() >= MAX_TUPLE {
                    return self.fail("a tuple has at most five elements");
                }
                let mut items = vec![inner];
                items.extend(rest);
                return Ok(Expr::new(line, ExprKind::Tuple(items, labels)));
            }
            _ => return self.fail("expected an expression"),
        };
        self.pos += 1;
        Ok(Expr::new(line, kind))
    }
}

impl Parser<'_> {
    fn key_path(&mut self, line: u32) -> PResult<Expr> {
        let root = match self.peek() {
            Some(Token::Ident(name)) if is_type_start(name) => {
                let root = TypeRef::from(name.as_str());
                self.pos += 1;
                Some(root)
            }
            _ => None,
        };
        let parameter = if root.is_some() { "$keypath" } else { "$0" };
        let mut body = Expr::new(line, ExprKind::Ident(parameter.to_string()));
        if !self.is_punct(".") {
            return self.fail("expected '.' in a key path");
        }
        while self.eat_punct(".") {
            let name = self.name()?;
            body = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(body),
                    name,
                },
            );
        }
        let params = root.map(|ty| vec![ClosureParam::new(parameter.to_string(), Some(ty))]);
        Ok(Expr::new(
            line,
            ExprKind::Closure(Box::new(ClosureExpr::new(
                params,
                None,
                vec![Stmt::new(line, StmtKind::Expr(body))],
            ))),
        ))
    }
}

fn is_type_start(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}
