use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn computed_read(
        &mut self,
        line: u32,
        base: &TExpr,
        name: &str,
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let getter = format!("$get_{name}");
        let reads_storage = matches!(base, TExpr::Local(local, _)
            if self.lookup("self", 0).is_ok_and(|b| b.local == *local));
        if reads_storage
            && sigs.stored_property(base.ty(), &getter).is_some()
            && (self.in_accessor("$get_", name)
                || (self.init_self.is_some() && self.own_stored_member(base.ty(), name)))
        {
            return Ok(None);
        }
        let own = sigs.resolve_method(base.ty(), &getter);
        let inherited = if own.is_none() && !self.property_requirement(base.ty(), &getter) {
            sigs.extension_method(base.ty(), &getter, &self.bounds)
        } else {
            None
        };
        let Some(qualified) = own.or(inherited) else {
            if !self.property_requirement(base.ty(), &getter) {
                return Ok(None);
            }
            let placeholder = Expr::new(line, ExprKind::Ident("$property".to_string()));
            let read = match base.ty() {
                ty @ (Ty::Param(_) | Ty::Assoc(_)) => {
                    self.witness_call(line, &placeholder, base.clone(), ty, &getter, &[])?
                }
                other => {
                    let protocol = sigs.existential_protocol(other).unwrap_or_default();
                    self.dispatch_call(line, base.clone(), &protocol, &getter, &[])?
                }
            };
            return Ok(Some(read));
        };
        let sig = sigs
            .func(&qualified)
            .ok_or_else(|| CheckError::at(line, format!("'{name}' has no getter")))?;
        let checked = self.check_values(line, sig, &sig.params()[1..], &[], vec![base.clone()])?;
        let call = self.finish_call(line, &qualified, sig, checked, None, None)?;
        let slot = if base.ty().is_class() && sigs.is_overridden_below(base.ty(), &getter) {
            sigs.vtable_slot(base.ty(), &getter)
        } else {
            None
        };
        Ok(Some(match (call, slot) {
            (TExpr::Call { args, ret, .. }, Some(slot)) => TExpr::VCall { slot, args, ret },
            (other, _) => other,
        }))
    }

    pub(super) fn bound_of(&self, ty: Ty) -> Vec<String> {
        match ty {
            Ty::Param(index) => self.bounds.get(index).cloned().unwrap_or_default(),
            Ty::Assoc(_) => {
                let mut bound = self.sigs.assoc_bounds(ty);
                for (assoc, more) in &self.extra_bounds {
                    if *assoc == ty {
                        bound.extend(more.iter().cloned());
                    }
                }
                bound
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn class_bound(&self, ty: Ty) -> Option<Ty> {
        let Ty::Param(index) = ty else { return None };
        let bound = self.bounds.get(index)?;
        bound.iter().find_map(|name| self.sigs.class_named(name))
    }

    pub(super) fn viewed_as_bound(&self, value: TExpr) -> TExpr {
        match self.class_bound(value.ty()) {
            Some(class) => TExpr::Retag(Box::new(value), class),
            None => value,
        }
    }

    pub(super) fn property_requirement(&self, ty: Ty, accessor: &str) -> bool {
        let sigs = self.sigs;
        match ty {
            Ty::Param(_) | Ty::Assoc(_) => sigs
                .find_requirement(&self.bound_of(ty), accessor)
                .is_some(),
            other => sigs.existential_protocol(other).is_some_and(|protocol| {
                let own = [protocol];
                sigs.protocol_closure(&own).into_iter().any(|name| {
                    sigs.protocol(name)
                        .is_some_and(|p| p.requirement(accessor).is_some())
                })
            }),
        }
    }

    pub(super) fn implicit_computed_read(
        &mut self,
        line: u32,
        name: &str,
    ) -> CResult<Option<TExpr>> {
        let Ok(receiver) = self.lookup("self", line) else {
            return Ok(None);
        };
        let base = TExpr::Local(receiver.local, receiver.ty);
        self.computed_read(line, &base, name)
    }

    pub(super) fn static_getter(&self, base: &Expr, name: &str) -> Option<String> {
        let ExprKind::Ident(owner) = base.kind() else {
            return None;
        };
        if self.lookup(owner, base.line()).is_ok() {
            return None;
        }
        let mut current = owner.as_str();
        for _ in 0..64 {
            let qualified = format!("{current}.$sget_{name}");
            if self.sigs.func(&qualified).is_some() {
                return Some(qualified);
            }
            current = self.sigs.superclass_name(current)?;
        }
        None
    }

    pub(super) fn static_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Member { base, name } = target.kind() else {
            return Ok(None);
        };
        let Some(getter) = self.static_getter(base, name) else {
            return Ok(None);
        };
        let setter = getter.replace(".$sget_", ".$sset_");
        if self.sigs.func(&setter).is_none() {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a get-only property"),
            ));
        }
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
        let call = self.call(line, &setter, &[Arg::new(None, new_value)], None)?;
        Ok(Some(TStmt::Eval(call)))
    }

    pub(super) fn property_target(&mut self, line: u32, target: &Expr) -> Option<(Expr, String)> {
        match target.kind() {
            ExprKind::Member { base, name } => Some(((**base).clone(), name.clone())),
            ExprKind::Ident(name) if self.lookup(name, line).is_err() => Some((
                Expr::new(line, ExprKind::Ident("self".to_string())),
                name.clone(),
            )),
            _ => None,
        }
    }

    pub(super) fn observed_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        if self.raw_assign {
            return Ok(None);
        }
        let Some((base, name)) = self.property_target(line, target) else {
            return Ok(None);
        };
        let Ok(subject) = self.value(&base) else {
            return Ok(None);
        };
        let sigs = self.sigs;
        let will_name = format!("$willSet_{name}");
        let did_name = format!("$didSet_{name}");
        let will = sigs.resolve_method(subject.ty(), &will_name).is_some();
        let did = sigs.resolve_method(subject.ty(), &did_name).is_some();
        if !will && !did {
            return Ok(None);
        }
        let setter_name = format!("$set_{name}");
        if sigs.resolve_method(subject.ty(), &setter_name).is_some()
            && sigs
                .stored_property(subject.ty(), &format!("$get_{name}"))
                .is_some()
            && !self.in_accessor("$set_", &name)
        {
            return Ok(None);
        }
        let in_observer = self
            .name
            .rsplit('.')
            .next()
            .is_some_and(|last| last == will_name || last == did_name);
        let initializing =
            matches!(base.kind(), ExprKind::Ident(v) if v == "self") && self.init_self.is_some();
        if in_observer || initializing {
            return Ok(None);
        }
        let (_, field) = self.member_of(line, subject.ty(), &name)?;
        let number = self.counter.get();
        self.counter.set(number + 1);
        let new_name = format!("$new{number}");
        let old_name = format!("$old{number}");
        let named = |text: &str| Expr::new(line, ExprKind::Ident(text.to_string()));
        let new_expr = match op {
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
        let mut stmts = Vec::new();
        self.expected = Some(field.ty());
        let computed = self.value(&new_expr)?;
        let computed = self.coerce(line, field.ty(), computed)?;
        let local = self.declare(line, &new_name, field.ty(), false)?;
        stmts.push(TStmt::Let {
            local,
            init: computed,
        });
        let call = |method: &str, argument: &str, base: &Expr| {
            Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(base.clone()),
                    name: method.to_string(),
                    args: vec![Arg::new(None, named(argument))],
                },
            )
        };
        if will {
            stmts.push(self.expr_stmt(&call(&will_name, &new_name, &base))?);
        }
        if did {
            let read = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(base.clone()),
                    name: name.clone(),
                },
            );
            stmts.push(self.stmt(&Stmt::new(
                line,
                StmtKind::Let {
                    name: old_name.clone(),
                    mutable: false,
                    ty: None,
                    init: Some(read),
                },
            ))?);
        }
        let saved = std::mem::replace(&mut self.raw_assign, true);
        let stored = self.assign(line, target, None, &named(&new_name));
        self.raw_assign = saved;
        stmts.push(stored?);
        if did {
            stmts.push(self.expr_stmt(&call(&did_name, &old_name, &base))?);
        }
        Ok(Some(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: stmts,
            else_body: Vec::new(),
        }))
    }

    pub(super) fn global_observed_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Ident(name) = target.kind() else {
            return Ok(None);
        };
        let will_name = format!("$gwillSet_{name}");
        let did_name = format!("$gdidSet_{name}");
        let will = self.sigs.func(&will_name).is_some();
        let did = self.sigs.func(&did_name).is_some();
        if self.raw_assign || (!will && !did) || self.name == will_name || self.name == did_name {
            return Ok(None);
        }
        let Ok(binding) = self.lookup(name, line) else {
            return Ok(None);
        };
        let number = self.counter.get();
        self.counter.set(number + 1);
        let new_name = format!("$new{number}");
        let old_name = format!("$old{number}");
        let named = |text: &str| Expr::new(line, ExprKind::Ident(text.to_string()));
        let new_expr = match op {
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
        let mut stmts = Vec::new();
        self.expected = Some(binding.ty);
        let computed = self.value(&new_expr)?;
        let computed = self.coerce(line, binding.ty, computed)?;
        let local = self.declare(line, &new_name, binding.ty, false)?;
        stmts.push(TStmt::Let {
            local,
            init: computed,
        });
        let call = |callee: &str, argument: &str| {
            Expr::new(
                line,
                ExprKind::Call {
                    callee: callee.to_string(),
                    args: vec![Arg::new(None, named(argument))],
                },
            )
        };
        if will {
            stmts.push(self.expr_stmt(&call(&will_name, &new_name))?);
        }
        if did {
            stmts.push(self.stmt(&Stmt::new(
                line,
                StmtKind::Let {
                    name: old_name.clone(),
                    mutable: false,
                    ty: None,
                    init: Some(target.clone()),
                },
            ))?);
        }
        let saved = std::mem::replace(&mut self.raw_assign, true);
        let stored = self.assign(line, target, None, &named(&new_name));
        self.raw_assign = saved;
        stmts.push(stored?);
        if did {
            stmts.push(self.expr_stmt(&call(&did_name, &old_name))?);
        }
        Ok(Some(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: stmts,
            else_body: Vec::new(),
        }))
    }

    pub(super) fn global_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Ident(name) = target.kind() else {
            return Ok(None);
        };
        if self.lookup(name, line).is_ok() || self.sigs.func(&format!("$gget_{name}")).is_none() {
            return Ok(None);
        }
        let setter = format!("$gset_{name}");
        let modify = format!("$gmodify_{name}");
        let has_setter = self.sigs.func(&setter).is_some();
        let has_modify = self.sigs.func(&modify).is_some();
        let call = if has_modify && (op.is_some() || !has_setter) {
            let operand = Expr::new(line, ExprKind::Ident("$0".to_string()));
            let produced = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(operand),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let closure = Expr::new(
                line,
                ExprKind::Closure(Box::new(ClosureExpr::new(
                    None,
                    None,
                    vec![Stmt::new(line, StmtKind::Return(Some(produced)))],
                ))),
            );
            Expr::new(
                line,
                ExprKind::Call {
                    callee: modify,
                    args: vec![Arg::new(None, closure)],
                },
            )
        } else if has_setter {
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
            Expr::new(
                line,
                ExprKind::Call {
                    callee: setter,
                    args: vec![Arg::new(None, new_value)],
                },
            )
        } else {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a get-only property"),
            ));
        };
        self.expr_stmt(&call).map(Some)
    }

    pub(super) fn computed_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let (base, name) = match target.kind() {
            ExprKind::Member { base, name } => ((**base).clone(), name.clone()),
            ExprKind::Ident(name) if self.lookup(name, line).is_err() => (
                Expr::new(line, ExprKind::Ident("self".to_string())),
                name.clone(),
            ),
            _ => return Ok(None),
        };
        if self.raw_assign {
            return Ok(None);
        }
        let Ok(subject) = self.value(&base) else {
            return Ok(None);
        };
        if self.stores_directly(&base, subject.ty(), "$set_", &name) {
            return Ok(None);
        }
        let sigs = self.sigs;
        let getter = format!("$get_{name}");
        let setter_name = format!("$set_{name}");
        if sigs.resolve_method(subject.ty(), &getter).is_none()
            && !self.property_requirement(subject.ty(), &getter)
            && sigs
                .extension_method(subject.ty(), &getter, &self.bounds)
                .is_none()
        {
            return Ok(None);
        }
        let modify_name = format!("$modify_{name}");
        let modify = sigs
            .resolve_method(subject.ty(), &modify_name)
            .or_else(|| sigs.extension_method(subject.ty(), &modify_name, &self.bounds));
        let setter = sigs
            .resolve_method(subject.ty(), &setter_name)
            .or_else(|| sigs.extension_method(subject.ty(), &setter_name, &self.bounds));
        if modify.is_some() && (op.is_some() || setter.is_none()) {
            if !subject.ty().is_class() && !self.is_mutable_variable(&base) {
                return Err(CheckError::at(
                    line,
                    format!("cannot assign to the property '{name}': its owner is a constant"),
                ));
            }
            let operand = Expr::new(line, ExprKind::Ident("$0".to_string()));
            let produced = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(operand),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let closure = Expr::new(
                line,
                ExprKind::Closure(Box::new(ClosureExpr::new(
                    None,
                    None,
                    vec![Stmt::new(line, StmtKind::Return(Some(produced)))],
                ))),
            );
            let call = Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(base),
                    name: modify_name,
                    args: vec![Arg::new(None, closure)],
                },
            );
            return self.expr_stmt(&call).map(Some);
        }
        if setter.is_none() && !self.property_requirement(subject.ty(), &setter_name) {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a get-only property"),
            ));
        }
        let mutating = match &setter {
            Some(setter) => sigs.func(setter).is_some_and(FuncSig::is_mutating),
            None => true,
        };
        if mutating && !subject.ty().is_class() && !self.is_mutable_variable(&base) {
            return Err(CheckError::at(
                line,
                format!("cannot assign to the property '{name}': its owner is a constant"),
            ));
        }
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
                base: Box::new(base),
                name: format!("$set_{name}"),
                args: vec![Arg::new(None, new_value)],
            },
        );
        self.expr_stmt(&call).map(Some)
    }

    pub(super) fn field_of(&mut self, line: u32, base: TExpr, name: &str) -> CResult<TExpr> {
        let base = if self.property_requirement(base.ty(), &format!("$get_{name}")) {
            base
        } else {
            self.viewed_as_bound(base)
        };
        if let Some(read) = self.computed_read(line, &base, name)? {
            return Ok(read);
        }
        if self.is_lazy(base.ty()) {
            let callee = match name {
                "first" => Some("_lazyFirst"),
                "count" => Some("_lazyCount"),
                "isEmpty" => Some("_lazyIsEmpty"),
                _ => None,
            };
            if let Some(callee) = callee {
                return self.library_call(line, callee, name, vec![base], &[]);
            }
        }
        if name == "hashValue"
            && self.sigs.hashable(base.ty())
            && self.member_of(line, base.ty(), name).is_err()
        {
            let ty = base.ty();
            return Ok(hash_value(ty, base));
        }
        if base.ty() == Ty::Int && name == "bitWidth" {
            return Ok(TExpr::Then {
                value: Box::new(TExpr::Int(64)),
                after: vec![TStmt::Eval(base)],
            });
        }
        if base.ty() == Ty::Char {
            return self.character_property(line, base, name);
        }
        if base.ty() == Ty::Str {
            let op = match name {
                "count" => StrOp::Count,
                "isEmpty" => StrOp::IsEmpty,
                "first" | "last" => return Ok(self.string_end(base, name == "first")),
                "startIndex" => return self.string_position(TExpr::Int(0)),
                "endIndex" => {
                    let held = self.temp(Ty::Str);
                    let bytes = TExpr::StrOp {
                        op: StrOp::Count,
                        args: vec![TExpr::Local(held, Ty::Str)],
                    };
                    return self.string_position(TExpr::StrOp {
                        op: StrOp::ScalarCount,
                        args: vec![
                            TExpr::Bind {
                                local: held,
                                init: Box::new(base),
                            },
                            bytes,
                        ],
                    });
                }
                _ => {
                    return Err(CheckError::at(
                        line,
                        format!("String has no member '{name}'"),
                    ));
                }
            };
            return Ok(TExpr::StrOp {
                op,
                args: vec![base],
            });
        }
        if let Some(elem) = self.sigs.array_element(base.ty())
            && matches!(name, "first" | "last")
        {
            return self.array_end(base, elem, name == "first");
        }
        if let Some((key, value)) = self.sigs.table_parts(base.ty()) {
            let ty = base.ty();
            let set = self.sigs.is_set(ty);
            match name {
                "isEmpty" => {
                    return Ok(compare(
                        BinOp::Eq,
                        TExpr::Field {
                            base: Box::new(base),
                            index: DICT_COUNT,
                            ty: Ty::Int,
                        },
                        TExpr::Int(0),
                    ));
                }
                "keys" | "values" if !set => {
                    let element = if name == "keys" { key } else { value };
                    return Ok(TExpr::Call {
                        callee: if name == "keys" { KEYS } else { VALUES }.to_string(),
                        type_args: vec![ty],
                        args: vec![base],
                        ret: self.sigs.array_of(element, line)?,
                    });
                }
                _ => {}
            }
        }
        if name == "isEmpty" && self.sigs.array_element(base.ty()).is_some() {
            return Ok(TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(base),
                    index: ARRAY_COUNT,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(0)),
            });
        }
        if name == "startIndex" && self.sigs.array_element(base.ty()).is_some() {
            return Ok(TExpr::Then {
                value: Box::new(TExpr::Int(0)),
                after: vec![TStmt::Eval(base)],
            });
        }
        if name == "endIndex" && self.sigs.array_element(base.ty()).is_some() {
            return Ok(TExpr::Field {
                base: Box::new(base),
                index: ARRAY_COUNT,
                ty: Ty::Int,
            });
        }
        let (index, field) = self.member_of(line, base.ty(), name)?;
        let ty = field.ty();
        Ok(TExpr::Field {
            base: Box::new(base),
            index,
            ty,
        })
    }
}
