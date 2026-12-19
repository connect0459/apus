use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<TStmt> {
        if matches!(target.kind(), ExprKind::Ident(n) if n == "_") {
            if op.is_some() {
                return Err(CheckError::at(line, "'_' can only be assigned to"));
            }
            let held = self.value(value)?;
            return Ok(TStmt::Eval(held));
        }
        if let ExprKind::Unwrap(inner) = target.kind() {
            return self.unwrap_assign(line, inner, op, value);
        }
        if let ExprKind::Member { base, name } = target.kind()
            && self.is_super(base)
        {
            return self.super_member_assign(line, target, name, op, value);
        }
        if let Some(stmt) = self.global_observed_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.global_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.static_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.observed_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.computed_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        if let Some(stmt) = self.subscript_assign(line, target, op, value)? {
            return Ok(stmt);
        }
        match target.kind() {
            ExprKind::Index { base, index } => {
                let dictionary = self.value(base).is_ok_and(|v| {
                    self.sigs.table_parts(v.ty()).is_some() && !self.sigs.is_set(v.ty())
                });
                if dictionary {
                    let entry = Update::Entry {
                        key: index,
                        default: None,
                        op,
                        value,
                    };
                    return self.update(line, base, &entry);
                }
                self.update(line, base, &Update::Element { index, op, value })
            }
            ExprKind::OptionalChain { subject, link }
                if matches!(link.kind(), ExprKind::ChainValue) =>
            {
                self.present_assign(line, subject, op, value)
            }
            ExprKind::OptionalChain { subject, link } => {
                match self.chain_update(line, subject, link, ChainKind::Assign { op, value })? {
                    Some(stmt) => Ok(stmt),
                    None => Err(CheckError::at(
                        line,
                        "an assignment through '?.' needs an optional variable, member or dictionary entry on the left",
                    )),
                }
            }
            ExprKind::IndexDefault {
                base,
                index,
                default,
            } => {
                let entry = Update::Entry {
                    key: index,
                    default: Some(default),
                    op,
                    value,
                };
                self.update(line, base, &entry)
            }
            ExprKind::Ident(_) | ExprKind::Member { .. } => {
                self.update(line, target, &Update::Assign { op, value })
            }
            _ => Err(CheckError::at(
                line,
                "the left side of an assignment must be assignable",
            )),
        }
    }

    #[inline(never)]
    fn present_assign(
        &mut self,
        line: u32,
        subject: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<TStmt> {
        let present = Expr::new(
            line,
            ExprKind::Binary {
                op: BinOp::Ne,
                lhs: Box::new(subject.clone()),
                rhs: Box::new(Expr::new(line, ExprKind::Nil)),
            },
        );
        let cond = self.value(&present)?;
        let store = match op {
            Some(op) => {
                let combined = Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(Expr::new(line, ExprKind::Unwrap(Box::new(subject.clone())))),
                        rhs: Box::new(value.clone()),
                    },
                );
                self.assign(line, subject, None, &combined)?
            }
            None => self.assign(line, subject, None, value)?,
        };
        Ok(TStmt::If {
            cond,
            then_body: vec![store],
            else_body: Vec::new(),
        })
    }

    #[inline(never)]
    fn unwrap_assign(
        &mut self,
        line: u32,
        inner: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<TStmt> {
        let unwrapped = Expr::new(line, ExprKind::Unwrap(Box::new(inner.clone())));
        match op {
            Some(op) => {
                let combined = Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(unwrapped),
                        rhs: Box::new(value.clone()),
                    },
                );
                self.assign(line, inner, None, &combined)
            }
            None => {
                let check = TStmt::Eval(self.value(&unwrapped)?);
                let store = self.assign(line, inner, None, value)?;
                Ok(TStmt::Block(vec![check, store]))
            }
        }
    }

    pub(super) fn array_target(&self, line: u32, ty: Ty) -> CResult<Ty> {
        self.sigs
            .array_element(ty)
            .ok_or_else(|| CheckError::at(line, format!("{} is not an array", self.name_of(ty))))
    }

    pub(super) fn assign_variable(
        &mut self,
        line: u32,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        let binding = match self.lookup_unshadowed(name, line) {
            Ok(binding) => binding,
            Err(error) => {
                return match self.implicit_member(line, name) {
                    Some((receiver, _, _)) => {
                        self.assign_through(line, "self", receiver, name, update)
                    }
                    None => Err(error),
                };
            }
        };
        if !binding.mutable {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        let current = TExpr::Local(binding.local, binding.ty);
        let new_value = self.updated(line, update, binding.ty, current)?;
        Ok(TStmt::Assign {
            local: binding.local,
            value: new_value,
        })
    }

    pub(super) fn assign_member(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        if let ExprKind::Ident(var) = base.kind()
            && let Ok(binding) = self.lookup(var, line)
        {
            return self.assign_through(line, var, binding, name, update);
        }
        self.assign_nested(line, base, name, update)
    }

    pub(super) fn assign_nested(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        let path = self.assignable_path(line, base)?;
        self.assign_at(line, path, name, update)
    }

    pub(super) fn assign_at(
        &mut self,
        line: u32,
        path: AssignPath,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        let container = path.value.ty();
        let (index, field) = self.member_of(line, container, name)?;
        let initializing = path.root == "self" && self.init_self.is_some();
        if !field.is_mutable() && !initializing {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        if !path.crossed_class && !container.is_class() && !path.root_mutable {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot assign to a member of '{}': it is a constant",
                    path.root
                ),
            ));
        }
        let field_ty = field.ty();
        let current = TExpr::Field {
            base: Box::new(path.value.clone()),
            index,
            ty: field_ty,
        };
        let new_value = self.updated(line, update, field_ty, current)?;
        Ok(TStmt::AssignPath {
            base: path.value,
            index,
            value: new_value,
        })
    }

    pub(super) fn default_member_update(
        &mut self,
        line: u32,
        base: &Expr,
        name: &str,
        update: &Update,
    ) -> CResult<Option<Vec<TStmt>>> {
        let mut names = vec![name];
        let mut cursor = base;
        let (dict, index, default) = loop {
            match cursor.kind() {
                ExprKind::Member { base: inner, name } => {
                    names.push(name);
                    cursor = inner;
                }
                ExprKind::IndexDefault {
                    base,
                    index,
                    default,
                } => break (base, index, default),
                _ => return Ok(None),
            }
        };
        let Ok(table) = self.value(dict) else {
            return Ok(None);
        };
        let Some((key, stored)) = self
            .sigs
            .table_parts(table.ty())
            .filter(|_| !self.sigs.is_set(table.ty()))
        else {
            return Ok(None);
        };
        let mut stmts = self.update_stmts(line, dict, &Update::EnsureKey(index, Some(default)))?;
        self.expected = Some(key);
        let wanted = self.value(index)?;
        let wanted = self.coerce(line, key, wanted)?;
        let table = self.value(dict)?;
        let at = self.temp(Ty::Int);
        stmts.push(TStmt::Let {
            local: at,
            init: table_op(
                DictOp::Find,
                key,
                stored,
                vec![table.clone(), wanted],
                Ty::Int,
            ),
        });
        let mut path = AssignPath {
            value: table_op(
                DictOp::Value,
                key,
                stored,
                vec![table, local(at, Ty::Int)],
                stored,
            ),
            root: "a dictionary entry".to_string(),
            root_mutable: true,
            crossed_class: stored.is_class(),
        };
        let Some((last, rest)) = names.split_first() else {
            return Ok(None);
        };
        for hop_name in rest.iter().rev() {
            path = self.hop(line, path, hop_name)?;
        }
        stmts.push(self.assign_at(line, path, last, update)?);
        Ok(Some(stmts))
    }

    pub(super) fn chain_root(
        &mut self,
        line: u32,
        subject: &Expr,
    ) -> CResult<Option<(TExpr, Vec<TStmt>, AssignPath)>> {
        match subject.kind() {
            ExprKind::Index { base, index } => {
                let Ok(table) = self.value(base) else {
                    return Ok(None);
                };
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(table.ty())
                    .filter(|_| !self.sigs.is_set(table.ty()))
                else {
                    return Ok(None);
                };
                self.expected = Some(key);
                let wanted = self.value(index)?;
                let wanted = self.coerce(line, key, wanted)?;
                let guard = compare(
                    BinOp::Ge,
                    table_op(
                        DictOp::Find,
                        key,
                        stored,
                        vec![table, wanted.clone()],
                        Ty::Int,
                    ),
                    TExpr::Int(0),
                );
                let mut prelude = self.update_stmts(line, base, &Update::EnsureKey(index, None))?;
                let table = self.value(base)?;
                let at = self.temp(Ty::Int);
                prelude.push(TStmt::Let {
                    local: at,
                    init: table_op(
                        DictOp::Find,
                        key,
                        stored,
                        vec![table.clone(), wanted],
                        Ty::Int,
                    ),
                });
                let value = table_op(
                    DictOp::Value,
                    key,
                    stored,
                    vec![table, local(at, Ty::Int)],
                    stored,
                );
                Ok(Some((
                    guard,
                    prelude,
                    AssignPath {
                        value,
                        root: "a dictionary entry".to_string(),
                        root_mutable: true,
                        crossed_class: stored.is_class(),
                    },
                )))
            }
            ExprKind::Ident(_) | ExprKind::Member { .. } => {
                let path = self.assignable_path(line, subject)?;
                let Some(inner) = self.sigs.unwrapped(path.value.ty()) else {
                    return Ok(None);
                };
                let guard = compare(
                    BinOp::Ne,
                    TExpr::Field {
                        base: Box::new(path.value.clone()),
                        index: 0,
                        ty: Ty::Int,
                    },
                    TExpr::Int(NONE_CASE as i64),
                );
                let value = TExpr::Field {
                    base: Box::new(path.value),
                    index: 1,
                    ty: inner,
                };
                Ok(Some((
                    guard,
                    Vec::new(),
                    AssignPath {
                        value,
                        root: path.root,
                        root_mutable: path.root_mutable,
                        crossed_class: path.crossed_class,
                    },
                )))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn chain_update(
        &mut self,
        line: u32,
        subject: &Expr,
        link: &Expr,
        kind: ChainKind,
    ) -> CResult<Option<TStmt>> {
        let mut names = Vec::new();
        let call = match &kind {
            ChainKind::Assign { .. } => {
                if !chain_names(link, &mut names) || names.is_empty() {
                    return Ok(None);
                }
                None
            }
            ChainKind::Call { name, args } => {
                let ExprKind::MemberCall { base, .. } = link.kind() else {
                    return Ok(None);
                };
                if !collection_mutator(name) || !chain_names(base, &mut names) {
                    return Ok(None);
                }
                Some((*name, *args))
            }
        };
        if names.is_empty() {
            let (Some((name, args)), ExprKind::Index { base, index }) = (call, subject.kind())
            else {
                return Ok(None);
            };
            let Ok(table) = self.value(base) else {
                return Ok(None);
            };
            let Some((key, stored)) = self
                .sigs
                .table_parts(table.ty())
                .filter(|_| !self.sigs.is_set(table.ty()))
            else {
                return Ok(None);
            };
            let set = self.sigs.is_set(stored);
            let Some(update) = collection_statement_update(name, args, set) else {
                return Ok(None);
            };
            self.expected = Some(key);
            let wanted = self.value(index)?;
            let wanted = self.coerce(line, key, wanted)?;
            let guard = compare(
                BinOp::Ge,
                table_op(DictOp::Find, key, stored, vec![table, wanted], Ty::Int),
                TExpr::Int(0),
            );
            let changed = self.update_stmts(
                line,
                base,
                &Update::Default {
                    key: index,
                    default: None,
                    inner: &update,
                },
            )?;
            return Ok(Some(TStmt::If {
                cond: guard,
                then_body: changed,
                else_body: Vec::new(),
            }));
        }
        let Some((guard, mut body, mut path)) = self.chain_root(line, subject)? else {
            return Ok(None);
        };
        let Some((last, hops)) = names.split_last() else {
            return Ok(None);
        };
        for name in hops {
            path = self.hop(line, path, name)?;
        }
        let changed = match (kind, call) {
            (ChainKind::Assign { op, value }, _) => {
                self.assign_at(line, path, last, &Update::Assign { op, value })?
            }
            (ChainKind::Call { .. }, Some((name, args))) => {
                let (_, field) = self.member_of(line, path.value.ty(), last)?;
                let field_ty = field.ty();
                let set = self.sigs.is_set(field_ty);
                let is_collection = self.sigs.array_element(field_ty).is_some()
                    || self.sigs.table_parts(field_ty).is_some();
                let Some(update) = collection_statement_update(name, args, set) else {
                    return Ok(None);
                };
                if !is_collection {
                    return Ok(None);
                }
                self.assign_at(line, path, last, &update)?
            }
            _ => return Ok(None),
        };
        body.push(changed);
        Ok(Some(TStmt::If {
            cond: guard,
            then_body: body,
            else_body: Vec::new(),
        }))
    }

    pub(super) fn assignable_path(&mut self, line: u32, expr: &Expr) -> CResult<AssignPath> {
        match expr.kind() {
            ExprKind::Ident(name) => match self.lookup_unshadowed(name, line) {
                Ok(binding) => Ok(AssignPath {
                    value: TExpr::Local(binding.local, binding.ty),
                    root: name.clone(),
                    root_mutable: binding.mutable,
                    crossed_class: false,
                }),
                Err(error) => match self.implicit_member(line, name) {
                    Some((receiver, _, _)) => {
                        let root = AssignPath {
                            value: TExpr::Local(receiver.local, receiver.ty),
                            root: "self".to_string(),
                            root_mutable: receiver.mutable,
                            crossed_class: false,
                        };
                        self.hop(line, root, name)
                    }
                    None => Err(error),
                },
            },
            ExprKind::Member { base, name } => {
                let path = self.assignable_path(line, base)?;
                self.hop(line, path, name)
            }
            ExprKind::Index { base, index } => {
                let array = self.value(base)?;
                let elem = self.array_target(line, array.ty())?;
                let position = self.int_value(index)?;
                Ok(AssignPath {
                    value: TExpr::ArrayOp {
                        op: ArrayOp::Get,
                        elem,
                        args: vec![array, position],
                        ty: elem,
                    },
                    root: "an array element".to_string(),
                    root_mutable: true,
                    crossed_class: elem.is_class(),
                })
            }
            _ => Err(CheckError::at(
                line,
                "only a member of a variable can be assigned",
            )),
        }
    }

    pub(super) fn hop(&self, line: u32, path: AssignPath, name: &str) -> CResult<AssignPath> {
        let container = path.value.ty();
        let (index, field) = self.member_of(line, container, name)?;
        if field.is_unowned() || field.is_weak() {
            return Err(CheckError::at(
                line,
                format!("cannot assign through the unowned or weak member '{name}'"),
            ));
        }
        let member_ty = field.ty();
        let initializing = path.root == "self" && self.init_self.is_some();
        if !member_ty.is_class() && !field.is_mutable() && !initializing {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        Ok(AssignPath {
            value: TExpr::Field {
                base: Box::new(path.value),
                index,
                ty: member_ty,
            },
            crossed_class: path.crossed_class || container.is_class(),
            root: path.root,
            root_mutable: path.root_mutable,
        })
    }

    pub(super) fn implicit_member(
        &self,
        line: u32,
        name: &str,
    ) -> Option<(Binding, usize, FieldSig)> {
        let receiver = self.lookup("self", line).ok()?;
        let (index, field) = self.member_of(line, receiver.ty, name).ok()?;
        Some((receiver, index, field))
    }

    pub(super) fn assign_through(
        &mut self,
        line: u32,
        var: &str,
        binding: Binding,
        name: &str,
        update: &Update,
    ) -> CResult<TStmt> {
        if !binding.mutable && !binding.ty.is_class() {
            return Err(CheckError::at(
                line,
                format!("cannot assign to a member of '{var}': it is a constant"),
            ));
        }
        let (index, field) = self.member_of(line, binding.ty, name)?;
        let initializing = var == "self" && self.init_self.is_some();
        if !field.is_mutable() && !initializing {
            return Err(CheckError::at(
                line,
                format!("cannot assign to '{name}': it is a constant"),
            ));
        }
        let field_ty = field.ty();
        let current = TExpr::Field {
            base: Box::new(TExpr::Local(binding.local, binding.ty)),
            index,
            ty: field_ty,
        };
        let new_value = self.updated(line, update, field_ty, current)?;
        Ok(TStmt::AssignField {
            local: binding.local,
            index,
            value: new_value,
        })
    }

    pub(super) fn assigned_value(
        &mut self,
        line: u32,
        target_ty: Ty,
        current: TExpr,
        op: Option<BinOp>,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        match op {
            None => self.coerce(line, target_ty, rhs),
            Some(BinOp::Add) if self.sigs.array_element(target_ty).is_some() => {
                self.expect(line, target_ty, rhs.ty())?;
                let elem = self.array_target(line, target_ty)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Concat,
                    elem,
                    args: vec![current, rhs],
                    ty: target_ty,
                })
            }
            Some(BinOp::Add) if target_ty == Ty::Str => {
                self.expect(line, Ty::Str, rhs.ty())?;
                Ok(TExpr::StrOp {
                    op: StrOp::Concat,
                    args: vec![current, rhs],
                })
            }
            Some(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul)) if target_ty.is_param_like() => {
                self.parameter_operator(line, op, target_ty, current, rhs)
            }
            Some(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div))
                if target_ty == Ty::Double =>
            {
                let rhs = self.coerce(line, Ty::Double, rhs)?;
                Ok(TExpr::Binary {
                    op: op.for_double(),
                    lhs: Box::new(current),
                    rhs: Box::new(rhs),
                })
            }
            Some(op) => {
                self.expect(line, Ty::Int, target_ty)?;
                self.expect(line, Ty::Int, rhs.ty())?;
                Ok(TExpr::Binary {
                    op,
                    lhs: Box::new(current),
                    rhs: Box::new(rhs),
                })
            }
        }
    }

    pub(super) fn member_of(&self, line: u32, ty: Ty, name: &str) -> CResult<(usize, FieldSig)> {
        let position;
        let name = match self.sigs.tuple_labels(ty) {
            Some(labels) => match labels.iter().position(|l| l.as_deref() == Some(name)) {
                Some(index) => {
                    position = index.to_string();
                    position.as_str()
                }
                None => name,
            },
            None => name,
        };
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return Err(CheckError::at(
                line,
                format!("a value of type {} has no members", self.name_of(ty)),
            ));
        };
        if self.sigs.enum_of(ty).is_some() {
            return Err(CheckError::at(
                line,
                format!("a value of type {} has no members", self.name_of(ty)),
            ));
        }
        let sig = self
            .sigs
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
        sig.field(name)
            .map(|(index, field)| (index, field.clone()))
            .ok_or_else(|| CheckError::at(line, format!("'{}' has no member '{name}'", sig.name())))
    }
}
