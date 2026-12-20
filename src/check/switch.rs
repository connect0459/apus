use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn switch_stmt(
        &mut self,
        line: u32,
        subject: &Expr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let subject_value = self.value(subject)?;
        let subject_ty = subject_value.ty();
        if cases
            .iter()
            .any(|case| matches!(case.label(), CaseLabel::Types(_)))
        {
            return self.type_switch(line, subject_value, cases, out);
        }
        if matches!(subject_ty, Ty::Int | Ty::Bool | Ty::Str | Ty::Char) {
            return self.value_switch(line, subject_value, cases, out);
        }
        if self.sigs.tuple_elements(subject_ty).is_some() {
            return self.tuple_switch(line, subject_value, cases, out);
        }
        let sigs = self.sigs;
        let Some(sig) = sigs.enum_of(subject_ty) else {
            return Err(CheckError::at(
                line,
                format!(
                    "switch is supported only on enums, Int, Bool and String, not {}",
                    sigs.type_name(subject_ty)
                ),
            ));
        };
        if cases.is_empty() {
            return Err(CheckError::at(line, "a switch needs at least one case"));
        }
        let temporary = LocalId::new(self.locals.len());
        self.locals.push(subject_ty);
        out.push(TStmt::Let {
            local: temporary,
            init: subject_value,
        });

        let flag = cases
            .iter()
            .any(|case| case.guard().is_some())
            .then(|| self.temp(Ty::Bool));
        if let Some(flag) = flag {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let mut covered = vec![false; sig.cases().len()];
        let mut unguarded: Vec<&Pattern> = Vec::new();
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        for (position, case) in cases.iter().enumerate() {
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Values(_) | CaseLabel::Tuples(_) | CaseLabel::Types(_) => {
                    return Err(CheckError::at(
                        case.line(),
                        format!("a case of '{}' cannot be a value", sig.base_name()),
                    ));
                }
                CaseLabel::Patterns(patterns) => {
                    if case.guard().is_none() {
                        unguarded.extend(patterns.iter());
                    }
                    self.scopes.push(HashMap::new());
                    let mut scratch = covered.clone();
                    let target = if case.guard().is_some() {
                        &mut scratch
                    } else {
                        &mut covered
                    };
                    let outcome =
                        self.case_patterns(case, patterns, (&sig, temporary, subject_ty), target);
                    let checked = outcome.and_then(|tests| {
                        let guard = case.guard().map(|g| self.condition(g)).transpose()?;
                        self.block(case.body()).map(|body| (tests, guard, body))
                    });
                    self.scopes.pop();
                    let (tests, guard, body) = checked?;
                    if tests.is_empty() {
                        return Err(CheckError::at(case.line(), "a case needs a pattern"));
                    }
                    if let (Some(guard), Some(flag)) = (guard, flag) {
                        for pattern in patterns[..patterns.len() - 1]
                            .iter()
                            .filter(|p| !p.has_nested())
                        {
                            if let Some(index) = sig.case_index(pattern.case()) {
                                covered[index] = true;
                            }
                        }
                        let last = tests.len() - 1;
                        for (position, (test, mut prelude)) in tests.into_iter().enumerate() {
                            if position == last {
                                prelude.push(guarded(guard.clone(), flag, body.clone()));
                            } else {
                                prelude.extend(body.iter().cloned());
                            }
                            branches.push((test, prelude));
                        }
                    } else if tests.iter().all(|(_, prelude)| prelude.is_empty()) {
                        let mut combined: Option<TExpr> = None;
                        for (test, _) in tests {
                            combined = Some(match combined.take() {
                                None => test,
                                Some(previous) => TExpr::Binary {
                                    op: BinOp::Or,
                                    lhs: Box::new(previous),
                                    rhs: Box::new(test),
                                },
                            });
                        }
                        if let Some(condition) = combined {
                            branches.push((condition, body));
                        }
                    } else {
                        for (test, mut prelude) in tests {
                            prelude.extend(body.iter().cloned());
                            branches.push((test, prelude));
                        }
                    }
                }
            }
        }

        if default_body.is_none() {
            let nested = self.nested_cover(&sig, &unguarded);
            for (slot, now) in covered.iter_mut().zip(nested) {
                *slot |= now;
            }
        }
        let missing = covered.iter().position(|c| !c);
        if let (None, Some(missing)) = (&default_body, missing) {
            return Err(CheckError::at(
                line,
                format!(
                    "switch must be exhaustive: missing case '{}'",
                    sig.cases()[missing].name()
                ),
            ));
        }
        out.extend(match flag {
            Some(flag) => flag_branches(branches, default_body, flag),
            None => chain_branches(branches, default_body),
        });
        Ok(())
    }

    fn nested_cover(&self, sig: &EnumSig, patterns: &[&Pattern]) -> Vec<bool> {
        sig.cases()
            .iter()
            .map(|case| {
                let mine: Vec<&&Pattern> = patterns
                    .iter()
                    .filter(|p| p.case() == case.name())
                    .collect();
                if mine.is_empty() {
                    return false;
                }
                if mine.iter().any(|p| !p.has_nested()) {
                    return true;
                }
                let [payload] = case.payload() else {
                    return false;
                };
                let Some(inner_sig) = self.sigs.enum_of(*payload) else {
                    return false;
                };
                let nil = Pattern::new(None, "none".to_string(), None);
                let mut inner: Vec<&Pattern> = Vec::new();
                for pattern in mine {
                    match pattern.nested(0) {
                        Some(crate::ast::NestedPattern::Nil) => inner.push(&nil),
                        Some(crate::ast::NestedPattern::Case(deeper)) => inner.push(deeper),
                        None => return false,
                    }
                }
                self.nested_cover(&inner_sig, &inner).iter().all(|c| *c)
            })
            .collect()
    }

    pub(super) fn value_switch(
        &mut self,
        line: u32,
        subject: TExpr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ty = subject.ty();
        if cases.is_empty() {
            return Err(CheckError::at(line, "a switch needs at least one case"));
        }
        let temporary = self.temp(ty);
        out.push(TStmt::Let {
            local: temporary,
            init: subject,
        });
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        let mut bools = [false, false];
        for (position, case) in cases.iter().enumerate() {
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Patterns(_) | CaseLabel::Tuples(_) | CaseLabel::Types(_) => {
                    return Err(CheckError::at(
                        case.line(),
                        format!("an enum case cannot match a {}", self.name_of(ty)),
                    ));
                }
                CaseLabel::Values(values) => {
                    let mut condition: Option<TExpr> = None;
                    let guard = case.guard().map(|g| self.condition(g)).transpose()?;
                    for (index, value) in values.iter().enumerate() {
                        let last = index + 1 == values.len();
                        let mut scratch = [false, false];
                        let target = if last && guard.is_some() {
                            &mut scratch
                        } else {
                            &mut bools
                        };
                        let mut test =
                            self.value_test(case.line(), temporary, ty, value, target)?;
                        if let (true, Some(guard)) = (last, &guard) {
                            test = compare(BinOp::And, test, guard.clone());
                        }
                        condition = Some(match condition {
                            None => test,
                            Some(before) => TExpr::Binary {
                                op: BinOp::Or,
                                lhs: Box::new(before),
                                rhs: Box::new(test),
                            },
                        });
                    }
                    let Some(condition) = condition else {
                        return Err(CheckError::at(case.line(), "a case needs a pattern"));
                    };
                    branches.push((condition, self.block(case.body())?));
                }
            }
        }
        if default_body.is_none() {
            if ty == Ty::Bool {
                if !(bools[0] && bools[1]) {
                    let missing = if bools[0] { "true" } else { "false" };
                    return Err(CheckError::at(
                        line,
                        format!("switch must be exhaustive: missing case '{missing}'"),
                    ));
                }
            } else {
                return Err(CheckError::at(
                    line,
                    format!(
                        "switch must be exhaustive: a switch over {} needs a 'default' case",
                        self.name_of(ty)
                    ),
                ));
            }
        }
        out.extend(chain_branches(branches, default_body));
        Ok(())
    }

    pub(super) fn literal_pattern(
        &mut self,
        line: u32,
        expr: &Expr,
        expected: Ty,
    ) -> CResult<TExpr> {
        self.expected = Some(expected);
        let value = self.value(expr)?;
        let literal = match &value {
            TExpr::Int(_) | TExpr::Bool(_) | TExpr::Str(_) | TExpr::Char(_) => true,
            TExpr::Unary {
                op: UnaryOp::Neg,
                expr,
            } => matches!(**expr, TExpr::Int(_)),
            _ => false,
        };
        if literal {
            Ok(value)
        } else {
            Err(CheckError::at(line, "a case value must be a literal"))
        }
    }

    pub(super) fn tuple_switch(
        &mut self,
        line: u32,
        subject: TExpr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        if cases.is_empty() {
            return Err(CheckError::at(line, "a switch needs at least one case"));
        }
        let nodes = self.explode_tuple(subject, out);
        let flag = cases
            .iter()
            .any(|case| case.guard().is_some() && matches!(case.label(), CaseLabel::Tuples(_)))
            .then(|| self.temp(Ty::Bool));
        if let Some(flag) = flag {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        for (position, case) in cases.iter().enumerate() {
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Tuples(alternatives) => {
                    self.scopes.push(HashMap::new());
                    let checked = self.tuple_case(case, alternatives, &nodes, flag);
                    self.scopes.pop();
                    branches.extend(checked?);
                }
                _ => {
                    return Err(CheckError::at(
                        case.line(),
                        "a case of a tuple needs a tuple pattern such as '(1, _)' or '(let a, b)'",
                    ));
                }
            }
        }
        if default_body.is_none() {
            let unguarded = cases.last().is_some_and(|case| case.guard().is_none());
            match branches.pop() {
                Some((TExpr::Bool(true), body)) if unguarded => default_body = Some(body),
                _ => {
                    return Err(CheckError::at(
                        line,
                        "a switch on a tuple needs a 'default' or a last case that matches every tuple",
                    ));
                }
            }
        }
        out.extend(match flag {
            Some(flag) => flag_branches(branches, default_body, flag),
            None => chain_branches(branches, default_body),
        });
        Ok(())
    }

    pub(super) fn explode_tuple(&mut self, subject: TExpr, out: &mut Vec<TStmt>) -> Vec<PartNode> {
        let ty = subject.ty();
        let held = self.temp(ty);
        out.push(TStmt::Let {
            local: held,
            init: subject,
        });
        self.explode_local(held, ty, out)
    }

    pub(super) fn explode_local(
        &mut self,
        held: LocalId,
        ty: Ty,
        out: &mut Vec<TStmt>,
    ) -> Vec<PartNode> {
        let elements = self.sigs.tuple_elements(ty).unwrap_or_default();
        let mut nodes = Vec::with_capacity(elements.len());
        for (index, element) in elements.iter().enumerate() {
            let local = self.temp(*element);
            out.push(TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(held, ty)),
                    index,
                    ty: *element,
                },
            });
            let children = if self.sigs.tuple_elements(*element).is_some() {
                self.explode_local(local, *element, out)
            } else {
                Vec::new()
            };
            nodes.push(PartNode {
                local,
                ty: *element,
                children,
            });
        }
        nodes
    }

    pub(super) fn tuple_case(
        &mut self,
        case: &SwitchCase,
        alternatives: &[Vec<TuplePart>],
        nodes: &[PartNode],
        flag: Option<LocalId>,
    ) -> CResult<Vec<(TExpr, Vec<TStmt>)>> {
        let line = case.line();
        let mut names: Option<Vec<String>> = None;
        let mut checked: Vec<(TExpr, Vec<TStmt>)> = Vec::with_capacity(alternatives.len());
        for alternative in alternatives {
            let mut bound = Vec::new();
            part_names(alternative, &mut bound);
            bound.sort();
            if let Some(twice) = bound.windows(2).find(|pair| pair[0] == pair[1]) {
                return Err(CheckError::at(
                    line,
                    format!("'{}' is already declared in this scope", twice[0]),
                ));
            }
            match &names {
                None => names = Some(bound),
                Some(expected) if *expected != bound => {
                    return Err(CheckError::at(
                        line,
                        "the patterns of a case must bind the same names",
                    ));
                }
                Some(_) => {}
            }
            let mut tests = Vec::new();
            let mut prelude = Vec::new();
            self.match_parts(line, alternative, nodes, (&mut tests, &mut prelude))?;
            let test = tests
                .into_iter()
                .reduce(|before, test| compare(BinOp::And, before, test))
                .unwrap_or(TExpr::Bool(true));
            checked.push((test, prelude));
        }
        let binds = checked.iter().any(|(_, prelude)| !prelude.is_empty());
        let guard = match case.guard() {
            Some(guard) => Some(self.condition(guard)?),
            None => None,
        };
        let body = self.block(case.body())?;
        let last = checked.len() - 1;
        if !binds {
            let tail = checked.pop().map_or(TExpr::Bool(true), |(test, _)| test);
            let head = checked
                .into_iter()
                .map(|(test, _)| test)
                .reduce(|before, test| compare(BinOp::Or, before, test));
            let mut inner = body;
            let tail = match (guard, flag, last) {
                (Some(guard), Some(flag), 0) => {
                    inner = vec![guarded(guard, flag, inner)];
                    tail
                }
                (Some(guard), _, _) => compare(BinOp::And, tail, guard),
                (None, _, _) => tail,
            };
            let condition = match head {
                Some(head) => compare(BinOp::Or, head, tail),
                None => tail,
            };
            return Ok(vec![(condition, inner)]);
        }
        let mut branches = Vec::with_capacity(checked.len());
        for (position, (test, mut prelude)) in checked.into_iter().enumerate() {
            match (position == last, &guard, flag) {
                (true, Some(guard), Some(flag)) => {
                    prelude.push(guarded(guard.clone(), flag, body.clone()));
                }
                (true, Some(_), None) => {
                    return Err(CheckError::at(line, "internal error: a guard needs a flag"));
                }
                _ => prelude.extend(body.iter().cloned()),
            }
            branches.push((test, prelude));
        }
        Ok(branches)
    }

    pub(super) fn tuple_bindings(
        &mut self,
        line: u32,
        alternatives: &[Vec<TuplePart>],
        nodes: &[PartNode],
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let mut combined: Option<TExpr> = None;
        let mut body = Vec::new();
        for alternative in alternatives {
            let mut tests = Vec::new();
            self.match_parts(line, alternative, nodes, (&mut tests, &mut body))?;
            if alternatives.len() > 1 && !body.is_empty() {
                return Err(CheckError::at(
                    line,
                    "a condition with several tuple patterns cannot bind names",
                ));
            }
            let test = tests
                .into_iter()
                .reduce(|before, test| compare(BinOp::And, before, test))
                .unwrap_or(TExpr::Bool(true));
            combined = Some(match combined {
                None => test,
                Some(before) => compare(BinOp::Or, before, test),
            });
        }
        Ok((combined.unwrap_or(TExpr::Bool(true)), body))
    }

    pub(super) fn match_parts(
        &mut self,
        line: u32,
        parts: &[TuplePart],
        nodes: &[PartNode],
        found: (&mut Vec<TExpr>, &mut Vec<TStmt>),
    ) -> CResult<()> {
        let (tests, body) = found;
        if parts.len() != nodes.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "this pattern has {} element(s), but the tuple has {}",
                    parts.len(),
                    nodes.len()
                ),
            ));
        }
        for (part, node) in parts.iter().zip(nodes) {
            match part {
                TuplePart::Wild => {}
                TuplePart::Bind(name) => {
                    let shared = self
                        .scopes
                        .last()
                        .and_then(|scope| scope.get(name))
                        .copied();
                    let local = match shared {
                        Some(existing) if existing.ty == node.ty => existing.local,
                        Some(existing) => {
                            return Err(CheckError::at(
                                line,
                                format!(
                                    "'{name}' is bound with the types {} and {} by the patterns of one case",
                                    self.name_of(existing.ty),
                                    self.name_of(node.ty)
                                ),
                            ));
                        }
                        None => self.declare(line, name, node.ty, false)?,
                    };
                    body.push(TStmt::Let {
                        local,
                        init: TExpr::Local(node.local, node.ty),
                    });
                }
                TuplePart::Value(expr) => {
                    let mut bools = [false, false];
                    tests.push(self.value_test(line, node.local, node.ty, expr, &mut bools)?);
                }
                TuplePart::Tuple(inner) => {
                    if node.children.is_empty() {
                        return Err(CheckError::at(
                            line,
                            format!("a tuple pattern cannot match a {}", self.name_of(node.ty)),
                        ));
                    }
                    self.match_parts(line, inner, &node.children, (tests, body))?;
                }
                TuplePart::Enum(pattern) => {
                    let Some(sig) = self.sigs.enum_of(node.ty) else {
                        return Err(CheckError::at(
                            line,
                            format!("an enum pattern cannot match a {}", self.name_of(node.ty)),
                        ));
                    };
                    let probe = SwitchCase::new(line, CaseLabel::Patterns(Vec::new()), Vec::new());
                    let mut covered = vec![false; sig.cases().len()];
                    let mut checked = self.case_patterns(
                        &probe,
                        std::slice::from_ref(pattern),
                        (&sig, node.local, node.ty),
                        &mut covered,
                    )?;
                    let (test, prelude) = checked.remove(0);
                    tests.push(test);
                    body.extend(prelude);
                }
            }
        }
        Ok(())
    }

    pub(super) fn type_condition(
        &mut self,
        line: u32,
        alternatives: &[TypeCase],
        subject: TExpr,
        out: &mut Vec<TStmt>,
    ) -> CResult<(TExpr, Vec<TStmt>)> {
        let ty = subject.ty();
        let name = self.fresh_name("$subject");
        let held = self.declare(line, &name, ty, false)?;
        out.push(TStmt::Let {
            local: held,
            init: subject,
        });
        let base = Expr::new(line, ExprKind::Ident(name));
        if let [only] = alternatives
            && let Some((bound, mutable)) = only.binding()
        {
            let cast = self.cast(line, &base, only.ty(), false, true)?;
            let optional = cast.ty();
            let payload = self.sigs.unwrapped(optional).ok_or_else(|| {
                CheckError::at(line, "internal error: a cast does not give an optional")
            })?;
            let found = self.temp(optional);
            out.push(TStmt::Let {
                local: found,
                init: cast,
            });
            let test = compare(
                BinOp::Ne,
                TExpr::Field {
                    base: Box::new(TExpr::Local(found, optional)),
                    index: 0,
                    ty: Ty::Int,
                },
                TExpr::Int(NONE_CASE as i64),
            );
            let local = self.declare(line, bound, payload, mutable)?;
            let binds = vec![TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(found, optional)),
                    index: 1,
                    ty: payload,
                },
            }];
            return Ok((test, binds));
        }
        let mut combined: Option<TExpr> = None;
        for alternative in alternatives {
            if alternative.binding().is_some() {
                return Err(CheckError::at(
                    line,
                    "a pattern that binds a name must be the only pattern",
                ));
            }
            let test = self.cast(line, &base, alternative.ty(), false, false)?;
            combined = Some(match combined {
                None => test,
                Some(before) => compare(BinOp::Or, before, test),
            });
        }
        Ok((combined.unwrap_or(TExpr::Bool(false)), Vec::new()))
    }

    pub(super) fn type_switch(
        &mut self,
        line: u32,
        subject: TExpr,
        cases: &[SwitchCase],
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ty = subject.ty();
        let temporary = self.temp(ty);
        out.push(TStmt::Let {
            local: temporary,
            init: subject,
        });
        let flag = cases
            .iter()
            .any(|case| case.guard().is_some())
            .then(|| self.temp(Ty::Bool));
        if let Some(flag) = flag {
            out.push(TStmt::Let {
                local: flag,
                init: TExpr::Bool(false),
            });
        }
        let mut default_body: Option<Vec<TStmt>> = None;
        let mut branches: Vec<(TExpr, Vec<TStmt>)> = Vec::new();
        let mut last_total = false;
        for (position, case) in cases.iter().enumerate() {
            last_total = false;
            match case.label() {
                CaseLabel::Default => {
                    if position + 1 != cases.len() {
                        return Err(CheckError::at(
                            case.line(),
                            "'default' must be the last case of a switch",
                        ));
                    }
                    default_body = Some(self.block(case.body())?);
                }
                CaseLabel::Types(alternatives) => {
                    self.scopes.push(HashMap::new());
                    let checked = self
                        .type_condition(case.line(), alternatives, TExpr::Local(temporary, ty), out)
                        .and_then(|(test, binds)| {
                            let guard = case.guard().map(|g| self.condition(g)).transpose()?;
                            let body = self.block(case.body())?;
                            Ok((test, binds, guard, body))
                        });
                    self.scopes.pop();
                    let (test, mut binds, guard, body) = checked?;
                    last_total = guard.is_none()
                        && alternatives.iter().any(|alternative| {
                            self.sigs
                                .resolve_type(alternative.ty(), &self.scope, case.line())
                                .is_ok_and(|wanted| self.sigs.is_subclass(ty, wanted))
                        });
                    match (guard, flag) {
                        (Some(guard), Some(flag)) => binds.push(guarded(guard, flag, body)),
                        _ => binds.extend(body),
                    }
                    branches.push((test, binds));
                }
                CaseLabel::Patterns(_) | CaseLabel::Values(_) | CaseLabel::Tuples(_) => {
                    return Err(CheckError::at(
                        case.line(),
                        "a switch that tests types cannot also have value or enum cases",
                    ));
                }
            }
        }
        if default_body.is_none() {
            match branches.pop() {
                Some((_, body)) if last_total => default_body = Some(body),
                _ => {
                    return Err(CheckError::at(
                        line,
                        "a switch over types needs a default case, or a last case that matches every value",
                    ));
                }
            }
        }
        out.extend(match flag {
            Some(flag) => flag_branches(branches, default_body, flag),
            None => chain_branches(branches, default_body),
        });
        Ok(())
    }
}

fn part_names(parts: &[TuplePart], found: &mut Vec<String>) {
    for part in parts {
        match part {
            TuplePart::Bind(name) => found.push(name.clone()),
            TuplePart::Tuple(inner) => part_names(inner, found),
            TuplePart::Enum(pattern) => {
                found.extend(pattern.bound_names().into_iter().map(str::to_string));
            }
            TuplePart::Wild | TuplePart::Value(_) => {}
        }
    }
}
