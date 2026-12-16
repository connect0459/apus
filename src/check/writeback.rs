use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn update(&mut self, line: u32, target: &Expr, update: &Update) -> CResult<TStmt> {
        let mut stmts = self.update_stmts(line, target, update)?;
        Ok(if stmts.len() == 1 {
            stmts.remove(0)
        } else {
            TStmt::If {
                cond: TExpr::Bool(true),
                then_body: stmts,
                else_body: Vec::new(),
            }
        })
    }

    pub(super) fn computed_kind(&mut self, node: &Expr) -> Option<bool> {
        if let ExprKind::Index { base, index } = node.kind() {
            let subject = self.value(base).ok()?;
            if !self.takes_user_subscript(subject.ty(), index) {
                return None;
            }
            return self.written_back_kind(node);
        }
        if let ExprKind::Unwrap(_) = node.kind() {
            return self.written_back_kind(node);
        }
        let ExprKind::Member { base, name } = node.kind() else {
            return None;
        };
        if self.is_super(base) {
            return None;
        }
        let Ok(subject) = self.value(base) else {
            return None;
        };
        let sigs = self.sigs;
        let getter = format!("$get_{name}");
        if (sigs.resolve_method(subject.ty(), &getter).is_none()
            && sigs
                .extension_method(subject.ty(), &getter, &self.bounds)
                .is_none())
            || sigs.stored_property(subject.ty(), &getter).is_some()
            || self.stores_directly(base, subject.ty(), "$get_", name)
        {
            return None;
        }
        self.written_back_kind(node)
    }

    pub(super) fn written_back_kind(&mut self, node: &Expr) -> Option<bool> {
        let sigs = self.sigs;
        let held = self.value(node).ok()?;
        let ty = held.ty();
        if ty.is_param_like() {
            return None;
        }
        let collection = sigs.array_element(ty).is_some() || sigs.table_parts(ty).is_some();
        Some(!ty.is_class() || collection)
    }

    pub(super) fn path_below(target: &Expr) -> Vec<&Expr> {
        let mut nodes = vec![target];
        let mut node = target;
        while let ExprKind::Member { base, .. }
        | ExprKind::Index { base, .. }
        | ExprKind::IndexDefault { base, .. }
        | ExprKind::Unwrap(base) = node.kind()
        {
            node = base;
            nodes.push(node);
        }
        nodes
    }

    pub(super) fn computed_in_path(
        &mut self,
        nodes: &[&Expr],
        include_target: bool,
    ) -> Option<(usize, bool)> {
        let first = usize::from(!include_target);
        (first..nodes.len())
            .rev()
            .find_map(|at| match self.computed_kind(nodes[at]) {
                Some(true) => Some((at, true)),
                Some(false) if at > 0 => Some((at, false)),
                _ => None,
            })
    }

    pub(super) fn rebuilt_path(nodes: &[&Expr], at: usize, replacement: Expr) -> Expr {
        let mut current = replacement;
        for node in nodes[..at].iter().rev() {
            let line = node.line();
            current = match node.kind() {
                ExprKind::Member { name, .. } => Expr::new(
                    line,
                    ExprKind::Member {
                        base: Box::new(current),
                        name: name.clone(),
                    },
                ),
                ExprKind::Index { index, .. } => Expr::new(
                    line,
                    ExprKind::Index {
                        base: Box::new(current),
                        index: index.clone(),
                    },
                ),
                ExprKind::Unwrap(_) => Expr::new(line, ExprKind::Unwrap(Box::new(current))),
                ExprKind::IndexDefault { index, default, .. } => Expr::new(
                    line,
                    ExprKind::IndexDefault {
                        base: Box::new(current),
                        index: index.clone(),
                        default: default.clone(),
                    },
                ),
                _ => current,
            };
        }
        current
    }

    pub(super) fn written_back(
        &mut self,
        line: u32,
        nodes: &[&Expr],
        at: usize,
        back: bool,
        change: impl FnOnce(&mut Self, &Expr) -> CResult<Vec<TStmt>>,
    ) -> CResult<Vec<TStmt>> {
        let number = self.counter.get();
        self.counter.set(number + 1);
        let temp = format!("$wb{number}");
        let held = nodes[at];
        let mut stmts = vec![self.stmt(&Stmt::new(
            line,
            StmtKind::Let {
                name: temp.clone(),
                mutable: true,
                ty: None,
                init: Some(held.clone()),
            },
        ))?];
        let named = Expr::new(line, ExprKind::Ident(temp));
        let rewritten = Self::rebuilt_path(nodes, at, named.clone());
        stmts.extend(change(self, &rewritten)?);
        if back {
            stmts.push(self.assign(line, held, None, &named)?);
        }
        Ok(stmts)
    }

    pub(super) fn update_stmts(
        &mut self,
        line: u32,
        target: &Expr,
        update: &Update,
    ) -> CResult<Vec<TStmt>> {
        let nodes = Self::path_below(target);
        let changes_whole = !matches!(update, Update::Assign { .. });
        if let Some((at, back)) = self.computed_in_path(&nodes, changes_whole) {
            return self.written_back(line, &nodes, at, back, |cx, rewritten| {
                cx.update_stmts(line, rewritten, update)
            });
        }
        match target.kind() {
            ExprKind::Ident(name) => Ok(vec![self.assign_variable(line, name, update)?]),
            ExprKind::Member { base, name } => {
                if let Some(stmts) = self.default_member_update(line, base, name, update)? {
                    return Ok(stmts);
                }
                let mut stmts = self.element_prefix(line, base)?;
                stmts.push(self.assign_member(line, base, name, update)?);
                Ok(stmts)
            }
            ExprKind::IndexDefault {
                base,
                index,
                default,
            } => self.update_stmts(
                line,
                base,
                &Update::Default {
                    key: index,
                    default: Some(default),
                    inner: update,
                },
            ),
            ExprKind::Index { base, index } => {
                let mut stmts = self.update_stmts(line, base, &Update::Unique)?;
                let within = Update::Within {
                    index,
                    inner: update,
                };
                stmts.extend(self.update_stmts(line, base, &within)?);
                Ok(stmts)
            }
            _ => Err(CheckError::at(
                line,
                "only a variable, a member or an element can be changed",
            )),
        }
    }

    pub(super) fn element_prefix(&mut self, line: u32, expr: &Expr) -> CResult<Vec<TStmt>> {
        match expr.kind() {
            ExprKind::Member { base, .. } => self.element_prefix(line, base),
            ExprKind::Index { base, .. } => {
                let element = self.value(expr)?.ty();
                if element.is_struct() {
                    self.update_stmts(line, base, &Update::Unique)
                } else {
                    Ok(Vec::new())
                }
            }
            _ => Ok(Vec::new()),
        }
    }

    pub(super) fn updated(
        &mut self,
        line: u32,
        update: &Update,
        target_ty: Ty,
        current: TExpr,
    ) -> CResult<TExpr> {
        match update {
            Update::Assign { op, value } => {
                self.expected = Some(target_ty);
                let rhs = self.value(value)?;
                self.assigned_value(line, target_ty, current, *op, rhs)
            }
            Update::Append(args) => {
                let elem = self.array_target(line, target_ty)?;
                let [arg] = args else {
                    return Err(CheckError::at(line, "append takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "append takes one unlabeled value"));
                }
                self.expected = Some(elem);
                let value = self.value(arg.value())?;
                let value = self.coerce(line, elem, value)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Append,
                    elem,
                    args: vec![current, value],
                    ty: target_ty,
                })
            }
            Update::Insert(args) => {
                let elem = self.array_target(line, target_ty)?;
                let usage = "insert takes a value and 'at:' with a position";
                let [value, at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if value.label().is_some() || at.label() != Some("at") {
                    return Err(CheckError::at(line, usage));
                }
                self.expected = Some(elem);
                let value = self.value(value.value())?;
                let value = self.coerce(line, elem, value)?;
                let position = self.int_value(at.value())?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Insert,
                    elem,
                    args: vec![current, position, value],
                    ty: target_ty,
                })
            }
            Update::Entry {
                key: key_expr,
                default,
                op,
                value,
            } => {
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| !self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a dictionary", self.name_of(target_ty)),
                    ));
                };
                self.expected = Some(key);
                let wanted = self.value(key_expr)?;
                let wanted = self.coerce(line, key, wanted)?;
                if op.is_none() && matches!(value.kind(), ExprKind::Nil) {
                    return Ok(table_op(
                        DictOp::Remove,
                        key,
                        stored,
                        vec![current, wanted],
                        target_ty,
                    ));
                }
                self.expected = Some(stored);
                let rhs = self.value(value)?;
                let held = self.temp(key);
                let (key_arg, new_value) = match op {
                    None => (wanted, self.coerce(line, stored, rhs)?),
                    Some(op) => {
                        let Some(default) = default else {
                            return Err(CheckError::at(
                                line,
                                "changing a dictionary value in place needs 'd[key, default: x]'",
                            ));
                        };
                        self.expected = Some(stored);
                        let fallback = self.value(default)?;
                        let fallback = self.coerce(line, stored, fallback)?;
                        let at = self.temp(Ty::Int);
                        let found = table_op(
                            DictOp::Find,
                            key,
                            stored,
                            vec![current.clone(), local(held, key)],
                            Ty::Int,
                        );
                        let present = TExpr::Select {
                            cond: Box::new(compare(
                                BinOp::Lt,
                                TExpr::Bind {
                                    local: at,
                                    init: Box::new(found),
                                },
                                TExpr::Int(0),
                            )),
                            then: Box::new(fallback),
                            otherwise: Box::new(table_op(
                                DictOp::Value,
                                key,
                                stored,
                                vec![current.clone(), local(at, Ty::Int)],
                                stored,
                            )),
                            ty: stored,
                        };
                        let changed = self.assigned_value(line, stored, present, Some(*op), rhs)?;
                        (
                            TExpr::Bind {
                                local: held,
                                init: Box::new(wanted),
                            },
                            changed,
                        )
                    }
                };
                Ok(table_op(
                    DictOp::Set,
                    key,
                    stored,
                    vec![current, key_arg, new_value],
                    target_ty,
                ))
            }
            Update::Default {
                key: key_expr,
                default,
                inner,
            } => {
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| !self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a dictionary", self.name_of(target_ty)),
                    ));
                };
                self.expected = Some(key);
                let wanted = self.value(key_expr)?;
                let wanted = self.coerce(line, key, wanted)?;
                let fallback = match default {
                    Some(default) => {
                        self.expected = Some(stored);
                        let value = self.value(default)?;
                        self.coerce(line, stored, value)?
                    }
                    None => TExpr::Zero(stored),
                };
                let held = self.temp(target_ty);
                let key_local = self.temp(key);
                let at = self.temp(Ty::Int);
                let ensured = table_op(
                    DictOp::Ensure,
                    key,
                    stored,
                    vec![
                        current,
                        TExpr::Bind {
                            local: key_local,
                            init: Box::new(wanted),
                        },
                        fallback,
                    ],
                    target_ty,
                );
                let position = table_op(
                    DictOp::Find,
                    key,
                    stored,
                    vec![local(held, target_ty), local(key_local, key)],
                    Ty::Int,
                );
                let present = table_op(
                    DictOp::Value,
                    key,
                    stored,
                    vec![local(held, target_ty), local(at, Ty::Int)],
                    stored,
                );
                let changed = self.updated(line, inner, stored, present)?;
                Ok(table_op(
                    DictOp::Store,
                    key,
                    stored,
                    vec![
                        TExpr::Bind {
                            local: held,
                            init: Box::new(ensured),
                        },
                        TExpr::Bind {
                            local: at,
                            init: Box::new(position),
                        },
                        changed,
                    ],
                    target_ty,
                ))
            }
            Update::SetInsert(args) | Update::SetRemove(args) => {
                let Some((element, _)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a set", self.name_of(target_ty)),
                    ));
                };
                let [arg] = args else {
                    return Err(CheckError::at(line, "this takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "this takes one unlabeled value"));
                }
                self.expected = Some(element);
                let member = self.value(arg.value())?;
                let member = self.coerce(line, element, member)?;
                let op = if matches!(update, Update::SetInsert(_)) {
                    DictOp::Set
                } else {
                    DictOp::Remove
                };
                Ok(table_op(
                    op,
                    element,
                    Ty::Void,
                    vec![current, member],
                    target_ty,
                ))
            }
            Update::RemoveAll(args) if self.sigs.table_parts(target_ty).is_some() => {
                if !args.is_empty() {
                    return Err(CheckError::at(line, "removeAll takes no arguments"));
                }
                Ok(empty_table(self.sigs, target_ty))
            }
            Update::RemoveAll(args) => {
                let elem = self.array_target(line, target_ty)?;
                if !args.is_empty() {
                    return Err(CheckError::at(line, "removeAll takes no arguments"));
                }
                let buffer = TExpr::ArrayOp {
                    op: ArrayOp::Buffer,
                    elem,
                    args: Vec::new(),
                    ty: Ty::Int,
                };
                Ok(self
                    .sigs
                    .construct(target_ty, vec![TExpr::Int(0), TExpr::Int(0), buffer]))
            }
            Update::EnsureKey(key_expr, default) => {
                let Some((key, stored)) = self
                    .sigs
                    .table_parts(target_ty)
                    .filter(|_| !self.sigs.is_set(target_ty))
                else {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a dictionary", self.name_of(target_ty)),
                    ));
                };
                self.expected = Some(key);
                let wanted = self.value(key_expr)?;
                let wanted = self.coerce(line, key, wanted)?;
                let fallback = match default {
                    Some(default) => {
                        self.expected = Some(stored);
                        let value = self.value(default)?;
                        self.coerce(line, stored, value)?
                    }
                    None => TExpr::Zero(stored),
                };
                Ok(table_op(
                    DictOp::Ensure,
                    key,
                    stored,
                    vec![current, wanted, fallback],
                    target_ty,
                ))
            }
            Update::Algebra(op, name, args) => {
                if !self.sigs.is_set(target_ty) {
                    return Err(CheckError::at(
                        line,
                        format!("{} is not a set", self.name_of(target_ty)),
                    ));
                }
                let other = self.set_operand(line, name, None, target_ty, args)?;
                Ok(TExpr::Call {
                    callee: op.callee().to_string(),
                    type_args: vec![target_ty],
                    args: vec![current, other],
                    ret: target_ty,
                })
            }
            Update::Sort(args) => {
                let elem = self.array_target(line, target_ty)?;
                match self.array_closure_method(line, &current, elem, "sorted", args)? {
                    Some(sorted) => Ok(sorted),
                    None => Err(CheckError::at(
                        line,
                        "sort takes no argument or a comparison closure",
                    )),
                }
            }
            Update::Unique => {
                let elem = self.array_target(line, target_ty)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Unique,
                    elem,
                    args: vec![current],
                    ty: target_ty,
                })
            }
            Update::Within { index, inner } => {
                let elem = self.array_target(line, target_ty)?;
                let position = self.int_value(index)?;
                let held = self.temp(Ty::Int);
                let element = TExpr::ArrayOp {
                    op: ArrayOp::Get,
                    elem,
                    args: vec![current.clone(), TExpr::Local(held, Ty::Int)],
                    ty: elem,
                };
                let changed = self.updated(line, inner, elem, element)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Set,
                    elem,
                    args: vec![
                        current,
                        TExpr::Bind {
                            local: held,
                            init: Box::new(position),
                        },
                        changed,
                    ],
                    ty: target_ty,
                })
            }
            Update::Remove(args) => {
                let elem = self.array_target(line, target_ty)?;
                let usage = "remove takes 'at:' with a position";
                let [at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if at.label() != Some("at") {
                    return Err(CheckError::at(line, usage));
                }
                let position = self.int_value(at.value())?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Remove,
                    elem,
                    args: vec![current, position],
                    ty: target_ty,
                })
            }
            Update::RemoveLast(args) => {
                let elem = self.array_target(line, target_ty)?;
                if !args.is_empty() {
                    return Err(CheckError::at(line, "removeLast takes no arguments"));
                }
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::RemoveLast,
                    elem,
                    args: vec![current],
                    ty: target_ty,
                })
            }
            Update::Element { index, op, value } => {
                let elem = self.array_target(line, target_ty)?;
                let position = self.int_value(index)?;
                let held = self.temp(Ty::Int);
                self.expected = Some(elem);
                let rhs = self.value(value)?;
                let element = TExpr::ArrayOp {
                    op: ArrayOp::Get,
                    elem,
                    args: vec![current.clone(), TExpr::Local(held, Ty::Int)],
                    ty: elem,
                };
                let stored = self.assigned_value(line, elem, element, *op, rhs)?;
                Ok(TExpr::ArrayOp {
                    op: ArrayOp::Set,
                    elem,
                    args: vec![
                        current,
                        TExpr::Bind {
                            local: held,
                            init: Box::new(position),
                        },
                        stored,
                    ],
                    ty: target_ty,
                })
            }
        }
    }
}
