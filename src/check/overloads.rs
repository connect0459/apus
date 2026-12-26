use super::*;

const BOUND_WEIGHT: usize = 64;

impl<'a> FnCx<'a> {
    pub(super) fn init_call(
        &mut self,
        line: u32,
        owner: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let names = sigs.initializers(owner);
        let has_extension_inits = sigs
            .plain_owner_ty(owner)
            .is_some_and(|ty| !sigs.extension_initializers(ty).is_empty());
        let candidates: Vec<&String> = if names.len() == 1 && !has_extension_inits {
            names.iter().collect()
        } else {
            names
                .iter()
                .filter(|name| {
                    sigs.func(name).is_some_and(|sig| {
                        let completed = complete_arguments(sig.params(), args);
                        completed.len() == sig.params().len()
                            && sig
                                .params()
                                .iter()
                                .zip(completed.iter())
                                .all(|(param, arg)| arg.fits(param.label()))
                    })
                })
                .collect()
        };
        let candidates = self.narrow_by_context(line, owner, candidates, expected, explicit)?;
        let exact: Vec<&String> = candidates
            .iter()
            .copied()
            .filter(|name| {
                sigs.func(name)
                    .is_some_and(|sig| sig.params().len() == args.len())
            })
            .collect();
        let candidates = if exact.is_empty() { candidates } else { exact };
        let (name, checked) = match candidates.as_slice() {
            [] => {
                if let Some(built) = self.extension_init_call(line, owner, args, expected)? {
                    return Ok(built);
                }
                return Err(self.no_initializer(line, owner));
            }
            [only] => {
                let sig = sigs
                    .func(only)
                    .ok_or_else(|| CheckError::at(line, "internal error: unknown initializer"))?;
                (
                    (*only).clone(),
                    self.check_arguments(line, only, sig, args)?,
                )
            }
            several => self.choose_initializer(line, owner, several, args)?,
        };
        let sig = sigs
            .func(&name)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown initializer"))?;
        let explicit = match explicit {
            Some(given) => {
                let owned = sigs.owner_generics(owner).min(sig.generics().len());
                Some(self.explicit_args(line, owner, owned, given)?)
            }
            None => None,
        };
        self.finish_call(line, &name, sig, checked, expected, explicit)
    }

    fn extension_init_call(
        &mut self,
        line: u32,
        owner: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let Some(ty) = sigs.plain_owner_ty(owner) else {
            return Ok(None);
        };
        let fits: Vec<String> = sigs
            .extension_initializers(ty)
            .into_iter()
            .filter(|name| {
                sigs.func(name).is_some_and(|sig| {
                    let completed = complete_arguments(sig.params(), args);
                    completed.len() == sig.params().len()
                        && sig
                            .params()
                            .iter()
                            .zip(completed.iter())
                            .all(|(param, arg)| arg.fits(param.label()))
                })
            })
            .collect();
        let [name] = fits.as_slice() else {
            return Ok(None);
        };
        let sig = sigs
            .func(name)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown initializer"))?;
        let checked = self.check_arguments(line, name, sig, args)?;
        self.finish_call(line, name, sig, checked, expected, Some(vec![ty]))
            .map(Some)
    }

    pub(super) fn no_initializer(&self, line: u32, owner: &str) -> CheckError {
        let prefix = format!("{owner}.");
        let choices: Vec<&str> = self
            .sigs
            .initializers(owner)
            .iter()
            .map(|name| name.strip_prefix(&prefix).unwrap_or(name))
            .collect();
        CheckError::at(
            line,
            format!(
                "no initializer of '{owner}' takes these arguments; the choices are {}",
                choices.join(", ")
            ),
        )
    }

    fn narrow_by_context<'n>(
        &self,
        line: u32,
        owner: &str,
        candidates: Vec<&'n String>,
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<Vec<&'n String>> {
        let sigs = self.sigs;
        let args: Option<Vec<Ty>> = match (explicit, expected) {
            (Some(given), _) => {
                Some(self.explicit_args(line, owner, sigs.owner_generics(owner), given)?)
            }
            (None, Some(ty)) if sigs.owner_name(ty).as_deref() == Some(owner) => {
                Some(sigs.type_arguments(ty))
            }
            _ => None,
        };
        let items: Vec<(&'n String, &FuncSig)> = candidates
            .iter()
            .filter_map(|name| sigs.func(name).map(|sig| (*name, sig)))
            .collect();
        Ok(self.narrow_same_shape(line, items, args.as_deref()))
    }

    fn narrow_same_shape<K: Copy>(
        &self,
        line: u32,
        items: Vec<(K, &FuncSig)>,
        args: Option<&[Ty]>,
    ) -> Vec<K> {
        let sigs = self.sigs;
        let same_shape = |a: &FuncSig, b: &FuncSig| {
            let skip = usize::from(a.has_receiver());
            a.params().len() == b.params().len()
                && a.params()
                    .iter()
                    .zip(b.params())
                    .skip(skip)
                    .all(|(x, y)| x.ty() == y.ty() && x.label() == y.label())
        };
        let specificity = |sig: &FuncSig| {
            sig.fixed().len() * 2 + sig.bounds().iter().map(Vec::len).sum::<usize>()
        };
        let applies = |sig: &FuncSig| match args {
            None => true,
            Some(args) => {
                sig.fixed().iter().all(|(index, ty)| {
                    sigs.subst(*ty, args, &[], line)
                        .is_ok_and(|wanted| args.get(*index) == Some(&wanted))
                }) && sigs
                    .unsatisfied_bound(sig.bounds(), args, &self.bounds, &self.extra_bounds)
                    .is_none()
            }
        };
        let mut kept = Vec::new();
        for (key, sig) in &items {
            let rivals: Vec<&FuncSig> = items
                .iter()
                .map(|(_, other)| *other)
                .filter(|other| same_shape(sig, other))
                .collect();
            if rivals.len() < 2 {
                kept.push(*key);
                continue;
            }
            let usable: Vec<&FuncSig> = rivals.into_iter().filter(|r| applies(r)).collect();
            let best = match args {
                Some(_) => usable.iter().map(|r| specificity(r)).max(),
                None => usable.iter().map(|r| specificity(r)).min(),
            };
            if applies(sig) && Some(specificity(sig)) == best {
                kept.push(*key);
            }
        }
        kept
    }

    pub(super) fn choose_initializer(
        &mut self,
        line: u32,
        owner: &str,
        candidates: &[&String],
        args: &[Arg],
    ) -> CResult<(String, Vec<TExpr>)> {
        let sigs = self.sigs;
        let cands: Vec<Cand> = candidates
            .iter()
            .filter_map(|name| {
                let sig = sigs.func(name)?;
                Some(Cand {
                    name,
                    params: sig.params(),
                    generics: sig.generics().len(),
                    bounds: sig.bounds(),
                })
            })
            .collect();
        match self.best_candidate(&cands, args)? {
            Choice::Chosen(name, checked) => Ok((name, checked)),
            Choice::Tied => Err(CheckError::at(
                line,
                format!("ambiguous use of an initializer of '{owner}'"),
            )),
            Choice::Nothing => Err(self.no_initializer(line, owner)),
        }
    }

    pub(super) fn best_candidate(&mut self, candidates: &[Cand], args: &[Arg]) -> CResult<Choice> {
        let sigs = self.sigs;
        let mut checked = Vec::with_capacity(args.len());
        for (position, arg) in args.iter().enumerate() {
            let wanted: Vec<Ty> = candidates
                .iter()
                .filter_map(|cand| cand.params.get(position))
                .map(ParamSig::ty)
                .collect();
            if let Some(first) = wanted.first()
                && wanted.iter().all(|ty| ty == first)
                && !sigs.has_param(*first)
            {
                self.expected = Some(*first);
            }
            let implicit_params = match arg.value().kind() {
                ExprKind::Closure(closure) if closure.params().is_none() => {
                    let shapes: Vec<Vec<Ty>> = candidates
                        .iter()
                        .filter_map(|cand| cand.params.get(position))
                        .filter_map(|param| sigs.func_parts(param.ty()))
                        .map(|(params, _)| params)
                        .collect();
                    shapes
                        .first()
                        .filter(|first| !first.is_empty() && shapes.iter().all(|s| s == *first))
                        .map(|first| {
                            if first.iter().any(|ty| sigs.has_param(*ty)) {
                                vec![Ty::Void; first.len()]
                            } else {
                                first.clone()
                            }
                        })
                }
                _ => None,
            };
            match (arg.value().kind(), implicit_params) {
                (ExprKind::Closure(closure), Some(params)) => {
                    let value =
                        self.closure_value(arg.value().line(), closure, Some(params), None)?;
                    checked.push(value);
                }
                _ => checked.push(self.value(arg.value())?),
            }
        }
        let mut best: Option<(usize, &str)> = None;
        let mut tied = false;
        for cand in candidates {
            let Some(values) = self.aligned_values(cand.params, args, &checked) else {
                continue;
            };
            let Some(score) =
                self.candidate_score(cand.params, cand.generics, cand.bounds, &values)
            else {
                continue;
            };
            match best {
                Some((top, _)) if score < top => {}
                Some((top, _)) if score == top => tied = true,
                _ => {
                    best = Some((score, cand.name));
                    tied = false;
                }
            }
        }
        Ok(match best {
            None => Choice::Nothing,
            Some(_) if tied => Choice::Tied,
            Some((_, name)) => Choice::Chosen(name.to_string(), checked),
        })
    }

    fn narrow_methods<'c>(&self, line: u32, ty: Ty, cands: &[Cand<'c>]) -> Vec<Cand<'c>> {
        let sigs = self.sigs;
        if matches!(ty, Ty::Param(_) | Ty::Assoc(_)) || sigs.existential_protocol(ty).is_some() {
            return cands.to_vec();
        }
        let args = sigs.type_arguments(ty);
        let items: Vec<(usize, &FuncSig)> = cands
            .iter()
            .enumerate()
            .filter_map(|(index, cand)| {
                let owner = sigs.owner_name(ty)?;
                sigs.func(&format!("{owner}.{}", cand.name))
                    .map(|sig| (index, sig))
            })
            .collect();
        if items.len() != cands.len() {
            return cands.to_vec();
        }
        self.narrow_same_shape(line, items, Some(&args))
            .into_iter()
            .map(|index| cands[index])
            .collect()
    }

    pub(super) fn method_member(
        &mut self,
        line: u32,
        ty: Ty,
        base: &str,
        args: &[Arg],
    ) -> CResult<Option<String>> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let found = sigs.method_candidates(ty, base, &bound, &self.bounds);
        let by_labels: Vec<Cand> = found
            .iter()
            .filter(|cand| {
                let completed = complete_arguments(cand.params(), args);
                completed.len() == cand.params().len()
                    && cand
                        .params()
                        .iter()
                        .zip(completed.iter())
                        .all(|(param, arg)| arg.fits(param.label()))
            })
            .map(|cand| Cand {
                name: cand.member(),
                params: cand.params(),
                generics: cand.generics(),
                bounds: &[],
            })
            .collect();
        let exact: Vec<Cand> = by_labels
            .iter()
            .filter(|cand| cand.params.len() == args.len())
            .map(|cand| Cand {
                name: cand.name,
                params: cand.params,
                generics: cand.generics,
                bounds: cand.bounds,
            })
            .collect();
        match (by_labels.as_slice(), exact.as_slice()) {
            (_, _) if found.is_empty() => Ok(None),
            ([], _) => Err(self.no_overload_among(line, base, &found)),
            ([only], _) => Ok(Some(only.name.to_string())),
            (_, []) => Err(self.no_overload_among(line, base, &found)),
            (_, several) => {
                match self.best_candidate(&self.narrow_methods(line, ty, several), args)? {
                    Choice::Chosen(name, _) => Ok(Some(name)),
                    Choice::Tied => Err(CheckError::at(line, format!("ambiguous use of '{base}'"))),
                    Choice::Nothing => Err(self.no_overload_among(line, base, &found)),
                }
            }
        }
    }

    pub(super) fn no_overload_among(
        &self,
        line: u32,
        base: &str,
        found: &[MethodCandidate],
    ) -> CheckError {
        let choices: Vec<&str> = found
            .iter()
            .map(|cand| cand.member().strip_prefix(base).unwrap_or(cand.member()))
            .collect();
        CheckError::at(
            line,
            format!(
                "no overload of '{base}' takes these arguments; the choices are {}",
                choices.join(", ")
            ),
        )
    }

    pub(super) fn overload_call(
        &mut self,
        line: u32,
        base: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let by_labels: Vec<&String> = sigs
            .overloads(base)
            .iter()
            .filter(|name| {
                sigs.func(name).is_some_and(|sig| {
                    let completed = complete_arguments(sig.params(), args);
                    completed.len() == sig.params().len()
                        && sig
                            .params()
                            .iter()
                            .zip(completed.iter())
                            .all(|(param, arg)| arg.fits(param.label()))
                })
            })
            .collect();
        let exact: Vec<&String> = by_labels
            .iter()
            .copied()
            .filter(|name| {
                sigs.func(name)
                    .is_some_and(|sig| sig.params().len() == args.len())
            })
            .collect();
        let (name, checked) = match (by_labels.as_slice(), exact.as_slice()) {
            ([], _) => return Err(self.no_overload(line, base)),
            ([only], _) => {
                let sig = sigs
                    .func(only)
                    .ok_or_else(|| CheckError::at(line, "internal error: unknown overload"))?;
                (
                    (*only).clone(),
                    self.check_arguments(line, only, sig, args)?,
                )
            }
            (several, []) | (_, several) => {
                match self.best_candidate(&cands_of(sigs, several), args)? {
                    Choice::Chosen(name, checked) => {
                        let chosen = sigs.func(&name).ok_or_else(|| {
                            CheckError::at(line, "internal error: unknown overload")
                        })?;
                        if chosen.params().len() == args.len() {
                            (name, checked)
                        } else {
                            let rechecked = self.check_arguments(line, &name, chosen, args)?;
                            (name, rechecked)
                        }
                    }
                    Choice::Tied => {
                        return Err(CheckError::at(line, format!("ambiguous use of '{base}'")));
                    }
                    Choice::Nothing => return Err(self.no_overload(line, base)),
                }
            }
        };
        let sig = sigs
            .func(&name)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown overload"))?;
        let explicit = match explicit {
            Some(given) => Some(self.explicit_args(line, &name, sig.generics().len(), given)?),
            None => None,
        };
        self.finish_call(line, &name, sig, checked, expected, explicit)
    }

    pub(super) fn no_overload(&self, line: u32, base: &str) -> CheckError {
        let choices: Vec<&str> = self
            .sigs
            .overloads(base)
            .iter()
            .map(|name| name.strip_prefix(base).unwrap_or(name))
            .collect();
        CheckError::at(
            line,
            format!(
                "no overload of '{base}' takes these arguments; the choices are {}",
                choices.join(", ")
            ),
        )
    }

    fn aligned_values(
        &self,
        params: &[ParamSig],
        args: &[Arg],
        checked: &[TExpr],
    ) -> Option<Vec<TExpr>> {
        let sigs = self.sigs;
        let completed = complete_arguments(params, args);
        if completed.len() != params.len() || !matches!(completed, std::borrow::Cow::Owned(_)) {
            return Some(checked.to_vec());
        }
        let found = |expr: &Expr| {
            args.iter()
                .position(|arg| arg.value() == expr)
                .and_then(|index| checked.get(index))
        };
        let mut values = Vec::with_capacity(params.len());
        for (param, packed) in params.iter().zip(completed.iter()) {
            if !param.is_variadic() {
                values.push(match found(packed.value()) {
                    Some(value) => value.clone(),
                    None => TExpr::Zero(param.ty()),
                });
                continue;
            }
            let ExprKind::ArrayLiteral(written) = packed.value().kind() else {
                return None;
            };
            let element = sigs.array_element(param.ty());
            if let [only] = written.as_slice()
                && found(only).is_some_and(|value| value.ty() == param.ty())
            {
                return None;
            }
            let mismatch = written
                .iter()
                .filter_map(&found)
                .find(|value| Some(value.ty()) != element);
            values.push(match mismatch {
                Some(value) => value.clone(),
                None => TExpr::Zero(param.ty()),
            });
        }
        Some(values)
    }

    pub(super) fn candidate_score(
        &self,
        params: &[ParamSig],
        generics: usize,
        bounds: &[Vec<String>],
        values: &[TExpr],
    ) -> Option<usize> {
        let sigs = self.sigs;
        let mut bound: Vec<Option<Ty>> = vec![None; generics.max(8)];
        let mut score = 0;
        for (param, value) in params.iter().zip(values) {
            let found = value.ty();
            if param.ty() == found {
                score += 3;
            } else if sigs.has_param(param.ty()) {
                if !sigs.unify(param.ty(), found, &mut bound) {
                    return None;
                }
                score += if matches!(param.ty(), Ty::Param(_)) {
                    1
                } else {
                    2
                };
                if sigs
                    .func_parts(param.ty())
                    .is_some_and(|(_, ret)| !sigs.has_param(ret))
                {
                    score += 1;
                }
            } else if !self.convertible(param.ty(), found) {
                return None;
            } else if sigs.existential_protocol(param.ty()).as_deref() != Some(ANY) {
                score += 1;
            }
        }
        if bounds.iter().all(Vec::is_empty) {
            return Some(score * BOUND_WEIGHT);
        }
        let held: Vec<Vec<String>> = bounds
            .iter()
            .enumerate()
            .map(
                |(index, required)| match bound.get(index).copied().flatten() {
                    Some(_) => required.clone(),
                    None => Vec::new(),
                },
            )
            .collect();
        let types: Vec<Ty> = (0..bounds.len())
            .map(|index| bound.get(index).copied().flatten().unwrap_or(Ty::Void))
            .collect();
        if sigs
            .unsatisfied_bound(&held, &types, &self.bounds, &self.extra_bounds)
            .is_some()
        {
            return None;
        }
        let depth: usize = held.iter().map(|bound| sigs.bound_depth(bound)).sum();
        Some(score * BOUND_WEIGHT + depth.min(BOUND_WEIGHT - 1))
    }

    pub(super) fn expect_label(&self, line: u32, arg: &Arg, label: Option<&str>) -> CResult<()> {
        if arg.fits(label) {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                format!(
                    "argument label {:?} does not match the expected label {:?}",
                    arg.label(),
                    label
                ),
            ))
        }
    }

    pub(super) fn finish_call(
        &mut self,
        line: u32,
        callee: &str,
        sig: &FuncSig,
        checked: Vec<TExpr>,
        expected: Option<Ty>,
        explicit: Option<Vec<Ty>>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let patterns: Vec<Ty> = sig.params().iter().map(ParamSig::ty).collect();
        let inout = sig.params().iter().any(ParamSig::is_inout);
        let type_args = if sig.generics().is_empty() {
            Vec::new()
        } else if let Some(given) = explicit
            .clone()
            .filter(|given| given.len() == sig.generics().len())
        {
            given
        } else {
            let mut preset = sig.preset();
            for (slot, ty) in preset.iter_mut().zip(explicit.iter().flatten()) {
                *slot = Some(*ty);
            }
            let context = expected.map(|e| (sig.ret(), e));
            let seen: Vec<TExpr>;
            let values = if inout {
                seen = sig
                    .params()
                    .iter()
                    .zip(&checked)
                    .map(
                        |(p, v)| match sigs.cell_value(v.ty()).filter(|_| p.is_inout()) {
                            Some(ty) => TExpr::Zero(ty),
                            None => v.clone(),
                        },
                    )
                    .collect();
                &seen
            } else {
                &checked
            };
            self.infer_from(
                preset,
                line,
                callee,
                sig.generics(),
                &patterns,
                values,
                context,
            )?
        };
        for (pack, element) in sig.packs() {
            let elements = type_args
                .get(*pack)
                .and_then(|ty| sigs.pack_elements(*ty))
                .unwrap_or_default();
            for ty in elements {
                let bound = std::slice::from_ref(&sig.bounds()[*element]);
                if let Some((ty, protocol)) =
                    sigs.unsatisfied_bound(bound, &[ty], &self.bounds, &self.extra_bounds)
                {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "type '{}' does not conform to the protocol '{protocol}' required by '{callee}'",
                            self.name_of(ty)
                        ),
                    ));
                }
            }
        }
        if let Some((ty, protocol)) = sigs.unsatisfied_bound(
            &sig.caller_bounds(),
            &type_args,
            &self.bounds,
            &self.extra_bounds,
        ) {
            return Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{callee}'",
                    self.name_of(ty)
                ),
            ));
        }
        if let Some(message) =
            sigs.unsatisfied_projection(sig, &type_args, &self.bounds, &self.extra_bounds)
        {
            return Err(CheckError::at(
                line,
                format!("{message}, required by '{callee}'"),
            ));
        }
        let mut args = Vec::with_capacity(checked.len());
        for ((pattern, param), value) in patterns.iter().zip(sig.params()).zip(checked) {
            let wanted =
                sigs.subst_with(*pattern, &type_args, &self.scope, &self.rewrites, line)?;
            if param.is_inout() {
                let held = sigs.cell_value(value.ty()).unwrap_or(value.ty());
                self.expect(line, wanted, held)?;
                args.push(value);
            } else {
                args.push(self.coerce(line, wanted, value)?);
            }
        }
        let ret = sigs.subst_with(sig.ret(), &type_args, &self.scope, &self.rewrites, line)?;
        Ok(TExpr::Call {
            callee: callee.to_string(),
            type_args,
            args,
            ret,
        })
    }

    pub(super) fn generic_call(
        &mut self,
        line: u32,
        callee: &str,
        type_args: &[TypeRef],
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if let Some(target) = self.alias_callee(callee, Some(type_args)) {
            let inner = target.args().to_vec();
            return self.call_with(line, target.name(), args, expected, Some(inner.as_slice()));
        }
        if matches!(callee, ARRAY | DICTIONARY | SET) {
            return self.collection_init(line, callee, Some(type_args), args, expected);
        }
        let type_callee = self.qualified_type(callee);
        let callee = type_callee.as_deref().unwrap_or(callee);
        let is_type =
            self.sigs.struct_def(callee).is_some() || self.sigs.enum_def(callee).is_some();
        let completed = self
            .sigs
            .with_outer_arguments(callee, type_args, &self.scope);
        let type_args = completed.as_deref().unwrap_or(type_args);
        if is_type && self.init_replaces_memberwise(callee, args) {
            return self.init_call(line, callee, args, None, Some(type_args));
        }
        match self.sigs.struct_def(callee) {
            Some(def) => self.struct_init(line, def, Some(type_args), args, None),
            None => self.call_with(line, callee, args, expected, Some(type_args)),
        }
    }
}
