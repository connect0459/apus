use super::*;

impl Signatures {
    pub fn owner_generics(&self, owner: &str) -> usize {
        if let Some(def) = self.struct_def_ids.get(owner) {
            self.struct_defs[*def].generics().len()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            self.enum_defs[*def].generics().len()
        } else if self.protocols.contains_key(owner) {
            1
        } else {
            0
        }
    }

    pub(super) fn owner_bounds(&self, owner: &str) -> Vec<Vec<String>> {
        if let Some(def) = self.struct_def_ids.get(owner) {
            let decl = &self.struct_defs[*def];
            (0..decl.generics().len())
                .map(|i| self.expanded_bound(decl.bound(i)))
                .collect()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            let decl = &self.enum_defs[*def];
            (0..decl.generics().len())
                .map(|i| self.expanded_bound(decl.bound(i)))
                .collect()
        } else if self.protocols.contains_key(owner) {
            vec![self.expanded_bound(&[owner.to_string()])]
        } else {
            Vec::new()
        }
    }

    pub fn resolve_type(&self, tr: &TypeRef, scope: &Scope, line: u32) -> CResult<Ty> {
        let name = tr.name();
        let args_given = !tr.args().is_empty();
        if name == "inout"
            && let [inner] = tr.args()
        {
            return Ok(self.cell_of(self.resolve_type(inner, scope, line)?));
        }
        if name == "->" || name == "->throws" {
            let Some((ret, params)) = tr.args().split_last() else {
                return Err(CheckError::at(line, "a function type needs a result type"));
            };
            let params = params
                .iter()
                .map(|p| self.resolve_type(p, scope, line))
                .collect::<CResult<Vec<_>>>()?;
            let ret = if ret.name() == "Void" && ret.args().is_empty() {
                Ty::Void
            } else {
                self.resolve_type(ret, scope, line)?
            };
            let ret = if name == "->throws" {
                self.result_of(ret, line)?
            } else {
                ret
            };
            return Ok(self.func_ty(params, ret));
        }
        if let Some(rest) = name.strip_prefix("$Tuple") {
            let labels: Vec<Option<String>> = match rest.split_once('(') {
                Some((_, labels)) => labels
                    .trim_end_matches(')')
                    .split(',')
                    .map(|l| (!l.is_empty()).then(|| l.to_string()))
                    .collect(),
                None => vec![None; tr.args().len()],
            };
            let elements = tr
                .args()
                .iter()
                .map(|arg| self.resolve_type(arg, scope, line))
                .collect::<CResult<Vec<_>>>()?;
            return self.tuple_of_labeled(elements, &labels, line);
        }
        if let Some((_, ty)) = scope.iter().find(|(n, _)| n == name) {
            return self.reject_args(args_given, name, line).map(|()| *ty);
        }
        if let Some(ty) = Ty::from_builtin_name(name) {
            return self.reject_args(args_given, name, line).map(|()| ty);
        }
        if name == "Void" {
            return self.reject_args(args_given, name, line).map(|()| Ty::Void);
        }
        if name == "AnyClass" && !self.struct_def_ids.contains_key(name) {
            self.reject_args(args_given, name, line)?;
            let object = self.existential(ANY_OBJECT, line)?;
            return self.meta_of(object);
        }
        let qualified = self.qualify(name, scope);
        let name = qualified.as_deref().unwrap_or(name);
        if let Some(alias) = self.aliases.get(name) {
            let args = self.resolve_args(tr, alias.generics().len(), scope, line)?;
            let mut inner: Vec<(String, Ty)> = alias.generics().iter().cloned().zip(args).collect();
            inner.push((format!("{CONTEXT_MARK}{}", alias.name()), Ty::Void));
            let depth = {
                let mut instances = self.instances.borrow_mut();
                instances.alias_depth += 1;
                instances.alias_depth
            };
            let resolved = if depth > ALIAS_DEPTH_LIMIT {
                Err(CheckError::at(
                    line,
                    format!("the type alias '{name}' is expanded too deeply"),
                ))
            } else {
                self.resolve_type(alias.target(), &inner, line)
            };
            self.instances.borrow_mut().alias_depth -= 1;
            return resolved;
        }
        if let Some(def) = self.struct_def_ids.get(name).copied() {
            let own = self
                .own_parameters(tr, name, self.struct_defs[def].generics(), scope)
                .or_else(|| {
                    self.outer_parameters(tr, name, self.struct_defs[def].generics(), scope)
                });
            let tr = own.as_ref().unwrap_or(tr);
            let args =
                self.resolve_args(tr, self.struct_defs[def].generics().len(), scope, line)?;
            let id = self.instantiate_struct(def, args, scope, line)?;
            return Ok(self.struct_ty(def, id));
        }
        if let Some(def) = self.enum_def_ids.get(name).copied() {
            let own = self
                .own_parameters(tr, name, self.enum_defs[def].generics(), scope)
                .or_else(|| self.outer_parameters(tr, name, self.enum_defs[def].generics(), scope));
            let tr = own.as_ref().unwrap_or(tr);
            let args = self.resolve_args(tr, self.enum_defs[def].generics().len(), scope, line)?;
            let id = self.instantiate_enum(def, args, scope, line)?;
            return Ok(self.enum_ty(id));
        }
        if self.is_protocol_type(name) {
            let primary = self
                .protocols
                .get(name)
                .is_some_and(|sig| !sig.associated().is_empty());
            if !primary {
                self.reject_args(args_given, name, line)?;
            }
            return self.existential(name, line);
        }
        if let Some(members) = composition_members(name) {
            for member in members {
                self.require_bound(member, line)?;
            }
        }
        if let Some((head, member)) = name.rsplit_once('.')
            && let Ok(owner) = self.resolve_type(
                &TypeRef::new(head.to_string(), tr.args().to_vec()),
                scope,
                line,
            )
            && !owner.is_param_like()
            && let Some(found) = self.member_type(owner, member)
        {
            return Ok(found);
        }
        Err(CheckError::at(line, format!("unknown type '{name}'")))
    }

    pub(super) fn own_parameters(
        &self,
        tr: &TypeRef,
        name: &str,
        generics: &[String],
        scope: &Scope,
    ) -> Option<TypeRef> {
        let inside = scope
            .iter()
            .any(|(entry, _)| entry.strip_prefix(SELF_MARK) == Some(name));
        let bound = generics
            .iter()
            .all(|g| scope.iter().any(|(entry, _)| entry == g));
        (tr.args().is_empty() && !generics.is_empty() && inside && bound).then(|| {
            let args = generics
                .iter()
                .map(|g| TypeRef::new(g.clone(), Vec::new()))
                .collect();
            TypeRef::new(tr.name().to_string(), args)
        })
    }

    pub(super) fn outer_count(&self, name: &str, generics: &[String]) -> usize {
        let Some((owner, _)) = name.rsplit_once('$') else {
            return 0;
        };
        let owner_generics = if let Some(def) = self.struct_def_ids.get(owner) {
            self.struct_defs[*def].generics()
        } else if let Some(def) = self.enum_def_ids.get(owner) {
            self.enum_defs[*def].generics()
        } else {
            return 0;
        };
        if !owner_generics.is_empty() && generics.starts_with(owner_generics) {
            owner_generics.len()
        } else {
            0
        }
    }

    pub(super) fn outer_parameters(
        &self,
        tr: &TypeRef,
        name: &str,
        generics: &[String],
        scope: &Scope,
    ) -> Option<TypeRef> {
        let outer = self.outer_count(name, generics);
        let named_in_scope = generics[..outer]
            .iter()
            .all(|g| scope.iter().any(|(entry, _)| entry == g));
        (outer > 0 && tr.args().len() + outer == generics.len() && named_in_scope).then(|| {
            let mut args: Vec<TypeRef> = generics[..outer]
                .iter()
                .map(|g| TypeRef::new(g.clone(), Vec::new()))
                .collect();
            args.extend(tr.args().iter().cloned());
            TypeRef::new(tr.name().to_string(), args)
        })
    }

    pub fn with_outer_arguments(
        &self,
        name: &str,
        given: &[TypeRef],
        scope: &Scope,
    ) -> Option<Vec<TypeRef>> {
        let generics = if let Some(def) = self.struct_def_ids.get(name) {
            self.struct_defs[*def].generics()
        } else {
            let def = self.enum_def_ids.get(name)?;
            self.enum_defs[*def].generics()
        };
        self.outer_parameters(
            &TypeRef::new(name.to_string(), given.to_vec()),
            name,
            generics,
            scope,
        )
        .map(|completed| completed.args().to_vec())
    }

    pub(super) fn reject_args(&self, args_given: bool, name: &str, line: u32) -> CResult<()> {
        if args_given {
            Err(CheckError::at(
                line,
                format!("'{name}' does not take type arguments"),
            ))
        } else {
            Ok(())
        }
    }

    pub(super) fn resolve_args(
        &self,
        tr: &TypeRef,
        expected: usize,
        scope: &Scope,
        line: u32,
    ) -> CResult<Vec<Ty>> {
        if tr.args().len() != expected {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}' expects {expected} type argument(s), but {} were given",
                    tr.name(),
                    tr.args().len()
                ),
            ));
        }
        tr.args()
            .iter()
            .map(|arg| self.resolve_type(arg, scope, line))
            .collect()
    }

    pub fn instance_name(&self, base: &str, args: &[Ty], scope: &Scope) -> String {
        if args.is_empty() {
            return base.to_string();
        }
        let names: Vec<String> = args.iter().map(|a| self.display(*a, scope)).collect();
        format!("{base}<{}>", names.join(","))
    }
}
