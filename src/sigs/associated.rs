use super::*;

impl Signatures {
    pub(super) fn assoc_id(&self, protocol: &str, name: &str) -> Option<usize> {
        self.assoc_types
            .iter()
            .position(|(p, n)| p == protocol && n == name)
    }

    pub fn scope_for(&self, generics: &[String], bounds: &[Vec<String>]) -> Vec<(String, Ty)> {
        let mut scope = scope_of(generics);
        for (index, name) in generics.iter().enumerate() {
            for protocol in bounds.get(index).map_or(&[][..], Vec::as_slice) {
                let Some(sig) = self.protocols.get(protocol) else {
                    continue;
                };
                for item in sig.associated() {
                    if let Some(id) = self.assoc_id(protocol, item) {
                        let path = format!("{name}.{item}");
                        self.push_projection(&mut scope, &path, Ty::Param(index), &[id]);
                    }
                }
                push_element_alias(&mut scope, name, protocol);
            }
        }
        scope
    }

    pub(super) fn push_projection(
        &self,
        scope: &mut Vec<(String, Ty)>,
        path: &str,
        base: Ty,
        ids: &[usize],
    ) {
        let projected = match base {
            Ty::Param(p) => Some(Ty::assoc_path(p, ids)),
            other => self.project(other, ids, 0).ok(),
        };
        let Some(projected) = projected else { return };
        scope.push((path.to_string(), projected));
        if ids.len() >= Ty::MAX_ASSOC_DEPTH {
            return;
        }
        let Some(last) = ids.last() else { return };
        for protocol in self.declared_bound_of(*last) {
            let Some(sig) = self.protocols.get(&protocol) else {
                continue;
            };
            for item in sig.associated() {
                if let Some(id) = self.assoc_id(&protocol, item) {
                    let mut deeper = ids.to_vec();
                    deeper.push(id);
                    self.push_projection(scope, &format!("{path}.{item}"), base, &deeper);
                }
            }
        }
    }

    pub(super) fn declared_bound_of(&self, id: usize) -> Vec<String> {
        let Some((protocol, name)) = self.assoc_types.get(id) else {
            return Vec::new();
        };
        let Some(sig) = self.protocols.get(protocol) else {
            return Vec::new();
        };
        let Some(position) = sig.associated.iter().position(|n| n == name) else {
            return Vec::new();
        };
        let own = sig
            .associated_bounds
            .get(position)
            .cloned()
            .unwrap_or_default();
        self.expanded_bound(&own)
    }

    pub fn assoc_bounds(&self, ty: Ty) -> Vec<String> {
        let Ty::Assoc(packed) = ty else {
            return Vec::new();
        };
        let (_, ids) = Ty::assoc_parts(packed);
        ids.last()
            .map_or_else(Vec::new, |id| self.declared_bound_of(*id))
    }

    pub(super) fn type_scope(
        &self,
        owner: &str,
        decl_generics: &[String],
        bounds: &[Vec<String>],
        args: &[Ty],
    ) -> Vec<(String, Ty)> {
        let mut scope: Vec<(String, Ty)> = decl_generics
            .iter()
            .cloned()
            .zip(args.iter().copied())
            .collect();
        scope.push((format!("{CONTEXT_MARK}{owner}"), Ty::Void));
        for (index, name) in decl_generics.iter().enumerate() {
            let Some(arg) = args.get(index) else { continue };
            for protocol in bounds.get(index).map_or(&[][..], Vec::as_slice) {
                let Some(sig) = self.protocols.get(protocol) else {
                    continue;
                };
                for item in sig.associated() {
                    let Some(id) = self.assoc_id(protocol, item) else {
                        continue;
                    };
                    let path = format!("{name}.{item}");
                    self.push_projection(&mut scope, &path, *arg, &[id]);
                }
                push_element_alias(&mut scope, name, protocol);
            }
        }
        for (name, alias) in self.owner_aliases(owner) {
            if let Ok(ty) = self.resolve_type(alias, &scope, 0) {
                scope.push((name.clone(), ty));
            }
        }
        scope
    }

    pub fn assoc_binding(&self, ty: Ty, id: usize) -> Option<Ty> {
        let (_, name) = self.assoc_types.get(id)?;
        self.member_type(ty, name)
    }

    pub fn member_type(&self, ty: Ty, name: &str) -> Option<Ty> {
        if ty == Ty::Str
            && let Some((_, _, alias)) = self
                .builtin_aliases
                .iter()
                .find(|(owner, alias_name, _)| owner == "String" && alias_name == name)
        {
            return self.resolve_type(alias, &[], 0).ok();
        }
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some((kind, def, args)) = self.origin_of(t) {
                let (generics, aliases) = match kind {
                    Kind::Struct => (
                        self.struct_defs[def].generics(),
                        self.struct_defs[def].aliases(),
                    ),
                    Kind::Enum => (
                        self.enum_defs[def].generics(),
                        self.enum_defs[def].aliases(),
                    ),
                };
                let declared = self
                    .builtin_aliases
                    .iter()
                    .filter(|(owner, _, _)| {
                        matches!(kind, Kind::Struct) && *owner == self.struct_defs[def].name()
                    })
                    .map(|(_, alias_name, alias)| (alias_name, alias));
                let found = aliases
                    .iter()
                    .map(|(n, alias)| (n, alias))
                    .chain(declared)
                    .find(|(n, _)| *n == name);
                if let Some((_, alias)) = found {
                    let mut scope: Vec<(String, Ty)> =
                        generics.iter().cloned().zip(args.iter().copied()).collect();
                    for _ in 0..aliases.len() {
                        for (sibling, target) in aliases {
                            if sibling != name
                                && !scope.iter().any(|(known, _)| known == sibling)
                                && let Ok(ty) = self.resolve_type(target, &scope, 0)
                            {
                                scope.push((sibling.clone(), ty));
                            }
                        }
                    }
                    return self.resolve_type(alias, &scope, 0).ok();
                }
                if let Some(index) = generics.iter().position(|g| g == name) {
                    return args.get(index).copied();
                }
            }
            current = self.superclass(t);
        }
        None
    }

    pub fn member_scope(
        &self,
        context: &str,
        owner: Option<&str>,
        generics: &[String],
        bounds: &[Vec<String>],
        fixed: &[(usize, Ty)],
        line: u32,
    ) -> CResult<Vec<(String, Ty)>> {
        let mut scope = self.scope_for(generics, bounds);
        if owner.is_some_and(|o| self.protocols.contains_key(o)) {
            let bare: Vec<(String, Ty)> = scope
                .iter()
                .filter_map(|(name, ty)| {
                    let rest = name.strip_prefix("Self.")?;
                    Some((rest.to_string(), *ty))
                })
                .collect();
            scope.extend(bare);
        }
        scope.push((
            format!("{CONTEXT_MARK}{}", context.replace('.', "$")),
            Ty::Void,
        ));
        if let Some(owner) = owner {
            scope.push((format!("{SELF_MARK}{}", owner.replace('.', "$")), Ty::Void));
        }
        for (index, ty) in fixed {
            if let Some(entry) = scope.iter_mut().find(|(name, _)| *name == generics[*index]) {
                entry.1 = *ty;
            }
        }
        let aliases = owner.map_or(&[][..], |owner| self.owner_aliases(owner));
        for (name, alias) in aliases {
            let ty = self.resolve_type(alias, &scope, line)?;
            scope.push((name.clone(), ty));
        }
        Ok(scope)
    }

    pub(super) fn owner_aliases(&self, owner: &str) -> &[(String, TypeRef)] {
        if let Some(def) = self.struct_def_ids.get(owner) {
            self.struct_defs[*def].aliases()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            self.enum_defs[*def].aliases()
        } else {
            &[]
        }
    }

    pub fn protocol(&self, name: &str) -> Option<&ProtocolSig> {
        self.protocols.get(name)
    }

    pub(super) fn declared_conformances(&self, ty: Ty, caller: &[Vec<String>]) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        let mut current = Some(ty);
        while let Some(t) = current {
            if let Some((kind, def, args)) = self.origin_of(t) {
                let (declared, type_name, generics) = match kind {
                    Kind::Struct => {
                        let decl = &self.struct_defs[def];
                        (decl.conformances(), decl.name(), decl.generics())
                    }
                    Kind::Enum => {
                        let decl = &self.enum_defs[def];
                        (decl.conformances(), decl.name(), decl.generics())
                    }
                };
                names.extend(self.protocol_closure(declared));
                for conditional in &self.conditional {
                    if conditional.type_name == type_name
                        && self.condition_holds(generics, &conditional.requirements, &args, caller)
                    {
                        names.extend(self.protocol_closure(&conditional.conformances));
                    }
                }
            }
            current = self.superclass(t);
        }
        for (basic, declared, _) in &self.primitive_conformances {
            if *basic == ty {
                names.extend(self.protocol_closure(declared));
            }
        }
        names
    }
}

pub(super) fn infer_associated_types(decls: &mut [Decl]) {
    let protocols: HashMap<String, ProtocolDecl> = decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Protocol(p) => Some((p.name().to_string(), p.clone())),
            _ => None,
        })
        .collect();
    let methods: Vec<FuncDecl> = decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Func(f) if f.owner().is_some() => Some(f.clone()),
            _ => None,
        })
        .collect();
    for decl in decls.iter_mut() {
        match decl {
            Decl::Struct(s) => {
                let inferred = inferred_aliases(
                    s.name(),
                    s.generics(),
                    s.conformances(),
                    s.aliases(),
                    &protocols,
                    &methods,
                );
                if !inferred.is_empty() {
                    let mut aliases = s.aliases().to_vec();
                    aliases.extend(inferred);
                    *s = s.clone().with_aliases(aliases);
                }
            }
            Decl::Enum(e) => {
                let inferred = inferred_aliases(
                    e.name(),
                    e.generics(),
                    e.conformances(),
                    e.aliases(),
                    &protocols,
                    &methods,
                );
                if !inferred.is_empty() {
                    let mut aliases = e.aliases().to_vec();
                    aliases.extend(inferred);
                    *e = e.clone().with_aliases(aliases);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn inferred_aliases(
    owner: &str,
    generics: &[String],
    conformances: &[String],
    declared: &[(String, TypeRef)],
    protocols: &HashMap<String, ProtocolDecl>,
    methods: &[FuncDecl],
) -> Vec<(String, TypeRef)> {
    let mut found: Vec<(String, TypeRef)> = Vec::new();
    let mut pending: Vec<&str> = conformances.iter().map(String::as_str).collect();
    let mut seen: Vec<&str> = Vec::new();
    while let Some(name) = pending.pop() {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let Some(protocol) = protocols.get(name) else {
            continue;
        };
        pending.extend(protocol.inherited().iter().map(String::as_str));
        for item in protocol.associated() {
            if declared.iter().chain(&found).any(|(n, _)| n == item) {
                continue;
            }
            let binding = protocol.requirements().iter().find_map(|requirement| {
                methods
                    .iter()
                    .filter(|m| m.owner() == Some(owner))
                    .filter(|m| {
                        m.name().rsplit('.').next() == requirement.name().rsplit('.').next()
                            && m.params().len() == requirement.params().len()
                    })
                    .find_map(|method| {
                        let mut bound = None;
                        let pairs = requirement
                            .params()
                            .iter()
                            .zip(method.params())
                            .filter(|(r, m)| r.label() == m.label())
                            .map(|(r, m)| (r.ty(), m.ty()))
                            .chain(requirement.ret().zip(method.ret()));
                        for (pattern, actual) in pairs {
                            match_associated(pattern, actual, item, &mut bound);
                        }
                        bound
                    })
            });
            let binding = binding.or_else(|| {
                protocol
                    .associated_default(item)
                    .map(|default| replacing_self(default, owner))
            });
            if let Some(binding) = binding {
                found.push((item.clone(), with_own_parameters(&binding, owner, generics)));
            }
        }
    }
    found
}

fn replacing_self(ty: &TypeRef, owner: &str) -> TypeRef {
    if ty.name() == "Self" && ty.args().is_empty() {
        return TypeRef::new(owner.to_string(), Vec::new());
    }
    let args = ty
        .args()
        .iter()
        .map(|arg| replacing_self(arg, owner))
        .collect();
    TypeRef::new(ty.name().to_string(), args)
}

pub(super) fn match_associated(
    pattern: &TypeRef,
    actual: &TypeRef,
    item: &str,
    bound: &mut Option<TypeRef>,
) {
    if pattern.name() == item && pattern.args().is_empty() {
        if bound.is_none() {
            *bound = Some(actual.clone());
        }
    } else if pattern.name() == actual.name() && pattern.args().len() == actual.args().len() {
        for (p, a) in pattern.args().iter().zip(actual.args()) {
            match_associated(p, a, item, bound);
        }
    }
}

pub(super) fn with_own_parameters(ty: &TypeRef, owner: &str, generics: &[String]) -> TypeRef {
    if ty.name() == owner && ty.args().is_empty() && !generics.is_empty() {
        let args = generics
            .iter()
            .map(|g| TypeRef::new(g.clone(), Vec::new()))
            .collect();
        return TypeRef::new(owner.to_string(), args);
    }
    let args = ty
        .args()
        .iter()
        .map(|a| with_own_parameters(a, owner, generics))
        .collect();
    TypeRef::new(ty.name().to_string(), args)
}

fn push_element_alias(scope: &mut Vec<(String, Ty)>, name: &str, protocol: &str) {
    if protocol != SEQUENCE {
        return;
    }
    let path = format!("{name}.Iterator.Element");
    if let Some(element) = scope.iter().find(|(p, _)| *p == path).map(|(_, ty)| *ty) {
        scope.push((format!("{name}.Element"), element));
    }
}
