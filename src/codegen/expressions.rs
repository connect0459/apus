use super::*;

impl Emitter<'_, '_> {
    pub(super) fn value(&mut self, expr: &TExpr) -> GResult<Value> {
        match self.expr(expr)? {
            Some(value) => Ok(value),
            None if expr.ty() == Ty::Void => Ok(self.builder.ins().iconst(types::I64, 0)),
            None => Err(CodegenError::from(
                "an expression without a value was used as a value",
            )),
        }
    }

    pub(super) fn expr(&mut self, expr: &TExpr) -> GResult<Option<Value>> {
        let value = match expr {
            TExpr::StrOp { op, args } => self.string_op(*op, args)?,
            TExpr::ArrayOp { op, elem, args, .. } => self.array_op(*op, *elem, args)?,
            TExpr::DictOp {
                op,
                key,
                value,
                hash,
                equal,
                args,
                ..
            } => self.dict_op(*op, *key, *value, hash, equal, args)?,
            TExpr::Closure {
                func,
                captures,
                params,
                ret,
                drop,
                ..
            } => {
                let values = captures
                    .iter()
                    .map(|c| self.value(c))
                    .collect::<GResult<Vec<_>>>()?;
                let words = i64::try_from(HEADER_SLOTS + 2 + values.len())?;
                let size = self.builder.ins().iconst(types::I64, words * 8);
                let env = self.allocate(size)?;
                let mut with_env = vec![Ty::Int];
                with_env.extend(params.iter().copied());
                let sig = signature(self.call_conv, &with_env, *ret);
                let func_ref = self.import_func(&symbol(func), sig, true);
                let code = self.builder.ins().func_addr(types::I64, func_ref);
                let descriptor = Descriptor::new(
                    format!("{drop}.env"),
                    StructId::new(0),
                    drop.clone(),
                    None,
                    Vec::new(),
                );
                let described = self.descriptor_address(&descriptor);
                let flags = MemFlagsData::trusted();
                let zero = self.zero();
                let one = self.builder.ins().iconst(types::I64, 1);
                let count = self
                    .builder
                    .ins()
                    .iconst(types::I64, i64::try_from(values.len())?);
                self.builder
                    .ins()
                    .store(flags, zero, env, field_offset(TAG_SLOT));
                self.builder
                    .ins()
                    .store(flags, one, env, field_offset(RC_SLOT));
                self.builder
                    .ins()
                    .store(flags, described, env, field_offset(DESC_SLOT));
                self.builder
                    .ins()
                    .store(flags, zero, env, field_offset(UNOWNED_SLOT));
                self.builder
                    .ins()
                    .store(flags, code, env, field_offset(HEADER_SLOTS));
                self.builder
                    .ins()
                    .store(flags, count, env, field_offset(HEADER_SLOTS + 1));
                for (index, value) in values.into_iter().enumerate() {
                    self.builder.ins().store(
                        flags,
                        value,
                        env,
                        field_offset(HEADER_SLOTS + 2 + index),
                    );
                }
                env
            }
            TExpr::CallValue {
                func,
                args,
                params,
                ret,
            } => {
                let mut with_env = vec![Ty::Int];
                with_env.extend(params.iter().copied());
                let sig = signature(self.call_conv, &with_env, *ret);
                let env = self.value(func)?;
                let result_slot = if ret.is_struct() {
                    Some(self.alloc_struct(*ret)?)
                } else {
                    None
                };
                let mut values: Vec<Value> = result_slot.into_iter().collect();
                values.push(env);
                for arg in args {
                    values.push(self.value(arg)?);
                }
                let flags = MemFlagsData::trusted();
                let code =
                    self.builder
                        .ins()
                        .load(types::I64, flags, env, field_offset(HEADER_SLOTS));
                let signature = self.builder.import_signature(sig);
                let call = self.builder.ins().call_indirect(signature, code, &values);
                return Ok(result_slot.or_else(|| self.builder.inst_results(call).first().copied()));
            }
            TExpr::GlobalCell { name, .. } => {
                let address = self.data_address(&global_symbol(name));
                self.builder
                    .ins()
                    .load(types::I64, MemFlagsData::trusted(), address, 0)
            }
            TExpr::EnvCell { env, index, .. } => {
                let env = self.value(env)?;
                self.builder.ins().load(
                    types::I64,
                    MemFlagsData::trusted(),
                    env,
                    field_offset(HEADER_SLOTS + 2 + index),
                )
            }
            TExpr::Retag(inner, _) => self.value(inner)?,
            TExpr::ToExistential(..) | TExpr::CastParam(_) => {
                return Err(CodegenError::from(
                    "a conversion of a type parameter value was not resolved",
                ));
            }
            TExpr::EnvCount(env) => {
                let env = self.value(env)?;
                self.builder.ins().load(
                    types::I64,
                    MemFlagsData::trusted(),
                    env,
                    field_offset(HEADER_SLOTS + 1),
                )
            }
            TExpr::DescName(desc) => {
                let desc = self.value(desc)?;
                let name = self.builder.ins().load(
                    types::I64,
                    MemFlagsData::trusted(),
                    desc,
                    field_offset(DESC_NAME),
                );
                self.builder.ins().iadd_imm_s(name, STRING_HEADER as i64)
            }
            TExpr::Capture(..) => {
                return Err(CodegenError::from("a captured variable was not lowered"));
            }
            TExpr::HashMix { acc, value } => {
                let acc = self.value(acc)?;
                let value = self.value(value)?;
                self.hash_mix(acc, value)
            }
            TExpr::Then { value, after } => {
                let result = match self.expr(value)? {
                    Some(result) => Some(self.detach(result, value.ty())?),
                    None => None,
                };
                if self.stmts(after)? {
                    let unreachable = self.builder.create_block();
                    self.builder.switch_to_block(unreachable);
                    self.builder.seal_block(unreachable);
                    return self.expr(value);
                }
                return Ok(result);
            }
            TExpr::Witness { .. } | TExpr::Dispatch { .. } => {
                return Err(CodegenError::from(
                    "a protocol requirement was not resolved",
                ));
            }
            TExpr::Int(n) => self.builder.ins().iconst(types::I64, *n),
            TExpr::Double(x) => self.double_constant(*x),
            TExpr::EnumCase { index, .. } => self
                .builder
                .ins()
                .iconst(types::I64, i64::try_from(*index)?),
            TExpr::Zero(ty) if ty.is_struct() => {
                let dest = self.alloc_struct(*ty)?;
                let zero = self.builder.ins().iconst(types::I64, 0);
                for slot in 0..self.struct_fields(*ty)?.len() {
                    self.builder.ins().store(
                        MemFlagsData::trusted(),
                        zero,
                        dest,
                        field_offset(slot),
                    );
                }
                dest
            }
            TExpr::Zero(ty) => {
                let clif = slot_type(*ty)
                    .ok_or_else(|| CodegenError::from("a zero value has no representable type"))?;
                self.builder.ins().iconst(clif, 0)
            }
            TExpr::Bool(b) => self.builder.ins().iconst(types::I8, i64::from(*b)),
            TExpr::Str(text) => self.string_address(text),
            TExpr::Char(value) => self.builder.ins().iconst(types::I64, i64::from(*value)),
            TExpr::Local(local, _) => self.builder.use_var(self.vars[local.index()]),
            TExpr::Unary { op, expr } => {
                let operand = self.value(expr)?;
                self.unary(*op, operand, expr.ty())
            }
            TExpr::Binary {
                op: BinOp::And,
                lhs,
                rhs,
            } => return self.short_circuit(true, lhs, rhs),
            TExpr::Binary {
                op: BinOp::Or,
                lhs,
                rhs,
            } => return self.short_circuit(false, lhs, rhs),
            TExpr::Binary { op, lhs, rhs }
                if lhs.ty() == Ty::Str && matches!(op, BinOp::Eq | BinOp::Ne) =>
            {
                let lhs = self.value(lhs)?;
                let rhs = self.value(rhs)?;
                let same = self.string_equals(lhs, rhs);
                if *op == BinOp::Ne {
                    self.builder.ins().bxor_imm_u(same, 1)
                } else {
                    same
                }
            }
            TExpr::Binary { op, lhs, rhs } if lhs.ty() == Ty::Str => {
                let lhs = self.value(lhs)?;
                let rhs = self.value(rhs)?;
                let order = self.string_order(lhs, rhs);
                let condition = comparison(*op)
                    .ok_or_else(|| CodegenError::from("a string supports only comparisons"))?;
                self.builder.ins().icmp_imm_s(condition, order, 0)
            }
            TExpr::Binary { op, lhs, rhs } if lhs.ty() == Ty::Double => {
                let lhs = self.value(lhs)?;
                let rhs = self.value(rhs)?;
                self.double_binary(*op, lhs, rhs)?
            }
            TExpr::Binary { op, lhs, rhs } => {
                let lhs = self.value(lhs)?;
                let rhs = self.value(rhs)?;
                self.binary(*op, lhs, rhs)
            }
            TExpr::Call {
                callee, args, ret, ..
            } => return self.call(callee, args, *ret),
            TExpr::Virtual {
                cases,
                default,
                args,
                ret,
            } => return self.virtual_call(cases, default, args, *ret),
            TExpr::Retain(inner) => {
                let value = self.value(inner)?;
                self.retain(value, inner.ty())?;
                value
            }
            TExpr::Moved(inner) => return self.expr(inner),
            TExpr::Select {
                cond,
                then,
                otherwise,
                ty,
            } => {
                let clif = slot_type(*ty).ok_or_else(|| {
                    CodegenError::from("a selected value has no representable type")
                })?;
                let condition = self.value(cond)?;
                let then_block = self.builder.create_block();
                let else_block = self.builder.create_block();
                let merge = self.builder.create_block();
                self.builder.append_block_param(merge, clif);
                self.builder
                    .ins()
                    .brif(condition, then_block, &[], else_block, &[]);
                self.builder.switch_to_block(then_block);
                let chosen = self.value(then)?;
                self.builder.ins().jump(merge, &[BlockArg::Value(chosen)]);
                self.builder.switch_to_block(else_block);
                let other = self.value(otherwise)?;
                self.builder.ins().jump(merge, &[BlockArg::Value(other)]);
                self.builder.switch_to_block(merge);
                self.builder.block_params(merge)[0]
            }
            TExpr::Unwrap { base, ty } => {
                let owner = base.ty();
                let base = self.value(base)?;
                let flags = MemFlagsData::trusted();
                let tag = self.builder.ins().load(types::I64, flags, base, 0);
                self.builder.ins().trapz(tag, UNWRAPPED_NIL);
                let offset = field_offset(self.slot_start(owner, 1));
                if ty.is_struct() {
                    self.builder.ins().iadd_imm_s(base, i64::from(offset))
                } else {
                    let clif = slot_type(*ty)
                        .ok_or_else(|| CodegenError::from("a payload has no representable type"))?;
                    self.builder.ins().load(clif, flags, base, offset)
                }
            }
            TExpr::RetainUnowned(inner) => {
                let value = self.value(inner)?;
                let target = self.unowned_target(value, inner.ty());
                self.retain_unowned(target)?;
                value
            }
            TExpr::RetainWeak(inner) => {
                let value = self.value(inner)?;
                let flags = MemFlagsData::trusted();
                let tag = self.builder.ins().load(types::I64, flags, value, 0);
                self.guarded(tag, |this| {
                    let payload =
                        this.builder
                            .ins()
                            .load(types::I64, flags, value, field_offset(1));
                    this.retain_unowned(payload)
                })?;
                value
            }
            TExpr::LoadWeak(inner) => {
                let ty = inner.ty();
                let source = self.value(inner)?;
                let flags = MemFlagsData::trusted();
                let dest = self.alloc_struct(ty)?;
                let zero = self.builder.ins().iconst(types::I64, 0);
                self.builder.ins().store(flags, zero, dest, 0);
                self.builder.ins().store(flags, zero, dest, field_offset(1));
                let tag = self.builder.ins().load(types::I64, flags, source, 0);
                self.guarded(tag, |this| {
                    let payload =
                        this.builder
                            .ins()
                            .load(types::I64, flags, source, field_offset(1));
                    let strong =
                        this.builder
                            .ins()
                            .load(types::I64, flags, payload, field_offset(RC_SLOT));
                    this.guarded(strong, |this| {
                        let next = this.builder.ins().iadd_imm_s(strong, 1);
                        this.builder
                            .ins()
                            .store(flags, next, payload, field_offset(RC_SLOT));
                        this.builder.ins().store(flags, tag, dest, 0);
                        this.builder
                            .ins()
                            .store(flags, payload, dest, field_offset(1));
                        Ok(())
                    })
                })?;
                dest
            }
            TExpr::LoadUnowned(inner) => {
                let value = self.value(inner)?;
                let target = self.unowned_target(value, inner.ty());
                self.load_unowned(target)?;
                value
            }
            TExpr::Bind { local, init } => {
                let mut value = self.value(init)?;
                if init.ty().is_struct() {
                    let copy = self.alloc_struct(init.ty())?;
                    self.copy_struct(copy, value, init.ty())?;
                    value = copy;
                }
                self.builder.def_var(self.vars[local.index()], value);
                value
            }
            TExpr::ClassDesc(_) => {
                return Err(CodegenError::from("a class descriptor was not resolved"));
            }
            TExpr::Conforms { .. } => {
                return Err(CodegenError::from("a protocol cast was not resolved"));
            }
            TExpr::Descriptor(descriptor) => self.descriptor_address(descriptor),
            TExpr::VCall { slot, args, ret } => return self.table_call(*slot, args, *ret),
            TExpr::InstanceOf { object, class } => {
                let object = self.value(object)?;
                if let TExpr::Int(code) = &**class
                    && *code < 0
                {
                    let index = usize::try_from(-1 - *code).unwrap_or(0);
                    self.witness_test(object, index)
                } else {
                    let target = self.value(class)?;
                    self.instance_of(object, target)
                }
            }
            TExpr::FuncAddr(name) => {
                let sig = signature(self.call_conv, &[Ty::Int], Ty::Void);
                let func_ref = self.import_func(&symbol(name), sig, true);
                self.builder.ins().func_addr(types::I64, func_ref)
            }
            TExpr::StructInit { ty, args } => {
                let values = args
                    .iter()
                    .map(|a| self.value(a))
                    .collect::<GResult<Vec<_>>>()?;
                let dest = self.alloc_struct(*ty)?;
                for (index, (value, arg)) in values.into_iter().zip(args).enumerate() {
                    self.store_field(dest, *ty, index, value, arg.ty())?;
                }
                dest
            }
            TExpr::New { ty, args } => {
                let values = args
                    .iter()
                    .map(|a| self.value(a))
                    .collect::<GResult<Vec<_>>>()?;
                let dest = self.alloc_object(*ty)?;
                for (index, (value, arg)) in values.into_iter().zip(args).enumerate() {
                    self.store_field(dest, *ty, index, value, arg.ty())?;
                }
                dest
            }
            TExpr::Field { base, index, ty } => {
                let owner = base.ty();
                let base = self.value(base)?;
                let offset = field_offset(self.slot_start(owner, *index));
                if ty.is_struct() {
                    self.builder.ins().iadd_imm_s(base, i64::from(offset))
                } else {
                    let clif = slot_type(*ty)
                        .ok_or_else(|| CodegenError::from("a field has no representable type"))?;
                    let flags = MemFlagsData::trusted();
                    self.builder.ins().load(clif, flags, base, offset)
                }
            }
        };
        Ok(Some(value))
    }

    #[inline(never)]
    pub(super) fn double_constant(&mut self, x: f64) -> Value {
        self.builder
            .ins()
            .iconst(types::I64, i64::from_ne_bytes(x.to_bits().to_ne_bytes()))
    }

    #[inline(never)]
    pub(super) fn unary(&mut self, op: UnaryOp, operand: Value, ty: Ty) -> Value {
        match op {
            UnaryOp::Neg if ty == Ty::Double => {
                let number = self.float_of(operand);
                let negated = self.builder.ins().fneg(number);
                self.bits_of(negated)
            }
            UnaryOp::Neg => {
                let zero = self.builder.ins().iconst(types::I64, 0);
                let (result, overflow) = self.builder.ins().ssub_overflow(zero, operand);
                self.builder
                    .ins()
                    .trapnz(overflow, TrapCode::INTEGER_OVERFLOW);
                result
            }
            UnaryOp::Not => self.builder.ins().bxor_imm_u(operand, 1),
            UnaryOp::BitNot => self.builder.ins().bnot(operand),
            UnaryOp::ToDouble => {
                let number = self.builder.ins().fcvt_from_sint(types::F64, operand);
                self.bits_of(number)
            }
            UnaryOp::ToInt => {
                let number = self.float_of(operand);
                self.builder.ins().fcvt_to_sint(types::I64, number)
            }
        }
    }

    pub(super) fn float_of(&mut self, bits: Value) -> Value {
        self.builder
            .ins()
            .bitcast(types::F64, MemFlagsData::new(), bits)
    }

    pub(super) fn bits_of(&mut self, number: Value) -> Value {
        self.builder
            .ins()
            .bitcast(types::I64, MemFlagsData::new(), number)
    }

    pub(super) fn double_binary(&mut self, op: BinOp, lhs: Value, rhs: Value) -> GResult<Value> {
        let lhs = self.float_of(lhs);
        let rhs = self.float_of(rhs);
        let condition = match op {
            BinOp::Eq => Some(FloatCC::Equal),
            BinOp::Ne => Some(FloatCC::NotEqual),
            BinOp::Lt => Some(FloatCC::LessThan),
            BinOp::Gt => Some(FloatCC::GreaterThan),
            BinOp::Le => Some(FloatCC::LessThanOrEqual),
            BinOp::Ge => Some(FloatCC::GreaterThanOrEqual),
            _ => None,
        };
        if let Some(condition) = condition {
            return Ok(self.builder.ins().fcmp(condition, lhs, rhs));
        }
        let result = match op {
            BinOp::FAdd => self.builder.ins().fadd(lhs, rhs),
            BinOp::FSub => self.builder.ins().fsub(lhs, rhs),
            BinOp::FMul => self.builder.ins().fmul(lhs, rhs),
            BinOp::FDiv => self.builder.ins().fdiv(lhs, rhs),
            _ => return Err(CodegenError::from("this operator does not apply to Double")),
        };
        Ok(self.bits_of(result))
    }

    pub(super) fn binary(&mut self, op: BinOp, lhs: Value, rhs: Value) -> Value {
        if let Some(cc) = comparison(op) {
            return self.builder.ins().icmp(cc, lhs, rhs);
        }
        let (result, overflow) = match op {
            BinOp::Add => self.builder.ins().sadd_overflow(lhs, rhs),
            BinOp::Sub => self.builder.ins().ssub_overflow(lhs, rhs),
            BinOp::Mul => self.builder.ins().smul_overflow(lhs, rhs),
            BinOp::Div => return self.builder.ins().sdiv(lhs, rhs),
            BinOp::BitAnd => return self.builder.ins().band(lhs, rhs),
            BinOp::BitOr => return self.builder.ins().bor(lhs, rhs),
            BinOp::BitXor => return self.builder.ins().bxor(lhs, rhs),
            BinOp::Shl => return self.smart_shift(lhs, rhs, true),
            BinOp::Shr => return self.smart_shift(lhs, rhs, false),
            _ => {
                let smallest = self.builder.ins().icmp_imm_s(IntCC::Equal, lhs, i64::MIN);
                let minus_one = self.builder.ins().icmp_imm_s(IntCC::Equal, rhs, -1);
                let overflow = self.builder.ins().band(smallest, minus_one);
                self.builder
                    .ins()
                    .trapnz(overflow, TrapCode::INTEGER_OVERFLOW);
                return self.builder.ins().srem(lhs, rhs);
            }
        };
        self.builder
            .ins()
            .trapnz(overflow, TrapCode::INTEGER_OVERFLOW);
        result
    }

    pub(super) fn smart_shift(&mut self, value: Value, amount: Value, left: bool) -> Value {
        let width = self.builder.ins().iconst(types::I64, 64);
        let sign = self.builder.ins().sshr_imm_s(value, 63);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let opposite = self.builder.ins().ineg(amount);
        let forward_fits = self
            .builder
            .ins()
            .icmp(IntCC::UnsignedLessThan, amount, width);
        let backward_fits = self
            .builder
            .ins()
            .icmp(IntCC::UnsignedLessThan, opposite, width);
        let (forward, backward, forward_overflow, backward_overflow) = if left {
            (
                self.builder.ins().ishl(value, amount),
                self.builder.ins().sshr(value, opposite),
                zero,
                sign,
            )
        } else {
            (
                self.builder.ins().sshr(value, amount),
                self.builder.ins().ishl(value, opposite),
                sign,
                zero,
            )
        };
        let forward = self
            .builder
            .ins()
            .select(forward_fits, forward, forward_overflow);
        let backward = self
            .builder
            .ins()
            .select(backward_fits, backward, backward_overflow);
        let negative = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedLessThan, amount, 0);
        self.builder.ins().select(negative, backward, forward)
    }

    pub(super) fn string_equals(&mut self, lhs: Value, rhs: Value) -> Value {
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        let advance = self.builder.create_block();
        let compare_end = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I8);
        let start = self.builder.ins().iconst(types::I64, 0);
        self.builder.ins().jump(header, &[BlockArg::Value(start)]);
        self.builder.switch_to_block(header);
        let offset = self.builder.block_params(header)[0];
        let flags = MemFlagsData::trusted();
        let left_address = self.builder.ins().iadd(lhs, offset);
        let right_address = self.builder.ins().iadd(rhs, offset);
        let left = self.builder.ins().load(types::I8, flags, left_address, 0);
        let right = self.builder.ins().load(types::I8, flags, right_address, 0);
        let differ = self.builder.ins().icmp(IntCC::NotEqual, left, right);
        let no = self.builder.ins().iconst(types::I8, 0);
        self.builder
            .ins()
            .brif(differ, done, &[BlockArg::Value(no)], compare_end, &[]);
        self.builder.switch_to_block(compare_end);
        let at_end = self.builder.ins().icmp_imm_s(IntCC::Equal, left, 0);
        let yes = self.builder.ins().iconst(types::I8, 1);
        self.builder
            .ins()
            .brif(at_end, done, &[BlockArg::Value(yes)], advance, &[]);
        self.builder.switch_to_block(advance);
        let next = self.builder.ins().iadd_imm_s(offset, 1);
        self.builder.ins().jump(header, &[BlockArg::Value(next)]);
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn short_circuit(
        &mut self,
        is_and: bool,
        lhs: &TExpr,
        rhs: &TExpr,
    ) -> GResult<Option<Value>> {
        let lhs = self.value(lhs)?;
        let rhs_block = self.builder.create_block();
        let merge = self.builder.create_block();
        self.builder.append_block_param(merge, types::I8);
        let decided = self.builder.ins().iconst(types::I8, i64::from(!is_and));
        let decided = [BlockArg::Value(decided)];
        if is_and {
            self.builder
                .ins()
                .brif(lhs, rhs_block, &[], merge, &decided);
        } else {
            self.builder
                .ins()
                .brif(lhs, merge, &decided, rhs_block, &[]);
        }
        self.builder.switch_to_block(rhs_block);
        let rhs = self.value(rhs)?;
        self.builder.ins().jump(merge, &[BlockArg::Value(rhs)]);
        self.builder.switch_to_block(merge);
        Ok(Some(self.builder.block_params(merge)[0]))
    }
}
