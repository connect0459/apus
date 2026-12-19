use super::*;

impl<'a> FnCx<'a> {
    #[inline(never)]
    fn range_value(&mut self, line: u32, lo: &Expr, hi: &Expr, inclusive: bool) -> CResult<TExpr> {
        let name = if inclusive { "ClosedRange" } else { "Range" };
        if self.sigs.struct_def(name).is_none() {
            return Err(CheckError::at(
                line,
                "a range is a value only where a Sequence is named, and otherwise it can only be used in a for loop",
            ));
        }
        let build = Expr::new(
            line,
            ExprKind::Call {
                callee: name.to_string(),
                args: vec![
                    Arg::new(Some("lowerBound".to_string()), lo.clone()),
                    Arg::new(Some("upperBound".to_string()), hi.clone()),
                ],
            },
        );
        self.expr(&build)
    }

    pub(super) fn condition(&mut self, expr: &Expr) -> CResult<TExpr> {
        let cond = self.value(expr)?;
        self.expect(expr.line(), Ty::Bool, cond.ty())?;
        Ok(cond)
    }

    pub(super) fn int_value(&mut self, expr: &Expr) -> CResult<TExpr> {
        let value = self.value(expr)?;
        self.expect(expr.line(), Ty::Int, value.ty())?;
        Ok(value)
    }

    pub(super) fn value(&mut self, expr: &Expr) -> CResult<TExpr> {
        self.expr(expr)
    }

    pub(super) fn expr(&mut self, expr: &Expr) -> CResult<TExpr> {
        let is_call = matches!(
            expr.kind(),
            ExprKind::Call { .. }
                | ExprKind::MemberCall { .. }
                | ExprKind::GenericCall { .. }
                | ExprKind::GenericMemberCall { .. }
                | ExprKind::Apply { .. }
        );
        if !is_call {
            return self.expr_kind(expr);
        }
        let checked = self.with_inout_writes(|cx| cx.expr_kind(expr))?;
        self.unwrap_thrown(expr.line(), checked)
    }

    pub(super) fn with_inout_writes(
        &mut self,
        call: impl FnOnce(&mut Self) -> CResult<TExpr>,
    ) -> CResult<TExpr> {
        let outer = std::mem::take(&mut self.inout_after);
        let result = call(self);
        let after = std::mem::replace(&mut self.inout_after, outer);
        let result = result?;
        if after.is_empty() {
            return Ok(result);
        }
        Ok(TExpr::Then {
            value: Box::new(result),
            after,
        })
    }

    pub(super) fn expr_kind(&mut self, expr: &Expr) -> CResult<TExpr> {
        let line = expr.line();
        let expected = self.expected.take();
        match expr.kind() {
            ExprKind::Try {
                kind: TryKind::Propagate,
                expr: inner,
            } => {
                self.try_depth += 1;
                self.expected = expected;
                let checked = self.expr(inner);
                self.try_depth -= 1;
                checked
            }
            ExprKind::Try {
                kind: TryKind::Force,
                expr: inner,
            } => {
                self.try_depth += 1;
                self.handlers.push(Handler::Force);
                self.expected = expected;
                let checked = self.expr(inner);
                self.handlers.pop();
                self.try_depth -= 1;
                checked
            }
            ExprKind::Try {
                kind: TryKind::Optional,
                expr: inner,
            } => self.try_optional(line, inner, expected),
            ExprKind::Nil => match expected {
                Some(ty) if self.sigs.unwrapped(ty).is_some() => Ok(self.none_of(ty)),
                Some(ty) => Err(CheckError::at(
                    line,
                    format!("nil cannot be a value of type {}", self.name_of(ty)),
                )),
                None => Err(CheckError::at(
                    line,
                    "nil needs a type from its context, such as 'let x: Int? = nil'",
                )),
            },
            ExprKind::InOut(_) => Err(CheckError::at(
                line,
                "'&' can only be written on an argument that is passed to an inout parameter",
            )),
            ExprKind::Unwrap(inner) => {
                let base = self.value(inner)?;
                let ty = self.sigs.unwrapped(base.ty()).ok_or_else(|| {
                    CheckError::at(
                        line,
                        format!(
                            "'!' needs an optional, but found {}",
                            self.name_of(base.ty())
                        ),
                    )
                })?;
                Ok(TExpr::Unwrap {
                    base: Box::new(base),
                    ty,
                })
            }
            ExprKind::Binary { op, lhs, rhs }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (matches!(lhs.kind(), ExprKind::Nil)
                        || matches!(rhs.kind(), ExprKind::Nil)) =>
            {
                self.nil_comparison(line, *op, lhs, rhs)
            }
            ExprKind::Int(n) => Ok(TExpr::Int(*n)),
            ExprKind::Double(x) => Ok(TExpr::Double(*x)),
            ExprKind::Bool(b) => Ok(TExpr::Bool(*b)),
            ExprKind::Str(text)
                if expected
                    .is_some_and(|t| t == Ty::Char || self.sigs.unwrapped(t) == Some(Ty::Char)) =>
            {
                Self::character_literal(line, text)
            }
            ExprKind::Str(text) if text.contains('\0') => Err(CheckError::at(
                line,
                "a string literal cannot contain a NUL character",
            )),
            ExprKind::Str(text) => Ok(TExpr::Str(text.clone())),
            ExprKind::Ident(name) => match self.lookup_unshadowed(name, line) {
                Ok(binding)
                    if self
                        .local_params
                        .get(&binding.local)
                        .is_some_and(|params| params.iter().any(ParamSig::is_inout)) =>
                {
                    Err(CheckError::at(
                        line,
                        format!(
                            "the local function '{name}' has an inout parameter and can only be called"
                        ),
                    ))
                }
                Ok(binding) => Ok(TExpr::Local(binding.local, binding.ty)),
                Err(error) => match self.implicit_member(line, name) {
                    None if let Some(read) = self.implicit_computed_read(line, name)? => Ok(read),
                    None if self.sigs.func(&format!("$gget_{name}")).is_some() => {
                        self.call(line, &format!("$gget_{name}"), &[], expected)
                    }
                    None if let Some(reference) =
                        self.function_reference(line, name, expected)? =>
                    {
                        Ok(reference)
                    }
                    Some((receiver, index, field)) => Ok(TExpr::Field {
                        base: Box::new(TExpr::Local(receiver.local, receiver.ty)),
                        index,
                        ty: field.ty(),
                    }),
                    None => Err(error),
                },
            },
            ExprKind::Unary { op, expr: operand } => {
                let operand = self.value(operand)?;
                let symbol = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                    UnaryOp::BitNot => "~",
                    UnaryOp::ToDouble | UnaryOp::ToInt => "",
                };
                if let Some(function) = self.sigs.operator_function(symbol, &[operand.ty()]) {
                    let function = function.to_string();
                    return self.operator_call(line, &function, vec![operand], expected);
                }
                let wanted = match op {
                    UnaryOp::Neg if operand.ty() == Ty::Double => Ty::Double,
                    UnaryOp::Neg => Ty::Int,
                    UnaryOp::Not => Ty::Bool,
                    UnaryOp::BitNot | UnaryOp::ToDouble | UnaryOp::ToInt => Ty::Int,
                };
                self.expect(line, wanted, operand.ty())?;
                Ok(TExpr::Unary {
                    op: *op,
                    expr: Box::new(operand),
                })
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let implicit = |e: &Expr| {
                    matches!(e.kind(), ExprKind::ImplicitMember { .. } | ExprKind::Str(_))
                };
                let literal = |e: &Expr| {
                    matches!(
                        e.kind(),
                        ExprKind::ArrayLiteral(_) | ExprKind::DictLiteral(_)
                    )
                };
                let comparing = matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge
                );
                let (mut lhs, rhs) = if comparing && implicit(lhs) && !implicit(rhs) {
                    let rhs = self.value(rhs)?;
                    self.expected = Some(rhs.ty());
                    (self.value(lhs)?, rhs)
                } else {
                    let lhs = self.value(lhs)?;
                    if (comparing && implicit(rhs))
                        || ((comparing || *op == BinOp::Add) && literal(rhs))
                    {
                        self.expected = Some(lhs.ty());
                    }
                    let short_circuit = matches!(op, BinOp::And | BinOp::Or);
                    let rhs = if short_circuit {
                        self.branch_value(rhs)?
                    } else {
                        self.value(rhs)?
                    };
                    (lhs, rhs)
                };
                if !matches!(op, BinOp::Is | BinOp::IsNot | BinOp::And | BinOp::Or)
                    && let Some(function) = self
                        .sigs
                        .operator_function(op.symbol(), &[lhs.ty(), rhs.ty()])
                {
                    let function = function.to_string();
                    return self.operator_call(line, &function, vec![lhs, rhs], expected);
                }
                if *op == BinOp::Ne
                    && let Some(function) = self.sigs.operator_function("==", &[lhs.ty(), rhs.ty()])
                {
                    let function = function.to_string();
                    let equal = self.operator_call(line, &function, vec![lhs, rhs], None)?;
                    return Ok(TExpr::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(equal),
                    });
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && self.sigs.meta_target(lhs.ty()).is_some()
                    && self.sigs.meta_target(rhs.ty()).is_some()
                {
                    let word = |value: TExpr| TExpr::Field {
                        base: Box::new(value),
                        index: 0,
                        ty: Ty::Int,
                    };
                    return Ok(TExpr::Binary {
                        op: *op,
                        lhs: Box::new(word(lhs)),
                        rhs: Box::new(word(rhs)),
                    });
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (self.sigs.unwrapped(lhs.ty()).is_some()
                        || self.sigs.unwrapped(rhs.ty()).is_some())
                {
                    let target = if self.sigs.unwrapped(lhs.ty()).is_some() {
                        lhs.ty()
                    } else {
                        rhs.ty()
                    };
                    let lhs = self.coerce(line, target, lhs)?;
                    let rhs = self.coerce(line, target, rhs)?;
                    return self.optional_equality(line, *op, lhs, rhs);
                }
                if lhs.ty().is_param_like()
                    && matches!(
                        op,
                        BinOp::Eq
                            | BinOp::Ne
                            | BinOp::Lt
                            | BinOp::Gt
                            | BinOp::Le
                            | BinOp::Ge
                            | BinOp::Add
                            | BinOp::Sub
                            | BinOp::Mul
                    )
                {
                    let ty = lhs.ty();
                    return self.parameter_operator(line, *op, ty, lhs, rhs);
                }
                if *op == BinOp::Add
                    && let Some(elem) = self.sigs.array_element(lhs.ty())
                {
                    self.expect(line, lhs.ty(), rhs.ty())?;
                    let ty = lhs.ty();
                    return Ok(TExpr::ArrayOp {
                        op: ArrayOp::Concat,
                        elem,
                        args: vec![lhs, rhs],
                        ty,
                    });
                }
                if matches!(op, BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge)
                    && lhs.ty() == self.sigs.string_index()?
                {
                    self.expect(line, lhs.ty(), rhs.ty())?;
                    let offset = |value: TExpr| TExpr::Field {
                        base: Box::new(value),
                        index: 0,
                        ty: Ty::Int,
                    };
                    return Ok(TExpr::Binary {
                        op: *op,
                        lhs: Box::new(offset(lhs)),
                        rhs: Box::new(offset(rhs)),
                    });
                }
                if *op == BinOp::Add && lhs.ty() == Ty::Str {
                    self.expect(line, Ty::Str, rhs.ty())?;
                    return Ok(TExpr::StrOp {
                        op: StrOp::Concat,
                        args: vec![lhs, rhs],
                    });
                }
                let mut rhs = if matches!(op, BinOp::Eq | BinOp::Ne)
                    && self.sigs.tuple_elements(lhs.ty()).is_some()
                    && self.sigs.tuple_elements(rhs.ty()).is_some()
                    && lhs.ty() != rhs.ty()
                {
                    self.coerce(line, lhs.ty(), rhs)?
                } else {
                    rhs
                };
                double_literals(&mut lhs, &mut rhs);
                self.operands(line, *op, lhs.ty(), rhs.ty())?;
                if matches!(op, BinOp::Eq | BinOp::Ne) && lhs.ty().is_struct() {
                    return self.struct_equality(line, *op, lhs, rhs);
                }
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && (self.sigs.array_element(lhs.ty()).is_some()
                        || self.sigs.table_parts(lhs.ty()).is_some())
                {
                    return self.array_equality(line, *op, lhs, rhs);
                }
                Ok(TExpr::Binary {
                    op: operator_for(*op, lhs.ty()),
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                })
            }
            ExprKind::Call { callee, .. } if callee == PRINT => {
                Err(CheckError::at(line, "print does not produce a value"))
            }
            ExprKind::Call { callee, .. } if callee == FATAL_ERROR => Err(CheckError::at(
                line,
                "fatalError does not produce a value: write it as a statement",
            )),
            ExprKind::Call { callee, .. }
                if matches!(callee.as_str(), "assert" | "precondition")
                    && self.sigs.func(callee).is_none() =>
            {
                Err(CheckError::at(
                    line,
                    format!("{callee} does not produce a value: write it as a statement"),
                ))
            }
            ExprKind::Call { callee, args } => self.call(line, callee, args, expected),
            ExprKind::GenericCall {
                callee,
                type_args,
                args,
            } => self.generic_call(line, callee, type_args, args, expected),
            ExprKind::GenericName { name, .. } => Err(CheckError::at(
                line,
                format!("'{name}' with type arguments is not a value"),
            )),
            ExprKind::ImplicitMember { name, args } => {
                self.implicit_member_value(line, name, args.as_deref(), expected)
            }
            ExprKind::Member { base, name } if self.static_getter(base, name).is_some() => {
                let getter = self.static_getter(base, name).unwrap_or_default();
                self.call(line, &getter, &[], expected)
            }
            ExprKind::Member { base, name }
                if name != "self" && self.enum_target(base).is_some() =>
            {
                self.enum_case(line, base, name, expected)
            }
            ExprKind::MemberCall { base, name, args } if self.enum_target(base).is_some() => {
                self.enum_construct(line, base, name, args, expected)
            }
            ExprKind::MemberCall { base, name, args }
                if self.nested_type_of(base, name).is_some() =>
            {
                let qualified = self.nested_type_of(base, name).unwrap_or_default();
                self.call(line, &qualified, args, expected)
            }
            ExprKind::MemberCall { base, name, args }
                if name == "init" && self.metatype_operand(base).is_some() =>
            {
                let meta = self.value(base)?;
                let target = self.sigs.meta_target(meta.ty()).unwrap_or(Ty::Void);
                self.meta_init(line, target, meta, args, expected)
            }
            ExprKind::MemberCall { base, name, args }
                if name == "init" && self.is_type_init(line, base) =>
            {
                self.type_init_call(line, base, args)
            }
            ExprKind::MemberCall { base, name, args } if self.is_swift_module(base) => {
                self.call(line, name, args, expected)
            }
            ExprKind::MemberCall { base, name, args } => {
                self.method_call(line, base, name, args, expected, None)
            }
            ExprKind::GenericMemberCall {
                base,
                name,
                type_args,
                args,
            } if self.nested_type_of(base, name).is_some() => {
                let qualified = self.nested_type_of(base, name).unwrap_or_default();
                self.generic_call(line, &qualified, type_args, args, expected)
            }
            ExprKind::GenericMemberCall {
                base,
                name,
                type_args,
                args,
            } => self.method_call(line, base, name, args, expected, Some(type_args)),
            ExprKind::Member { base, name } if name == "self" => {
                match self.type_operand(line, base) {
                    Some(target) => self.meta_value(line, target?),
                    None => self.value(base),
                }
            }
            ExprKind::Member { base, name } if name == "lazy" => self.lazy_of(line, base),
            ExprKind::Member { base, name } if self.is_super(base) => {
                self.super_member_read(line, name)
            }
            ExprKind::Member { base, name } => {
                let base = self.value(base)?;
                self.field_of(line, base, name)
            }
            ExprKind::Coalesce { lhs, rhs } => self.coalesce(line, lhs, rhs),
            ExprKind::Ternary {
                cond,
                then,
                otherwise,
            } => self.ternary(line, cond, then, otherwise, expected),
            ExprKind::Cast {
                expr,
                ty,
                forced,
                checked,
            } => self.cast(line, expr, ty, *forced, *checked),
            ExprKind::Coerce { expr, ty } => self.coercion(line, expr, ty),
            ExprKind::OptionalChain { subject, link } => {
                let (held, value, payload) = self.optional_chain(line, subject)?;
                let condition = Self::is_some(held, value);
                self.chain_values.push(payload);
                let access = self.value(link);
                self.chain_values.pop();
                self.chain_result(condition, access?)
            }
            ExprKind::ChainValue => {
                self.chain_values.last().cloned().ok_or_else(|| {
                    CheckError::at(line, "internal error: no optional chain is open")
                })
            }
            ExprKind::Range { lo, hi, inclusive } => self.range_value(line, lo, hi, *inclusive),
            ExprKind::ArrayLiteral(items) => {
                let expected = self.through_optionals(expected);
                self.array_literal(line, items, expected)
            }
            ExprKind::DictLiteral(pairs) => {
                let expected = self.through_optionals(expected);
                self.dict_literal(line, pairs, expected)
            }
            ExprKind::Tuple(items, _) if items.is_empty() => Ok(TExpr::Zero(Ty::Void)),
            ExprKind::Tuple(items, labels) => self.tuple_literal(line, items, labels, expected),
            ExprKind::Apply { func, args } => self.apply_expr(line, func, args, expected),
            ExprKind::Closure(closure) => {
                let target = expected.map(|ty| self.sigs.unwrapped(ty).unwrap_or(ty));
                let parts = target.and_then(|ty| self.sigs.func_parts(ty));
                let (params, ret) = match parts {
                    Some((params, ret)) => (Some(params), Some(ret)),
                    None => (None, None),
                };
                self.closure_value(line, closure, params, ret)
            }
            ExprKind::TypeCall { ty, args } => {
                self.collection_init(line, ty.name(), Some(ty.args()), args, expected)
            }
            ExprKind::IndexDefault {
                base,
                index,
                default,
            } => {
                let table = self.value(base)?;
                match self.sigs.table_parts(table.ty()) {
                    Some((key, value)) if !self.sigs.is_set(table.ty()) => {
                        self.lookup_entry(line, table, key, value, index, Some(default))
                    }
                    _ => Err(CheckError::at(
                        line,
                        format!(
                            "{} has no subscript with 'default:'",
                            self.name_of(table.ty())
                        ),
                    )),
                }
            }
            ExprKind::Index { base, index } => self.subscript(line, base, index),
        }
    }
}

#[inline(never)]
fn double_literals(lhs: &mut TExpr, rhs: &mut TExpr) {
    if let TExpr::Int(n) = lhs
        && rhs.ty() == Ty::Double
    {
        *lhs = TExpr::Double(*n as f64);
    } else if let TExpr::Int(n) = rhs
        && lhs.ty() == Ty::Double
    {
        *rhs = TExpr::Double(*n as f64);
    }
}

#[inline(never)]
fn operator_for(op: BinOp, operand: Ty) -> BinOp {
    if operand == Ty::Double {
        op.for_double()
    } else {
        op
    }
}
