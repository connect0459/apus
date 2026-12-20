use super::*;

impl Parser<'_> {
    pub(super) fn switch_kind(&mut self) -> PResult<StmtKind> {
        let subject = self.header_expr()?;
        self.expect_punct("{")?;
        let mut cases = Vec::new();
        let outer = self.depth;
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                self.depth = outer;
                return Ok(StmtKind::Switch { subject, cases });
            }
            self.depth += 1;
            self.check_depth(0)?;
            cases.push(self.switch_case()?);
        }
    }

    pub(super) fn at_value_pattern(&self) -> bool {
        match self.peek() {
            Some(Token::Int(_) | Token::Str(_)) => true,
            Some(Token::Punct(p)) => p == "-",
            Some(Token::Ident(s)) => {
                s == "true"
                    || s == "false"
                    || (!KEYWORDS.contains(&s.as_str())
                        && !matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "."))
            }
            _ => false,
        }
    }

    pub(super) fn at_enum_pattern(&self) -> bool {
        match self.peek() {
            Some(Token::Punct(p)) => p == ".",
            Some(Token::Ident(s)) => {
                !KEYWORDS.contains(&s.as_str())
                    && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ".")
            }
            _ => false,
        }
    }

    pub(super) fn tuple_pattern_binding(&mut self, binds: bool) -> PResult<Vec<TuplePart>> {
        self.expect_punct("(")?;
        let mut parts = Vec::new();
        while !self.is_punct(")") {
            if !parts.is_empty() {
                self.expect_punct(",")?;
            }
            let plain_name = binds
                && self.peek_name().is_some()
                && !matches!(self.peek(), Some(Token::Ident(w)) if matches!(w.as_str(), "true" | "false" | "nil"))
                && !matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "." || p == "(" || p == "..." || p == "..<");
            if self.is_keyword("_") {
                self.pos += 1;
                parts.push(TuplePart::Wild);
            } else if self.eat_keyword("let") || plain_name {
                parts.push(TuplePart::Bind(self.name()?));
            } else if self.is_punct("(") {
                self.enter()?;
                let nested = self.tuple_pattern_binding(binds);
                self.leave();
                parts.push(TuplePart::Tuple(nested?));
            } else if self.at_enum_pattern() {
                parts.push(TuplePart::Enum(self.pattern(binds.then_some(false))?));
            } else {
                parts.push(TuplePart::Value(self.range_expr()?));
            }
        }
        self.expect_punct(")")?;
        if !(2..=MAX_TUPLE).contains(&parts.len()) {
            return self.fail("a tuple pattern has two to five elements");
        }
        Ok(parts)
    }

    pub(super) fn switch_case(&mut self) -> PResult<SwitchCase> {
        let line = self.line();
        let mut guard = None;
        let label = if self.eat_keyword("default") {
            CaseLabel::Default
        } else if self.eat_keyword("case") {
            let label = self.case_label()?;
            if self.eat_keyword("where") {
                guard = Some(self.header_expr()?);
            }
            label
        } else {
            return self.fail("expected 'case' or 'default' in a switch body");
        };
        self.expect_punct(":")?;
        let mut body = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.is_punct("}") || self.is_keyword("case") || self.is_keyword("default") {
                return Ok(SwitchCase::new(line, label, body).with_guard(guard));
            }
            if self.peek().is_none() {
                return self.fail("unterminated switch, expected '}'");
            }
            self.push_statement(&mut body)?;
            self.end_of_statement()?;
        }
    }

    pub(super) fn pattern(&mut self, shared: Option<bool>) -> PResult<Pattern> {
        let type_name = if self.is_punct(".") {
            None
        } else {
            Some(self.name()?)
        };
        self.expect_punct(".")?;
        let case = self.name()?;
        let mut labels = Vec::new();
        let mut mutable = Vec::new();
        let mut nested = Vec::new();
        let bindings = if self.eat_punct("(") {
            let mut bindings = Vec::new();
            loop {
                labels.push(self.payload_label()?);
                if self.is_keyword("nil") {
                    self.pos += 1;
                    nested.push(Some(NestedPattern::Nil));
                    bindings.push(None);
                    mutable.push(false);
                } else if self.at_enum_pattern() {
                    self.enter()?;
                    let inner = self.pattern(shared);
                    self.leave();
                    nested.push(Some(NestedPattern::Case(Box::new(inner?))));
                    bindings.push(None);
                    mutable.push(false);
                } else {
                    let (name, is_mutable) = self.binding(shared)?;
                    nested.push(None);
                    bindings.push(name);
                    mutable.push(is_mutable);
                }
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_punct(")")?;
            Some(bindings)
        } else {
            None
        };
        Ok(Pattern::new(type_name, case, bindings)
            .with_labels(labels)
            .with_mutable(mutable)
            .with_nested(nested))
    }

    pub(super) fn binding(&mut self, shared: Option<bool>) -> PResult<(Option<String>, bool)> {
        if matches!(self.peek(), Some(Token::Ident(s)) if s == "_") {
            self.pos += 1;
            return Ok((None, false));
        }
        let mutable = match shared {
            Some(mutable) => mutable,
            None if self.eat_keyword("let") => false,
            None if self.eat_keyword("var") => true,
            None => return self.fail("expected 'let' or 'var'"),
        };
        Ok((Some(self.name()?), mutable))
    }

    pub(super) fn type_case_label(&mut self) -> PResult<Option<CaseLabel>> {
        if self.is_keyword("is") {
            let mut cases = Vec::new();
            loop {
                self.expect_keyword("is")?;
                cases.push(TypeCase::new(self.type_ref()?, None));
                if !self.eat_punct(",") {
                    break;
                }
            }
            return Ok(Some(CaseLabel::Types(cases)));
        }
        let binds = (self.is_keyword("let") || self.is_keyword("var"))
            && self.peek_at(1).is_some_and(is_name)
            && matches!(self.peek_at(2), Some(Token::Ident(w)) if w == "as");
        if !binds {
            return Ok(None);
        }
        let mutable = self.is_keyword("var");
        self.pos += 1;
        let name = self.name()?;
        self.expect_keyword("as")?;
        let ty = self.type_ref()?;
        Ok(Some(CaseLabel::Types(vec![TypeCase::new(
            ty,
            Some((name, mutable)),
        )])))
    }

    pub(super) fn case_label(&mut self) -> PResult<CaseLabel> {
        if let Some(label) = self.type_case_label()? {
            return Ok(label);
        }
        if self.is_keyword("nil") {
            self.pos += 1;
            return Ok(CaseLabel::Patterns(vec![Pattern::new(
                None,
                "none".to_string(),
                None,
            )]));
        }
        let shared_tuple = (self.is_keyword("let") || self.is_keyword("var"))
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "(");
        Ok(if self.is_punct("(") || shared_tuple {
            let mut alternatives = Vec::new();
            loop {
                let binds = self.eat_keyword("let") || self.eat_keyword("var");
                alternatives.push(self.tuple_pattern_binding(binds)?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            CaseLabel::Tuples(alternatives)
        } else if self.at_value_pattern() {
            let mut values = vec![self.range_expr()?];
            while self.eat_punct(",") {
                values.push(self.range_expr()?);
            }
            CaseLabel::Values(values)
        } else {
            let shared = if self.eat_keyword("let") {
                Some(false)
            } else if self.eat_keyword("var") {
                Some(true)
            } else {
                None
            };
            let first = match (shared, self.peek_name()) {
                (Some(mutable), Some(_)) if matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "?") =>
                {
                    let name = self.name()?;
                    self.expect_punct("?")?;
                    Pattern::new(None, "some".to_string(), Some(vec![Some(name)]))
                        .with_labels(vec![None])
                        .with_mutable(vec![mutable])
                }
                _ => self.pattern(shared)?,
            };
            let mut patterns = vec![first];
            while self.eat_punct(",") {
                let shared = if self.eat_keyword("let") {
                    Some(false)
                } else if self.eat_keyword("var") {
                    Some(true)
                } else {
                    None
                };
                patterns.push(self.pattern(shared)?);
            }
            CaseLabel::Patterns(patterns)
        })
    }
}
