use super::*;

pub(super) fn init_prelude(
    cx: &mut FnCx,
    func: &FuncDecl,
    ty: Ty,
    body: &[Stmt],
) -> CResult<Vec<TStmt>> {
    let methods = cx.sigs.method_names(ty);
    let methods: Vec<&str> = methods.iter().map(String::as_str).collect();
    let params: Vec<&str> = func.params().iter().map(|p| p.name()).collect();
    let whole_value = cx.sigs.is_enum_ty(ty)
        || (matches!(ty, Ty::Struct(_))
            && (assigns_whole_self(body) || delegates_repeatedly(body)))
        || cx.sigs.array_element(ty).is_some()
        || cx.sigs.table_parts(ty).is_some()
        || ty.is_param_like()
        || crate::sigs::is_basic(ty);
    let init = if whole_value {
        let scope = InitScope::new(&[], &methods, &params);
        check_enum_initialization(body, scope, func.line())
            .map_err(|violation| CheckError::at(violation.line(), violation.message()))?;
        match ty {
            Ty::Struct(id) => zero_struct(cx, func, id, ty)?,
            _ => TExpr::Zero(ty),
        }
    } else {
        let (Ty::Struct(id) | Ty::Class(id)) = ty else {
            return Err(CheckError::at(
                func.line(),
                "internal error: an initializer needs a struct, a class or an enum",
            ));
        };
        let sig = cx
            .sigs
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(func.line(), "internal error: unknown struct"))?;
        let members: Vec<&str> = sig.members().map(|(_, f)| f.name()).collect();
        let parent = cx.sigs.superclass(ty);
        let inherited = match parent {
            Some(Ty::Class(parent)) => cx
                .sigs
                .struct_sig(parent)
                .map_or(0, |s| s.members().count()),
            _ => 0,
        };
        let own = &members[inherited.min(members.len())..];
        let scope = InitScope::new(&members, &methods, &params);
        let scope = if parent.is_some() {
            scope.with_superclass(own)
        } else {
            scope
        };
        check_initialization(body, scope, func.line())
            .map_err(|violation| CheckError::at(violation.line(), violation.message()))?;
        zero_struct(cx, func, id, ty)?
    };
    let local = cx.declare(func.line(), "self", ty, true)?;
    cx.init_self = Some(local);
    Ok(vec![TStmt::Let { local, init }])
}

pub(super) fn with_member_defaults(sigs: &Signatures, func: &FuncDecl, ty: Ty) -> Vec<Stmt> {
    let delegates = func.body().iter().any(|stmt| {
        matches!(stmt.kind(), StmtKind::Expr(expr)
            if matches!(peeled_try(expr).kind(), ExprKind::MemberCall { base, name, .. }
                if name == "init" && matches!(base.kind(), ExprKind::Ident(n) if n == "self")))
    });
    let (Ty::Struct(id) | Ty::Class(id)) = ty else {
        return func.body().to_vec();
    };
    let (Some(sig), Some(owner)) = (sigs.struct_sig(id), sigs.owner_name(ty)) else {
        return func.body().to_vec();
    };
    if delegates || assigns_whole_self(func.body()) || !sigs.has_field_defaults(&owner) {
        return func.body().to_vec();
    }
    let inherited = match sigs.superclass(ty) {
        Some(Ty::Class(parent)) => sigs.struct_sig(parent).map_or(0, |s| s.members().count()),
        _ => 0,
    };
    let line = func.line();
    let mut body: Vec<Stmt> = sig
        .members()
        .skip(inherited)
        .filter_map(|(_, field)| {
            let value = sigs.field_default(&owner, field.name())?;
            let target = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(Expr::new(line, ExprKind::Ident("self".to_string()))),
                    name: field.name().to_string(),
                },
            );
            Some(Stmt::new(
                line,
                StmtKind::Assign {
                    target,
                    op: None,
                    value: value.clone(),
                },
            ))
        })
        .collect();
    body.extend(func.body().iter().cloned());
    body
}

pub(super) fn with_implicit_super_init(
    sigs: &Signatures,
    func: &FuncDecl,
    ty: Ty,
    mut body: Vec<Stmt>,
) -> Vec<Stmt> {
    let Ty::Class(_) = ty else { return body };
    let Some(parent) = sigs.superclass(ty) else {
        return body;
    };
    let call = |base: &str| {
        body.iter().any(|stmt| {
            matches!(stmt.kind(), StmtKind::Expr(expr)
                if matches!(peeled_try(expr).kind(), ExprKind::MemberCall { base: receiver, name, .. }
                    if name == "init" && matches!(receiver.kind(), ExprKind::Ident(n) if n == base)))
        })
    };
    if call("super") || call("self") {
        return body;
    }
    let (Some(owner), Ty::Class(parent_id)) = (sigs.owner_name(parent), parent) else {
        return body;
    };
    let takes_nothing = if sigs.has_init(&owner) {
        sigs.initializers(&owner)
            .iter()
            .any(|name| sigs.func(name).is_some_and(|sig| sig.params().is_empty()))
    } else {
        sigs.struct_sig(parent_id)
            .is_some_and(|sig| sig.members().count() == 0)
    };
    if takes_nothing {
        let line = func.line();
        body.push(Stmt::new(
            line,
            StmtKind::Expr(Expr::new(
                line,
                ExprKind::MemberCall {
                    base: Box::new(Expr::new(line, ExprKind::Ident("super".to_string()))),
                    name: "init".to_string(),
                    args: Vec::new(),
                },
            )),
        ));
    }
    body
}

fn peeled_try(expr: &Expr) -> &Expr {
    match expr.kind() {
        ExprKind::Try { expr: inner, .. } => inner,
        _ => expr,
    }
}

pub(super) fn zero_struct(cx: &FnCx, func: &FuncDecl, id: StructId, ty: Ty) -> CResult<TExpr> {
    let sig = cx
        .sigs
        .struct_sig(id)
        .ok_or_else(|| CheckError::at(func.line(), "internal error: unknown struct"))?;
    let zeros: Vec<TExpr> = sig.members().map(|(_, f)| TExpr::Zero(f.ty())).collect();
    Ok(cx.sigs.construct(ty, zeros))
}

impl<'a> FnCx<'a> {
    pub(super) fn is_super_init(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::MemberCall { base, name, .. } if name == "init" && self.is_super(base)
        )
    }

    pub(super) fn is_delegation_with_try(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::Try { kind: TryKind::Propagate, expr: inner }
                if self.is_self_init(inner) || self.is_super_init(inner)
        )
    }

    pub(super) fn delegation_with_try(
        &mut self,
        line: u32,
        expr: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ExprKind::Try { expr: inner, .. } = expr.kind() else {
            return Err(CheckError::at(line, "internal error: not a try"));
        };
        self.try_depth += 1;
        let result = if self.is_self_init(inner) {
            self.self_init(line, inner, out)
        } else {
            self.super_init(line, inner, out)
        };
        self.try_depth -= 1;
        result
    }

    pub(super) fn super_init(
        &mut self,
        line: u32,
        expr: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ExprKind::MemberCall { args, .. } = expr.kind() else {
            return Err(CheckError::at(
                line,
                "internal error: not a super.init call",
            ));
        };
        let Some(target) = self.init_self else {
            return Err(CheckError::at(
                line,
                "'super.init' can only be called from an initializer",
            ));
        };
        let (_, parent) = self.super_receiver(line)?;
        if std::mem::replace(&mut self.super_initialized, true) {
            return Err(CheckError::at(line, "'super.init' is called twice"));
        }
        let sigs = self.sigs;
        let parent_name = sigs.owner_name(parent).unwrap_or_default();
        let built = self.call(line, &parent_name, args, Some(parent))?;
        let shared = self.sigs.is_result(built.ty());
        let built = self.unwrap_thrown(line, built)?;
        let (built, shared) = self.failable_built(line, parent, built, shared, out)?;
        self.expect(line, parent, built.ty())?;
        let Ty::Class(parent_id) = parent else {
            return Err(CheckError::at(
                line,
                "internal error: a superclass is a class",
            ));
        };
        self.adopt_members(line, target, parent_id, built, shared, out)
    }

    fn failable_built(
        &mut self,
        line: u32,
        expected: Ty,
        built: TExpr,
        shared: bool,
        out: &mut Vec<TStmt>,
    ) -> CResult<(TExpr, bool)> {
        let optional = built.ty();
        if self.sigs.unwrapped(optional) != Some(expected) {
            return Ok((built, shared));
        }
        if self.sigs.unwrapped(self.ret) != self.init_self.map(|local| self.locals[local.index()]) {
            return Err(CheckError::at(
                line,
                "an initializer that can fail can only be delegated to from an initializer that can fail",
            ));
        }
        let held = self.temp(optional);
        out.push(TStmt::Let {
            local: held,
            init: built,
        });
        let missing = TExpr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(TExpr::Field {
                base: Box::new(TExpr::Local(held, optional)),
                index: 0,
                ty: Ty::Int,
            }),
            rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
        };
        out.push(TStmt::If {
            cond: missing,
            then_body: vec![TStmt::Return(Some(self.none_of(self.ret)))],
            else_body: Vec::new(),
        });
        Ok((
            TExpr::Unwrap {
                base: Box::new(TExpr::Local(held, optional)),
                ty: expected,
            },
            true,
        ))
    }

    pub(super) fn adopt_members(
        &mut self,
        line: u32,
        target: LocalId,
        source_id: StructId,
        built: TExpr,
        shared: bool,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let source = built.ty();
        let layout = self
            .sigs
            .struct_sig(source_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown class layout"))?;
        let temporary = LocalId::new(self.locals.len());
        self.locals.push(source);
        out.push(TStmt::Let {
            local: temporary,
            init: built,
        });
        for (index, field) in layout.members() {
            let member = TExpr::Field {
                base: Box::new(TExpr::Local(temporary, source)),
                index,
                ty: field.ty(),
            };
            if shared {
                out.push(TStmt::AssignField {
                    local: target,
                    index,
                    value: member,
                });
                out.push(TStmt::AssignField {
                    local: temporary,
                    index,
                    value: TExpr::Zero(field.ty()),
                });
            } else {
                out.push(TStmt::AssignField {
                    local: target,
                    index,
                    value: TExpr::Moved(Box::new(member)),
                });
            }
        }
        if !shared {
            out.push(TStmt::Free(TExpr::Local(temporary, source)));
        }
        Ok(())
    }

    pub(super) fn is_self_init(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::MemberCall { base, name, .. }
                if name == "init"
                    && matches!(base.kind(), ExprKind::Ident(n) if n == "self")
                    && self.lookup("self", base.line()).is_ok()
        )
    }

    pub(super) fn self_init(
        &mut self,
        line: u32,
        expr: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ExprKind::MemberCall { args, .. } = expr.kind() else {
            return Err(CheckError::at(line, "internal error: not a self.init call"));
        };
        let Some(target) = self.init_self else {
            return Err(CheckError::at(
                line,
                "'self.init' can only be called from an initializer",
            ));
        };
        let ty = self.locals[target.index()];
        if ty.is_param_like() {
            let built = self.param_init(line, ty, args)?;
            let built = self.unwrap_thrown(line, built)?;
            let (built, _) = self.failable_built(line, ty, built, false, out)?;
            out.push(TStmt::Assign {
                local: target,
                value: built,
            });
            return Ok(());
        }
        let owner = self
            .sigs
            .owner_name(ty)
            .ok_or_else(|| CheckError::at(line, "internal error: an initializer needs a type"))?;
        let built = self.call(line, &owner, args, None)?;
        let shared = self.sigs.is_result(built.ty());
        let built = self.unwrap_thrown(line, built)?;
        let (built, shared) = self.failable_built(line, ty, built, shared, out)?;
        if let TExpr::Call { callee, .. } = &built
            && *callee == self.name
        {
            return Err(CheckError::at(
                line,
                "an initializer cannot delegate to itself",
            ));
        }
        self.expect(line, ty, built.ty())?;
        match ty {
            Ty::Class(id) => self.adopt_members(line, target, id, built, shared, out),
            _ => {
                out.push(TStmt::Assign {
                    local: target,
                    value: built,
                });
                Ok(())
            }
        }
    }

    pub(super) fn inherited_init(
        &mut self,
        line: u32,
        ty: Ty,
        base_name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let (Some(parent), Ty::Class(id)) = (sigs.superclass(ty), ty) else {
            return Err(CheckError::at(
                line,
                "internal error: a class has a superclass",
            ));
        };
        let Ty::Class(parent_id) = parent else {
            return Err(CheckError::at(
                line,
                "internal error: a superclass is a class",
            ));
        };
        let parent_name = sigs.owner_name(parent).unwrap_or_default();
        let built = self.call(line, &parent_name, args, Some(parent))?;
        self.expect(line, parent, built.ty())?;
        let layout = sigs
            .struct_sig(id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown class layout"))?;
        let parent_layout = sigs
            .struct_sig(parent_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown class layout"))?;
        let held = self.temp(parent);
        let mut built = Some(built);
        let mut values = Vec::new();
        let inherited = parent_layout.members().count();
        for (position, (index, field)) in layout.members().enumerate() {
            if position < inherited {
                let base = match built.take() {
                    Some(init) => TExpr::Bind {
                        local: held,
                        init: Box::new(init),
                    },
                    None => TExpr::Local(held, parent),
                };
                values.push(TExpr::Moved(Box::new(TExpr::Field {
                    base: Box::new(base),
                    index,
                    ty: field.ty(),
                })));
                continue;
            }
            let Some(default) = sigs.field_default(base_name, field.name()) else {
                return Err(CheckError::at(
                    line,
                    "internal error: a member has no default",
                ));
            };
            self.expected = Some(field.ty());
            let value = self.value(default)?;
            values.push(self.coerce(line, field.ty(), value)?);
        }
        let made = sigs.construct(ty, values);
        Ok(match built {
            Some(init) => TExpr::Then {
                value: Box::new(made),
                after: vec![TStmt::Eval(init)],
            },
            None => TExpr::Then {
                value: Box::new(made),
                after: vec![TStmt::Free(TExpr::Local(held, parent))],
            },
        })
    }

    pub(super) fn struct_init(
        &mut self,
        line: u32,
        def: usize,
        explicit: Option<&[TypeRef]>,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let generics = sigs.struct_generics(def);
        let base_name = sigs.struct_sig_of_def(def).unwrap_or_default();
        let from_expected = match (explicit, expected) {
            (None, Some(expected)) if !generics.is_empty() => {
                sigs.instance_arguments(expected, def).filter(|targs| {
                    targs
                        .iter()
                        .any(|t| sigs.existential_protocol(*t).is_some())
                })
            }
            _ => None,
        };
        let inferring = !generics.is_empty() && explicit.is_none() && from_expected.is_none();
        let mut default_scope: Vec<(String, Ty)> = Vec::new();
        let pattern_id = if inferring {
            let identity: Vec<Ty> = (0..generics.len()).map(Ty::Param).collect();
            sigs.instantiate_struct(def, identity, &scope_of(generics), line)?
        } else {
            let type_args = match from_expected {
                Some(targs) => targs,
                None => {
                    self.explicit_args(line, &base_name, generics.len(), explicit.unwrap_or(&[]))?
                }
            };
            default_scope = generics
                .iter()
                .cloned()
                .zip(type_args.iter().copied())
                .collect();
            sigs.instantiate_struct(def, type_args, &self.scope, line)?
        };
        let sig = sigs
            .struct_sig(pattern_id)
            .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
        let members: Vec<&FieldSig> = sig.members().map(|(_, f)| f).collect();
        if let Some(parent) = sigs.inherited_init_owner(sigs.struct_ty(def, pattern_id)) {
            let own_values_given = !inferring
                && members
                    .iter()
                    .skip(sigs.inherited_member_count(sigs.struct_ty(def, pattern_id)))
                    .all(|field| sigs.field_default(&base_name, field.name()).is_some());
            if !own_values_given {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{base_name}' must declare an initializer because its superclass '{parent}' does"
                    ),
                ));
            }
            return self.inherited_init(line, sigs.struct_ty(def, pattern_id), &base_name, args);
        }
        let class_ty = sigs.struct_ty(def, pattern_id);
        let default_of = |name: &str| {
            sigs.field_default(&base_name, name)
                .or_else(|| sigs.inherited_default(class_ty, name))
        };
        let defaults = members
            .iter()
            .any(|field| default_of(field.name()).is_some());
        if inferring
            && members.iter().any(|field| {
                default_of(field.name()).is_some_and(|value| !matches!(value.kind(), ExprKind::Nil))
            })
        {
            return Err(CheckError::at(
                line,
                "a member with a default value is not supported in a generic type yet",
            ));
        }
        if args.len() != members.len() && !defaults {
            return Err(CheckError::at(
                line,
                format!(
                    "'{}' takes {} member(s), but {} were given",
                    sig.name(),
                    members.len(),
                    args.len()
                ),
            ));
        }
        let mut values = Vec::with_capacity(members.len());
        let mut omitted = Vec::new();
        let mut deferred = Vec::new();
        let mut given = args.iter().peekable();
        for (position, field) in members.iter().enumerate() {
            let last = position + 1 == members.len();
            let wanted = given
                .peek()
                .is_some_and(|a| a.label() == Some(field.name()) || (a.is_trailing() && last));
            let default = default_of(field.name());
            let value = match (wanted, default) {
                (true, _) => given.next().map(Arg::value),
                (false, Some(default)) => Some(default),
                (false, None) => {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "expected the label '{}' here, in the order the members are declared",
                            field.name()
                        ),
                    ));
                }
            };
            let Some(value) = value else { continue };
            if inferring && !wanted {
                omitted.push(position);
                continue;
            }
            if inferring
                && let ExprKind::Closure(closure) = value.kind()
                && sigs.func_parts(field.ty()).is_some()
            {
                deferred.push((values.len(), position, closure));
                values.push(TExpr::Int(0));
                continue;
            }
            if !inferring {
                self.expected = Some(field.ty());
            }
            let value = if wanted || default_scope.is_empty() {
                self.value(value)
            } else {
                let caller = std::mem::replace(&mut self.scope, default_scope.clone());
                let checked = self.value(value);
                self.scope = caller;
                checked
            };
            let mut value = value?;
            if !inferring {
                value = self.coerce(line, field.ty(), value)?;
            }
            values.push(value);
        }
        if let Some(extra) = given.next() {
            return Err(CheckError::at(
                line,
                match extra.label() {
                    Some(label) => format!(
                        "'{label}' is not a member that can be given here, in the order the members are declared"
                    ),
                    None => format!("'{}' takes labeled values", sig.name()),
                },
            ));
        }
        if !deferred.is_empty() {
            let mut bound: Vec<Option<Ty>> = vec![None; generics.len()];
            let mut at = 0;
            for (position, field) in members.iter().enumerate() {
                if omitted.contains(&position) {
                    continue;
                }
                if !deferred.iter().any(|(index, ..)| *index == at) {
                    let mut attempt = bound.clone();
                    if sigs.unify(field.ty(), values[at].ty(), &mut attempt) {
                        bound = attempt;
                    }
                }
                at += 1;
            }
            for (index, position, closure) in deferred {
                let Some((pattern_params, pattern_ret)) = sigs.func_parts(members[position].ty())
                else {
                    continue;
                };
                let implicit = closure.params().is_none();
                let known: Option<Vec<Ty>> = pattern_params
                    .iter()
                    .map(|p| {
                        sigs.subst_known(*p, &bound)
                            .map(|ty| Signatures::rewritten(ty, &self.rewrites))
                            .or_else(|| implicit.then_some(Ty::Void))
                    })
                    .collect();
                let ret = sigs
                    .subst_known(pattern_ret, &bound)
                    .map(|ty| Signatures::rewritten(ty, &self.rewrites));
                values[index] = self.closure_value(line, closure, known, ret)?;
                let mut attempt = bound.clone();
                if sigs.unify(members[position].ty(), values[index].ty(), &mut attempt) {
                    bound = attempt;
                }
            }
        }
        let id = if inferring {
            let patterns: Vec<Ty> = members
                .iter()
                .enumerate()
                .filter(|(position, _)| !omitted.contains(position))
                .map(|(_, f)| f.ty())
                .collect();
            let context = expected.map(|e| (sigs.struct_ty(def, pattern_id), e));
            let type_args = self.infer(line, &base_name, generics, &patterns, &values, context)?;
            sigs.instantiate_struct(def, type_args, &self.scope, line)?
        } else {
            pattern_id
        };
        if !omitted.is_empty() {
            let concrete = sigs
                .struct_sig(id)
                .ok_or_else(|| CheckError::at(line, "internal error: unknown struct"))?;
            let types: Vec<Ty> = concrete.members().map(|(_, f)| f.ty()).collect();
            for position in omitted {
                self.expected = Some(types[position]);
                let nil = self.value(&Expr::new(line, ExprKind::Nil))?;
                values.insert(position, self.coerce(line, types[position], nil)?);
            }
        }
        Ok(sigs.construct(sigs.struct_ty(def, id), values))
    }
}
