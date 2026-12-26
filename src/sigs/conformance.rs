use super::*;

impl Signatures {
    pub fn conforms(&self, ty: Ty, protocol: &str) -> bool {
        self.conforms_in(ty, protocol, &[])
    }

    pub fn conforms_in(&self, ty: Ty, protocol: &str, caller: &[Vec<String>]) -> bool {
        if let Some(members) = composition_members(protocol) {
            return members
                .iter()
                .all(|member| self.conforms_in(ty, member, caller));
        }
        if let Some(class) = self.class_named(protocol) {
            return self.is_subclass(ty, class);
        }
        match protocol {
            ANY => true,
            ANY_OBJECT => ty.is_class() && self.existential_protocol(ty).is_none(),
            EQUATABLE => {
                matches!(
                    ty,
                    Ty::Int | Ty::Double | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_)
                ) || self.declared_conformances(ty, caller).contains(&protocol)
                    || self
                        .unwrapped(ty)
                        .is_some_and(|inner| self.conforms_in(inner, EQUATABLE, caller))
                    || self.tuple_elements(ty).is_some_and(|all| {
                        all.iter().all(|e| self.conforms_in(*e, EQUATABLE, caller))
                    })
                    || self
                        .array_element(ty)
                        .is_some_and(|inner| self.conforms_in(inner, EQUATABLE, caller))
                    || self.table_parts(ty).is_some_and(|(_, value)| {
                        value == Ty::Void || self.conforms_in(value, EQUATABLE, caller)
                    })
            }
            ERROR if self.existential_protocol(ty).as_deref() == Some(ERROR) => true,
            COMPARABLE => matches!(ty, Ty::Int | Ty::Double | Ty::Str | Ty::Char),
            NUMERIC => matches!(ty, Ty::Int | Ty::Double),
            HASHABLE => {
                self.declared_conformances(ty, caller).contains(&protocol)
                    || (self.hashable(ty) && self.conforms_in(ty, EQUATABLE, caller))
            }
            _ => self.declared_conformances(ty, caller).contains(&protocol),
        }
    }

    pub(super) fn condition_holds(
        &self,
        generics: &[String],
        requirements: &[WhereRequirement],
        args: &[Ty],
        caller: &[Vec<String>],
    ) -> bool {
        requirements.iter().all(|requirement| {
            let Some(arg) = generics
                .iter()
                .position(|g| g == requirement.name())
                .and_then(|index| args.get(index))
            else {
                return false;
            };
            match requirement.constraint() {
                Constraint::Conforms(names) => names.iter().all(|protocol| match arg {
                    Ty::Param(index) => caller
                        .get(*index)
                        .is_some_and(|have| bound_includes(have, protocol)),
                    other => self.conforms_in(*other, protocol, caller),
                }),
                Constraint::SameType(target) => {
                    let scope: Vec<(String, Ty)> =
                        generics.iter().cloned().zip(args.iter().copied()).collect();
                    self.resolve_type(target, &scope, 0).ok() == Some(*arg)
                }
            }
        })
    }

    pub fn protocol_requirement(&self, protocol: &str, name: &str) -> Option<&Requirement> {
        self.protocols.get(protocol)?.requirement(name)
    }

    pub fn matching_initializer(&self, ty: Ty, requirement: &Requirement) -> Option<String> {
        let owner = self.owner_name(ty)?;
        self.initializers(&owner)
            .iter()
            .find(|init| {
                self.funcs.get(*init).is_some_and(|sig| {
                    sig.params().len() == requirement.params().len()
                        && sig
                            .params()
                            .iter()
                            .zip(requirement.params())
                            .all(|(have, want)| {
                                have.label() == want.label()
                                    && self.subst(want.ty(), &[ty], &[], 0).is_ok_and(|wanted| {
                                        have.ty() == wanted || self.has_param(have.ty())
                                    })
                            })
                })
            })
            .cloned()
    }

    pub fn init_requirements(&self, bound: &[String]) -> Vec<(&ProtocolSig, &Requirement)> {
        let mut found = Vec::new();
        for name in self.protocol_closure(bound) {
            let Some(protocol) = self.protocols.get(name) else {
                continue;
            };
            found.extend(
                protocol
                    .requirements()
                    .iter()
                    .filter(|r| r.name().starts_with("init("))
                    .map(|r| (protocol, r)),
            );
        }
        found
    }

    pub fn find_requirement(
        &self,
        bound: &[String],
        method: &str,
    ) -> Option<(&ProtocolSig, &Requirement)> {
        bound.iter().find_map(|name| {
            let protocol = self.protocols.get(name)?;
            Some((protocol, protocol.requirement(method)?))
        })
    }

    pub fn unsatisfied_bound(
        &self,
        bounds: &[Vec<String>],
        type_args: &[Ty],
        caller_bounds: &[Vec<String>],
        extras: &[(Ty, Vec<String>)],
    ) -> Option<(Ty, String)> {
        for (bound, ty) in bounds.iter().zip(type_args) {
            for protocol in bound {
                let holds = match ty {
                    Ty::Param(index) => caller_bounds
                        .get(*index)
                        .is_some_and(|have| bound_includes(have, protocol)),
                    Ty::Assoc(_) => {
                        bound_includes(&self.assoc_bounds(*ty), protocol)
                            || extras
                                .iter()
                                .any(|(t, bound)| t == ty && bound_includes(bound, protocol))
                    }
                    other => self.conforms_in(*other, protocol, caller_bounds),
                };
                if !holds {
                    return Some((*ty, protocol.clone()));
                }
            }
        }
        None
    }

    pub(super) fn check_type_bounds(
        &self,
        bounds: &[Vec<String>],
        args: &[Ty],
        type_name: &str,
        line: u32,
    ) -> CResult<()> {
        if args.iter().any(|a| self.has_param(*a)) {
            return Ok(());
        }
        match self.unsatisfied_bound(bounds, args, &[], &[]) {
            Some((ty, protocol)) => Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{type_name}'",
                    self.type_name(ty)
                ),
            )),
            None => Ok(()),
        }
    }

    pub(super) fn check_type_same_types(
        &self,
        decl: &StructDecl,
        args: &[Ty],
        line: u32,
    ) -> CResult<()> {
        if args.iter().any(|a| self.has_param(*a)) {
            return Ok(());
        }
        let generics = scope_of(decl.generics());
        for requirement in decl.context() {
            let Constraint::SameType(target) = requirement.constraint() else {
                continue;
            };
            let Some(index) = decl.generics().iter().position(|g| g == requirement.name()) else {
                continue;
            };
            let wanted = self.resolve_type(target, &generics, line)?;
            let wanted = self.subst(wanted, args, &[], line)?;
            if wanted != args[index] {
                return Err(CheckError::at(
                    line,
                    format!(
                        "type '{}' is not the same type as '{}', required by '{}'",
                        self.type_name(args[index]),
                        self.type_name(wanted),
                        decl.name()
                    ),
                ));
            }
        }
        Ok(())
    }

    pub fn equatable_value(&self, ty: Ty) -> bool {
        match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) => true,
            Ty::Class(_) => {
                self.array_element(ty)
                    .is_some_and(|inner| self.equatable_value(inner))
                    || self
                        .table_parts(ty)
                        .is_some_and(|(_, value)| value == Ty::Void || self.equatable_value(value))
            }
            Ty::Struct(_) => match self.unwrapped(ty) {
                Some(inner) => self.equatable_value(inner),
                None => match self.payload_enum(ty) {
                    Some(_) => {
                        self.declared_conformances(ty, &[]).contains(&EQUATABLE)
                            && self.payloads_equatable(ty)
                    }
                    None => self.enum_of(ty).is_none() && self.equality_leaves(0, ty).is_ok(),
                },
            },
            _ => false,
        }
    }

    pub fn payloads_equatable(&self, ty: Ty) -> bool {
        self.payload_enum(ty).is_some_and(|sig| {
            sig.cases()
                .iter()
                .all(|case| case.payload().iter().all(|t| self.equatable_value(*t)))
        })
    }

    pub fn payload_enum(&self, ty: Ty) -> Option<Rc<EnumSig>> {
        if self.unwrapped(ty).is_some() {
            return None;
        }
        self.enum_of(ty).filter(|sig| sig.has_payload())
    }

    pub fn equality_leaves(&self, line: u32, ty: Ty) -> CResult<Vec<Vec<(usize, Ty)>>> {
        let mut leaves = Vec::new();
        self.collect_equality_leaves(line, ty, &mut Vec::new(), &mut leaves)?;
        Ok(leaves)
    }

    pub(super) fn collect_equality_leaves(
        &self,
        line: u32,
        ty: Ty,
        path: &mut Vec<(usize, Ty)>,
        leaves: &mut Vec<Vec<(usize, Ty)>>,
    ) -> CResult<()> {
        let Ty::Struct(id) = ty else {
            return Ok(());
        };
        let sig = self
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
        for (index, field) in sig.members() {
            let member = field.ty();
            path.push((index, member));
            match member {
                Ty::Param(_) => leaves.push(path.clone()),
                _ if self.has_own_equality(member) || self.custom_hash(member).is_some() => {
                    leaves.push(path.clone());
                }
                Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) => leaves.push(path.clone()),
                Ty::Struct(_) if self.enum_of(member).is_none() => {
                    self.collect_equality_leaves(line, member, path, leaves)?;
                }
                Ty::Struct(_)
                    if self
                        .unwrapped(member)
                        .is_some_and(|inner| self.equatable_value(inner)) =>
                {
                    leaves.push(path.clone());
                }
                Ty::Struct(_)
                    if self.payload_enum(member).is_some() && self.equatable_value(member) =>
                {
                    leaves.push(path.clone());
                }
                _ => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "equality is not supported for {}: member '{}' has type {}",
                            self.type_name(ty),
                            field.name(),
                            self.type_name(member)
                        ),
                    ));
                }
            }
            path.pop();
        }
        Ok(())
    }

    pub(super) fn check_conformances(&self) -> CResult<()> {
        for def in 0..self.struct_defs.len() {
            let decl = &self.struct_defs[def];
            let generics = decl.generics().to_vec();
            let id = self.instantiate_struct(
                def,
                identity(&generics),
                &scope_of(&generics),
                decl.line(),
            )?;
            let ty = self.struct_ty(def, id);
            self.require_comparable_parameters(decl)?;
            self.check_type_conformances(
                ty,
                decl.name(),
                decl.conformances(),
                !generics.is_empty(),
                decl.line(),
            )?;
        }
        for def in 0..self.enum_defs.len() {
            let decl = &self.enum_defs[def];
            let generics = decl.generics().to_vec();
            let id =
                self.instantiate_enum(def, identity(&generics), &scope_of(&generics), decl.line())?;
            let ty = self.enum_ty(id);
            self.check_type_conformances(
                ty,
                decl.name(),
                decl.conformances(),
                !generics.is_empty(),
                decl.line(),
            )?;
        }
        for (ty, conformances, line) in &self.primitive_conformances {
            let name = self.owner_name(*ty).unwrap_or_default();
            self.check_type_conformances(*ty, &name, conformances, false, *line)?;
        }
        for conditional in &self.conditional {
            let line = conditional.line;
            for name in &conditional.conformances {
                self.require_protocol(name, line)?;
            }
            for requirement in &conditional.requirements {
                if let Constraint::Conforms(names) = requirement.constraint() {
                    for name in names {
                        self.require_protocol(name, line)?;
                    }
                }
            }
            let name = &conditional.type_name;
            let generics = if let Some(def) = self.struct_def_ids.get(name) {
                self.struct_defs[*def].generics().to_vec()
            } else if let Some(def) = self.enum_def_ids.get(name) {
                self.enum_defs[*def].generics().to_vec()
            } else {
                Vec::new()
            };
            let ty = self.owner_instance(name, identity(&generics), &generics, line)?;
            self.check_type_conformances(ty, name, &conditional.conformances, true, line)?;
        }
        Ok(())
    }

    fn require_comparable_parameters(&self, decl: &StructDecl) -> CResult<()> {
        let comparable = self
            .protocol_closure(decl.conformances())
            .into_iter()
            .any(|protocol| protocol == EQUATABLE);
        if !comparable || decl.is_class() {
            return Ok(());
        }
        for (index, generic) in decl.generics().iter().enumerate() {
            let stored = decl
                .fields()
                .iter()
                .any(|field| field.ty().name() == generic);
            let bounded = self
                .protocol_closure(decl.bound(index))
                .into_iter()
                .any(|protocol| protocol == EQUATABLE);
            if stored && !bounded {
                return Err(CheckError::at(
                    decl.line(),
                    format!(
                        "'{}' cannot conform to 'Equatable': '{generic}' is not Equatable",
                        decl.name()
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_type_conformances(
        &self,
        ty: Ty,
        name: &str,
        conformances: &[String],
        generic: bool,
        line: u32,
    ) -> CResult<()> {
        for protocol in self.protocol_closure(conformances) {
            if self.protocols.get(protocol).is_some_and(|p| p.class_only) && !ty.is_class() {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{name}' cannot conform to '{protocol}': only a class can conform to a class-only protocol"
                    ),
                ));
            }
            match protocol {
                COMPARABLE => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "'{name}' cannot conform to 'Comparable': only Int and String are Comparable yet"
                        ),
                    ));
                }
                NUMERIC => {
                    return Err(CheckError::at(
                        line,
                        format!("'{name}' cannot conform to 'Numeric': only Int is Numeric yet"),
                    ));
                }
                EQUATABLE => self.check_equatable(ty, name, generic, line)?,
                HASHABLE if !self.hashable(ty) => {
                    return Err(CheckError::at(
                        line,
                        format!("'{name}' cannot conform to 'Hashable': a member cannot be hashed"),
                    ));
                }
                HASHABLE => {}
                _ => self.check_requirements(ty, name, protocol, line)?,
            }
        }
        Ok(())
    }

    pub(super) fn check_equatable(
        &self,
        ty: Ty,
        name: &str,
        generic: bool,
        line: u32,
    ) -> CResult<()> {
        if generic && !matches!(ty, Ty::Struct(_)) {
            return Err(CheckError::at(
                line,
                format!("the generic type '{name}' cannot conform to 'Equatable' yet"),
            ));
        }
        if ty.is_class() || self.has_own_equality(ty) {
            return Ok(());
        }
        if matches!(ty, Ty::Enum(_)) {
            return Ok(());
        }
        if self.enum_of(ty).is_some() {
            if self.payloads_equatable(ty) {
                return Ok(());
            }
            return Err(CheckError::at(
                line,
                format!(
                    "equality is not supported for '{name}': a payload of the enum is not Equatable"
                ),
            ));
        }
        self.equality_leaves(line, ty).map(|_| ())
    }

    fn requirement_args(
        &self,
        ty: Ty,
        owner_generics: usize,
        requirement: &Requirement,
    ) -> Vec<Ty> {
        let mut args = vec![ty];
        args.extend((0..requirement.generics().len()).map(|i| Ty::Param(owner_generics + i)));
        args
    }

    fn bounds_allow(
        &self,
        method: &FuncSig,
        owner_generics: usize,
        requirement: &Requirement,
    ) -> bool {
        (0..requirement.generics().len()).all(|i| {
            let given = requirement
                .bounds()
                .get(i + 1)
                .map_or(&[][..], Vec::as_slice);
            method
                .bounds()
                .get(owner_generics + i)
                .is_none_or(|have| have.iter().all(|protocol| bound_includes(given, protocol)))
        })
    }

    pub(super) fn check_requirements(
        &self,
        ty: Ty,
        name: &str,
        protocol: &str,
        line: u32,
    ) -> CResult<()> {
        let Some(sig) = self.protocols.get(protocol) else {
            return Ok(());
        };
        let owner_generics = self.owner_generics(name);
        for item in sig.associated() {
            let bound = self
                .assoc_id(protocol, item)
                .and_then(|id| self.assoc_binding(ty, id));
            if bound.is_none() {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{name}' does not define the associated type '{item}' of '{protocol}': add 'typealias {item} = ...'"
                    ),
                ));
            }
            if let (Some(id), Some(held)) = (self.assoc_id(protocol, item), bound)
                && !self.has_param(held)
            {
                for required in self.declared_bound_of(id) {
                    if !self.conforms(held, &required) {
                        return Err(CheckError::at(
                            line,
                            format!(
                                "'{name}' binds '{item}' to '{}', which does not conform to '{required}'",
                                self.type_name(held)
                            ),
                        ));
                    }
                }
            }
        }
        for requirement in sig.requirements() {
            let mismatch = |why: &str| {
                CheckError::at(
                    line,
                    format!(
                        "'{name}' does not implement the requirement '{}' of '{protocol}': {why}",
                        requirement.name()
                    ),
                )
            };
            if requirement.name().starts_with("init(") {
                let met =
                    self.initializers(name).iter().any(|init| {
                        self.funcs.get(init).is_some_and(|sig| {
                            sig.params().len() == requirement.params().len()
                                && sig.params().iter().zip(requirement.params()).all(
                                    |(have, want)| {
                                        have.label() == want.label()
                                            && self
                                                .subst(want.ty(), &[ty], &[], line)
                                                .is_ok_and(|wanted| have.ty() == wanted)
                                    },
                                )
                        })
                    });
                if !met {
                    return Err(mismatch("no initializer has these labels and types"));
                }
                continue;
            }
            if ["$sfn_", "$sget_", "$sset_"]
                .iter()
                .any(|prefix| requirement.name().starts_with(prefix))
            {
                let qualified = format!("{name}.{}", requirement.name());
                let method = self
                    .funcs
                    .get(&qualified)
                    .filter(|sig| !sig.has_receiver())
                    .ok_or_else(|| mismatch("the static member is missing"))?;
                let args = self.requirement_args(ty, owner_generics, requirement);
                if method.generics().len() != owner_generics + requirement.generics().len() {
                    return Err(mismatch("the type parameters differ"));
                }
                if !self.bounds_allow(method, owner_generics, requirement) {
                    return Err(mismatch(
                        "a type parameter needs more than the requirement gives",
                    ));
                }
                if method.params().len() != requirement.params().len() {
                    return Err(mismatch("the number of parameters differs"));
                }
                for (have, want) in method.params().iter().zip(requirement.params()) {
                    let wanted = self.subst(want.ty(), &args, &[], line)?;
                    if have.label() != want.label() || have.ty() != wanted {
                        return Err(mismatch("a parameter label or type differs"));
                    }
                }
                if !requirement.name().starts_with("$sset_")
                    && method.ret() != self.subst(requirement.ret(), &args, &[], line)?
                {
                    return Err(mismatch("the result type differs"));
                }
                continue;
            }
            let own = self.resolve_method(ty, requirement.name());
            if own.is_none()
                && let Some((_, field)) = self.stored_property(ty, requirement.name())
            {
                let setter = requirement.name().starts_with("$set_");
                let (want, writable) = if setter {
                    (requirement.params()[0].ty(), true)
                } else {
                    (requirement.ret(), false)
                };
                let want = self.subst(want, &[ty], &[], line)?;
                if field.ty() != want {
                    return Err(mismatch("the type of the property differs"));
                }
                if writable && !field.is_mutable() {
                    return Err(mismatch("the property is a constant but must be settable"));
                }
                continue;
            }
            if own.is_none() && self.extension_method(ty, requirement.name(), &[]).is_some() {
                continue;
            }
            let qualified = own.ok_or_else(|| mismatch("the method is missing"))?;
            let method = self
                .funcs
                .get(&qualified)
                .ok_or_else(|| mismatch("the method is missing"))?;
            let args = self.requirement_args(ty, owner_generics, requirement);
            if method.generics().len() != owner_generics + requirement.generics().len() {
                return Err(mismatch(if requirement.generics().is_empty() {
                    "a generic method cannot satisfy a requirement without type parameters"
                } else {
                    "the type parameters differ"
                }));
            }
            if !self.bounds_allow(method, owner_generics, requirement) {
                return Err(mismatch(
                    "a type parameter needs more than the requirement gives",
                ));
            }
            let given = &method.params()[1..];
            if given.len() != requirement.params().len() {
                return Err(mismatch("the number of parameters differs"));
            }
            for (have, want) in given.iter().zip(requirement.params()) {
                let wanted = self.subst(want.ty(), &args, &[], line)?;
                if have.label() != want.label() || have.ty() != wanted {
                    return Err(mismatch("a parameter label or type differs"));
                }
            }
            if method.ret() != self.subst(requirement.ret(), &args, &[], line)? {
                return Err(mismatch("the result type differs"));
            }
            if method.is_mutating() && !requirement.is_mutating() {
                return Err(mismatch(
                    "the method is mutating but the requirement is not",
                ));
            }
            if requirement.is_mutating() && !method.is_mutating() && !ty.is_class() {
                return Err(mismatch(
                    "the requirement is mutating but the method is not",
                ));
            }
            if requirement.is_mutating() && matches!(ty, Ty::Enum(_)) {
                return Err(mismatch(
                    "an enum without payloads cannot satisfy a mutating requirement yet",
                ));
            }
        }
        Ok(())
    }
}
