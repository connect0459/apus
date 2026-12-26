use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn dispatch_call(
        &mut self,
        line: u32,
        receiver: TExpr,
        protocol: &str,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let own = [protocol.to_string()];
        let (protocol, requirement) = sigs
            .protocol_closure(&own)
            .into_iter()
            .find_map(|owner| Some((owner, sigs.protocol(owner)?.requirement(name)?)))
            .ok_or_else(|| {
                CheckError::at(
                    line,
                    format!("'{name}' is not a requirement of the protocol '{protocol}'"),
                )
            })?;
        if requirement.is_mutating() {
            return Err(CheckError::at(
                line,
                format!(
                    "the mutating requirement '{name}' cannot be called through a value of the protocol '{protocol}'"
                ),
            ));
        }
        let params = requirement.params();
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut checked = vec![receiver];
        for (arg, param) in args.iter().zip(params) {
            self.expect_label(line, arg, param.label())?;
            self.expected = Some(param.ty());
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, param.ty(), value)?);
        }
        Ok(TExpr::Dispatch {
            protocol: protocol.to_string(),
            method: name.to_string(),
            args: checked,
            ret: requirement.ret(),
        })
    }

    pub(super) fn witness_call(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        ty: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let (protocol, requirement) = sigs.find_requirement(&bound, name).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'{name}' is not a requirement of the constraints of {}",
                    self.name_of(ty)
                ),
            )
        })?;
        if requirement.is_mutating() && !self.is_mutable_variable(base) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot call the mutating method '{name}' on a constant or a temporary value"
                ),
            ));
        }
        let (values, method_args, ret) =
            self.requirement_arguments(line, name, requirement, ty, args)?;
        let mut checked = vec![receiver];
        checked.extend(values);
        Ok(TExpr::Witness {
            protocol: protocol.name().to_string(),
            method: name.to_string(),
            self_ty: ty,
            method_args,
            args: checked,
            ret,
        })
    }

    pub(super) fn requirement_arguments(
        &mut self,
        line: u32,
        name: &str,
        requirement: &Requirement,
        ty: Ty,
        args: &[Arg],
    ) -> CResult<(Vec<TExpr>, Vec<Ty>, Ty)> {
        let sigs = self.sigs;
        let params = requirement.params();
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut values = Vec::with_capacity(args.len());
        if requirement.generics().is_empty() {
            for (arg, param) in args.iter().zip(params) {
                self.expect_label(line, arg, param.label())?;
                let wanted =
                    sigs.subst_with(param.ty(), &[ty], &self.scope, &self.rewrites, line)?;
                if !sigs.has_param(wanted) {
                    self.expected = Some(wanted);
                }
                let value = self.value(arg.value())?;
                values.push(self.coerce(line, wanted, value)?);
            }
            let ret =
                sigs.subst_with(requirement.ret(), &[ty], &self.scope, &self.rewrites, line)?;
            return Ok((values, Vec::new(), ret));
        }
        let mut checked = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(params) {
            self.expect_label(line, arg, param.label())?;
            if !sigs.has_param(param.ty()) {
                self.expected = Some(param.ty());
            }
            checked.push(self.value(arg.value())?);
        }
        let mut names = vec![SELF_TYPE.to_string()];
        names.extend(requirement.generics().iter().cloned());
        let mut bound = vec![None; names.len()];
        bound[0] = Some(ty);
        let patterns: Vec<Ty> = params.iter().map(ParamSig::ty).collect();
        let type_args = self.infer_from(bound, line, name, &names, &patterns, &checked, None)?;
        if let Some((held, protocol)) = sigs.unsatisfied_bound(
            requirement.bounds(),
            &type_args,
            &self.bounds,
            &self.extra_bounds,
        ) {
            return Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{name}'",
                    self.name_of(held)
                ),
            ));
        }
        for (value, param) in checked.into_iter().zip(params) {
            let wanted =
                sigs.subst_with(param.ty(), &type_args, &self.scope, &self.rewrites, line)?;
            values.push(self.coerce(line, wanted, value)?);
        }
        let ret = sigs.subst_with(
            requirement.ret(),
            &type_args,
            &self.scope,
            &self.rewrites,
            line,
        )?;
        Ok((values, type_args[1..].to_vec(), ret))
    }

    fn class_bound_init(
        &mut self,
        line: u32,
        ty: Ty,
        bound: &[String],
        args: &[Arg],
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        for class in bound.iter().filter(|name| sigs.class_named(name).is_some()) {
            let prefix = format!("{class}.");
            let found = sigs.initializers(class).iter().find(|init| {
                sigs.func(init).is_some_and(|sig| {
                    sig.params().len() == args.len()
                        && sig
                            .params()
                            .iter()
                            .zip(args)
                            .all(|(param, arg)| arg.fits(param.label()))
                })
            });
            let Some((init, sig)) = found.and_then(|init| Some((init, sigs.func(init)?))) else {
                continue;
            };
            let mut checked = Vec::with_capacity(args.len());
            for (arg, param) in args.iter().zip(sig.params()) {
                self.expected = Some(param.ty());
                let value = self.value(arg.value())?;
                checked.push(self.coerce(line, param.ty(), value)?);
            }
            return Ok(Some(TExpr::Witness {
                protocol: class.clone(),
                method: init.strip_prefix(&prefix).unwrap_or(init).to_string(),
                self_ty: ty,
                method_args: Vec::new(),
                args: checked,
                ret: ty,
            }));
        }
        Ok(None)
    }

    pub(super) fn param_init(&mut self, line: u32, ty: Ty, args: &[Arg]) -> CResult<TExpr> {
        let sigs = self.sigs;
        let bound = self.bound_of(ty);
        let found = sigs.init_requirements(&bound).into_iter().find(|(_, r)| {
            r.params().len() == args.len()
                && r.params()
                    .iter()
                    .zip(args)
                    .all(|(param, arg)| arg.fits(param.label()))
        });
        let Some((protocol, requirement)) = found else {
            if let Some(built) = self.class_bound_init(line, ty, &bound, args)? {
                return Ok(built);
            }
            return Err(CheckError::at(
                line,
                format!(
                    "{} has no initializer requirement for these arguments: constrain it to a protocol that declares one",
                    self.name_of(ty)
                ),
            ));
        };
        let mut checked = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(requirement.params()) {
            let wanted = sigs.subst_with(param.ty(), &[ty], &self.scope, &self.rewrites, line)?;
            if !sigs.has_param(wanted) {
                self.expected = Some(wanted);
            }
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, wanted, value)?);
        }
        let ret = sigs.subst_with(requirement.ret(), &[ty], &self.scope, &self.rewrites, line)?;
        Ok(TExpr::Witness {
            protocol: protocol.name().to_string(),
            method: requirement.name().to_string(),
            self_ty: ty,
            method_args: Vec::new(),
            args: checked,
            ret,
        })
    }

    pub(super) fn parameter_operator(
        &mut self,
        line: u32,
        op: BinOp,
        ty: Ty,
        lhs: TExpr,
        rhs: TExpr,
    ) -> CResult<TExpr> {
        let bound = self.bound_of(ty);
        let (protocol, method) = match op {
            BinOp::Eq | BinOp::Ne => (EQUATABLE, "=="),
            BinOp::Lt => (COMPARABLE, "<"),
            BinOp::Gt => (COMPARABLE, ">"),
            BinOp::Le => (COMPARABLE, "<="),
            BinOp::Ge => (COMPARABLE, ">="),
            BinOp::Add => (NUMERIC, "+"),
            BinOp::Sub => (NUMERIC, "-"),
            BinOp::Mul => (NUMERIC, "*"),
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("the operator is not supported for {}", self.name_of(ty)),
                ));
            }
        };
        if !bound_includes(&bound, protocol) {
            return Err(CheckError::at(
                line,
                format!(
                    "{} needs the constraint '{protocol}' to be used with this operator",
                    self.name_of(ty)
                ),
            ));
        }
        self.expect(line, ty, rhs.ty())?;
        let witness = TExpr::Witness {
            protocol: protocol.to_string(),
            method: method.to_string(),
            self_ty: ty,
            method_args: Vec::new(),
            args: vec![lhs, rhs],
            ret: if protocol == NUMERIC { ty } else { Ty::Bool },
        };
        Ok(if op == BinOp::Ne {
            TExpr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(witness),
            }
        } else {
            witness
        })
    }

    pub(super) fn operands(&self, line: u32, op: BinOp, lhs: Ty, rhs: Ty) -> CResult<()> {
        match op {
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::Div
            | BinOp::Lt
            | BinOp::Gt
            | BinOp::Le
            | BinOp::Ge
                if lhs == Ty::Double =>
            {
                self.expect(line, Ty::Double, rhs)
            }
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge if lhs == Ty::Str => {
                self.expect(line, Ty::Str, rhs)
            }
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge if lhs == Ty::Char => {
                self.expect(line, Ty::Char, rhs)
            }
            BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::Div
            | BinOp::Rem
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::Lt
            | BinOp::Gt
            | BinOp::Le
            | BinOp::Ge => {
                self.expect(line, Ty::Int, lhs)?;
                self.expect(line, Ty::Int, rhs)
            }
            BinOp::Eq | BinOp::Ne => {
                self.expect(line, lhs, rhs)?;
                let comparable = matches!(
                    lhs,
                    Ty::Int | Ty::Double | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_)
                ) || self.sigs.array_element(lhs).is_some()
                    || self.sigs.table_parts(lhs).is_some()
                    || (lhs.is_struct() && self.sigs.enum_of(lhs).is_none())
                    || (self.sigs.payload_enum(lhs).is_some()
                        && self.sigs.conforms(lhs, EQUATABLE));
                if comparable {
                    Ok(())
                } else {
                    Err(CheckError::at(
                        line,
                        format!("equality is not supported for {} yet", self.name_of(lhs)),
                    ))
                }
            }
            BinOp::Is | BinOp::IsNot => {
                if lhs.is_class()
                    && rhs.is_class()
                    && (self.sigs.is_subclass(lhs, rhs) || self.sigs.is_subclass(rhs, lhs))
                {
                    Ok(())
                } else {
                    Err(CheckError::at(
                        line,
                        "'===' and '!==' compare instances of related classes",
                    ))
                }
            }
            BinOp::And | BinOp::Or => {
                self.expect(line, Ty::Bool, lhs)?;
                self.expect(line, Ty::Bool, rhs)
            }
            BinOp::FAdd | BinOp::FSub | BinOp::FMul | BinOp::FDiv => {
                self.expect(line, Ty::Double, lhs)?;
                self.expect(line, Ty::Double, rhs)
            }
        }
    }

    pub(super) fn call(
        &mut self,
        line: u32,
        callee: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        self.call_with(line, callee, args, expected, None)
    }

    pub(super) fn call_with(
        &mut self,
        line: u32,
        callee: &str,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        if let Some(op) = operator_of_call(callee) {
            return self.custom_operator(line, &op, args, expected);
        }
        if explicit.is_none()
            && self.lookup(callee, line).is_err()
            && self.sigs.alias_generic_count(callee, &self.scope) > 0
        {
            return Err(CheckError::at(
                line,
                format!("the type alias '{callee}' needs its type arguments: write {callee}<...>"),
            ));
        }
        if let Some(target) = self.alias_callee(callee, explicit) {
            let type_args = target.args().to_vec();
            let explicit = (!type_args.is_empty()).then_some(type_args.as_slice());
            return self.call_with(line, target.name(), args, expected, explicit);
        }
        if explicit.is_none()
            && self.lookup(callee, line).is_err()
            && let Some(ty) = self
                .scope
                .iter()
                .rev()
                .find(|(name, _)| name == callee)
                .map(|(_, ty)| *ty)
        {
            if ty.is_param_like() {
                return self.param_init(line, ty, args);
            }
            return self.meta_init_of(line, ty, args);
        }
        if matches!(callee, ARRAY | DICTIONARY | SET) {
            return self.collection_init(line, callee, explicit, args, expected);
        }
        if callee == "type"
            && explicit.is_none()
            && self.lookup(callee, line).is_err()
            && self.sigs.func(callee).is_none()
        {
            let [arg] = args else {
                return Err(CheckError::at(line, "type(of:) takes one value"));
            };
            if arg.label() != Some("of") {
                return Err(CheckError::at(
                    line,
                    "type(of:) takes one value labeled 'of'",
                ));
            }
            let held = self.value(arg.value())?;
            let ty = held.ty();
            if ty.is_class() && !self.sigs.has_param(ty) {
                let desc = TExpr::Field {
                    base: Box::new(held),
                    index: DESC_SLOT,
                    ty: Ty::Int,
                };
                return self.meta_with(line, ty, desc);
            }
            return self.meta_value(line, ty);
        }
        if callee == PACK_LITERAL {
            let values = args
                .iter()
                .map(|arg| self.value(arg.value()))
                .collect::<CResult<Vec<_>>>()?;
            let ty = self
                .sigs
                .pack_of(values.iter().map(TExpr::ty).collect(), line)?;
            return Ok(TExpr::StructInit { ty, args: values });
        }
        if callee == "_combineHash" && self.sigs.func(callee).is_none() {
            let [state, value] = args else {
                return Err(CheckError::at(
                    line,
                    "_combineHash takes a state and a value",
                ));
            };
            let state = self.value(state.value())?;
            self.expect(line, Ty::Int, state.ty())?;
            let value = self.value(value.value())?;
            let ty = value.ty();
            return Ok(TExpr::Call {
                callee: COMBINE.to_string(),
                type_args: vec![ty],
                args: vec![state, value],
                ret: Ty::Int,
            });
        }
        if matches!(callee, "_doubleExp" | "_doubleParse") && self.sigs.func(callee).is_none() {
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                values.push(self.value(arg.value())?);
            }
            let op = if callee == "_doubleExp" {
                StrOp::DoubleExp
            } else {
                StrOp::ParseDouble
            };
            return Ok(TExpr::StrOp { op, args: values });
        }
        if callee == "Optional"
            && args.len() == 1
            && args[0].label().is_none()
            && self.sigs.func(callee).is_none()
            && self.sigs.struct_def(callee).is_none()
        {
            let value = self.value(args[0].value())?;
            let wrapped = self.sigs.optional_of(value.ty())?;
            return self.coerce(line, wrapped, value);
        }
        if callee == "unsafeBitCast"
            && explicit.is_none()
            && self.lookup(callee, line).is_err()
            && self.sigs.func(callee).is_none()
        {
            return self.bit_cast(line, args);
        }
        if callee == "zip" && self.lookup(callee, line).is_err() && self.sigs.func(callee).is_none()
        {
            return self.zip_call(line, args);
        }
        if callee == "isKnownUniquelyReferenced"
            && self.lookup(callee, line).is_err()
            && self.sigs.func(callee).is_none()
        {
            return self.unique_reference(line, args);
        }
        if let Ok(binding) = self.lookup(callee, line)
            && self.sigs.func_parts(binding.ty).is_some()
        {
            return self.call_value(line, callee, binding, args);
        }
        if let Ok(binding) = self.lookup(callee, line)
            && self.has_call_as_function(binding.ty)
        {
            let base = Expr::new(line, ExprKind::Ident(callee.to_string()));
            return self.method_call(line, &base, CALL_AS_FUNCTION, args, expected, None);
        }
        if explicit.is_none()
            && !self.init_only
            && self.lookup(callee, line).is_err()
            && self
                .sigs
                .func(&format!("{callee}.{CALL_AS_FUNCTION}"))
                .is_some()
            && let Some((last, init_args)) = args.split_last()
            && last.label().is_none()
            && matches!(last.value().kind(), ExprKind::Closure(_))
        {
            let saved = std::mem::replace(&mut self.init_only, true);
            let attempt = self.call_with(line, callee, args, expected, None);
            self.init_only = saved;
            if attempt.is_ok() {
                return attempt;
            }
            let made = Expr::new(
                line,
                ExprKind::Call {
                    callee: callee.to_string(),
                    args: init_args.to_vec(),
                },
            );
            return self.method_call(
                line,
                &made,
                CALL_AS_FUNCTION,
                std::slice::from_ref(last),
                expected,
                None,
            );
        }
        if let Some((_, template)) = self.templates.iter().rev().find(|(n, _)| n == callee) {
            let template = Rc::clone(template);
            return self.template_call(line, template, args, expected, explicit);
        }
        if matches!(callee, "Int" | "Bool" | "String" | "Character")
            && self.declares_init_for(callee, args)
        {
            return self.init_call(line, callee, args, expected, explicit);
        }
        if matches!(callee, "Int" | "Double")
            && self.sigs.func(callee).is_none()
            && self.sigs.struct_def(callee).is_none()
        {
            return self.number_conversion(line, callee, args);
        }
        if callee == "String" {
            return self.string_conversion(line, args);
        }
        if callee == "Character" {
            return self.character_conversion(line, args);
        }
        if callee == "UnicodeScalar" {
            return self.unicode_scalar_conversion(line, args);
        }
        let sigs = self.sigs;
        let type_callee = self.qualified_type(callee);
        let callee = type_callee.as_deref().unwrap_or(callee);
        if let Some(receiver) = self.lookup("self", line).ok()
            && (sigs.resolve_method(receiver.ty, callee).is_some()
                || (sigs.is_overloaded_method(callee)
                    && !sigs
                        .method_candidates(
                            receiver.ty,
                            callee,
                            &self.bound_of(receiver.ty),
                            &self.bounds,
                        )
                        .is_empty())
                || sigs
                    .extension_method(receiver.ty, callee, &self.bounds)
                    .is_some()
                || (receiver.ty.is_param_like()
                    && sigs
                        .find_requirement(&self.bound_of(receiver.ty), callee)
                        .is_some()))
        {
            let base = Expr::new(line, ExprKind::Ident("self".to_string()));
            return self.method_call(line, &base, callee, args, expected, explicit);
        }
        let is_type = sigs.struct_def(callee).is_some() || sigs.enum_def(callee).is_some();
        if is_type && self.init_replaces_memberwise(callee, args) {
            return self.init_call(line, callee, args, expected, explicit);
        }
        if let Some(def) = sigs.struct_def(callee) {
            return self.struct_init(line, def, None, args, expected);
        }
        if !sigs.overloads(callee).is_empty() {
            return self.overload_call(line, callee, args, expected, explicit);
        }
        let sig = sigs
            .func(callee)
            .ok_or_else(|| CheckError::at(line, format!("cannot find function '{callee}'")))?;
        let checked = self.check_arguments(line, callee, sig, args)?;
        let explicit = match explicit {
            Some(given) => Some(self.explicit_args(line, callee, sig.generics().len(), given)?),
            None => None,
        };
        self.finish_call(line, callee, sig, checked, expected, explicit)
    }

    pub(super) fn custom_operator(
        &mut self,
        line: u32,
        op: &str,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if let Some(first) = args.first() {
            let lhs_ty = self.value(first.value())?.ty();
            if let Some(function) = self.sigs.inout_operator_function(op, lhs_ty, args.len()) {
                let function = function.to_string();
                let mut passed: Vec<Arg> = args.to_vec();
                passed[0] = Arg::new(
                    None,
                    Expr::new(line, ExprKind::InOut(Box::new(first.value().clone()))),
                );
                return self.call_with(line, &function, &passed, expected, None);
            }
        }
        let mut operands = Vec::with_capacity(args.len());
        for arg in args {
            operands.push(self.value(arg.value())?);
        }
        let types: Vec<Ty> = operands.iter().map(TExpr::ty).collect();
        if self.sigs.operator_function(op, &types).is_none()
            && let Some(function) = self.autoclosure_operator(op, &types)
        {
            return self.call_with(line, &function, args, expected, None);
        }
        let Some(function) = self.sigs.operator_function(op, &types) else {
            let names: Vec<String> = types.iter().map(|ty| self.name_of(*ty)).collect();
            return Err(CheckError::at(
                line,
                format!(
                    "no operator '{op}' for operands of type {}",
                    names.join(" and ")
                ),
            ));
        };
        let function = function.to_string();
        self.operator_call(line, &function, operands, expected)
    }

    fn autoclosure_operator(&self, op: &str, types: &[Ty]) -> Option<String> {
        (1..types.len()).find_map(|index| {
            let mut variant = types.to_vec();
            variant[index] = self.sigs.func_ty(Vec::new(), types[index]);
            let function = self.sigs.operator_function(op, &variant)?;
            let sig = self.sigs.func(function)?;
            sig.params()
                .get(index)
                .is_some_and(ParamSig::is_autoclosure)
                .then(|| function.to_string())
        })
    }

    pub(super) fn operator_call(
        &mut self,
        line: u32,
        function: &str,
        args: Vec<TExpr>,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let sig = sigs.func(function).ok_or_else(|| {
            CheckError::at(
                line,
                format!("internal error: no operator function '{function}'"),
            )
        })?;
        self.finish_call(line, function, sig, args, expected, None)
    }

    pub(super) fn check_arguments(
        &mut self,
        line: u32,
        callee: &str,
        sig: &FuncSig,
        args: &[Arg],
    ) -> CResult<Vec<TExpr>> {
        let args = &complete_arguments(sig.params(), args)[..];
        if args.len() != sig.params().len() {
            return Err(argument_count_error(line, callee, sig.params().len(), args));
        }
        self.check_values(line, sig, sig.params(), args, Vec::new())
    }

    pub(super) fn unique_reference(&mut self, line: u32, args: &[Arg]) -> CResult<TExpr> {
        let usage =
            "isKnownUniquelyReferenced takes one unlabeled class reference, written with '&'";
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label().is_some() {
            return Err(CheckError::at(line, usage));
        }
        let target = match arg.value().kind() {
            ExprKind::InOut(target) => target,
            _ => arg.value(),
        };
        let reference = self.value(target)?;
        if !reference.ty().is_class() {
            return Err(CheckError::at(
                line,
                format!(
                    "isKnownUniquelyReferenced needs a class instance, not {}",
                    self.name_of(reference.ty())
                ),
            ));
        }
        Ok(TExpr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(TExpr::Field {
                base: Box::new(reference),
                index: crate::tir::RC_SLOT,
                ty: Ty::Int,
            }),
            rhs: Box::new(TExpr::Int(1)),
        })
    }

    pub(super) fn inout_argument(&mut self, line: u32, expr: &Expr) -> CResult<TExpr> {
        let sigs = self.sigs;
        let ExprKind::InOut(target) = expr.kind() else {
            return Err(CheckError::at(
                line,
                "an inout argument needs '&' before the variable",
            ));
        };
        if !matches!(
            target.kind(),
            ExprKind::Ident(_)
                | ExprKind::Member { .. }
                | ExprKind::Index { .. }
                | ExprKind::IndexDefault { .. }
                | ExprKind::Unwrap(_)
        ) {
            return Err(CheckError::at(
                line,
                "only a variable, a member or an element can be changed",
            ));
        }
        let read = self.value(target)?;
        let ty = read.ty();
        let cell = sigs.cell_of(ty);
        let held = self.temp(cell);
        let copy = TExpr::Bind {
            local: held,
            init: Box::new(sigs.construct(cell, vec![read])),
        };
        let name = format!("$inout{}", self.locals.len());
        let result = self.declare(line, &name, ty, false)?;
        let written = Expr::new(line, ExprKind::Ident(name));
        let stores = vec![self.assign(line, target, None, &written)?];
        self.inout_after.push(TStmt::Let {
            local: result,
            init: TExpr::Field {
                base: Box::new(TExpr::Local(held, cell)),
                index: crate::tir::HEADER_SLOTS,
                ty,
            },
        });
        self.inout_after.extend(stores);
        Ok(copy)
    }

    #[inline(never)]
    fn throwing_adapter(
        &mut self,
        line: u32,
        written: &Expr,
        wanted: Ty,
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let ExprKind::Ident(name) = written.kind() else {
            return Ok(None);
        };
        if sigs.has_param(wanted) {
            return Ok(None);
        }
        let Some((wanted_params, wanted_ret)) = sigs.func_parts(wanted) else {
            return Ok(None);
        };
        let Some(payload) = sigs.result_payload(wanted_ret) else {
            return Ok(None);
        };
        if self
            .lookup(name, line)
            .is_ok_and(|binding| binding.ty == wanted)
        {
            return Ok(None);
        }
        let candidates = if payload == Ty::Bool {
            vec![Ty::Bool, Ty::Void]
        } else {
            vec![payload]
        };
        for candidate in candidates {
            let plain = sigs.func_ty(wanted_params.clone(), candidate);
            self.expected = Some(plain);
            let Ok(value) = self.value(written) else {
                continue;
            };
            if value.ty() != plain {
                continue;
            }
            let at = |kind| Expr::new(line, kind);
            let args: Vec<Arg> = (0..wanted_params.len())
                .map(|index| Arg::new(None, at(ExprKind::Ident(format!("${index}")))))
                .collect();
            let call = at(ExprKind::Call {
                callee: name.clone(),
                args,
            });
            let closure = ClosureExpr::new(None, None, vec![Stmt::new(line, StmtKind::Expr(call))]);
            return self
                .closure_value(line, &closure, Some(wanted_params), Some(wanted_ret))
                .map(Some);
        }
        Ok(None)
    }

    fn autoclosure_arguments(params: &[ParamSig], args: &[Arg]) -> Vec<Arg> {
        args.iter()
            .enumerate()
            .map(|(index, arg)| {
                let wanted = params.get(index).is_some_and(ParamSig::is_autoclosure);
                if !wanted || matches!(arg.value().kind(), ExprKind::Closure(_)) {
                    return arg.clone();
                }
                let line = arg.value().line();
                let body = vec![Stmt::new(line, StmtKind::Expr(arg.value().clone()))];
                let closure = Expr::new(
                    line,
                    ExprKind::Closure(Box::new(ClosureExpr::new(Some(Vec::new()), None, body))),
                );
                Arg::new(arg.label().map(str::to_string), closure)
            })
            .collect()
    }

    pub(super) fn check_values(
        &mut self,
        line: u32,
        sig: &FuncSig,
        params: &[ParamSig],
        args: &[Arg],
        prefix: Vec<TExpr>,
    ) -> CResult<Vec<TExpr>> {
        let sigs = self.sigs;
        let wrapped = Self::autoclosure_arguments(params, args);
        let args = &wrapped[..];
        let mut checked: Vec<Option<TExpr>> = prefix.into_iter().map(Some).collect();
        let offset = checked.len();
        let mut deferred = Vec::new();
        for (index, (arg, param)) in args.iter().zip(params).enumerate() {
            self.expect_label(line, arg, param.label())?;
            if param.is_inout() {
                let value = self.inout_argument(line, arg.value())?;
                checked.push(Some(value));
                continue;
            }
            if matches!(arg.value().kind(), ExprKind::InOut(_)) {
                return Err(CheckError::at(
                    line,
                    "'&' was written, but this parameter is not an inout parameter",
                ));
            }
            let closure_param = sigs.func_parts(param.ty()).is_some() && sigs.has_param(param.ty());
            let member_param = sigs.has_param(param.ty())
                && matches!(arg.value().kind(), ExprKind::ImplicitMember { .. });
            if member_param {
                deferred.push(index);
                checked.push(None);
                continue;
            }
            if closure_param && matches!(arg.value().kind(), ExprKind::Closure(_)) {
                deferred.push(index);
                checked.push(None);
                continue;
            }
            if !sigs.has_param(param.ty()) {
                self.expected = Some(param.ty());
            }
            if let Some(adapted) = self.throwing_adapter(line, arg.value(), param.ty())? {
                checked.push(Some(adapted));
                continue;
            }
            checked.push(Some(self.value(arg.value())?));
        }
        if !deferred.is_empty() {
            let patterns: Vec<Ty> = sig.params().iter().map(ParamSig::ty).collect();
            let mut bound: Vec<Option<Ty>> = vec![None; sig.generics().len()];
            for (pattern, value) in patterns.iter().zip(&checked) {
                if let Some(value) = value {
                    let mut attempt = bound.clone();
                    if sigs.unify(*pattern, value.ty(), &mut attempt) {
                        bound = attempt;
                    }
                }
            }
            for index in deferred {
                if matches!(args[index].value().kind(), ExprKind::ImplicitMember { .. }) {
                    let wanted = sigs
                        .subst_known(params[index].ty(), &bound)
                        .map(|ty| Signatures::rewritten(ty, &self.rewrites));
                    self.expected = wanted;
                    let value = self.value(args[index].value())?;
                    checked[offset + index] = Some(value);
                    continue;
                }
                let ExprKind::Closure(closure) = args[index].value().kind() else {
                    continue;
                };
                let pattern = params[index].ty();
                let Some((pattern_params, pattern_ret)) = sigs.func_parts(pattern) else {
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
                    .map(|ty| Signatures::rewritten(ty, &self.rewrites))
                    .or_else(|| sigs.is_result(pattern_ret).then_some(pattern_ret));
                let value = self.closure_value(line, closure, known, ret)?;
                checked[offset + index] = Some(value);
            }
        }
        Ok(checked.into_iter().flatten().collect())
    }
}
