use super::*;
use crate::ast::composition_members;
use crate::tir::CastParam;

impl<'a> FnCx<'a> {
    pub(super) fn instance_test(&mut self, subject: TExpr, target: Ty) -> (TExpr, LocalId) {
        let object = self.temp(subject.ty());
        let condition = TExpr::InstanceOf {
            object: Box::new(TExpr::Bind {
                local: object,
                init: Box::new(subject),
            }),
            class: Box::new(TExpr::ClassDesc(target)),
        };
        (condition, object)
    }

    #[inline(never)]
    pub(super) fn coercion(&mut self, line: u32, expr: &Expr, ty: &TypeRef) -> CResult<TExpr> {
        let target = self.sigs.resolve_type(ty, &self.scope, line)?;
        self.expected = Some(target);
        let value = self.value(expr)?;
        let coerced = self.coerce(line, target, value)?;
        if coerced.ty() == target {
            Ok(coerced)
        } else {
            Ok(TExpr::Retag(Box::new(coerced), target))
        }
    }

    pub(super) fn cast(
        &mut self,
        line: u32,
        expr: &Expr,
        ty: &TypeRef,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let value = self.value(expr)?;
        let value = self.viewed_as_bound(value);
        let target = self.sigs.resolve_type(ty, &self.scope, line)?;
        let node_target = target;
        let (target, layers) = self.peeled_optionals(target);
        let target = self.class_bound(target).unwrap_or(target);
        if layers > 0 || self.peeled_optionals(value.ty()).1 > 1 {
            return self.cast_to_optional(
                line,
                value,
                node_target,
                target,
                layers,
                forced,
                checked,
            );
        }
        if let Some(protocol) = self.sigs.existential_protocol(target) {
            return self.cast_protocol(line, value, target, &protocol, forced, checked);
        }
        if !target.is_class()
            && self.sigs.existential_protocol(value.ty()).is_some()
            && self.sigs.type_arguments(target).is_empty()
        {
            return self.cast_boxed(line, value, target, forced, checked);
        }
        if !target.is_class() {
            return Err(CheckError::at(
                line,
                format!(
                    "'is' and 'as' cast class references, but {} is not a class",
                    self.name_of(target)
                ),
            ));
        }
        let source = value.ty();
        let (class, through_optional) = if source.is_class() {
            (source, false)
        } else if let Some(inner) = self.sigs.unwrapped(source).filter(|t| t.is_class()) {
            (inner, true)
        } else {
            return Err(CheckError::at(
                line,
                format!(
                    "'is' and 'as' cast class references, but found {}",
                    self.name_of(source)
                ),
            ));
        };
        if !self.sigs.is_subclass(class, target) && !self.sigs.is_subclass(target, class) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot cast {} to {}: the classes are unrelated",
                    self.name_of(class),
                    self.name_of(target)
                ),
            ));
        }
        let optional_target = self.sigs.optional_of(node_target)?;
        let result = if through_optional {
            let held = self.temp(source);
            let payload = TExpr::Field {
                base: Box::new(TExpr::Local(held, source)),
                index: 1,
                ty: class,
            };
            let present = Self::is_some(held, value);
            let inner = self.cast_class(payload, node_target, optional_target, checked);
            let otherwise = if checked {
                self.none_of(optional_target)
            } else {
                TExpr::Bool(false)
            };
            TExpr::Select {
                cond: Box::new(present),
                ty: otherwise.ty(),
                then: Box::new(inner),
                otherwise: Box::new(otherwise),
            }
        } else {
            self.cast_class(value, node_target, optional_target, checked)
        };
        Ok(if forced {
            TExpr::Unwrap {
                base: Box::new(result),
                ty: node_target,
            }
        } else {
            result
        })
    }

    fn optional_upcasts(&self, found: Ty, expected: Ty) -> bool {
        match (self.sigs.unwrapped(found), self.sigs.unwrapped(expected)) {
            (Some(from), Some(to)) => {
                (from.is_class() && to.is_class() && self.sigs.is_subclass(from, to))
                    || self.optional_upcasts(from, to)
            }
            _ => false,
        }
    }

    fn peeled_optionals(&self, mut ty: Ty) -> (Ty, usize) {
        let mut layers = 0;
        while let Some(inner) = self.sigs.unwrapped(ty) {
            ty = inner;
            layers += 1;
        }
        (ty, layers)
    }

    #[allow(clippy::too_many_arguments)]
    fn cast_to_optional(
        &mut self,
        line: u32,
        value: TExpr,
        node_target: Ty,
        class: Ty,
        layers: usize,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let (base, depth) = self.peeled_optionals(value.ty());
        if !class.is_class() || !base.is_class() || depth < layers {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot cast {} to {}",
                    self.name_of(value.ty()),
                    self.name_of(node_target)
                ),
            ));
        }
        if !self.sigs.is_subclass(base, class) && !self.sigs.is_subclass(class, base) {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot cast {} to {}: the classes are unrelated",
                    self.name_of(base),
                    self.name_of(class)
                ),
            ));
        }
        let result = self.sigs.optional_of(node_target)?;
        let cast = self.peel_then_cast(value, depth - layers, layers, class, node_target)?;
        if forced {
            return Ok(TExpr::Unwrap {
                base: Box::new(cast),
                ty: node_target,
            });
        }
        if checked {
            return Ok(cast);
        }
        let held = self.temp(result);
        Ok(Self::is_some(held, cast))
    }

    fn peel_then_cast(
        &mut self,
        subject: TExpr,
        peel: usize,
        layers: usize,
        class: Ty,
        target: Ty,
    ) -> CResult<TExpr> {
        if peel == 0 {
            return self.cast_layers(subject, layers, class);
        }
        let source = subject.ty();
        let inner = self.sigs.unwrapped(source).unwrap_or(source);
        let result = self.sigs.optional_of(target)?;
        let held = self.temp(source);
        let payload = TExpr::Field {
            base: Box::new(TExpr::Local(held, source)),
            index: 1,
            ty: inner,
        };
        let present = Self::is_some(held, subject);
        let then = self.peel_then_cast(payload, peel - 1, layers, class, target)?;
        Ok(TExpr::Select {
            cond: Box::new(present),
            then: Box::new(then),
            otherwise: Box::new(self.none_of(result)),
            ty: result,
        })
    }

    fn cast_layers(&mut self, subject: TExpr, layers: usize, class: Ty) -> CResult<TExpr> {
        if layers == 0 {
            let optional = self.sigs.optional_of(class)?;
            return Ok(self.cast_class(subject, class, optional, true));
        }
        let source = subject.ty();
        let inner = self.sigs.unwrapped(source).unwrap_or(source);
        let mut held_ty = class;
        for _ in 0..layers {
            held_ty = self.sigs.optional_of(held_ty)?;
        }
        let result = self.sigs.optional_of(held_ty)?;
        let held = self.temp(source);
        let payload = TExpr::Field {
            base: Box::new(TExpr::Local(held, source)),
            index: 1,
            ty: inner,
        };
        let present = Self::is_some(held, subject);
        let cast = self.cast_layers(payload, layers - 1, class)?;
        let casted = self.temp(held_ty);
        let succeeded = Self::is_some(casted, cast);
        let wrapped = TExpr::StructInit {
            ty: result,
            args: vec![TExpr::Int(SOME_CASE as i64), TExpr::Local(casted, held_ty)],
        };
        let kept = TExpr::Select {
            cond: Box::new(succeeded),
            then: Box::new(wrapped),
            otherwise: Box::new(self.none_of(result)),
            ty: result,
        };
        let absent = TExpr::StructInit {
            ty: result,
            args: vec![TExpr::Int(SOME_CASE as i64), self.none_of(held_ty)],
        };
        Ok(TExpr::Select {
            cond: Box::new(present),
            then: Box::new(kept),
            otherwise: Box::new(absent),
            ty: result,
        })
    }

    fn bound_implies(&self, ty: Ty, protocol: &str) -> bool {
        let held = self.sigs.expanded_bound(&self.bound_of(ty));
        let members = composition_members(protocol).unwrap_or_else(|| vec![protocol]);
        members
            .iter()
            .all(|member| *member == ANY || held.iter().any(|name| name == member))
    }

    fn shuffled_tuple(&mut self, value: TExpr, to: Ty, order: &[usize]) -> TExpr {
        let from = value.ty();
        let elements = self.sigs.tuple_elements(from).unwrap_or_default();
        let held = self.temp(from);
        let mut init = Some(value);
        let members = order
            .iter()
            .map(|&index| {
                let base = match init.take() {
                    Some(init) => TExpr::Bind {
                        local: held,
                        init: Box::new(init),
                    },
                    None => TExpr::Local(held, from),
                };
                TExpr::Field {
                    base: Box::new(base),
                    index,
                    ty: elements[index],
                }
            })
            .collect();
        self.sigs.construct(to, members)
    }

    pub(super) fn cast_protocol(
        &mut self,
        line: u32,
        value: TExpr,
        target: Ty,
        protocol: &str,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let source = value.ty();
        if !source.is_class() && !matches!(source, Ty::Param(_)) {
            return Err(CheckError::at(
                line,
                format!(
                    "'is' and 'as' cast class references, but found {}",
                    self.name_of(source)
                ),
            ));
        }
        let optional_target = self.sigs.optional_of(target)?;
        let original = matches!(source, Ty::Param(_)).then(|| value.clone());
        let object = self.temp(source);
        let condition = TExpr::Conforms {
            object: Box::new(TExpr::Bind {
                local: object,
                init: Box::new(value),
            }),
            protocol: protocol.to_string(),
        };
        let result = if checked {
            TExpr::Select {
                cond: Box::new(condition),
                then: Box::new(TExpr::StructInit {
                    ty: optional_target,
                    args: vec![
                        TExpr::Int(SOME_CASE as i64),
                        TExpr::Retag(Box::new(TExpr::Local(object, source)), target),
                    ],
                }),
                otherwise: Box::new(self.none_of(optional_target)),
                ty: optional_target,
            }
        } else {
            condition
        };
        let runtime = if forced {
            TExpr::Unwrap {
                base: Box::new(result),
                ty: target,
            }
        } else {
            result
        };
        Ok(match original {
            Some(value) => TExpr::CastParam(Box::new(CastParam {
                value,
                runtime,
                protocol: protocol.to_string(),
                target,
                optional: optional_target,
                forced,
                checked,
            })),
            None => runtime,
        })
    }

    pub(super) fn cast_boxed(
        &mut self,
        line: u32,
        value: TExpr,
        target: Ty,
        forced: bool,
        checked: bool,
    ) -> CResult<TExpr> {
        let boxed = self.sigs.box_of(target, line)?;
        let optional_target = self.sigs.optional_of(target)?;
        let (condition, object) = self.instance_test(value, boxed);
        let result = if checked {
            TExpr::Select {
                cond: Box::new(condition),
                then: Box::new(TExpr::StructInit {
                    ty: optional_target,
                    args: vec![
                        TExpr::Int(SOME_CASE as i64),
                        TExpr::Field {
                            base: Box::new(TExpr::Local(object, boxed)),
                            index: crate::tir::HEADER_SLOTS,
                            ty: target,
                        },
                    ],
                }),
                otherwise: Box::new(self.none_of(optional_target)),
                ty: optional_target,
            }
        } else {
            condition
        };
        Ok(if forced {
            TExpr::Unwrap {
                base: Box::new(result),
                ty: target,
            }
        } else {
            result
        })
    }

    pub(super) fn cast_class(
        &mut self,
        subject: TExpr,
        target: Ty,
        optional_target: Ty,
        checked: bool,
    ) -> TExpr {
        let (condition, object) = self.instance_test(subject, target);
        if !checked {
            return condition;
        }
        TExpr::Select {
            cond: Box::new(condition),
            then: Box::new(TExpr::StructInit {
                ty: optional_target,
                args: vec![TExpr::Int(SOME_CASE as i64), TExpr::Local(object, target)],
            }),
            otherwise: Box::new(self.none_of(optional_target)),
            ty: optional_target,
        }
    }

    pub(super) fn optional_chain(
        &mut self,
        line: u32,
        subject: &Expr,
    ) -> CResult<(LocalId, TExpr, TExpr)> {
        let value = self.value(subject)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'?.' needs an optional, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        let held = self.temp(optional);
        let payload = TExpr::Field {
            base: Box::new(TExpr::Local(held, optional)),
            index: 1,
            ty: inner,
        };
        Ok((held, value, payload))
    }

    pub(super) fn is_some(held: LocalId, value: TExpr) -> TExpr {
        TExpr::Binary {
            op: BinOp::Ne,
            lhs: Box::new(TExpr::Field {
                base: Box::new(TExpr::Bind {
                    local: held,
                    init: Box::new(value),
                }),
                index: 0,
                ty: Ty::Int,
            }),
            rhs: Box::new(TExpr::Int(NONE_CASE as i64)),
        }
    }

    pub(super) fn chain_result(&self, condition: TExpr, access: TExpr) -> CResult<TExpr> {
        let result = access.ty();
        let (ty, then) = if self.sigs.unwrapped(result).is_some() {
            (result, access)
        } else {
            let optional = self.sigs.optional_of(result)?;
            (
                optional,
                TExpr::StructInit {
                    ty: optional,
                    args: vec![TExpr::Int(SOME_CASE as i64), access],
                },
            )
        };
        Ok(TExpr::Select {
            cond: Box::new(condition),
            then: Box::new(then),
            otherwise: Box::new(self.none_of(ty)),
            ty,
        })
    }

    pub(super) fn branch_value(&mut self, expr: &Expr) -> CResult<TExpr> {
        let mark = self.prelude.len();
        let checked = self.value(expr)?;
        if self.prelude.len() != mark {
            return Err(CheckError::at(
                expr.line(),
                "'try' cannot appear in a conditionally evaluated operand: move it to its own statement",
            ));
        }
        Ok(checked)
    }

    pub(super) fn coalesce(&mut self, line: u32, lhs: &Expr, rhs: &Expr) -> CResult<TExpr> {
        let value = self.value(lhs)?;
        let optional = value.ty();
        let inner = self.sigs.unwrapped(optional).ok_or_else(|| {
            CheckError::at(
                line,
                format!(
                    "'??' needs an optional on its left, but found {}",
                    self.name_of(optional)
                ),
            )
        })?;
        self.expected = Some(if matches!(rhs.kind(), ExprKind::Nil) {
            optional
        } else {
            inner
        });
        let fallback = self.branch_value(rhs)?;
        let held = self.temp(optional);
        let condition = Self::is_some(held, value);
        let (ty, then) = if self.convertible(inner, fallback.ty()) {
            (
                inner,
                TExpr::Field {
                    base: Box::new(TExpr::Local(held, optional)),
                    index: 1,
                    ty: inner,
                },
            )
        } else if self.convertible(optional, fallback.ty()) {
            (optional, TExpr::Local(held, optional))
        } else {
            self.expect(line, inner, fallback.ty())?;
            (inner, TExpr::Local(held, optional))
        };
        let otherwise = self.coerce(line, ty, fallback)?;
        Ok(TExpr::Select {
            cond: Box::new(condition),
            then: Box::new(then),
            otherwise: Box::new(otherwise),
            ty,
        })
    }

    pub(super) fn ternary(
        &mut self,
        line: u32,
        cond: &Expr,
        then: &Expr,
        otherwise: &Expr,
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        self.expected = Some(Ty::Bool);
        let test = self.value(cond)?;
        self.expect(line, Ty::Bool, test.ty())?;
        let optional_of = |ty: Ty| match sigs.unwrapped(ty) {
            Some(_) => Ok(ty),
            None => sigs.optional_of(ty),
        };
        let then_is_nil = matches!(then.kind(), ExprKind::Nil);
        let (a, b) = if then_is_nil && !matches!(otherwise.kind(), ExprKind::Nil) {
            self.expected = expected;
            let b = self.branch_value(otherwise)?;
            self.expected = Some(optional_of(b.ty())?);
            let a = self.branch_value(then)?;
            (a, b)
        } else {
            self.expected = expected;
            let a = self.branch_value(then)?;
            self.expected = Some(if matches!(otherwise.kind(), ExprKind::Nil) {
                optional_of(a.ty())?
            } else {
                a.ty()
            });
            let b = self.branch_value(otherwise)?;
            (a, b)
        };
        let ty = if self.convertible(a.ty(), b.ty()) {
            a.ty()
        } else if self.convertible(b.ty(), a.ty()) {
            b.ty()
        } else {
            self.expect(line, a.ty(), b.ty())?;
            a.ty()
        };
        let then = self.coerce(line, ty, a)?;
        let otherwise = self.coerce(line, ty, b)?;
        Ok(TExpr::Select {
            cond: Box::new(test),
            then: Box::new(then),
            otherwise: Box::new(otherwise),
            ty,
        })
    }

    pub(super) fn boxable(&self, expected: Ty, found: Ty) -> bool {
        self.sigs
            .existential_protocol(expected)
            .is_some_and(|protocol| {
                !found.is_class()
                    && (protocol == ANY
                        || self.sigs.witness_slot(&protocol, None).is_some()
                        || self.sigs.type_arguments(found).is_empty())
                    && self.sigs.conforms(found, &protocol)
            })
    }

    pub(super) fn coerce(&mut self, line: u32, expected: Ty, value: TExpr) -> CResult<TExpr> {
        let found = value.ty();
        if expected == Ty::Char
            && let TExpr::Str(text) = &value
        {
            return Self::character_literal(line, text);
        }
        if expected == Ty::Double
            && let TExpr::Int(n) = &value
        {
            return Ok(TExpr::Double(*n as f64));
        }
        if expected != found
            && let (Some(to), Some(from)) = (
                self.sigs.meta_target(expected),
                self.sigs.meta_target(found),
            )
            && self.sigs.meta_converts(from, to)
        {
            return Ok(TExpr::Retag(Box::new(value), expected));
        }
        if expected == found || self.sigs.is_subclass(found, expected) {
            return Ok(value);
        }
        if self
            .class_bound(found)
            .is_some_and(|class| self.sigs.is_subclass(class, expected))
        {
            return Ok(TExpr::Retag(Box::new(value), expected));
        }
        if self.sigs.tuple_converts(found, expected) {
            return Ok(TExpr::Retag(Box::new(value), expected));
        }
        if let Some(order) = self.sigs.tuple_shuffle(found, expected) {
            return Ok(self.shuffled_tuple(value, expected, &order));
        }
        if let Some(protocol) = self.sigs.existential_protocol(expected)
            && !found.is_class()
        {
            if found.is_param_like() && self.bound_implies(found, &protocol) {
                return Ok(TExpr::ToExistential(Box::new(value), expected));
            }
            if !self.sigs.conforms(found, &protocol) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "type '{}' does not conform to the protocol '{protocol}'",
                        self.name_of(found)
                    ),
                ));
            }
            if !self.boxable(expected, found) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "{} is generic and cannot be stored in a value of the protocol '{protocol}' yet",
                        self.name_of(found)
                    ),
                ));
            }
            let boxed = self.sigs.box_of(found, line)?;
            return Ok(self.sigs.construct(boxed, vec![value]));
        }
        if self.optional_upcasts(found, expected) {
            return Ok(TExpr::Retag(Box::new(value), expected));
        }
        if let Some(inner) = self.sigs.unwrapped(expected)
            && self.convertible(inner, found)
        {
            let payload = self.coerce(line, inner, value)?;
            return Ok(TExpr::StructInit {
                ty: expected,
                args: vec![TExpr::Int(SOME_CASE as i64), payload],
            });
        }
        self.expect(line, expected, found)?;
        Ok(value)
    }

    pub(super) fn none_of(&self, ty: Ty) -> TExpr {
        let inner = self.sigs.unwrapped(ty).unwrap_or(Ty::Int);
        TExpr::StructInit {
            ty,
            args: vec![TExpr::Int(NONE_CASE as i64), TExpr::Zero(inner)],
        }
    }

    pub(super) fn pad_payload(&self, ty: Ty, mut args: Vec<TExpr>) -> Vec<TExpr> {
        if let Ty::Struct(id) = ty
            && let Some(layout) = self.sigs.struct_sig(id)
        {
            for field in layout.fields().iter().skip(args.len()) {
                args.push(TExpr::Zero(field.ty()));
            }
        }
        args
    }
}
