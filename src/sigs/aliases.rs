use super::*;

impl Signatures {
    pub fn result_of(&self, value: Ty, line: u32) -> CResult<Ty> {
        let payload = if value == Ty::Void { Ty::Bool } else { value };
        let def = self
            .enum_def_ids
            .get(RESULT)
            .copied()
            .ok_or_else(|| CheckError::at(line, "internal error: no result enum"))?;
        let id = self.instantiate_enum(def, vec![payload], &[], line)?;
        Ok(self.enum_ty(id))
    }

    pub fn result_payload(&self, ty: Ty) -> Option<Ty> {
        if !self.is_result(ty) {
            return None;
        }
        self.origin_of(ty)?.2.first().copied()
    }

    pub fn is_result(&self, ty: Ty) -> bool {
        self.enum_def_ids.get(RESULT).is_some_and(|def| {
            self.origin_of(ty)
                .is_some_and(|(kind, origin, _)| kind == Kind::Enum && origin == *def)
        })
    }

    pub fn resolve_result(&self, ret: Option<&TypeRef>, scope: &Scope, line: u32) -> CResult<Ty> {
        match ret {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Ok(Ty::Void),
            Some(tr) => self.resolve_type(tr, scope, line),
            None => Ok(Ty::Void),
        }
    }

    pub(super) fn is_declared_type(&self, name: &str) -> bool {
        self.struct_def_ids.contains_key(name)
            || self.enum_def_ids.contains_key(name)
            || self.aliases.contains_key(name)
    }

    pub(super) fn register_alias(&mut self, alias: &AliasDecl) -> CResult<()> {
        let name = alias.name();
        if self.struct_def_ids.contains_key(name)
            || self.enum_def_ids.contains_key(name)
            || self.protocols.contains_key(name)
            || Ty::from_builtin_name(name).is_some()
            || name == "Void"
        {
            return Err(CheckError::at(
                alias.line(),
                format!("'{name}' is already the name of a type"),
            ));
        }
        if self
            .aliases
            .insert(name.to_string(), alias.clone())
            .is_some()
        {
            return Err(CheckError::at(
                alias.line(),
                format!("duplicate type alias '{name}'"),
            ));
        }
        Ok(())
    }

    pub(super) fn check_alias_cycles(&self) -> CResult<()> {
        fn mentions(tr: &TypeRef, names: &mut Vec<String>) {
            names.push(tr.name().to_string());
            for arg in tr.args() {
                mentions(arg, names);
            }
        }
        for alias in self.aliases.values() {
            let mut seen: Vec<String> = vec![alias.name().to_string()];
            let mut stack: Vec<&AliasDecl> = vec![alias];
            while let Some(current) = stack.pop() {
                let mut names = Vec::new();
                mentions(current.target(), &mut names);
                for name in names {
                    let context = current.name();
                    let resolved = self.alias_name(&name, context);
                    let Some(target) = resolved.and_then(|n| self.aliases.get(&n)) else {
                        continue;
                    };
                    if target.name() == alias.name() {
                        return Err(CheckError::at(
                            alias.line(),
                            format!("the type alias '{}' refers to itself", alias.name()),
                        ));
                    }
                    if !seen.iter().any(|s| s == target.name()) {
                        seen.push(target.name().to_string());
                        stack.push(target);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn alias_name(&self, name: &str, context: &str) -> Option<String> {
        let scope = [(format!("{CONTEXT_MARK}{context}"), Ty::Void)];
        let found = self
            .qualify(name, &scope)
            .unwrap_or_else(|| name.to_string());
        self.aliases.contains_key(&found).then_some(found)
    }

    pub fn alias_generic_count(&self, name: &str, scope: &Scope) -> usize {
        let found = self
            .qualify(name, scope)
            .unwrap_or_else(|| name.to_string());
        self.aliases
            .get(&found)
            .map_or(0, |alias| alias.generics().len())
    }

    pub fn has_aliases(&self) -> bool {
        !self.aliases.is_empty()
    }

    pub fn alias_target(&self, name: &str, scope: &Scope, args: &[TypeRef]) -> Option<TypeRef> {
        let found = self
            .qualify(name, scope)
            .unwrap_or_else(|| name.to_string());
        let alias = self.aliases.get(&found)?;
        if alias.generics().len() != args.len() {
            return None;
        }
        Some(substitute_type(alias.target(), alias.generics(), args))
    }

    pub fn has_nested_types(&self) -> bool {
        self.nested
    }

    pub fn qualify(&self, name: &str, scope: &Scope) -> Option<String> {
        if !self.nested {
            return None;
        }
        let normalized = name.replace('.', "$");
        for context in scope
            .iter()
            .rev()
            .filter_map(|(entry, _)| entry.strip_prefix(CONTEXT_MARK))
        {
            let mut prefix = context;
            loop {
                let candidate = format!("{prefix}${normalized}");
                if self.is_declared_type(&candidate) {
                    return Some(candidate);
                }
                match prefix.rfind('$') {
                    Some(at) if at > 0 => prefix = &prefix[..at],
                    _ => break,
                }
            }
        }
        (normalized != name && self.is_declared_type(&normalized)).then_some(normalized)
    }
}
