use super::*;

impl Signatures {
    pub(super) fn check_init_override(&self, func: &FuncDecl, owner: &str) -> CResult<()> {
        let line = func.line();
        let (ty, _) = self.member_owner(func, owner)?;
        if !ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("'override' applies only to initializers of a class, not of '{owner}'"),
            ));
        }
        let Some(parent) = self.superclass(ty) else {
            return Err(CheckError::at(
                line,
                format!("'init' is marked 'override', but '{owner}' has no superclass"),
            ));
        };
        let Some(mine) = self.funcs.get(func.name()) else {
            return Ok(());
        };
        let mut current = Some(parent);
        let mut inherited = false;
        while let Some(candidate) = current {
            let Some(name) = self.owner_name(candidate) else {
                break;
            };
            if self.has_init(&name) {
                let args = self.type_arguments(candidate);
                let seen = |ty: Ty| self.subst(ty, &args, &[], line).unwrap_or(ty);
                inherited = self.initializers(&name).iter().any(|init| {
                    self.funcs.get(init).is_some_and(|theirs| {
                        mine.params.len() == theirs.params.len()
                            && mine
                                .params
                                .iter()
                                .zip(&theirs.params)
                                .all(|(a, b)| a.ty == seen(b.ty) && a.label == b.label)
                    })
                });
                break;
            }
            current = self.superclass(candidate);
            inherited = mine.params.is_empty() && current.is_none();
        }
        if inherited {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                format!(
                    "'init' is marked 'override', but no initializer of a superclass of '{owner}' has these parameters"
                ),
            ))
        }
    }

    pub(super) fn check_override(&self, func: &FuncDecl) -> CResult<()> {
        if func.is_init()
            && func.is_override()
            && let Some(owner) = func.owner()
        {
            return self.check_init_override(func, owner);
        }
        let Some(owner) = func
            .owner()
            .filter(|_| !func.is_init() && !func.is_deinit())
        else {
            return Ok(());
        };
        let (ty, _) = self.member_owner(func, owner)?;
        let name = func.name().strip_prefix(owner).map_or("", |n| &n[1..]);
        let inherited = self
            .superclass(ty)
            .and_then(|parent| self.resolve_method(parent, name));
        let line = func.line();
        let own_generics = self.owner_generics(owner);
        let has_own_parameters = self
            .funcs
            .get(func.name())
            .is_some_and(|sig| sig.generics().len() > own_generics);
        if has_own_parameters && (func.is_override() || inherited.is_some()) {
            return Err(CheckError::at(
                line,
                format!("'{name}' has type parameters of its own and cannot be overridden"),
            ));
        }
        match (func.is_override(), inherited) {
            (true, None) => Err(CheckError::at(
                line,
                format!("'{name}' is marked 'override', but no superclass of '{owner}' has it"),
            )),
            (false, Some(_)) if name.starts_with("$set_") => Ok(()),
            (false, Some(_)) => Err(CheckError::at(
                line,
                format!("'{name}' overrides an inherited method: write 'override'"),
            )),
            (true, Some(inherited)) => {
                let (Some(mine), Some(theirs)) =
                    (self.funcs.get(func.name()), self.funcs.get(&inherited))
                else {
                    return Ok(());
                };
                let owner_args = self
                    .superclass(ty)
                    .and_then(|parent| self.resolve_method_owner(parent, name))
                    .map(|(_, owner_ty)| self.type_arguments(owner_ty))
                    .unwrap_or_default();
                let seen = |ty: Ty| self.subst(ty, &owner_args, &[], line).unwrap_or(ty);
                let same = mine.ret == seen(theirs.ret)
                    && mine.params.len() == theirs.params.len()
                    && mine
                        .params
                        .iter()
                        .zip(&theirs.params)
                        .skip(1)
                        .all(|(a, b)| a.ty == seen(b.ty) && a.label == b.label);
                if same {
                    Ok(())
                } else {
                    Err(CheckError::at(
                        line,
                        format!("'{name}' must keep the signature of '{inherited}' to override it"),
                    ))
                }
            }
            (false, None) => Ok(()),
        }
    }

    pub fn is_overloaded_method(&self, base: &str) -> bool {
        self.overloaded_methods.contains(base)
    }

    pub fn method_candidates(
        &self,
        ty: Ty,
        base: &str,
        bound: &[String],
        caller: &[Vec<String>],
    ) -> Vec<MethodCandidate> {
        let prefix = format!("{base}(");
        let mut owners: Vec<String> = Vec::new();
        let mut requirement_protocols: Vec<String> = Vec::new();
        match ty {
            Ty::Param(_) | Ty::Assoc(_) => {
                requirement_protocols
                    .extend(self.protocol_closure(bound).into_iter().map(String::from));
                if let Ty::Param(index) = ty {
                    let declared: &[String] = caller.get(index).map_or(&[], Vec::as_slice);
                    owners.extend(
                        self.protocol_closure(declared)
                            .into_iter()
                            .map(String::from),
                    );
                }
            }
            other => {
                if let Some(protocol) = self.existential_protocol(other) {
                    let members = if protocol == ANY || protocol == ANY_OBJECT {
                        Vec::new()
                    } else {
                        composition_members(&protocol).unwrap_or_else(|| vec![protocol.as_str()])
                    };
                    let names: Vec<String> = members.into_iter().map(String::from).collect();
                    requirement_protocols
                        .extend(self.protocol_closure(&names).into_iter().map(String::from));
                } else {
                    let mut current = Some(other);
                    while let Some(t) = current {
                        owners.extend(self.owner_name(t));
                        current = self.superclass(t);
                    }
                    owners.extend(
                        self.declared_conformances(other, caller)
                            .into_iter()
                            .map(String::from),
                    );
                }
            }
        }
        let mut found: Vec<MethodCandidate> = Vec::new();
        for owner in &owners {
            let owner_prefix = format!("{owner}.{prefix}");
            let mut names: Vec<&String> = self
                .funcs
                .keys()
                .filter(|key| key.starts_with(&owner_prefix))
                .collect();
            names.sort();
            for key in names {
                let sig = &self.funcs[key];
                let member = key[owner.len() + 1..].to_string();
                if sig.has_receiver() && !found.iter().any(|c| c.member == member) {
                    found.push(MethodCandidate {
                        member,
                        params: sig.params()[1..].to_vec(),
                        generics: sig.generics().len(),
                    });
                }
            }
        }
        for protocol in &requirement_protocols {
            let Some(sig) = self.protocols.get(protocol) else {
                continue;
            };
            for requirement in sig.requirements() {
                if requirement.name().starts_with(&prefix)
                    && !found.iter().any(|c| c.member == requirement.name())
                {
                    found.push(MethodCandidate {
                        member: requirement.name().to_string(),
                        params: requirement.params().to_vec(),
                        generics: 0,
                    });
                }
            }
        }
        let required: Vec<String> = found
            .iter()
            .filter(|c| !c.member.contains('['))
            .map(|c| c.member.clone())
            .collect();
        found.retain(|c| {
            c.member
                .split_once('[')
                .is_none_or(|(plain, _)| !required.iter().any(|r| r == plain))
        });
        found
    }

    pub fn function_name(&self, name: &str) -> Option<&String> {
        self.funcs.get_key_value(name).map(|(key, _)| key)
    }

    pub fn overloads(&self, base: &str) -> &[String] {
        self.overloads.get(base).map_or(&[], Vec::as_slice)
    }

    pub fn initializers(&self, owner: &str) -> &[String] {
        self.inits.get(owner).map_or(&[], Vec::as_slice)
    }

    pub fn plain_owner_ty(&self, owner: &str) -> Option<Ty> {
        if let Some(def) = self.struct_def_ids.get(owner).copied() {
            if !self.struct_defs[def].generics().is_empty() {
                return None;
            }
            let id = self.instantiate_struct(def, Vec::new(), &[], 0).ok()?;
            return Some(self.struct_ty(def, id));
        }
        let def = self.enum_def_ids.get(owner).copied()?;
        if !self.enum_defs[def].generics().is_empty() {
            return None;
        }
        let id = self.instantiate_enum(def, Vec::new(), &[], 0).ok()?;
        Some(self.enum_ty(id))
    }

    pub fn extension_initializers(&self, ty: Ty) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (owner, inits) in &self.inits {
            if self.protocols.contains_key(owner)
                && !self.struct_def_ids.contains_key(owner)
                && self.conforms(ty, owner)
            {
                names.extend(inits.iter().cloned());
            }
        }
        names.sort();
        names
    }

    pub fn has_init_in_body(&self, owner: &str) -> bool {
        self.body_inits.contains(owner)
    }

    pub fn has_init(&self, owner: &str) -> bool {
        !self.initializers(owner).is_empty()
    }

    pub fn inherited_member_count(&self, ty: Ty) -> usize {
        match self.superclass(ty) {
            Some(Ty::Class(id)) => self.struct_sig(id).map_or(0, |sig| sig.members().count()),
            _ => 0,
        }
    }

    pub fn inherited_init_owner(&self, ty: Ty) -> Option<String> {
        let mut current = self.superclass(ty);
        while let Some(t) = current {
            let owner = self.owner_name(t)?;
            if self.has_init(&owner) {
                return Some(owner);
            }
            current = self.superclass(t);
        }
        None
    }

    pub fn stored_property(&self, ty: Ty, accessor: &str) -> Option<(usize, FieldSig)> {
        let name = accessor
            .strip_prefix("$get_")
            .or_else(|| accessor.strip_prefix("$set_"))?;
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return None;
        };
        if self.enum_of(ty).is_some() {
            return None;
        }
        let sig = self.struct_sig(id)?;
        let (index, field) = sig.field(name)?;
        Some((index, field.clone()))
    }

    pub(super) fn assoc_extension_method(&self, ty: Ty, name: &str) -> Option<String> {
        self.assoc_bounds(ty).into_iter().find_map(|protocol| {
            let qualified = format!("{protocol}.{name}");
            self.funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
                .then_some(qualified)
        })
    }

    pub fn extension_method(&self, ty: Ty, name: &str, caller: &[Vec<String>]) -> Option<String> {
        let protocols: Vec<&str> = match ty {
            Ty::Param(index) => caller
                .get(index)
                .map(|bound| bound.iter().map(String::as_str).collect())
                .unwrap_or_default(),
            Ty::Assoc(_) => {
                return self.assoc_extension_method(ty, name);
            }
            other => self.declared_conformances(other, caller),
        };
        protocols.into_iter().find_map(|protocol| {
            let qualified = format!("{protocol}.{name}");
            if self
                .funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
            {
                return Some(qualified);
            }
            self.conditional_default(ty, &format!("{qualified}["), caller)
        })
    }

    fn conditional_default(&self, ty: Ty, prefix: &str, caller: &[Vec<String>]) -> Option<String> {
        let mut names: Vec<&String> = self
            .funcs
            .keys()
            .filter(|key| key.starts_with(prefix))
            .collect();
        names.sort();
        let known = !ty.is_param_like();
        let weight = |sig: &FuncSig| {
            sig.fixed().len() * 2
                + sig.bounds().iter().map(Vec::len).sum::<usize>()
                + sig.rewrites().len() * 2
                + sig.projected_bounds().len()
        };
        let mut best: Option<(usize, &String)> = None;
        for name in names {
            let sig = &self.funcs[name];
            if !sig.has_receiver() {
                continue;
            }
            if known {
                let args = [ty];
                if self
                    .unsatisfied_bound(sig.bounds(), &args, caller, &[])
                    .is_some()
                    || self
                        .unsatisfied_projection(sig, &args, caller, &[])
                        .is_some()
                {
                    continue;
                }
            }
            let score = weight(sig);
            if best.is_none_or(|(top, _)| score > top) {
                best = Some((score, name));
            }
        }
        best.map(|(_, name)| name.clone())
    }

    pub fn resolve_method(&self, ty: Ty, name: &str) -> Option<String> {
        let mut current = Some(ty);
        while let Some(t) = current {
            let qualified = format!("{}.{name}", self.owner_name(t)?);
            if self
                .funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
            {
                return Some(qualified);
            }
            current = self.superclass(t);
        }
        None
    }

    pub fn mangled_call(&self, callee: &str, args: &[Ty]) -> String {
        let names: Vec<String> = args.iter().map(|a| self.type_name(*a)).collect();
        format!("{callee}<{}>", names.join(","))
    }

    pub fn deinit_of(&self, class: Ty) -> Option<(String, Vec<Ty>)> {
        let qualified = format!("{}.deinit", self.owner_name(class)?);
        self.funcs.get(&qualified)?;
        Some((qualified, self.type_arguments(class)))
    }

    pub fn deinit_name(&self, class: Ty) -> Option<String> {
        let (qualified, args) = self.deinit_of(class)?;
        Some(if args.is_empty() {
            qualified
        } else {
            self.mangled_call(&qualified, &args)
        })
    }

    pub fn descriptor_name(&self, class: Ty) -> String {
        format!("apus_class_{}", self.type_name(class))
    }

    pub fn resolve_method_owner(&self, ty: Ty, name: &str) -> Option<(String, Ty)> {
        let mut current = Some(ty);
        while let Some(t) = current {
            let qualified = format!("{}.{name}", self.owner_name(t)?);
            if self
                .funcs
                .get(&qualified)
                .is_some_and(FuncSig::has_receiver)
            {
                return Some((qualified, t));
            }
            current = self.superclass(t);
        }
        None
    }

    pub(super) fn virtual_candidates(&self, class: Ty) -> Vec<String> {
        let Some(owner) = self.owner_name(class) else {
            return Vec::new();
        };
        let own_generics = self.owner_generics(&owner);
        let prefix = format!("{owner}.");
        let mut names: Vec<String> = self
            .funcs
            .iter()
            .filter(|(_, sig)| {
                sig.has_receiver() && !sig.is_mutating() && sig.generics().len() == own_generics
            })
            .filter_map(|(name, _)| name.strip_prefix(&prefix))
            .filter(|name| !name.contains('.') && *name != "deinit")
            .map(str::to_string)
            .collect();
        names.sort();
        names
    }

    pub fn vtable_methods(&self, class: Ty) -> Vec<String> {
        let mut chain = Vec::new();
        let mut current = Some(class);
        while let Some(t) = current {
            chain.push(t);
            current = self.superclass(t);
        }
        let mut methods: Vec<String> = Vec::new();
        for t in chain.into_iter().rev() {
            for name in self.virtual_candidates(t) {
                if !methods.contains(&name) {
                    methods.push(name);
                }
            }
        }
        methods
    }

    pub fn vtable_slot(&self, class: Ty, name: &str) -> Option<usize> {
        self.vtable_methods(class)
            .iter()
            .position(|method| method == name)
    }

    pub fn is_overridden_below(&self, class: Ty, name: &str) -> bool {
        let Some((Kind::Struct, def, _)) = self.origin_of(class) else {
            return false;
        };
        (0..self.struct_defs.len()).any(|candidate| {
            if candidate == def || !self.struct_defs[candidate].is_class() {
                return false;
            }
            let mut current = self.struct_defs[candidate].superclass();
            let mut steps = 0;
            while let Some(parent) = current {
                let Some(parent_def) = self.struct_def_ids.get(parent.name()).copied() else {
                    return false;
                };
                if parent_def == def {
                    let method = format!("{}.{name}", self.struct_defs[candidate].name());
                    return self.funcs.get(&method).is_some_and(FuncSig::has_receiver);
                }
                current = self.struct_defs[parent_def].superclass();
                steps += 1;
                if steps > self.struct_defs.len() {
                    return false;
                }
            }
            false
        })
    }

    pub(super) fn owner_instance(
        &self,
        owner: &str,
        args: Vec<Ty>,
        generics: &[String],
        line: u32,
    ) -> CResult<Ty> {
        let scope = scope_of(generics);
        if let Some(def) = self.struct_def_ids.get(owner).copied() {
            let id = self.instantiate_struct(def, args, &scope, line)?;
            Ok(self.struct_ty(def, id))
        } else if let Some(def) = self.enum_def_ids.get(owner).copied() {
            let id = self.instantiate_enum(def, args, &scope, line)?;
            Ok(self.enum_ty(id))
        } else {
            Err(CheckError::at(line, format!("unknown type '{owner}'")))
        }
    }

    pub(super) fn member_owner(&self, func: &FuncDecl, owner: &str) -> CResult<(Ty, Vec<String>)> {
        let line = func.line();
        if let Some(ty) = basic_type(owner) {
            if func.is_deinit() || func.is_override() {
                return Err(CheckError::at(
                    line,
                    format!("a method of '{owner}' cannot be a deinit or an override"),
                ));
            }
            return Ok((ty, Vec::new()));
        }
        if self.protocols.contains_key(owner)
            && !self.struct_def_ids.contains_key(owner)
            && !self.enum_def_ids.contains_key(owner)
        {
            if func.is_mutating() || func.is_deinit() || func.is_override() {
                return Err(CheckError::at(
                    line,
                    format!(
                        "a method of the protocol '{owner}' cannot be mutating or a deinit yet"
                    ),
                ));
            }
            return Ok((Ty::Param(0), vec![SELF_TYPE.to_string()]));
        }
        let (ty, generics) = if let Some(def) = self.struct_def_ids.get(owner).copied() {
            let generics = self.struct_defs[def].generics().to_vec();
            let id =
                self.instantiate_struct(def, identity(&generics), &scope_of(&generics), line)?;
            (self.struct_ty(def, id), generics)
        } else if let Some(def) = self.enum_def_ids.get(owner).copied() {
            let generics = self.enum_defs[def].generics().to_vec();
            let id = self.instantiate_enum(def, identity(&generics), &scope_of(&generics), line)?;
            (self.enum_ty(id), generics)
        } else {
            return Err(CheckError::at(line, format!("unknown type '{owner}'")));
        };
        if func.is_deinit() && !ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("'deinit' applies only to a class, not to '{owner}'"),
            ));
        }
        if func.is_override() && !ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("'override' applies only to methods of a class, not of '{owner}'"),
            ));
        }
        if func.is_mutating() && ty.is_class() && !func.is_setter() {
            return Err(CheckError::at(
                line,
                format!("a method of the class '{owner}' cannot be mutating"),
            ));
        }
        Ok((ty, generics))
    }

    pub fn method_names(&self, ty: Ty) -> Vec<String> {
        let mut names = Vec::new();
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some(owner) = self.owner_name(t) {
                let prefix = format!("{owner}.");
                names.extend(
                    self.funcs
                        .iter()
                        .filter(|(_, sig)| sig.has_receiver())
                        .filter_map(|(name, _)| name.strip_prefix(&prefix).map(str::to_string)),
                );
            }
            current = self.superclass(t);
        }
        names
    }

    pub fn owner_name(&self, ty: Ty) -> Option<String> {
        let basic = match ty {
            Ty::Int => Some("Int"),
            Ty::Double => Some("Double"),
            Ty::Bool => Some("Bool"),
            Ty::Str => Some("String"),
            Ty::Char => Some("Character"),
            _ => None,
        };
        if let Some(name) = basic {
            return Some(name.to_string());
        }
        let (kind, def, _) = self.origin_of(ty)?;
        Some(match kind {
            Kind::Struct => self.struct_defs[def].name().to_string(),
            Kind::Enum => self.enum_defs[def].name().to_string(),
        })
    }
}
