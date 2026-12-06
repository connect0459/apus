use super::*;

impl Emitter<'_, '_> {
    pub(super) fn array_op(&mut self, op: ArrayOp, elem: Ty, args: &[TExpr]) -> GResult<Value> {
        let values = args
            .iter()
            .map(|a| self.value(a))
            .collect::<GResult<Vec<_>>>()?;
        let flags = MemFlagsData::trusted();
        let stride = self.stride(elem)?;
        let inline = elem.is_struct();
        match op {
            ArrayOp::Buffer => {
                let slots = i64::try_from(values.len().max(1))?;
                let size = self.builder.ins().iconst(types::I64, slots * stride);
                let buffer = self.allocate(size)?;
                for (index, value) in values.into_iter().enumerate() {
                    let offset = i64::try_from(index)? * stride;
                    self.put_element(buffer, offset, value, elem)?;
                }
                Ok(buffer)
            }
            ArrayOp::Get => {
                let address = self.element_address(values[0], values[1], stride);
                if inline {
                    Ok(address)
                } else {
                    let clif = self.element_type(elem)?;
                    Ok(self.builder.ins().load(clif, flags, address, 0))
                }
            }
            ArrayOp::Append => {
                let value = self.detach(values[1], elem)?;
                let array = self.unique_array(values[0], elem, 1)?;
                let count =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
                let buffer =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
                let at = self.builder.ins().imul_imm_s(count, stride);
                let address = self.builder.ins().iadd(buffer, at);
                self.put_element(address, 0, value, elem)?;
                let next = self.builder.ins().iadd_imm_s(count, 1);
                self.builder
                    .ins()
                    .store(flags, next, array, field_offset(ARRAY_COUNT));
                Ok(array)
            }
            ArrayOp::Insert => {
                let count0 = self.builder.ins().load(
                    types::I64,
                    flags,
                    values[0],
                    field_offset(ARRAY_COUNT),
                );
                let outside =
                    self.builder
                        .ins()
                        .icmp(IntCC::UnsignedGreaterThan, values[1], count0);
                self.builder.ins().trapnz(outside, INDEX_OUT_OF_RANGE);
                let value = self.detach(values[2], elem)?;
                let array = self.unique_array(values[0], elem, 1)?;
                let count =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
                let buffer =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
                let from = self.builder.ins().imul_imm_s(values[1], stride);
                let source = self.builder.ins().iadd(buffer, from);
                let target = self.builder.ins().iadd_imm_s(source, stride);
                let moved = self.builder.ins().isub(count, values[1]);
                let bytes = self.builder.ins().imul_imm_s(moved, stride);
                let mut sig = Signature::new(self.call_conv);
                for _ in 0..3 {
                    sig.params.push(AbiParam::new(types::I64));
                }
                let memmove = self.import_func("memmove", sig, false);
                self.builder.ins().call(memmove, &[target, source, bytes]);
                self.put_element(source, 0, value, elem)?;
                let next = self.builder.ins().iadd_imm_s(count, 1);
                self.builder
                    .ins()
                    .store(flags, next, array, field_offset(ARRAY_COUNT));
                Ok(array)
            }
            ArrayOp::RemoveLast => {
                let count0 = self.builder.ins().load(
                    types::I64,
                    flags,
                    values[0],
                    field_offset(ARRAY_COUNT),
                );
                self.builder.ins().trapz(count0, INDEX_OUT_OF_RANGE);
                let array = self.unique_array(values[0], elem, 0)?;
                let count =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
                let last = self.builder.ins().iadd_imm_s(count, -1);
                self.builder
                    .ins()
                    .store(flags, last, array, field_offset(ARRAY_COUNT));
                let buffer =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
                let at = self.builder.ins().imul_imm_s(last, stride);
                let address = self.builder.ins().iadd(buffer, at);
                if inline {
                    self.release(address, elem)?;
                } else {
                    let clif = self.element_type(elem)?;
                    let old = self.builder.ins().load(clif, flags, address, 0);
                    self.release(old, elem)?;
                }
                Ok(array)
            }
            ArrayOp::Unique => self.unique_array(values[0], elem, 0),
            ArrayOp::Remove => {
                self.element_address(values[0], values[1], stride);
                let array = self.unique_array(values[0], elem, 0)?;
                let count =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
                let buffer =
                    self.builder
                        .ins()
                        .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
                let at = self.builder.ins().imul_imm_s(values[1], stride);
                let address = self.builder.ins().iadd(buffer, at);
                if inline {
                    self.release(address, elem)?;
                } else {
                    let clif = self.element_type(elem)?;
                    let old = self.builder.ins().load(clif, flags, address, 0);
                    self.release(old, elem)?;
                }
                let tail = self.builder.ins().iadd_imm_s(address, stride);
                let after = self.builder.ins().isub(count, values[1]);
                let remaining = self.builder.ins().iadd_imm_s(after, -1);
                let bytes = self.builder.ins().imul_imm_s(remaining, stride);
                let mut sig = Signature::new(self.call_conv);
                for _ in 0..3 {
                    sig.params.push(AbiParam::new(types::I64));
                }
                let memmove = self.import_func("memmove", sig, false);
                self.builder.ins().call(memmove, &[address, tail, bytes]);
                let last = self.builder.ins().iadd_imm_s(count, -1);
                self.builder
                    .ins()
                    .store(flags, last, array, field_offset(ARRAY_COUNT));
                Ok(array)
            }
            ArrayOp::Concat => self.concat_arrays(values[0], values[1], elem, stride),
            ArrayOp::Set => {
                self.element_address(values[0], values[1], stride);
                let value = self.detach(values[2], elem)?;
                let array = self.unique_array(values[0], elem, 0)?;
                let address = self.element_address(array, values[1], stride);
                if inline {
                    self.release(address, elem)?;
                } else {
                    let clif = self.element_type(elem)?;
                    let old = self.builder.ins().load(clif, flags, address, 0);
                    self.release(old, elem)?;
                }
                self.put_element(address, 0, value, elem)?;
                Ok(array)
            }
        }
    }

    pub(super) fn element_type(&self, elem: Ty) -> GResult<Type> {
        slot_type(elem)
            .ok_or_else(|| CodegenError::from("an array element has no representable type"))
    }

    pub(super) fn stride(&self, elem: Ty) -> GResult<i64> {
        if elem.is_struct() {
            Ok(i64::try_from(self.struct_fields(elem)?.len().max(1))? * ELEMENT_SIZE)
        } else {
            Ok(ELEMENT_SIZE)
        }
    }

    pub(super) fn put_element(
        &mut self,
        base: Value,
        offset: i64,
        value: Value,
        elem: Ty,
    ) -> GResult<()> {
        if elem.is_struct() {
            let target = self.builder.ins().iadd_imm_s(base, offset);
            return self.copy_struct(target, value, elem);
        }
        self.builder
            .ins()
            .store(MemFlagsData::trusted(), value, base, i32::try_from(offset)?);
        Ok(())
    }

    pub(super) fn detach(&mut self, value: Value, elem: Ty) -> GResult<Value> {
        if !elem.is_struct() {
            return Ok(value);
        }
        let copy = self.alloc_struct(elem)?;
        self.copy_struct(copy, value, elem)?;
        Ok(copy)
    }

    pub(super) fn allocate(&mut self, size: Value) -> GResult<Value> {
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I64));
        let malloc = self.import_func("malloc", sig, false);
        let call = self.builder.ins().call(malloc, &[size]);
        self.builder
            .inst_results(call)
            .first()
            .copied()
            .ok_or_else(|| CodegenError::from("malloc returned no value"))
    }

    pub(super) fn element_address(&mut self, array: Value, index: Value, stride: i64) -> Value {
        let flags = MemFlagsData::trusted();
        let count = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
        let outside = self
            .builder
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, index, count);
        self.builder.ins().trapnz(outside, INDEX_OUT_OF_RANGE);
        let buffer = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
        let at = self.builder.ins().imul_imm_s(index, stride);
        self.builder.ins().iadd(buffer, at)
    }

    pub(super) fn unique_array(&mut self, array: Value, elem: Ty, extra: i64) -> GResult<Value> {
        let flags = MemFlagsData::trusted();
        let stride = self.stride(elem)?;
        let merge = self.builder.create_block();
        self.builder.append_block_param(merge, types::I64);
        let reuse = self.builder.create_block();
        let copy = self.builder.create_block();
        let strong = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(RC_SLOT));
        let sole = self.builder.ins().icmp_imm_s(IntCC::Equal, strong, 1);
        self.builder.ins().brif(sole, reuse, &[], copy, &[]);

        self.builder.switch_to_block(reuse);
        let count = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
        let capacity =
            self.builder
                .ins()
                .load(types::I64, flags, array, field_offset(ARRAY_CAPACITY));
        let needed = self.builder.ins().iadd_imm_s(count, extra);
        let fits = self
            .builder
            .ins()
            .icmp(IntCC::SignedLessThanOrEqual, needed, capacity);
        let grow = self.builder.create_block();
        let keep = self.builder.create_block();
        self.builder.ins().brif(fits, keep, &[], grow, &[]);
        self.builder.switch_to_block(grow);
        let wanted = self.grown_capacity(needed, capacity);
        let bytes = self.builder.ins().imul_imm_s(wanted, stride);
        let buffer = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I64));
        let realloc = self.import_func("realloc", sig, false);
        let call = self.builder.ins().call(realloc, &[buffer, bytes]);
        let moved = self
            .builder
            .inst_results(call)
            .first()
            .copied()
            .ok_or_else(|| CodegenError::from("realloc returned no value"))?;
        self.builder
            .ins()
            .store(flags, moved, array, field_offset(ARRAY_BUFFER));
        self.builder
            .ins()
            .store(flags, wanted, array, field_offset(ARRAY_CAPACITY));
        self.builder.ins().jump(keep, &[]);
        self.builder.switch_to_block(keep);
        self.retain_reference(array)?;
        self.builder.ins().jump(merge, &[BlockArg::Value(array)]);

        self.builder.switch_to_block(copy);
        let count = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
        let needed = self.builder.ins().iadd_imm_s(count, extra);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let wanted = self.grown_capacity(needed, zero);
        let object_size = self
            .builder
            .ins()
            .iconst(types::I64, i64::try_from(ARRAY_BUFFER + 1)? * ELEMENT_SIZE);
        let fresh = self.allocate(object_size)?;
        for slot in 0..ARRAY_COUNT {
            let value = self
                .builder
                .ins()
                .load(types::I64, flags, array, field_offset(slot));
            self.builder
                .ins()
                .store(flags, value, fresh, field_offset(slot));
        }
        let one = self.builder.ins().iconst(types::I64, 1);
        self.builder
            .ins()
            .store(flags, one, fresh, field_offset(RC_SLOT));
        self.builder
            .ins()
            .store(flags, zero, fresh, field_offset(UNOWNED_SLOT));
        self.builder
            .ins()
            .store(flags, count, fresh, field_offset(ARRAY_COUNT));
        self.builder
            .ins()
            .store(flags, wanted, fresh, field_offset(ARRAY_CAPACITY));
        let bytes = self.builder.ins().imul_imm_s(wanted, stride);
        let target = self.allocate(bytes)?;
        self.builder
            .ins()
            .store(flags, target, fresh, field_offset(ARRAY_BUFFER));
        let source = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
        self.copy_elements(source, target, count, elem, stride)?;
        self.builder.ins().jump(merge, &[BlockArg::Value(fresh)]);

        self.builder.switch_to_block(merge);
        Ok(self.builder.block_params(merge)[0])
    }

    pub(super) fn concat_arrays(
        &mut self,
        left: Value,
        right: Value,
        elem: Ty,
        stride: i64,
    ) -> GResult<Value> {
        let flags = MemFlagsData::trusted();
        let left_count =
            self.builder
                .ins()
                .load(types::I64, flags, left, field_offset(ARRAY_COUNT));
        let right_count =
            self.builder
                .ins()
                .load(types::I64, flags, right, field_offset(ARRAY_COUNT));
        let total = self.builder.ins().iadd(left_count, right_count);
        let one = self.builder.ins().iconst(types::I64, 1);
        let capacity = self.builder.ins().smax(total, one);
        let object_size = self
            .builder
            .ins()
            .iconst(types::I64, i64::try_from(ARRAY_BUFFER + 1)? * ELEMENT_SIZE);
        let fresh = self.allocate(object_size)?;
        for slot in 0..ARRAY_COUNT {
            let value = self
                .builder
                .ins()
                .load(types::I64, flags, left, field_offset(slot));
            self.builder
                .ins()
                .store(flags, value, fresh, field_offset(slot));
        }
        let zero = self.builder.ins().iconst(types::I64, 0);
        self.builder
            .ins()
            .store(flags, one, fresh, field_offset(RC_SLOT));
        self.builder
            .ins()
            .store(flags, zero, fresh, field_offset(UNOWNED_SLOT));
        self.builder
            .ins()
            .store(flags, total, fresh, field_offset(ARRAY_COUNT));
        self.builder
            .ins()
            .store(flags, capacity, fresh, field_offset(ARRAY_CAPACITY));
        let bytes = self.builder.ins().imul_imm_s(capacity, stride);
        let target = self.allocate(bytes)?;
        self.builder
            .ins()
            .store(flags, target, fresh, field_offset(ARRAY_BUFFER));
        let left_buffer =
            self.builder
                .ins()
                .load(types::I64, flags, left, field_offset(ARRAY_BUFFER));
        let right_buffer =
            self.builder
                .ins()
                .load(types::I64, flags, right, field_offset(ARRAY_BUFFER));
        let shifted = self.builder.ins().imul_imm_s(left_count, stride);
        let after = self.builder.ins().iadd(target, shifted);
        self.copy_elements(left_buffer, target, left_count, elem, stride)?;
        self.copy_elements(right_buffer, after, right_count, elem, stride)?;
        Ok(fresh)
    }

    pub(super) fn copy_elements(
        &mut self,
        source: Value,
        target: Value,
        count: Value,
        elem: Ty,
        stride: i64,
    ) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.each_element(count, |this, index| {
            let at = this.builder.ins().imul_imm_s(index, stride);
            let from = this.builder.ins().iadd(source, at);
            let to = this.builder.ins().iadd(target, at);
            if elem.is_struct() {
                this.copy_struct(to, from, elem)?;
                return this.retain(to, elem);
            }
            let value = this.builder.ins().load(types::I64, flags, from, 0);
            this.retain(value, elem)?;
            this.builder.ins().store(flags, value, to, 0);
            Ok(())
        })
    }

    pub(super) fn grown_capacity(&mut self, needed: Value, current: Value) -> Value {
        let doubled = self.builder.ins().imul_imm_s(current, 2);
        let wanted = self.builder.ins().smax(needed, doubled);
        let floor = self.builder.ins().iconst(types::I64, MIN_ARRAY_CAPACITY);
        self.builder.ins().smax(wanted, floor)
    }

    pub(super) fn each_element(
        &mut self,
        count: Value,
        mut body: impl FnMut(&mut Self, Value) -> GResult<()>,
    ) -> GResult<()> {
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        let step = self.builder.create_block();
        let exit = self.builder.create_block();
        let start = self.builder.ins().iconst(types::I64, 0);
        self.builder.ins().jump(header, &[BlockArg::Value(start)]);
        self.builder.switch_to_block(header);
        let index = self.builder.block_params(header)[0];
        let more = self.builder.ins().icmp(IntCC::SignedLessThan, index, count);
        self.builder.ins().brif(more, step, &[], exit, &[]);
        self.builder.switch_to_block(step);
        body(self, index)?;
        let next = self.builder.ins().iadd_imm_s(index, 1);
        self.builder.ins().jump(header, &[BlockArg::Value(next)]);
        self.builder.switch_to_block(exit);
        Ok(())
    }

    pub(super) fn drop_array(&mut self, array: Value, elem: Ty) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        let buffer = self
            .builder
            .ins()
            .load(types::I64, flags, array, field_offset(ARRAY_BUFFER));
        let counted = match elem {
            Ty::Str | Ty::Class(_) | Ty::Func(_) => true,
            Ty::Struct(_) => !self.counted_slots(elem)?.is_empty(),
            _ => false,
        };
        if counted {
            let stride = self.stride(elem)?;
            let count =
                self.builder
                    .ins()
                    .load(types::I64, flags, array, field_offset(ARRAY_COUNT));
            self.each_element(count, |this, index| {
                let at = this.builder.ins().imul_imm_s(index, stride);
                let address = this.builder.ins().iadd(buffer, at);
                if elem.is_struct() {
                    return this.release(address, elem);
                }
                let value = this.builder.ins().load(types::I64, flags, address, 0);
                this.release(value, elem)
            })?;
        }
        self.free_pointer(buffer);
        Ok(())
    }
}
