use super::*;

impl Signatures {
    pub fn unify(&self, pattern: Ty, actual: Ty, bound: &mut [Option<Ty>]) -> bool {
        if matches!(pattern, Ty::Assoc(_)) {
            return true;
        }
        if let Ty::Param(index) = pattern {
            return match bound.get_mut(index) {
                Some(slot @ None) => {
                    *slot = Some(actual);
                    true
                }
                Some(Some(existing)) => *existing == actual,
                None => false,
            };
        }
        if let (Some((pattern_params, pattern_ret)), Some((actual_params, actual_ret))) =
            (self.func_parts(pattern), self.func_parts(actual))
        {
            return pattern_params.len() == actual_params.len()
                && pattern_params
                    .iter()
                    .zip(&actual_params)
                    .all(|(p, a)| self.unify(*p, *a, bound))
                && self.unify(pattern_ret, actual_ret, bound);
        }
        if pattern.is_class()
            && let Some((_, pattern_def, _)) = self.origin_of(pattern)
        {
            let mut current = Some(actual);
            while let Some(candidate) = current {
                if self
                    .origin_of(candidate)
                    .is_some_and(|(_, d, _)| d == pattern_def)
                {
                    return self.unify_instances(pattern, candidate, bound);
                }
                current = self.superclass(candidate);
            }
        }
        self.unify_instances(pattern, actual, bound)
    }

    pub(super) fn unify_instances(
        &self,
        pattern: Ty,
        actual: Ty,
        bound: &mut [Option<Ty>],
    ) -> bool {
        match (self.origin_of(pattern), self.origin_of(actual)) {
            (Some((pk, pd, pargs)), Some((ak, ad, aargs))) if pk == ak && pd == ad => pargs
                .iter()
                .zip(aargs.iter())
                .all(|(p, a)| self.unify(*p, *a, bound)),
            _ => pattern == actual,
        }
    }

    pub(super) fn project(&self, base: Ty, ids: &[usize], line: u32) -> CResult<Ty> {
        let mut current = base;
        for (position, id) in ids.iter().enumerate() {
            match current {
                Ty::Param(p) => return self.projected_path(p, &[], &ids[position..], line),
                Ty::Assoc(packed) => {
                    let (index, held) = Ty::assoc_parts(packed);
                    return self.projected_path(index, &held, &ids[position..], line);
                }
                concrete => {
                    current = self.assoc_binding(concrete, *id).ok_or_else(|| {
                        let (protocol, name) = self
                            .assoc_types
                            .get(*id)
                            .map_or(("?", "?"), |(p, n)| (p.as_str(), n.as_str()));
                        CheckError::at(
                            line,
                            format!(
                                "'{}' does not define the associated type '{name}' of '{protocol}'",
                                self.type_name(concrete)
                            ),
                        )
                    })?;
                }
            }
        }
        Ok(current)
    }

    pub(super) fn projected_path(
        &self,
        index: usize,
        held: &[usize],
        more: &[usize],
        line: u32,
    ) -> CResult<Ty> {
        let path: Vec<usize> = held.iter().chain(more).copied().collect();
        if path.len() > Ty::MAX_ASSOC_DEPTH {
            return Err(CheckError::at(
                line,
                "an associated type of an associated type is nested too deeply",
            ));
        }
        Ok(Ty::assoc_path(index, &path))
    }

    pub fn subst(&self, ty: Ty, args: &[Ty], scope: &Scope, line: u32) -> CResult<Ty> {
        self.subst_with(ty, args, scope, &[], line)
    }

    pub fn subst_with(
        &self,
        ty: Ty,
        args: &[Ty],
        scope: &Scope,
        rewrites: &[(Ty, Ty)],
        line: u32,
    ) -> CResult<Ty> {
        if let Ty::Assoc(packed) = ty {
            let (index, ids) = Ty::assoc_parts(packed);
            let base = args
                .get(index)
                .copied()
                .ok_or_else(|| CheckError::at(line, "internal error: unbound type parameter"))?;
            let projected = self.project(base, &ids, line)?;
            return Ok(Self::rewritten(projected, rewrites));
        }
        if let Ty::Param(index) = ty {
            return args
                .get(index)
                .copied()
                .ok_or_else(|| CheckError::at(line, "internal error: unbound type parameter"));
        }
        if let Some((params, ret)) = self.func_parts(ty) {
            let params = params
                .iter()
                .map(|p| self.subst_with(*p, args, scope, rewrites, line))
                .collect::<CResult<Vec<_>>>()?;
            let ret = self.subst_with(ret, args, scope, rewrites, line)?;
            return Ok(self.func_ty(params, ret));
        }
        let Some((kind, def, inner)) = self.origin_of(ty) else {
            return Ok(ty);
        };
        if !inner.iter().any(|a| self.has_param(*a)) {
            return Ok(ty);
        }
        let substituted = inner
            .iter()
            .map(|a| self.subst_with(*a, args, scope, rewrites, line))
            .collect::<CResult<Vec<_>>>()?;
        match kind {
            Kind::Struct => {
                let id = self.instantiate_struct(def, substituted, scope, line)?;
                Ok(self.struct_ty(def, id))
            }
            Kind::Enum => {
                let id = self.instantiate_enum(def, substituted, scope, line)?;
                Ok(self.enum_ty(id))
            }
        }
    }

    pub fn apply_rewrites(scope: &mut [(String, Ty)], rewrites: &[(Ty, Ty)]) {
        for entry in scope.iter_mut() {
            entry.1 = Self::rewritten(entry.1, rewrites);
        }
    }

    pub fn unsatisfied_projection(
        &self,
        sig: &FuncSig,
        type_args: &[Ty],
        caller_bounds: &[Vec<String>],
        extras: &[(Ty, Vec<String>)],
    ) -> Option<String> {
        for (assoc, protocols) in &sig.projected_bounds {
            let Ok(actual) = self.subst(*assoc, type_args, &[], 0) else {
                continue;
            };
            for protocol in protocols {
                let holds = match actual {
                    Ty::Param(index) => caller_bounds
                        .get(index)
                        .is_some_and(|have| bound_includes(have, protocol)),
                    Ty::Assoc(_) => {
                        bound_includes(&self.assoc_bounds(actual), protocol)
                            || extras
                                .iter()
                                .any(|(ty, bound)| *ty == actual && bound_includes(bound, protocol))
                    }
                    other => self.conforms_in(other, protocol, caller_bounds),
                };
                if !holds {
                    return Some(format!(
                        "type '{}' does not conform to the protocol '{protocol}' required of its associated type",
                        self.type_name(actual)
                    ));
                }
            }
        }
        for (from, to) in &sig.rewrites {
            let (Ok(left), Ok(right)) = (
                self.subst(*from, type_args, &[], 0),
                self.subst(*to, type_args, &[], 0),
            ) else {
                continue;
            };
            if left != right {
                return Some(format!(
                    "the associated type '{}' is not the same type as '{}'",
                    self.type_name(left),
                    self.type_name(right)
                ));
            }
        }
        None
    }

    pub fn rewritten(ty: Ty, rewrites: &[(Ty, Ty)]) -> Ty {
        rewrites
            .iter()
            .find(|(from, _)| *from == ty)
            .map_or(ty, |(_, to)| *to)
    }

    pub fn layouts(&self) -> Vec<TStruct> {
        let instances = self.instances.borrow();
        instances
            .structs
            .iter()
            .map(|s| {
                let mut slots = Vec::new();
                let mut unowned = Vec::new();
                let mut starts = Vec::new();
                for field in &s.fields {
                    starts.push(slots.len());
                    Self::flatten(
                        &instances,
                        field.ty,
                        field.unowned,
                        &mut slots,
                        &mut unowned,
                    );
                }
                TStruct::new(s.name.clone(), slots, starts, unowned)
            })
            .collect()
    }

    pub(super) fn flatten(
        instances: &Instances,
        ty: Ty,
        unowned: bool,
        slots: &mut Vec<Ty>,
        flags: &mut Vec<bool>,
    ) {
        match ty {
            Ty::Struct(id) => match instances.structs.get(id.index()) {
                Some(sig) => {
                    for field in &sig.fields {
                        Self::flatten(instances, field.ty, unowned || field.unowned, slots, flags);
                    }
                }
                None => {
                    slots.push(ty);
                    flags.push(false);
                }
            },
            other => {
                slots.push(other);
                flags.push(unowned && matches!(other, Ty::Class(_)));
            }
        }
    }
}
