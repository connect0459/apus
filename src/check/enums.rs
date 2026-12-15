use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn enum_target<'e>(&self, base: &'e Expr) -> Option<EnumTarget<'e>> {
        match base.kind() {
            ExprKind::Ident(name) if self.lookup(name, base.line()).is_err() => {
                let name = match self.alias_callee(name, None) {
                    Some(target) if target.args().is_empty() => target.name().to_string(),
                    _ => self.qualified_type(name).unwrap_or_else(|| name.clone()),
                };
                self.sigs.enum_def(&name).map(|def| EnumTarget {
                    def,
                    explicit: None,
                    name,
                })
            }
            ExprKind::GenericName { name, type_args } => {
                let name = self.qualified_type(name).unwrap_or_else(|| name.clone());
                self.sigs.enum_def(&name).map(|def| EnumTarget {
                    def,
                    explicit: Some(type_args.as_slice()),
                    name,
                })
            }
            ExprKind::Member { base: outer, name } => {
                let qualified = self.nested_type_of(outer, name)?;
                self.sigs.enum_def(&qualified).map(|def| EnumTarget {
                    def,
                    explicit: None,
                    name: qualified,
                })
            }
            _ => None,
        }
    }

    pub(super) fn explicit_args(
        &self,
        line: u32,
        name: &str,
        expected: usize,
        given: &[TypeRef],
    ) -> CResult<Vec<Ty>> {
        if given.len() != expected {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' expects {expected} type argument(s), but {} were given",
                    given.len()
                ),
            ));
        }
        given
            .iter()
            .map(|tr| self.sigs.resolve_type(tr, &self.scope, line))
            .collect()
    }

    pub(super) fn infer(
        &self,
        line: u32,
        owner: &str,
        generics: &[String],
        patterns: &[Ty],
        values: &[TExpr],
        context: Option<(Ty, Ty)>,
    ) -> CResult<Vec<Ty>> {
        let bound = vec![None; generics.len()];
        self.infer_from(bound, line, owner, generics, patterns, values, context)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn infer_from(
        &self,
        bound: Vec<Option<Ty>>,
        line: u32,
        owner: &str,
        generics: &[String],
        patterns: &[Ty],
        values: &[TExpr],
        context: Option<(Ty, Ty)>,
    ) -> CResult<Vec<Ty>> {
        let first = self.infer_with(
            bound.clone(),
            line,
            owner,
            generics,
            patterns,
            values,
            context,
        );
        match (first, context) {
            (Err(error), Some(_)) => self
                .infer_with(bound, line, owner, generics, patterns, values, None)
                .map_err(|_| error),
            (result, _) => result,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_with(
        &self,
        mut bound: Vec<Option<Ty>>,
        line: u32,
        owner: &str,
        generics: &[String],
        patterns: &[Ty],
        values: &[TExpr],
        context: Option<(Ty, Ty)>,
    ) -> CResult<Vec<Ty>> {
        let mut pending: Vec<(usize, Ty)> = Vec::new();
        for (index, slot) in bound.iter_mut().enumerate() {
            if let Some(ty) = *slot
                && !matches!(ty, Ty::Param(_))
                && self.sigs.has_param(ty)
            {
                pending.push((index, ty));
                *slot = None;
            }
        }
        if let Some((result, expected)) = context {
            let mut attempt = bound.clone();
            if self.sigs.unify(result, expected, &mut attempt) {
                bound = attempt;
            }
        }
        let callee_scope = scope_of(generics);
        for (pattern, value) in patterns.iter().zip(values) {
            if !self.sigs.has_param(*pattern) {
                continue;
            }
            let mut candidate = *pattern;
            let mut unified = false;
            loop {
                let mut attempt = bound.clone();
                if self.sigs.unify(candidate, value.ty(), &mut attempt) {
                    bound = attempt;
                    unified = true;
                    break;
                }
                match self.sigs.unwrapped(candidate) {
                    Some(inner) => candidate = inner,
                    None => break,
                }
            }
            let literal_character = matches!(value, TExpr::Str(text) if text.chars().count() == 1)
                && match pattern {
                    Ty::Param(index) => bound.get(*index).copied().flatten() == Some(Ty::Char),
                    other => *other == Ty::Char,
                };
            if !unified && literal_character {
                continue;
            }
            if !unified {
                let wanted = match pattern {
                    Ty::Param(index) => bound.get(*index).copied().flatten().unwrap_or(*pattern),
                    other => *other,
                };
                let shown = if wanted == *pattern {
                    self.sigs.display(wanted, &callee_scope)
                } else {
                    self.name_of(wanted)
                };
                return Err(CheckError::at(
                    line,
                    format!("expected {shown}, but found {}", self.name_of(value.ty())),
                ));
            }
        }
        for _ in 0..pending.len() {
            let args: Vec<Ty> = bound
                .iter()
                .enumerate()
                .map(|(index, ty)| ty.unwrap_or(Ty::Param(index)))
                .collect();
            for (index, ty) in &pending {
                if bound[*index].is_none() {
                    let resolved = self.sigs.subst(*ty, &args, &[], line)?;
                    if !self.sigs.has_param(resolved) {
                        bound[*index] = Some(resolved);
                    }
                }
            }
        }
        if let Some(sig) = self.sigs.func(owner) {
            for _ in 0..sig.rewrites().len() {
                for (from, to) in sig.rewrites() {
                    for (target, source) in [(from, to), (to, from)] {
                        let Ty::Param(index) = *target else {
                            continue;
                        };
                        if bound.get(index).is_some_and(Option::is_none) {
                            let args: Vec<Ty> = bound
                                .iter()
                                .enumerate()
                                .map(|(i, ty)| ty.unwrap_or(Ty::Param(i)))
                                .collect();
                            if let Ok(resolved) = self.sigs.subst(*source, &args, &[], line)
                                && !self.sigs.has_param(resolved)
                            {
                                bound[index] = Some(resolved);
                            }
                        }
                    }
                }
            }
        }
        bound
            .into_iter()
            .zip(generics)
            .map(|(ty, name)| {
                ty.ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!("cannot infer the type parameter '{name}' of '{owner}'"),
                    )
                })
            })
            .collect()
    }

    pub(super) fn implicit_member_value(
        &mut self,
        line: u32,
        name: &str,
        args: Option<&[Arg]>,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let Some(context) = expected else {
            return Err(CheckError::at(
                line,
                format!("'.{name}' needs a type from its context"),
            ));
        };
        if context == Ty::Int && name == "zero" && args.is_none() {
            return Ok(TExpr::Int(0));
        }
        let inner = sigs.unwrapped(context);
        if name == "init" {
            let target = inner.unwrap_or(context);
            let built = self.meta_init_of(line, target, args.unwrap_or(&[]))?;
            return self.coerce(line, context, built);
        }
        let enum_ty = inner.unwrap_or(context);
        let own_case = matches!(name, "none" | "some");
        let wrapped_case = sigs
            .enum_of(enum_ty)
            .filter(|sig| inner.is_none() || (!own_case && sig.case_index(name).is_some()));
        let Some(sig) = wrapped_case else {
            return match (inner, name, args) {
                (Some(_), "none", None) => Ok(self.none_of(context)),
                (Some(payload), "some", Some([arg])) if arg.label().is_none() => {
                    self.expected = Some(payload);
                    let value = self.value(arg.value())?;
                    self.coerce(line, context, value)
                }
                _ => Err(CheckError::at(
                    line,
                    format!(
                        "'.{name}' needs an enum type from its context, but found {}",
                        self.name_of(context)
                    ),
                )),
            };
        };
        let target = EnumTarget {
            def: sigs
                .enum_def(sig.base_name())
                .ok_or_else(|| CheckError::at(line, "internal error: an enum has no definition"))?,
            explicit: None,
            name: sig.base_name().to_string(),
        };
        let built = match args {
            Some(args) => self.enum_construct_of(line, target, name, args, Some(enum_ty))?,
            None => self.enum_case_of(line, target, name, Some(enum_ty))?,
        };
        self.coerce(line, context, built)
    }

    pub(super) fn enum_case(
        &self,
        line: u32,
        base: &Expr,
        name: &str,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let Some(target) = self.enum_target(base) else {
            return Err(CheckError::at(line, "internal error: not an enum name"));
        };
        self.enum_case_of(line, target, name, expected)
    }

    pub(super) fn enum_case_of(
        &self,
        line: u32,
        target: EnumTarget<'_>,
        name: &str,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let EnumTarget {
            def,
            explicit,
            name: base_name,
        } = target;
        let sigs = self.sigs;
        let generics = sigs.enum_generics(def);
        let args = match (generics.is_empty(), explicit) {
            (true, None) => Vec::new(),
            (_, Some(given)) => self.explicit_args(line, &base_name, generics.len(), given)?,
            (false, None) => {
                let identity: Vec<Ty> = (0..generics.len()).map(Ty::Param).collect();
                let pattern = sigs.instantiate_enum(def, identity, &scope_of(generics), line)?;
                let context = expected.map(|e| (sigs.enum_ty(pattern), e));
                self.infer(line, &base_name, generics, &[], &[], context)
                    .map_err(|_| {
                        CheckError::at(
                            line,
                            format!(
                                "cannot infer the type parameters of '{base_name}'; write '{base_name}<...>.{name}'"
                            ),
                        )
                    })?
            }
        };
        let id = sigs.instantiate_enum(def, args, &self.scope, line)?;
        let sig = sigs
            .enum_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown enum"))?;
        let index = sig.case_index(name).ok_or_else(|| {
            CheckError::at(line, format!("'{}' has no case '{name}'", sig.name()))
        })?;
        if !sig.cases()[index].payload().is_empty() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}.{name}' carries values and must be called with them",
                    sig.name()
                ),
            ));
        }
        let ty = sigs.enum_ty(id);
        if sig.has_payload() {
            Ok(TExpr::StructInit {
                ty,
                args: self.pad_payload(ty, vec![TExpr::Int(index as i64)]),
            })
        } else {
            Ok(TExpr::EnumCase { ty, index })
        }
    }

    pub(super) fn enum_construct(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let Some(target) = self.enum_target(base) else {
            return Err(CheckError::at(line, "internal error: not an enum name"));
        };
        self.enum_construct_of(line, target, name, args, expected)
    }

    pub(super) fn enum_construct_of(
        &mut self,
        line: u32,
        target: EnumTarget<'_>,
        name: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let EnumTarget {
            def,
            explicit,
            name: base_name,
        } = target;
        let sigs = self.sigs;
        let generics = sigs.enum_generics(def);
        let inferring = !generics.is_empty() && explicit.is_none();
        let pattern_id = if inferring {
            let identity: Vec<Ty> = (0..generics.len()).map(Ty::Param).collect();
            sigs.instantiate_enum(def, identity, &scope_of(generics), line)?
        } else {
            let given = explicit.unwrap_or(&[]);
            let type_args = self.explicit_args(line, &base_name, generics.len(), given)?;
            sigs.instantiate_enum(def, type_args, &self.scope, line)?
        };
        let pattern_sig = sigs
            .enum_sig(pattern_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown enum"))?;
        let index = pattern_sig
            .case_index(name)
            .ok_or_else(|| CheckError::at(line, format!("'{base_name}' has no case '{name}'")))?;
        let payload = pattern_sig.cases()[index].payload().to_vec();
        if args.len() != payload.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}.{name}' takes {} value(s), but {} were given",
                    pattern_sig.name(),
                    payload.len(),
                    args.len()
                ),
            ));
        }
        let labels = pattern_sig.cases()[index].labels().to_vec();
        let mut values = Vec::with_capacity(args.len());
        for ((arg, wanted), label) in args.iter().zip(&payload).zip(&labels) {
            self.expect_label(line, arg, label.as_deref())?;
            if !inferring {
                self.expected = Some(*wanted);
            }
            values.push(self.value(arg.value())?);
        }
        let id = if inferring {
            let context = expected.map(|e| (sigs.enum_ty(pattern_id), e));
            let type_args = self.infer(line, &base_name, generics, &payload, &values, context)?;
            sigs.instantiate_enum(def, type_args, &self.scope, line)?
        } else {
            let mut coerced = Vec::with_capacity(values.len());
            for (value, expected) in values.into_iter().zip(&payload) {
                coerced.push(self.coerce(line, *expected, value)?);
            }
            values = coerced;
            pattern_id
        };
        let ty = sigs.enum_ty(id);
        let placed = sigs
            .enum_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown enum"))?
            .cases()[index]
            .slots()
            .to_vec();
        let mut args = self.pad_payload(ty, vec![TExpr::Int(index as i64)]);
        for (value, slot) in values.into_iter().zip(placed) {
            args[slot] = value;
        }
        Ok(TExpr::StructInit { ty, args })
    }

    pub(super) fn nil_comparison(
        &mut self,
        line: u32,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
    ) -> CResult<TExpr> {
        let subject = if matches!(rhs.kind(), ExprKind::Nil) {
            lhs
        } else {
            rhs
        };
        if matches!(subject.kind(), ExprKind::Nil) {
            return Err(CheckError::at(line, "nil cannot be compared with nil"));
        }
        let value = self.value(subject)?;
        if self.sigs.unwrapped(value.ty()).is_none() {
            return Err(CheckError::at(
                line,
                format!(
                    "a value of type {} is not an optional, so it cannot be compared with nil",
                    self.name_of(value.ty())
                ),
            ));
        }
        Ok(TExpr::Binary {
            op,
            lhs: Box::new(TExpr::Field {
                base: Box::new(value),
                index: 0,
                ty: Ty::Int,
            }),
            rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
        })
    }
}
