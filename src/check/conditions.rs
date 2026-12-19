use super::*;
use crate::ast::NestedPattern;

impl<'a> FnCx<'a> {
    pub(super) fn case_condition(
        &mut self,
        line: u32,
        label: &CaseLabel,
        subject: TExpr,
        out: &mut Vec<TStmt>,
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let ty = subject.ty();
        match label {
            CaseLabel::Types(alternatives) => self.type_condition(line, alternatives, subject, out),
            CaseLabel::Patterns(patterns) => {
                let Some(sig) = self.sigs.enum_of(ty) else {
                    return Err(CheckError::at(
                        line,
                        format!("an enum pattern cannot match a {}", self.name_of(ty)),
                    ));
                };
                let held = self.temp(ty);
                out.push(TStmt::Let {
                    local: held,
                    init: subject,
                });
                let mut covered = vec![false; sig.cases().len()];
                let probe = SwitchCase::new(line, label.clone(), Vec::new());
                let tests = self.case_patterns(&probe, patterns, (&sig, held, ty), &mut covered)?;
                if tests.is_empty() {
                    return Err(CheckError::at(line, "a case needs a pattern"));
                }
                if tests.iter().all(|(_, prelude)| prelude.is_empty()) {
                    let mut combined: Option<TExpr> = None;
                    for (test, _) in tests {
                        combined = Some(match combined {
                            None => test,
                            Some(before) => compare(BinOp::Or, before, test),
                        });
                    }
                    return Ok((combined.unwrap_or(TExpr::Bool(false)), Vec::new()));
                }
                let mut tests = tests;
                if tests.len() != 1 {
                    return Err(CheckError::at(
                        line,
                        "a pattern that binds names must be the only pattern",
                    ));
                }
                let (test, prelude) = tests.remove(0);
                Ok((test, prelude))
            }
            CaseLabel::Tuples(alternatives) => {
                if self.sigs.tuple_elements(ty).is_none() {
                    return Err(CheckError::at(
                        line,
                        format!("a tuple pattern cannot match a {}", self.name_of(ty)),
                    ));
                }
                let nodes = self.explode_tuple(subject, out);
                self.tuple_bindings(line, alternatives, &nodes)
            }
            CaseLabel::Values(values) => {
                if !matches!(ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char) {
                    return Err(CheckError::at(
                        line,
                        format!("a value pattern cannot match a {}", self.name_of(ty)),
                    ));
                }
                let held = self.temp(ty);
                out.push(TStmt::Let {
                    local: held,
                    init: subject,
                });
                let mut bools = [false, false];
                let mut combined: Option<TExpr> = None;
                for value in values {
                    let test = self.value_test(line, held, ty, value, &mut bools)?;
                    combined = Some(match combined {
                        None => test,
                        Some(before) => compare(BinOp::Or, before, test),
                    });
                }
                Ok((combined.unwrap_or(TExpr::Bool(false)), Vec::new()))
            }
            CaseLabel::Default => Err(CheckError::at(line, "'default' is not a pattern here")),
        }
    }

    pub(super) fn conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        inner: &mut dyn FnMut(&mut Self) -> CResult<Vec<TStmt>>,
    ) -> CResult<Vec<TStmt>> {
        let Some((first, rest)) = conditions.split_first() else {
            return inner(self);
        };
        match first {
            Condition::Expr(expr) => {
                let test = self.condition(expr)?;
                let then_body = self.conditions(line, rest, inner)?;
                Ok(vec![TStmt::If {
                    cond: test,
                    then_body,
                    else_body: Vec::new(),
                }])
            }
            Condition::Let {
                name,
                mutable,
                value,
            } => {
                let value = self.value(value)?;
                let optional = value.ty();
                let payload = self.sigs.unwrapped(optional).ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!(
                            "'let' in a condition needs an optional, but found {}",
                            self.name_of(optional)
                        ),
                    )
                })?;
                let held = self.temp(optional);
                self.scopes.push(HashMap::new());
                let body = self
                    .declare(line, name, payload, *mutable)
                    .and_then(|local| {
                        let mut body = vec![TStmt::Let {
                            local,
                            init: TExpr::Field {
                                base: Box::new(TExpr::Local(held, optional)),
                                index: 1,
                                ty: payload,
                            },
                        }];
                        body.extend(self.conditions(line, rest, inner)?);
                        Ok(body)
                    });
                self.scopes.pop();
                let body = body?;
                Ok(vec![TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: vec![
                        TStmt::Let {
                            local: held,
                            init: value,
                        },
                        TStmt::If {
                            cond: compare(
                                BinOp::Ne,
                                TExpr::Field {
                                    base: Box::new(TExpr::Local(held, optional)),
                                    index: 0,
                                    ty: Ty::Int,
                                },
                                TExpr::Int(NONE_CASE as i64),
                            ),
                            then_body: body,
                            else_body: Vec::new(),
                        },
                    ],
                    else_body: Vec::new(),
                }])
            }
            Condition::Case { label, subject } => {
                let subject = self.value(subject)?;
                let mut prefix = Vec::new();
                self.scopes.push(HashMap::new());
                let body = self
                    .case_condition(line, label, subject, &mut prefix)
                    .and_then(|(test, binds)| {
                        let mut body = binds;
                        body.extend(self.conditions(line, rest, inner)?);
                        Ok((test, body))
                    });
                self.scopes.pop();
                let (test, body) = body?;
                prefix.push(TStmt::If {
                    cond: test,
                    then_body: body,
                    else_body: Vec::new(),
                });
                Ok(vec![TStmt::If {
                    cond: TExpr::Bool(true),
                    then_body: prefix,
                    else_body: Vec::new(),
                }])
            }
        }
    }

    pub(super) fn if_conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        then_body: &[Stmt],
        else_body: Option<&[Stmt]>,
    ) -> CResult<Vec<TStmt>> {
        let matched = else_body.map(|_| self.temp(Ty::Bool));
        let mut out = Vec::new();
        if let Some(flag) = matched {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let chain = self.conditions(line, conditions, &mut |cx| {
            let mut body = Vec::new();
            if let Some(flag) = matched {
                body.push(TStmt::Assign {
                    local: flag,
                    value: TExpr::Bool(true),
                });
            }
            body.extend(cx.block(then_body)?);
            Ok(body)
        })?;
        out.extend(chain);
        if let (Some(flag), Some(stmts)) = (matched, else_body) {
            let otherwise = self.block(stmts)?;
            out.push(TStmt::If {
                cond: TExpr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(local(flag, Ty::Bool)),
                },
                then_body: otherwise,
                else_body: Vec::new(),
            });
        }
        Ok(out)
    }

    pub(super) fn while_conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let matched = self.temp(Ty::Bool);
        let mut stmts = vec![TStmt::Let {
            local: matched,
            init: TExpr::Bool(false),
        }];
        let label = self.pending_label.take();
        self.targets.push(Target {
            label,
            kind: TargetKind::Loop,
            frames: self.defers.len(),
        });
        let chain = self.conditions(line, conditions, &mut |cx| {
            let mut inner = vec![TStmt::Assign {
                local: matched,
                value: TExpr::Bool(true),
            }];
            inner.extend(cx.block(body)?);
            Ok(inner)
        });
        self.targets.pop();
        stmts.extend(chain?);
        stmts.push(TStmt::If {
            cond: TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(local(matched, Ty::Bool)),
            },
            then_body: vec![TStmt::Break(0)],
            else_body: Vec::new(),
        });
        Ok(TStmt::While {
            cond: TExpr::Bool(true),
            body: stmts,
        })
    }

    pub(super) fn guard_conditions(
        &mut self,
        line: u32,
        conditions: &[Condition],
        else_body: &[Stmt],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        self.require_exit(line, else_body)?;
        for condition in conditions {
            match condition {
                Condition::Expr(expr) => {
                    let test = self.condition(expr)?;
                    let leave = self.block(else_body)?;
                    out.push(TStmt::If {
                        cond: TExpr::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(test),
                        },
                        then_body: leave,
                        else_body: Vec::new(),
                    });
                }
                Condition::Let {
                    name,
                    mutable,
                    value,
                } => self.guard_let(line, name, *mutable, value, else_body, out)?,
                Condition::Case { label, subject } => {
                    let subject = self.value(subject)?;
                    let leave = self.block(else_body)?;
                    let (test, binds) = self.case_condition(line, label, subject, out)?;
                    out.push(TStmt::If {
                        cond: TExpr::Unary {
                            op: UnaryOp::Not,
                            expr: Box::new(test),
                        },
                        then_body: leave,
                        else_body: Vec::new(),
                    });
                    out.extend(binds);
                }
            }
        }
        Ok(())
    }

    pub(super) fn value_test(
        &mut self,
        line: u32,
        local: LocalId,
        ty: Ty,
        pattern: &Expr,
        bools: &mut [bool; 2],
    ) -> CResult<TExpr> {
        let subject = TExpr::Local(local, ty);
        if let ExprKind::Range { lo, hi, inclusive } = pattern.kind() {
            if !matches!(ty, Ty::Int | Ty::Char) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "a range pattern needs an Int or a Character, not {}",
                        self.name_of(ty)
                    ),
                ));
            }
            let lo = self.literal_pattern(line, lo, ty)?;
            let hi = self.literal_pattern(line, hi, ty)?;
            self.expect(line, ty, lo.ty())?;
            self.expect(line, ty, hi.ty())?;
            let upper = if *inclusive { BinOp::Le } else { BinOp::Lt };
            return Ok(TExpr::Binary {
                op: BinOp::And,
                lhs: Box::new(TExpr::Binary {
                    op: BinOp::Ge,
                    lhs: Box::new(subject.clone()),
                    rhs: Box::new(lo),
                }),
                rhs: Box::new(TExpr::Binary {
                    op: upper,
                    lhs: Box::new(subject),
                    rhs: Box::new(hi),
                }),
            });
        }
        let value = self.literal_pattern(line, pattern, ty)?;
        self.expect(line, ty, value.ty())?;
        if let TExpr::Bool(b) = value {
            bools[usize::from(b)] = true;
        }
        Ok(TExpr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(subject),
            rhs: Box::new(value),
        })
    }

    pub(super) fn case_patterns(
        &mut self,
        case: &SwitchCase,
        patterns: &[Pattern],
        subject: (&EnumSig, LocalId, Ty),
        covered: &mut [bool],
    ) -> CResult<Vec<(TExpr, Vec<TStmt>)>> {
        let (sig, temporary, subject_ty) = subject;
        let mut tests: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        let mut first_names: Option<Vec<String>> = None;
        for pattern in patterns {
            let mut prelude = Vec::new();
            let base = TExpr::Local(temporary, subject_ty);
            let (index, test) = self.pattern_test(case.line(), sig, base, pattern, &mut prelude)?;
            if !pattern.has_nested() {
                covered[index] = true;
            }
            let mut names: Vec<String> = pattern
                .bound_names()
                .into_iter()
                .map(str::to_string)
                .collect();
            names.sort();
            match &first_names {
                None => first_names = Some(names),
                Some(expected) if *expected != names => {
                    return Err(CheckError::at(
                        case.line(),
                        "the patterns of a case must bind the same names",
                    ));
                }
                Some(_) => {}
            }
            tests.push((test, prelude));
        }
        Ok(tests)
    }

    fn pattern_test(
        &mut self,
        line: u32,
        sig: &EnumSig,
        base: TExpr,
        pattern: &Pattern,
        prelude: &mut Vec<TStmt>,
    ) -> CResult<(usize, TExpr)> {
        if pattern.type_name().is_some_and(|n| n != sig.base_name()) {
            return Err(CheckError::at(
                line,
                format!("expected a case of '{}'", sig.base_name()),
            ));
        }
        let index = sig.case_index(pattern.case()).ok_or_else(|| {
            CheckError::at(
                line,
                format!("'{}' has no case '{}'", sig.name(), pattern.case()),
            )
        })?;
        let extra = if pattern.bindings().is_some() {
            self.bind_payload(line, sig, index, &base, pattern, prelude)?
        } else {
            None
        };
        let subject_ty = base.ty();
        let tag = if sig.has_payload() {
            TExpr::Field {
                base: Box::new(base),
                index: 0,
                ty: Ty::Int,
            }
        } else {
            base
        };
        let test = compare(BinOp::Eq, tag, self.case_tag(sig, subject_ty, index));
        let test = match extra {
            Some(extra) => compare(BinOp::And, test, extra),
            None => test,
        };
        Ok((index, test))
    }

    fn nested_test(
        &mut self,
        line: u32,
        place: TExpr,
        nested: &NestedPattern,
        prelude: &mut Vec<TStmt>,
    ) -> CResult<TExpr> {
        let ty = place.ty();
        let Some(sig) = self.sigs.enum_of(ty) else {
            return Err(CheckError::at(
                line,
                format!("an enum pattern cannot match a {}", self.name_of(ty)),
            ));
        };
        match nested {
            NestedPattern::Nil => {
                if self.sigs.unwrapped(ty).is_none() {
                    return Err(CheckError::at(
                        line,
                        format!("'nil' cannot match a {}", self.name_of(ty)),
                    ));
                }
                let probe = Pattern::new(None, "none".to_string(), None);
                Ok(self.pattern_test(line, &sig, place, &probe, prelude)?.1)
            }
            NestedPattern::Case(inner) => {
                Ok(self.pattern_test(line, &sig, place, inner, prelude)?.1)
            }
        }
    }

    pub(super) fn case_tag(&self, sig: &EnumSig, ty: Ty, index: usize) -> TExpr {
        if sig.has_payload() {
            TExpr::Int(index as i64)
        } else {
            TExpr::EnumCase { ty, index }
        }
    }

    pub(super) fn bind_payload(
        &mut self,
        line: u32,
        sig: &EnumSig,
        index: usize,
        base: &TExpr,
        pattern: &Pattern,
        prelude: &mut Vec<TStmt>,
    ) -> CResult<Option<TExpr>> {
        let bindings = pattern.bindings().unwrap_or_default();
        let given = pattern.labels();
        let mutable = |position: usize| pattern.is_mutable(position);
        let case = &sig.cases()[index];
        for (position, label) in given.iter().enumerate() {
            let declared = case.labels().get(position).and_then(|l| l.as_deref());
            if label.is_some() && label.as_deref() != declared {
                return Err(CheckError::at(
                    line,
                    format!(
                        "the label {:?} of the pattern does not match the label {:?} of '{}.{}'",
                        label,
                        declared,
                        sig.name(),
                        case.name()
                    ),
                ));
            }
        }
        if bindings.len() != case.payload().len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}.{}' carries {} value(s), but the pattern binds {}",
                    sig.name(),
                    case.name(),
                    case.payload().len(),
                    bindings.len()
                ),
            ));
        }
        let mut bound_here: Vec<&str> = Vec::new();
        let mut condition: Option<TExpr> = None;
        for (position, (binding, ty)) in bindings.iter().zip(case.payload()).enumerate() {
            if let Some(nested) = pattern.nested(position) {
                let place = TExpr::Field {
                    base: Box::new(base.clone()),
                    index: case.slots()[position],
                    ty: *ty,
                };
                let test = self.nested_test(line, place, nested, prelude)?;
                condition = Some(match condition {
                    Some(before) => compare(BinOp::And, before, test),
                    None => test,
                });
                continue;
            }
            let Some(name) = binding else { continue };
            if bound_here.contains(&name.as_str()) {
                return Err(CheckError::at(
                    line,
                    format!("'{name}' is already declared in this scope"),
                ));
            }
            bound_here.push(name);
            let shared = self
                .scopes
                .last()
                .and_then(|scope| scope.get(name))
                .copied();
            let local = match shared {
                Some(existing) if existing.ty == *ty => existing.local,
                Some(existing) => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "'{name}' is bound with the types {} and {} by the patterns of one case",
                            self.name_of(existing.ty),
                            self.name_of(*ty)
                        ),
                    ));
                }
                None => self.declare(line, name, *ty, mutable(position))?,
            };
            prelude.push(TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(base.clone()),
                    index: case.slots()[position],
                    ty: *ty,
                },
            });
        }
        Ok(condition)
    }
}
