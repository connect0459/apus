use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn child(&self, name: String, ret: Ty) -> FnCx<'a> {
        FnCx {
            sigs: self.sigs,
            scope: self.scope.clone(),
            expected: None,
            ret,
            locals: Vec::new(),
            scopes: vec![HashMap::new(), HashMap::new()],
            init_self: None,
            cell_self: None,
            cell_call: CellCall::default(),
            super_initialized: false,
            raw_assign: false,
            init_only: false,
            chain_values: Vec::new(),
            targets: Vec::new(),
            pending_label: None,
            bounds: self.bounds.clone(),
            name,
            owner: self.owner.clone(),
            counter: Rc::clone(&self.counter),
            captured: Vec::new(),
            unowned: Vec::new(),
            environment: Vec::new(),
            local_params: HashMap::new(),
            hoisted: Vec::new(),
            templates: self.templates.clone(),
            pack_parameters: self.pack_parameters.clone(),
            open_packs: self.open_packs.clone(),
            lenient_text: self.lenient_text,
            globals: Vec::new(),
            inout_params: Vec::new(),
            inout_after: Vec::new(),
            thrown: None,
            try_depth: 0,
            prelude: Vec::new(),
            handlers: Vec::new(),
            rewrites: self.rewrites.clone(),
            extra_bounds: self.extra_bounds.clone(),
            defers: Vec::new(),
        }
    }

    pub(super) fn generic_identity(&self) -> Vec<Ty> {
        let count = self
            .scope
            .iter()
            .filter_map(|(_, ty)| match ty {
                Ty::Param(index) => Some(index + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        if count == 0 {
            vec![Ty::Int]
        } else {
            (0..count).map(Ty::Param).collect()
        }
    }

    pub(super) fn next_closure_name(&self) -> String {
        let number = self.counter.get();
        self.counter.set(number + 1);
        format!("{}.$closure{}", self.owner, number)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn lift(
        &mut self,
        line: u32,
        names: &[String],
        parameters: &[(String, Ty)],
        ret: Ty,
        self_name: Option<(&str, Ty, &[ParamSig])>,
        listed: &[ListedCapture],
        inout: &[bool],
        body: impl FnOnce(&mut FnCx<'a>) -> CResult<Vec<TStmt>>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let name = self.next_closure_name();
        let mut cx = self.child(name.clone(), ret);
        cx.declare(line, "$env", Ty::Int, false)?;
        for (index, (param, ty)) in parameters.iter().enumerate() {
            let held = inout.get(index).copied().unwrap_or(false);
            let local = cx.declare(line, param, *ty, held)?;
            if held {
                cx.inout_params.push(local);
            }
        }
        let mut candidates: Vec<String> = names.to_vec();
        self.extend_with_template_names(&mut candidates);
        if !candidates.iter().any(|n| n == "self") {
            candidates.push("self".to_string());
        }
        let mut captures = Vec::new();
        let mut handled: Vec<&str> = Vec::new();
        for entry in listed {
            if entry.init.is_none() && !entry.copy && entry.kind == EnvKind::Strong {
                continue;
            }
            handled.push(entry.name.as_str());
            let (value, value_ty) = match &entry.init {
                Some(init) => (init.clone(), init.ty()),
                None => {
                    let outer = self.lookup(&entry.name, line)?;
                    (TExpr::Local(outer.local, outer.ty), outer.ty)
                }
            };
            let weakly = entry.kind != EnvKind::Strong;
            if weakly && !matches!(value_ty, Ty::Class(_)) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "'{}' cannot be captured weakly or unowned: it is {}, not a class instance",
                        entry.name,
                        self.name_of(value_ty)
                    ),
                ));
            }
            let (inner_ty, cell) = match entry.kind {
                EnvKind::Strong => (
                    value_ty,
                    sigs.construct(sigs.cell_of(value_ty), vec![value]),
                ),
                EnvKind::Weak => {
                    let optional = sigs.optional_of(value_ty)?;
                    let wrapped = TExpr::StructInit {
                        ty: optional,
                        args: vec![TExpr::Int(SOME_CASE as i64), value],
                    };
                    (
                        optional,
                        sigs.construct(sigs.weak_cell_of(value_ty), vec![wrapped]),
                    )
                }
                EnvKind::Unowned => (
                    value_ty,
                    sigs.construct(sigs.unowned_cell_of(value_ty), vec![value]),
                ),
            };
            let inner = cx.declare(line, &entry.name, inner_ty, false)?;
            cx.environment.push((inner, captures.len(), entry.kind));
            captures.push(cell);
        }
        for candidate in &candidates {
            if parameters.iter().any(|(p, _)| p == candidate)
                || handled.contains(&candidate.as_str())
            {
                continue;
            }
            if self_name.is_some_and(|(own, _, _)| own == candidate) {
                continue;
            }
            let Ok(outer) = self.lookup(candidate, line) else {
                continue;
            };
            if self.globals.iter().any(|(local, _)| *local == outer.local) {
                if !cx.scopes[0].contains_key(candidate.as_str()) {
                    cx.declare_global(candidate, outer.ty, outer.mutable)?;
                }
                continue;
            }
            if self.unowned.contains(&outer.local) {
                return Err(CheckError::at(
                    line,
                    format!("the 'unowned' variable '{candidate}' cannot be captured by a closure"),
                ));
            }
            let inherited = self
                .environment
                .iter()
                .find(|(l, _, _)| *l == outer.local)
                .map(|(_, _, kind)| *kind);
            let kind = inherited.unwrap_or(EnvKind::Strong);
            let mutable = outer.mutable && kind == EnvKind::Strong;
            let inner = cx.declare(line, candidate, outer.ty, mutable)?;
            if let Some(params) = self.local_params.get(&outer.local) {
                cx.local_params.insert(inner, params.clone());
            }
            cx.environment.push((inner, captures.len(), kind));
            if inherited.is_none() && !self.captured.contains(&outer.local) {
                self.captured.push(outer.local);
            }
            captures.push(TExpr::Capture(outer.local, outer.ty));
        }
        let mut prologue = Vec::new();
        if let Some((own, ty, params)) = self_name {
            let local = cx.declare(line, own, ty, false)?;
            cx.local_params.insert(local, params.to_vec());
            prologue.push(TStmt::Let {
                local,
                init: TExpr::Local(LocalId::new(0), ty),
            });
        }
        let mut statements = body(&mut cx)?;
        statements.splice(0..0, prologue);
        let param_types: Vec<Ty> = parameters
            .iter()
            .enumerate()
            .map(|(index, (_, ty))| {
                if inout.get(index).copied().unwrap_or(false) {
                    sigs.cell_of(*ty)
                } else {
                    *ty
                }
            })
            .collect();
        let typed = TFunc::new(
            name.clone(),
            1 + parameters.len(),
            cx.ret,
            cx.locals.clone(),
            statements,
        );
        let lowered = crate::capture::lower(
            &typed,
            &cx.captured,
            &cx.unowned,
            &cx.environment,
            &cx.globals,
            &cx.inout_params,
            sigs,
        );
        sigs.register_closure(name.clone(), Rc::new(lowered));
        let ty = sigs.func_ty(param_types.clone(), cx.ret);
        Ok(TExpr::Closure {
            func: name,
            type_args: self.generic_identity(),
            captures,
            params: param_types,
            ret: cx.ret,
            ty,
            drop: String::new(),
        })
    }

    pub(super) fn capture_list(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
    ) -> CResult<Vec<ListedCapture>> {
        let mut listed = Vec::new();
        for entry in closure.captures() {
            let kind = match entry.kind() {
                CaptureKind::Weak => EnvKind::Weak,
                CaptureKind::Unowned => EnvKind::Unowned,
                CaptureKind::Strong => EnvKind::Strong,
            };
            let init = match entry.value() {
                Some(expr) => {
                    self.expected = None;
                    Some(self.value(expr)?)
                }
                None => {
                    if self.lookup(entry.name(), line).is_err() {
                        return Err(CheckError::at(
                            line,
                            format!("cannot find '{}' in scope", entry.name()),
                        ));
                    }
                    None
                }
            };
            listed.push(ListedCapture {
                name: entry.name().to_string(),
                kind,
                copy: entry.name() != "self",
                init,
            });
        }
        Ok(listed)
    }

    pub(super) fn function_reference(
        &mut self,
        line: u32,
        name: &str,
        expected: Option<Ty>,
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let names: Vec<&String> = if sigs.overloads(name).is_empty() {
            sigs.function_name(name).into_iter().collect()
        } else {
            sigs.overloads(name).iter().collect()
        };
        let wanted = expected
            .map(|ty| sigs.unwrapped(ty).unwrap_or(ty))
            .and_then(|ty| sigs.func_parts(ty));
        let candidates: Vec<(&String, &FuncSig)> = names
            .into_iter()
            .filter_map(|candidate| Some((candidate, sigs.func(candidate)?)))
            .filter(|(_, sig)| {
                !sig.has_receiver()
                    && sig.params().iter().all(|param| !param.is_inout())
                    && match &wanted {
                        Some((params, ret)) => {
                            sig.params().len() == params.len()
                                && (!sig.generics().is_empty()
                                    || (sig.ret() == *ret
                                        && sig
                                            .params()
                                            .iter()
                                            .zip(params)
                                            .all(|(p, w)| p.ty() == *w)))
                        }
                        None => sig.generics().is_empty(),
                    }
            })
            .collect();
        let (callee, sig) = match candidates.as_slice() {
            [] if sigs.function_name(name).is_some() || !sigs.overloads(name).is_empty() => {
                return Err(CheckError::at(
                    line,
                    format!("no function '{name}' has the type that is expected here"),
                ));
            }
            [] => return Ok(None),
            [only] => *only,
            _ => {
                return Err(CheckError::at(
                    line,
                    format!("ambiguous use of '{name}' as a value"),
                ));
            }
        };
        let (params, ret) = match wanted {
            Some(found) => found,
            None => (sig.params().iter().map(ParamSig::ty).collect(), sig.ret()),
        };
        let args: Vec<Arg> = sig
            .params()
            .iter()
            .enumerate()
            .map(|(index, param)| {
                Arg::new(
                    param.label().map(str::to_string),
                    Expr::new(line, ExprKind::Ident(format!("${index}"))),
                )
            })
            .collect();
        let call = Expr::new(
            line,
            ExprKind::Call {
                callee: callee.clone(),
                args,
            },
        );
        let call = if sigs.is_result(ret) {
            Expr::new(
                line,
                ExprKind::Try {
                    kind: TryKind::Propagate,
                    expr: Box::new(call),
                },
            )
        } else {
            call
        };
        let closure = ClosureExpr::new(None, None, vec![Stmt::new(line, StmtKind::Expr(call))]);
        self.closure_value(line, &closure, Some(params), Some(ret))
            .map(Some)
    }

    pub(super) fn closure_value(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        expected_params: Option<Vec<Ty>>,
        expected_ret: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        if let (Some(list), Some(tys)) = (closure.params(), &expected_params)
            && list.len() != tys.len()
        {
            return Err(CheckError::at(
                line,
                format!(
                    "this closure takes {} parameter(s), but {} are expected",
                    list.len(),
                    tys.len()
                ),
            ));
        }
        let mut parameters: Vec<(String, Ty)> = Vec::new();
        let mut held: Vec<bool> = Vec::new();
        match closure.params() {
            Some(list) => {
                for (index, param) in list.iter().enumerate() {
                    let ty = match param.ty() {
                        Some(annotation) if annotation.name() == "inout" => {
                            let [inner] = annotation.args() else {
                                return Err(CheckError::at(line, "'inout' needs a type"));
                            };
                            sigs.resolve_type(inner, &self.scope, line)?
                        }
                        Some(annotation) => sigs.resolve_type(annotation, &self.scope, line)?,
                        None => expected_params
                            .as_ref()
                            .and_then(|tys| tys.get(index).copied())
                            .ok_or_else(|| {
                                CheckError::at(
                                    line,
                                    format!(
                                        "cannot infer the type of '{}': write it in the closure",
                                        param.name()
                                    ),
                                )
                            })?,
                    };
                    let name = if param.name() == "_" {
                        format!("$unused{index}")
                    } else {
                        param.name().to_string()
                    };
                    let inout = param.ty().is_some_and(|t| t.name() == "inout")
                        || (param.ty().is_none() && sigs.cell_value(ty).is_some());
                    held.push(inout);
                    let ty = match sigs.cell_value(ty) {
                        Some(plain) if param.ty().is_none() => plain,
                        _ => ty,
                    };
                    parameters.push((name, ty));
                }
            }
            None => {
                for (index, ty) in expected_params.iter().flatten().enumerate() {
                    let plain = sigs.cell_value(*ty);
                    held.push(plain.is_some());
                    parameters.push((format!("${index}"), plain.unwrap_or(*ty)));
                }
            }
        }
        if let Some(tys) = &expected_params
            && tys.len() != parameters.len()
        {
            return Err(CheckError::at(
                line,
                format!(
                    "this closure takes {} parameter(s), but {} are expected",
                    parameters.len(),
                    tys.len()
                ),
            ));
        }
        let throwing = closure.is_throwing() || expected_ret.is_some_and(|ty| sigs.is_result(ty));
        if throwing {
            return self.throwing_closure(line, closure, parameters, held, expected_ret);
        }
        let annotated = match closure.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Some(Ty::Void),
            Some(tr) => Some(sigs.resolve_type(tr, &self.scope, line)?),
            None => expected_ret,
        };
        let names = crate::free::names_in(closure.body());
        let statements = closure.body();
        let single = match statements {
            [only] => match only.kind() {
                StmtKind::Expr(expr) => Some(expr),
                StmtKind::Return(Some(expr)) if annotated.is_none() => Some(expr),
                _ => None,
            },
            _ => None,
        };
        let inferred_void = annotated.is_none() && single.is_none() && !statements.is_empty();
        let annotated = if inferred_void {
            Some(Ty::Void)
        } else {
            annotated
        };
        let ret = annotated.unwrap_or(Ty::Void);
        let listed = self.capture_list(line, closure)?;
        let lifted = self.lift(
            line,
            &names,
            &parameters,
            ret,
            None,
            &listed,
            &held,
            move |cx| {
                let mut body: Vec<TStmt> = Vec::new();
                if annotated.is_none() {
                    if let Some(expr) = single {
                        let value = match cx.expr(expr) {
                            Ok(value) => value,
                            Err(error) if error.message().contains("does not produce a value") => {
                                body.push(cx.expr_stmt(expr)?);
                                return Ok(body);
                            }
                            Err(error) => return Err(error),
                        };
                        if value.ty() == Ty::Void {
                            body.push(TStmt::Eval(value));
                        } else {
                            cx.ret = value.ty();
                            body.push(TStmt::Return(Some(value)));
                        }
                    }
                    return Ok(body);
                }
                let returns_value = ret != Ty::Void;
                let last_is_value = returns_value
                    && matches!(statements.last().map(Stmt::kind), Some(StmtKind::Expr(_)));
                if last_is_value {
                    let (init, last) = statements.split_at(statements.len() - 1);
                    body = cx.block(init)?;
                    if let Some(StmtKind::Expr(expr)) = last.first().map(Stmt::kind) {
                        cx.expected = Some(ret);
                        let value = cx.value(expr)?;
                        let value = cx.coerce(line, ret, value)?;
                        body.push(TStmt::Return(Some(value)));
                    }
                } else {
                    body = cx.block(statements)?;
                    if returns_value && !always_returns(statements) {
                        return Err(CheckError::at(
                            line,
                            "this closure must return a value on every path",
                        ));
                    }
                }
                Ok(body)
            },
        );
        lifted.map_err(|error| {
            if inferred_void && error.message().contains("does not return a value") {
                CheckError::at(
                    line,
                    "cannot infer the result of this closure: write '-> Type' after its parameters",
                )
            } else {
                error
            }
        })
    }

    #[inline(never)]
    fn throwing_closure(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        parameters: Vec<(String, Ty)>,
        held: Vec<bool>,
        expected_ret: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let declared = match closure.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Some(Ty::Void),
            Some(tr) => Some(sigs.resolve_type(tr, &self.scope, line)?),
            None => None,
        };
        let payload = expected_ret.and_then(|ty| sigs.result_payload(ty));
        let single = matches!(closure.body(), [only] if matches!(only.kind(), StmtKind::Expr(_)));
        let candidates: Vec<Option<Ty>> = match (declared, payload) {
            (Some(ty), _) => vec![Some(ty)],
            (None, Some(ty)) if sigs.has_param(ty) => vec![None],
            (None, Some(Ty::Bool)) if single => vec![Some(Ty::Bool), Some(Ty::Void)],
            (None, Some(Ty::Bool)) => vec![Some(Ty::Void), Some(Ty::Bool)],
            (None, Some(ty)) => vec![Some(ty)],
            (None, None) => vec![None],
        };
        let mut last = None;
        for inner in candidates {
            let outcome = match inner {
                Some(_) => self.throwing_closure_as(
                    line,
                    closure,
                    parameters.clone(),
                    held.clone(),
                    inner,
                    None,
                ),
                None => self.throwing_closure_inferred(line, closure, &parameters, &held),
            };
            match outcome {
                Ok(value) => return Ok(value),
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(|| CheckError::at(line, "internal error: a closure")))
    }

    fn throwing_closure_inferred(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        parameters: &[(String, Ty)],
        held: &[bool],
    ) -> CResult<TExpr> {
        let found = std::rc::Rc::new(std::cell::Cell::new(None));
        let probe = self.throwing_closure_as(
            line,
            closure,
            parameters.to_vec(),
            held.to_vec(),
            None,
            Some(std::rc::Rc::clone(&found)),
        )?;
        match found.get() {
            Some(payload) => self.throwing_closure_as(
                line,
                closure,
                parameters.to_vec(),
                held.to_vec(),
                Some(payload),
                None,
            ),
            None => Ok(probe),
        }
    }

    fn throwing_closure_as(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        parameters: Vec<(String, Ty)>,
        held: Vec<bool>,
        inner: Option<Ty>,
        probe: Option<std::rc::Rc<std::cell::Cell<Option<Ty>>>>,
    ) -> CResult<TExpr> {
        let ret = self.sigs.result_of(inner.unwrap_or(Ty::Void), line)?;
        let names = crate::free::names_in(closure.body());
        let statements = closure.body();
        let listed = self.capture_list(line, closure)?;
        self.lift(
            line,
            &names,
            &parameters,
            ret,
            None,
            &listed,
            &held,
            move |cx| {
                cx.handlers = vec![Handler::Function];
                let mut body: Vec<TStmt>;
                let Some(inner) = inner else {
                    cx.thrown = Some(Ty::Void);
                    if let [only] = statements
                        && let StmtKind::Expr(expr) = only.kind()
                    {
                        let value = match cx.expr(expr) {
                            Ok(value) => value,
                            Err(error) if error.message().contains("does not produce a value") => {
                                let mut body = vec![cx.expr_stmt(expr)?];
                                cx.success_return(line, None, &mut body)?;
                                return Ok(body);
                            }
                            Err(error) => return Err(error),
                        };
                        let held = value.ty();
                        if let Some(probe) = &probe {
                            probe.set(Some(held));
                        }
                        let result = cx.sigs.result_of(held, line)?;
                        cx.ret = result;
                        cx.thrown = Some(held);
                        body = std::mem::take(&mut cx.prelude);
                        if held == Ty::Void {
                            body.push(TStmt::Eval(value));
                            cx.success_return(line, None, &mut body)?;
                        } else {
                            cx.success_return(line, Some(value), &mut body)?;
                        }
                        return Ok(body);
                    }
                    body = cx.block(statements)?;
                    if !always_returns(statements) {
                        cx.success_return(line, None, &mut body)?;
                    }
                    return Ok(body);
                };
                cx.thrown = Some(inner);
                let last_is_value = inner != Ty::Void
                    && matches!(statements.last().map(Stmt::kind), Some(StmtKind::Expr(_)));
                if last_is_value {
                    let (init, last) = statements.split_at(statements.len() - 1);
                    body = cx.block(init)?;
                    if let Some(StmtKind::Expr(expr)) = last.first().map(Stmt::kind) {
                        let returned = Stmt::new(line, StmtKind::Return(Some(expr.clone())));
                        cx.lower_stmt(&returned, &mut body)?;
                    }
                } else {
                    body = cx.block(statements)?;
                    if !always_returns(statements) {
                        if inner == Ty::Void {
                            cx.success_return(line, None, &mut body)?;
                        } else {
                            return Err(CheckError::at(
                                line,
                                "this closure must return a value on every path",
                            ));
                        }
                    }
                }
                Ok(body)
            },
        )
    }

    pub(super) fn closure_into(
        &mut self,
        line: u32,
        closure: &ClosureExpr,
        accumulator: Ty,
        elem: Ty,
    ) -> CResult<TExpr> {
        let (first, second) = match closure.params() {
            Some([a, b]) => (a.name().to_string(), b.name().to_string()),
            None => ("$0".to_string(), "$1".to_string()),
            Some(_) => {
                return Err(CheckError::at(
                    line,
                    "reduce(into:) takes a closure with two parameters",
                ));
            }
        };
        let names = crate::free::names_in(closure.body());
        let parameters = vec![(first.clone(), accumulator), (second, elem)];
        let statements = closure.body();
        let listed = self.capture_list(line, closure)?;
        self.lift(
            line,
            &names,
            &parameters,
            accumulator,
            None,
            &listed,
            &[],
            move |cx| {
                let copy = LocalId::new(cx.locals.len());
                cx.locals.push(accumulator);
                if let Some(scope) = cx.scopes.last_mut() {
                    scope.insert(
                        first.clone(),
                        Binding {
                            local: copy,
                            ty: accumulator,
                            mutable: true,
                        },
                    );
                }
                let mut body = vec![TStmt::Let {
                    local: copy,
                    init: TExpr::Local(LocalId::new(1), accumulator),
                }];
                body.extend(cx.block(statements)?);
                body.push(TStmt::Return(Some(TExpr::Local(copy, accumulator))));
                Ok(body)
            },
        )
    }

    pub(super) fn local_func_ty(
        &self,
        parameters: &[(String, Ty)],
        params: &[ParamSig],
        ret: Ty,
    ) -> Ty {
        let sigs = self.sigs;
        let held = parameters
            .iter()
            .zip(params)
            .map(|((_, ty), param)| {
                if param.is_inout() {
                    sigs.cell_of(*ty)
                } else {
                    *ty
                }
            })
            .collect();
        sigs.func_ty(held, ret)
    }

    pub(super) fn local_signature(&self, line: u32, func: &FuncDecl) -> CResult<LocalSignature> {
        let sigs = self.sigs;
        let mut parameters = Vec::new();
        let mut labels = Vec::new();
        for param in func.params() {
            let element = sigs.resolve_type(param.ty(), &self.scope, line)?;
            let ty = if param.is_variadic() {
                sigs.array_of(element, line)?
            } else {
                element
            };
            parameters.push((param.name().to_string(), ty));
            let mut sig = ParamSig::new(param.label().map(str::to_string), ty);
            if param.is_inout() {
                sig = sig.as_inout();
            }
            if param.is_variadic() {
                sig = sig.as_variadic();
            }
            labels.push(sig);
        }
        let ret = match func.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Ty::Void,
            Some(tr) => sigs.resolve_type(tr, &self.scope, line)?,
            None => Ty::Void,
        };
        Ok((parameters, labels, ret))
    }

    pub(super) fn local_function(&mut self, line: u32, func: &FuncDecl) -> CResult<TStmt> {
        if !func.generics().is_empty() {
            return Ok(TStmt::Block(Vec::new()));
        }
        let (parameters, params, ret) = self.local_signature(line, func)?;
        let (closure, own_ty) = self.lift_local_function(line, func, &parameters, &params, ret)?;
        let hoisted = self
            .scopes
            .last()
            .and_then(|scope| scope.get(func.name()))
            .map(|binding| binding.local)
            .filter(|local| self.hoisted.contains(local));
        if let Some(local) = hoisted {
            return Ok(TStmt::Assign {
                local,
                value: closure,
            });
        }
        let local = self.declare(line, func.name(), own_ty, false)?;
        self.local_params.insert(local, params);
        Ok(TStmt::Let {
            local,
            init: closure,
        })
    }

    pub(super) fn lift_local_function(
        &mut self,
        line: u32,
        func: &FuncDecl,
        parameters: &[(String, Ty)],
        params: &[ParamSig],
        ret: Ty,
    ) -> CResult<(TExpr, Ty)> {
        let own_ty = self.local_func_ty(parameters, params, ret);
        let inout: Vec<bool> = params.iter().map(ParamSig::is_inout).collect();
        let inout = &inout[..];
        let names = crate::free::names_in(func.body());
        let body = func.body();
        let closure = self.lift(
            line,
            &names,
            parameters,
            ret,
            Some((func.name(), own_ty, params)),
            &[],
            inout,
            |cx| {
                let statements = cx.block(body)?;
                if ret != Ty::Void && !always_returns(body) {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "function '{}' must return a value on every path",
                            func.name()
                        ),
                    ));
                }
                Ok(statements)
            },
        )?;
        Ok((closure, own_ty))
    }

    pub(super) fn extend_with_template_names(&self, names: &mut Vec<String>) {
        let mut index = 0;
        while index < names.len() {
            let name = names[index].clone();
            index += 1;
            if let Some((_, template)) = self.templates.iter().rev().find(|(n, _)| *n == name) {
                for inner in crate::free::names_in(template.body()) {
                    if !names.contains(&inner) {
                        names.push(inner);
                    }
                }
            }
        }
    }

    pub(super) fn template_call(
        &mut self,
        line: u32,
        func: Rc<FuncDecl>,
        args: &[Arg],
        expected: Option<Ty>,
        explicit: Option<&[TypeRef]>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let name = func.name().to_string();
        if func
            .params()
            .iter()
            .any(|p| p.is_inout() || p.is_variadic())
        {
            return Err(CheckError::at(
                line,
                "a generic local function cannot have an inout or a variadic parameter yet",
            ));
        }
        let outer: Vec<String> = {
            let mut found: Vec<(usize, String)> = self
                .scope
                .iter()
                .filter_map(|(n, ty)| match ty {
                    Ty::Param(index) => Some((*index, n.clone())),
                    _ => None,
                })
                .collect();
            found.sort_by_key(|(index, _)| *index);
            found.dedup_by_key(|(index, _)| *index);
            found.into_iter().map(|(_, n)| n).collect()
        };
        let count = outer.len();
        let mut pattern_scope = self.scope.clone();
        pattern_scope.retain(|(n, _)| !func.generics().contains(n));
        for (index, generic) in func.generics().iter().enumerate() {
            pattern_scope.push((generic.clone(), Ty::Param(count + index)));
        }
        let mut params = Vec::new();
        for param in func.params() {
            params.push(ParamSig::new(
                param.label().map(str::to_string),
                sigs.resolve_type(param.ty(), &pattern_scope, line)?,
            ));
        }
        let ret = match func.ret() {
            Some(tr) if tr.name() == "Void" && tr.args().is_empty() => Ty::Void,
            Some(tr) => sigs.resolve_type(tr, &pattern_scope, line)?,
            None => Ty::Void,
        };
        let mut generics = outer.clone();
        generics.extend(func.generics().iter().cloned());
        let mut bounds: Vec<Vec<String>> = vec![Vec::new(); count];
        bounds.extend((0..func.generics().len()).map(|i| sigs.expanded_bound(func.bound(i))));
        let sig = FuncSig::new(generics.clone(), bounds, params, ret);
        if args.len() != sig.params().len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{name}' takes {} argument(s), but {} were given",
                    sig.params().len(),
                    args.len()
                ),
            ));
        }
        let checked = self.check_values(line, &sig, sig.params(), args, Vec::new())?;
        let mut prebound: Vec<Option<Ty>> = (0..count).map(|i| Some(Ty::Param(i))).collect();
        prebound.resize(generics.len(), None);
        let type_args = match explicit {
            Some(given) => {
                let mut all: Vec<Ty> = (0..count).map(Ty::Param).collect();
                all.extend(self.explicit_args(line, &name, func.generics().len(), given)?);
                all
            }
            None => {
                let patterns: Vec<Ty> = sig.params().iter().map(ParamSig::ty).collect();
                let context = expected.map(|e| (sig.ret(), e));
                self.infer_from(
                    prebound, line, &name, &generics, &patterns, &checked, context,
                )?
            }
        };
        if let Some((ty, protocol)) =
            sigs.unsatisfied_bound(sig.bounds(), &type_args, &self.bounds, &self.extra_bounds)
        {
            return Err(CheckError::at(
                line,
                format!(
                    "type '{}' does not conform to the protocol '{protocol}' required by '{name}'",
                    self.name_of(ty)
                ),
            ));
        }
        let saved = self.scope.clone();
        self.scope.retain(|(n, _)| !func.generics().contains(n));
        for (generic, ty) in func.generics().iter().zip(&type_args[count..]) {
            self.scope.push((generic.clone(), *ty));
        }
        let instance = self.template_instance(line, &func, checked);
        self.scope = saved;
        instance
    }

    pub(super) fn template_instance(
        &mut self,
        line: u32,
        func: &FuncDecl,
        checked: Vec<TExpr>,
    ) -> CResult<TExpr> {
        let (parameters, params, ret) = self.local_signature(line, func)?;
        let mut args = Vec::with_capacity(checked.len());
        for ((_, wanted), value) in parameters.iter().zip(checked) {
            args.push(self.coerce(line, *wanted, value)?);
        }
        let (closure, _) = self.lift_local_function(line, func, &parameters, &params, ret)?;
        Ok(TExpr::CallValue {
            params: parameters.iter().map(|(_, ty)| *ty).collect(),
            func: Box::new(closure),
            args,
            ret,
        })
    }

    pub(super) fn call_value(
        &mut self,
        line: u32,
        callee: &str,
        binding: Binding,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let params = self.local_params.get(&binding.local).cloned();
        let target = TExpr::Local(binding.local, binding.ty);
        self.apply_value(line, callee, target, params, args)
    }

    pub(super) fn apply_value(
        &mut self,
        line: u32,
        callee: &str,
        target: TExpr,
        declared: Option<Vec<ParamSig>>,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let Some((params, ret)) = sigs.func_parts(target.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} is not a function", self.name_of(target.ty())),
            ));
        };
        let completed = match &declared {
            Some(declared) => complete_arguments(declared, args),
            None => std::borrow::Cow::Borrowed(args),
        };
        let args = &completed[..];
        if args.len() != params.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "'{callee}' takes {} argument(s), but {} were given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut checked = Vec::with_capacity(args.len());
        for (index, (arg, param)) in args.iter().zip(&params).enumerate() {
            let known = declared.as_ref().and_then(|d| d.get(index));
            let wanted = known.and_then(|p| p.label());
            self.expect_label(line, arg, wanted)?;
            if known.map_or_else(|| sigs.cell_value(*param).is_some(), ParamSig::is_inout) {
                let value = self.inout_argument(line, arg.value())?;
                self.expect(line, *param, value.ty())?;
                checked.push(value);
                continue;
            }
            self.expected = Some(*param);
            let value = self.value(arg.value())?;
            checked.push(self.coerce(line, *param, value)?);
        }
        Ok(TExpr::CallValue {
            func: Box::new(target),
            args: checked,
            params,
            ret,
        })
    }
}
