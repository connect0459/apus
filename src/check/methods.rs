use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn static_method_target(
        &self,
        base: &Expr,
        name: &str,
    ) -> Option<(String, Option<Vec<TypeRef>>)> {
        let (path, args) = match base.kind() {
            ExprKind::GenericName {
                name: written,
                type_args,
            } => (written.clone(), Some(type_args.clone())),
            _ => (self.type_path(base)?, None),
        };
        let mut owner = self.sigs.qualify(&path, &self.scope).unwrap_or(path);
        for _ in 0..64 {
            let qualified = format!("{owner}.$sfn_{name}");
            if self.sigs.func(&qualified).is_some() {
                return Some((qualified, args));
            }
            owner = self.sigs.superclass_name(&owner)?.to_string();
        }
        None
    }

    pub(super) fn method_call(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        if let Some((qualified, written)) = self.static_method_target(base, name) {
            return self.call_with(
                line,
                &qualified,
                args,
                expected,
                written.as_deref().or(explicit),
            );
        }
        if let Some(ty) = self.member_type_target(line, base, name)
            && let Some(owner) = self.sigs.owner_name(ty)
        {
            return self.call_with(line, &owner, args, Some(ty), None);
        }
        if let Some(ty) = self.param_static_target(line, base)
            && self
                .sigs
                .find_requirement(&self.bound_of(ty), &format!("$sfn_{name}"))
                .is_some()
        {
            return self.static_witness_call(line, ty, &format!("$sfn_{name}"), args);
        }
        let sigs = self.sigs;
        let picked;
        let name = if sigs.is_overloaded_method(name) {
            let ty = if self.is_super(base) {
                self.super_receiver(line)?.1
            } else {
                self.value(base)?.ty()
            };
            match self.method_member(line, ty, name, args)? {
                Some(member) => {
                    picked = member;
                    picked.as_str()
                }
                None => name,
            }
        } else {
            name
        };
        let (receiver, lookup_ty, dispatching) = if self.is_super(base) {
            let (receiver, parent) = self.super_receiver(line)?;
            (receiver, parent, false)
        } else {
            let receiver = self.value(base)?;
            let ty = receiver.ty();
            if let Ok((_, field)) = self.member_of(line, ty, name)
                && sigs.func_parts(field.ty()).is_some()
            {
                let function = self.field_of(line, receiver, name)?;
                return self.apply_value(line, name, function, None, args);
            }
            if sigs.resolve_method(ty, name).is_none()
                && let Some(getter) = sigs.resolve_method(ty, &format!("$get_{name}"))
                && sigs
                    .func(&getter)
                    .is_some_and(|sig| sigs.func_parts(sig.ret()).is_some())
            {
                let function = self.field_of(line, receiver, name)?;
                return self.apply_value(line, name, function, None, args);
            }
            let extended = (matches!(ty, Ty::Char | Ty::Str)
                || sigs.array_element(ty).is_some()
                || sigs.table_parts(ty).is_some())
                && sigs.resolve_method(ty, name).is_some();
            let fallback = !extended && sigs.extension_method(ty, name, &self.bounds).is_some();
            let missing = |result: &CResult<TExpr>| {
                fallback
                    && result
                        .as_ref()
                        .is_err_and(|e| e.message().contains("has no method"))
            };
            if ty == Ty::Char && !extended {
                let result = self.character_method(line, receiver.clone(), name, args);
                if !missing(&result) {
                    return result;
                }
            } else if ty == Ty::Str && !extended {
                if explicit.is_some() {
                    return Err(CheckError::at(
                        line,
                        "a method of String takes no explicit type arguments",
                    ));
                }
                let result = self.string_method(line, receiver.clone(), name, args);
                if !missing(&result) {
                    return result;
                }
            } else if let Some(elem) = sigs.array_element(ty).filter(|_| !extended) {
                let result = self.array_method(line, base, receiver.clone(), elem, name, args);
                if !missing(&result) {
                    return result;
                }
            } else if let Some(parts) = sigs.table_parts(ty).filter(|_| !extended) {
                let result = self.table_method(line, base, receiver.clone(), parts, name, args);
                if !missing(&result) {
                    return result;
                }
            }
            let requirement_call = matches!(ty, Ty::Param(_) | Ty::Assoc(_))
                || sigs.existential_protocol(ty).is_some();
            if requirement_call && explicit.is_some() {
                return Err(CheckError::at(
                    line,
                    "a protocol requirement takes no explicit type arguments",
                ));
            }
            if matches!(ty, Ty::Param(_) | Ty::Assoc(_)) {
                let bound = self.bound_of(ty);
                if sigs.find_requirement(&bound, name).is_some() {
                    return self.witness_call(line, base, receiver, ty, name, args);
                }
            }
            if let Some(protocol) = sigs.existential_protocol(ty) {
                return self.dispatch_call(line, receiver, &protocol, name, args);
            }
            match self.class_bound(ty) {
                Some(class) => (self.viewed_as_bound(receiver), class, true),
                None => (receiver, ty, true),
            }
        };
        let renamed = if self.is_lazy(lookup_ty) {
            match (name, args.first().and_then(Arg::label)) {
                ("prefix", Some("while")) => Some("prefixWhile"),
                ("drop", Some("while")) => Some("dropWhile"),
                ("first", Some("where")) => Some("firstWhere"),
                ("contains", Some("where")) => Some("containsWhere"),
                _ => None,
            }
        } else {
            None
        };
        let name = renamed.unwrap_or(name);
        let owner = sigs
            .owner_name(lookup_ty)
            .unwrap_or_else(|| self.name_of(lookup_ty));
        let own_method = sigs.resolve_method(lookup_ty, name);
        let via_extension = own_method.is_none();
        let qualified = own_method
            .or_else(|| sigs.extension_method(lookup_ty, name, &self.bounds))
            .ok_or_else(|| {
                if sigs.owner_name(lookup_ty).is_none() && !lookup_ty.is_param_like() {
                    CheckError::at(
                        line,
                        format!("a value of type {} has no methods", self.name_of(lookup_ty)),
                    )
                } else if lookup_ty.is_param_like() {
                    CheckError::at(
                        line,
                        format!(
                            "'{name}' is not a requirement of the constraints of {}",
                            self.name_of(lookup_ty)
                        ),
                    )
                } else {
                    CheckError::at(line, format!("'{owner}' has no method '{name}'"))
                }
            })?;
        let sig = sigs
            .func(&qualified)
            .ok_or_else(|| CheckError::at(line, format!("'{owner}' has no method '{name}'")))?;
        if sig.is_mutating() && !self.is_mutable_variable(base) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot call the mutating method '{name}' on a constant or a temporary value"
                ),
            ));
        }
        let cell = sigs
            .cell_enum(sig.params()[0].ty())
            .map(|_| sig.params()[0].ty());
        let receiver = match cell {
            Some(cell_ty) => self.enum_cell_receiver(line, base, receiver, cell_ty)?,
            None if sig.is_mutating() && crate::sigs::is_basic(lookup_ty) => {
                let target = Expr::new(line, ExprKind::InOut(Box::new(base.clone())));
                self.inout_argument(line, &target)?
            }
            None => receiver,
        };
        let params = &sig.params()[1..];
        let args = &complete_arguments(params, args)[..];
        if args.len() != params.len() {
            return Err(argument_count_error(line, &qualified, params.len(), args));
        }
        let checked = self.check_values(line, sig, params, args, vec![receiver])?;
        let explicit = match explicit {
            Some(given) => {
                let mut all = if via_extension {
                    vec![lookup_ty]
                } else {
                    sigs.type_arguments(lookup_ty)
                };
                let own = sig.generics().len().saturating_sub(all.len());
                all.extend(self.explicit_args(line, &qualified, own, given)?);
                Some(all)
            }
            None => None,
        };
        let call = self.finish_call(line, &qualified, sig, checked, expected, explicit)?;
        let slot =
            if dispatching && lookup_ty.is_class() && sigs.is_overridden_below(lookup_ty, name) {
                sigs.vtable_slot(lookup_ty, name)
            } else {
                None
            };
        Ok(match (call, slot) {
            (TExpr::Call { args, ret, .. }, Some(slot)) => TExpr::VCall { slot, args, ret },
            (other, _) => other,
        })
    }

    pub(super) fn super_member_read(&mut self, line: u32, name: &str) -> CResult<TExpr> {
        let (receiver, parent) = self.super_receiver(line)?;
        let getter = format!("$get_{name}");
        if self.sigs.resolve_method(parent, &getter).is_some() {
            let call = Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(Expr::new(line, ExprKind::Ident(SUPER.to_string()))),
                    name: getter,
                    args: Vec::new(),
                },
            );
            return self.value(&call);
        }
        let (index, field) = self.member_of(line, receiver.ty(), name)?;
        Ok(TExpr::Field {
            base: Box::new(receiver),
            index,
            ty: field.ty(),
        })
    }

    pub(super) fn super_member_assign(
        &mut self,
        line: u32,
        target: &Expr,
        name: &str,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<TStmt> {
        let (_, parent) = self.super_receiver(line)?;
        let setter = format!("$set_{name}");
        if let ExprKind::Member { base, .. } = target.kind()
            && self.sigs.resolve_method(parent, &setter).is_some()
        {
            let new_value = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(target.clone()),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let call = Expr::new(
                line,
                ExprKind::MemberCall {
                    base: base.clone(),
                    name: setter,
                    args: vec![Arg::new(None, new_value)],
                },
            );
            return self.expr_stmt(&call);
        }
        let own = Expr::new(
            line,
            ExprKind::Member {
                base: Box::new(Expr::new(line, ExprKind::Ident("self".to_string()))),
                name: name.to_string(),
            },
        );
        let saved = std::mem::replace(&mut self.raw_assign, true);
        let stored = self.assign(line, &own, op, value);
        self.raw_assign = saved;
        stored
    }

    pub(super) fn in_accessor(&self, prefix: &str, name: &str) -> bool {
        self.name
            .rsplit('.')
            .next()
            .is_some_and(|last| last.strip_prefix(prefix) == Some(name))
    }

    pub(super) fn own_stored_member(&self, ty: Ty, name: &str) -> bool {
        let sigs = self.sigs;
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return false;
        };
        let inherited = match sigs.superclass(ty) {
            Some(Ty::Class(parent)) => sigs.struct_sig(parent).map_or(0, |s| s.members().count()),
            _ => 0,
        };
        sigs.struct_sig(id).is_some_and(|sig| {
            sig.members()
                .skip(inherited)
                .any(|(_, field)| field.name() == name)
        })
    }

    pub(super) fn stores_directly(&self, base: &Expr, ty: Ty, prefix: &str, name: &str) -> bool {
        let accessor = format!("$get_{name}");
        if self.sigs.stored_property(ty, &accessor).is_none() {
            return false;
        }
        let is_self = matches!(base.kind(), ExprKind::Ident(n) if n == "self");
        self.in_accessor(prefix, name)
            || (is_self && self.init_self.is_some() && self.own_stored_member(ty, name))
    }

    pub(super) fn is_super(&self, base: &Expr) -> bool {
        matches!(base.kind(), ExprKind::Ident(name) if name == SUPER && self.lookup(name, base.line()).is_err())
    }

    pub(super) fn super_receiver(&self, line: u32) -> CResult<(TExpr, Ty)> {
        let binding = self.lookup("self", line).map_err(|_| {
            CheckError::at(line, "'super' can only be used inside a method of a class")
        })?;
        let parent = self.sigs.superclass(binding.ty).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'super' needs a superclass, but {} has none",
                    self.name_of(binding.ty)
                ),
            )
        })?;
        Ok((TExpr::Local(binding.local, binding.ty), parent))
    }

    pub(super) fn enum_cell_receiver(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        cell_ty: Ty,
    ) -> CResult<TExpr> {
        let ExprKind::Ident(name) = base.kind() else {
            return Err(CheckError::at(
                line,
                "internal error: a cell needs a variable",
            ));
        };
        if !self.cell_call.allowed || self.cell_call.pending.is_some() {
            return Err(CheckError::at(
                line,
                "a mutating method of an enum must be called as a statement of its own, once per statement",
            ));
        }
        let binding = self.lookup(name, line)?;
        let cell = LocalId::new(self.locals.len());
        self.locals.push(cell_ty);
        let before = TStmt::Let {
            local: cell,
            init: TExpr::StructInit {
                ty: cell_ty,
                args: vec![receiver],
            },
        };
        let after = TStmt::Assign {
            local: binding.local,
            value: TExpr::Field {
                base: Box::new(TExpr::Local(cell, cell_ty)),
                index: 0,
                ty: binding.ty,
            },
        };
        self.cell_call.pending = Some((before, after));
        Ok(TExpr::Local(cell, cell_ty))
    }

    pub(super) fn is_mutable_variable(&mut self, base: &Expr) -> bool {
        match base.kind() {
            ExprKind::Ident(name) => self
                .lookup(name, base.line())
                .is_ok_and(|binding| binding.mutable),
            ExprKind::Member { base: owner, .. } => {
                let through_class = !matches!(owner.kind(), ExprKind::ChainValue)
                    && self.value(owner).is_ok_and(|owner| owner.ty().is_class());
                through_class || self.is_mutable_variable(owner)
            }
            _ => false,
        }
    }

    pub(super) fn alias_callee(
        &self,
        callee: &str,
        explicit: Option<&[TypeRef]>,
    ) -> Option<TypeRef> {
        if !self.sigs.has_aliases() || self.lookup(callee, 0).is_ok() {
            return None;
        }
        self.sigs
            .alias_target(callee, &self.scope, explicit.unwrap_or(&[]))
    }

    pub(super) fn qualified_type(&self, name: &str) -> Option<String> {
        if !self.sigs.has_nested_types() || self.lookup(name, 0).is_ok() {
            return None;
        }
        self.sigs.qualify(name, &self.scope)
    }

    pub(super) fn param_static_target(&self, line: u32, base: &Expr) -> Option<Ty> {
        if let Some(path) = self.type_path(base)
            && let Some((_, ty)) = self.scope.iter().find(|(name, _)| *name == path)
            && ty.is_param_like()
        {
            return Some(*ty);
        }
        if let ExprKind::Ident(name) = base.kind()
            && let Ok(binding) = self.lookup(name, line)
            && let Some(target) = self.sigs.meta_target(binding.ty)
            && target.is_param_like()
        {
            return Some(target);
        }
        None
    }

    pub(super) fn static_witness_call(
        &mut self,
        line: u32,
        ty: Ty,
        requirement_name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let (protocol, requirement) =
            sigs.find_requirement(&bound, requirement_name)
                .ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!(
                            "'{requirement_name}' is not a requirement of {}",
                            self.name_of(ty)
                        ),
                    )
                })?;
        let (checked, method_args, ret) =
            self.requirement_arguments(line, requirement_name, requirement, ty, args)?;
        Ok(TExpr::Witness {
            protocol: protocol.name().to_string(),
            method: requirement_name.to_string(),
            self_ty: ty,
            method_args,
            args: checked,
            ret,
        })
    }

    pub(super) fn type_path(&self, expr: &Expr) -> Option<String> {
        match expr.kind() {
            ExprKind::Ident(name) if self.lookup(name, expr.line()).is_err() => Some(name.clone()),
            ExprKind::Member { base, name } => Some(format!("{}.{name}", self.type_path(base)?)),
            _ => None,
        }
    }

    pub(super) fn member_type_target(&self, line: u32, base: &Expr, name: &str) -> Option<Ty> {
        let path = self.type_path(base)?;
        let owner = self
            .sigs
            .resolve_type(&TypeRef::new(path, Vec::new()), &self.scope, line)
            .ok()?;
        if owner.is_param_like() {
            return None;
        }
        let found = self.sigs.member_type(owner, name)?;
        (found.is_struct() || found.is_class()).then_some(found)
    }

    pub(super) fn nested_type_of(&self, base: &Expr, name: &str) -> Option<String> {
        if !self.sigs.has_nested_types() {
            return None;
        }
        let path = self.type_path(base)?;
        self.sigs.qualify(&format!("{path}.{name}"), &self.scope)
    }
}
