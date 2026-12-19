use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn metatype_operand(&mut self, base: &Expr) -> Option<Ty> {
        let held = self.value(base).ok()?;
        self.sigs.meta_target(held.ty())
    }

    pub(super) fn dynamic_init(
        &mut self,
        line: u32,
        target: Ty,
        protocol: &str,
        meta: TExpr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let own = [protocol.to_string()];
        let found = sigs.init_requirements(&own).into_iter().find(|(_, r)| {
            r.params().len() == args.len()
                && r.params()
                    .iter()
                    .zip(args)
                    .all(|(param, arg)| arg.fits(param.label()))
        });
        let Some((owner, requirement)) = found else {
            return Err(CheckError::at(
                line,
                format!(
                    "{} has no initializer requirement for these arguments",
                    self.name_of(target)
                ),
            ));
        };
        let (owner, requirement) = (owner.name().to_string(), requirement.clone());
        let desc_name = self.fresh_name("$desc");
        let desc = self.declare(line, &desc_name, Ty::Int, false)?;
        self.prelude.push(TStmt::Let {
            local: desc,
            init: TExpr::Field {
                base: Box::new(meta),
                index: 0,
                ty: Ty::Int,
            },
        });
        let mut locals = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(requirement.params()) {
            self.expected = Some(param.ty());
            let value = self.value(arg.value())?;
            let value = self.coerce(line, param.ty(), value)?;
            let name = self.fresh_name("$arg");
            let local = self.declare(line, &name, param.ty(), false)?;
            self.prelude.push(TStmt::Let { local, init: value });
            locals.push(TExpr::Local(local, param.ty()));
        }
        let result_name = self.fresh_name("$made");
        let result = self.declare(line, &result_name, target, true)?;
        self.prelude.push(TStmt::Let {
            local: result,
            init: TExpr::Zero(target),
        });
        let mut chain = vec![TStmt::Fatal(
            "Fatal error: no initializer for this metatype\n".to_string(),
        )];
        let conformers = sigs.existential_conformers(protocol)?;
        for conformer in conformers.into_iter().rev() {
            let (key, ty, boxed) = match conformer {
                crate::sigs::Conformer::Class(ty) => (ty, ty, None),
                crate::sigs::Conformer::Boxed { value, boxed } => (boxed, value, Some(boxed)),
            };
            let made = TExpr::Witness {
                protocol: owner.clone(),
                method: requirement.name().to_string(),
                self_ty: ty,
                method_args: Vec::new(),
                args: locals.clone(),
                ret: ty,
            };
            let made = match boxed {
                Some(boxed) => sigs.construct(boxed, vec![made]),
                None => made,
            };
            chain = vec![TStmt::If {
                cond: TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(TExpr::Local(desc, Ty::Int)),
                    rhs: Box::new(TExpr::ClassDesc(key)),
                },
                then_body: vec![TStmt::Assign {
                    local: result,
                    value: made,
                }],
                else_body: chain,
            }];
        }
        self.prelude.extend(chain);
        Ok(TExpr::Local(result, target))
    }

    #[inline(never)]
    pub(super) fn is_swift_module(&self, base: &Expr) -> bool {
        matches!(base.kind(), ExprKind::Ident(n) if n == "Swift" && self.lookup(n, base.line()).is_err())
    }

    #[inline(never)]
    pub(super) fn is_type_init(&mut self, line: u32, base: &Expr) -> bool {
        matches!(self.type_operand(line, base), Some(Ok(ty)) if self.sigs.owner_name(ty).is_some())
    }

    #[inline(never)]
    pub(super) fn type_init_call(
        &mut self,
        line: u32,
        base: &Expr,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let Some(Ok(ty)) = self.type_operand(line, base) else {
            return Err(CheckError::at(line, "internal error: not a type name"));
        };
        self.meta_init_of(line, ty, args)
    }

    #[inline(never)]
    pub(super) fn apply_expr(
        &mut self,
        line: u32,
        func: &Expr,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if let (ExprKind::Closure(_), Some(result)) = (func.kind(), expected) {
            self.expected = Some(self.sigs.func_ty(Vec::new(), result));
        }
        let target = self.value(func)?;
        if self.sigs.func_parts(target.ty()).is_none() && self.has_call_as_function(target.ty()) {
            return self.method_call(line, func, CALL_AS_FUNCTION, args, expected, None);
        }
        self.apply_value(line, "function", target, None, args)
    }

    pub(super) fn has_call_as_function(&self, ty: Ty) -> bool {
        let sigs = self.sigs;
        sigs.resolve_method(ty, CALL_AS_FUNCTION).is_some()
            || (sigs.is_overloaded_method(CALL_AS_FUNCTION)
                && !sigs
                    .method_candidates(ty, CALL_AS_FUNCTION, &self.bound_of(ty), &self.bounds)
                    .is_empty())
    }

    pub(super) fn meta_init_of(&mut self, line: u32, target: Ty, args: &[Arg]) -> CResult<TExpr> {
        match self.sigs.owner_name(target) {
            Some(owner) if self.sigs.type_arguments(target).is_empty() => {
                self.call(line, &owner, args, Some(target))
            }
            _ => Err(CheckError::at(
                line,
                format!(
                    "'.init' needs a type without type arguments from its context, but found {}",
                    self.name_of(target)
                ),
            )),
        }
    }

    pub(super) fn meta_init(
        &mut self,
        line: u32,
        target: Ty,
        meta: TExpr,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if target.is_param_like() {
            return self.param_init(line, target, args);
        }
        let sigs = self.sigs;
        if let Some(protocol) = sigs.existential_protocol(target) {
            return self.dynamic_init(line, target, &protocol, meta, args);
        }
        match sigs.owner_name(target) {
            Some(owner) if sigs.type_arguments(target).is_empty() => {
                self.call(line, &owner, args, expected)
            }
            _ => Err(CheckError::at(
                line,
                format!(
                    "'init' through a metatype of {} is not supported",
                    self.name_of(target)
                ),
            )),
        }
    }

    pub(super) fn meta_text(&self, value: TExpr) -> TExpr {
        TExpr::DescName(Box::new(TExpr::Field {
            base: Box::new(value),
            index: 0,
            ty: Ty::Int,
        }))
    }

    pub(super) fn meta_value(&self, line: u32, target: Ty) -> CResult<TExpr> {
        if self.sigs.existential_protocol(target).is_some() {
            return Err(CheckError::at(
                line,
                format!(
                    "the metatype of the protocol {} is not supported",
                    self.name_of(target)
                ),
            ));
        }
        self.meta_with(line, target, TExpr::ClassDesc(target))
    }

    pub(super) fn meta_with(&self, line: u32, target: Ty, desc: TExpr) -> CResult<TExpr> {
        let ty = self
            .sigs
            .meta_of(target)
            .map_err(|e| CheckError::at(line, e.message()))?;
        Ok(TExpr::StructInit {
            ty,
            args: vec![desc],
        })
    }

    pub(super) fn type_operand(&mut self, line: u32, expr: &Expr) -> Option<CResult<Ty>> {
        let written = match expr.kind() {
            ExprKind::Ident(name) => {
                if self.lookup(name, line).is_ok() {
                    return None;
                }
                TypeRef::from(name.as_str())
            }
            ExprKind::Member { .. } => TypeRef::from(self.type_path(expr)?.as_str()),
            _ => crate::parser::expr_as_type(expr)?,
        };
        Some(self.sigs.resolve_type(&written, &self.scope, line))
    }
}

impl<'a> FnCx<'a> {
    pub(super) fn bit_cast(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage = "unsafeBitCast takes a value and 'to:' a metatype";
        let [value, target] = args else {
            return Err(CheckError::at(line, usage));
        };
        if value.label().is_some() || target.label() != Some("to") {
            return Err(CheckError::at(line, usage));
        }
        let value = self.value(value.value())?;
        let target = self.value(target.value())?;
        let Some(to) = self.sigs.meta_target(target.ty()) else {
            return Err(CheckError::at(line, usage));
        };
        let from = value.ty();
        if from != to && !self.sigs.has_param(from) && !self.sigs.has_param(to) {
            return Err(CheckError::at(
                line,
                format!(
                    "unsafeBitCast cannot change {} to {}",
                    self.name_of(from),
                    self.name_of(to)
                ),
            ));
        }
        Ok(TExpr::Retag(Box::new(value), to))
    }
}
