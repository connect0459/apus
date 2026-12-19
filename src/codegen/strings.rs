use super::*;

impl Emitter<'_, '_> {
    pub(super) fn string_op(&mut self, op: StrOp, args: &[TExpr]) -> GResult<Value> {
        let values = args
            .iter()
            .map(|arg| self.value(arg))
            .collect::<GResult<Vec<_>>>()?;
        let flags = MemFlagsData::trusted();
        match (op, values.as_slice()) {
            (StrOp::Concat, [left, right]) => {
                let left_len = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *left, STRING_LEN);
                let right_len = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *right, STRING_LEN);
                let total = self.builder.ins().iadd(left_len, right_len);
                let result = self.alloc_string(total);
                self.copy_bytes(result, *left, left_len);
                let tail = self.builder.ins().iadd(result, left_len);
                self.copy_bytes(tail, *right, right_len);
                Ok(result)
            }
            (StrOp::Count, [text]) => {
                Ok(self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN))
            }
            (StrOp::IsEmpty, [text]) => {
                let len = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                Ok(self.builder.ins().icmp_imm_s(IntCC::Equal, len, 0))
            }
            (StrOp::FromInt, [number]) => Ok(self.int_to_string(*number)),
            (StrOp::DoubleExp, [number, precision]) => {
                Ok(self.double_to_string(*number, *precision))
            }
            (StrOp::ParseDouble, [text]) => Ok(self.parse_double(*text)),
            (StrOp::CharValue, [scalar]) => Ok(*scalar),
            (StrOp::CharWidth, [scalar]) => Ok(self.char_width(*scalar)),
            (StrOp::FromChar, [scalar]) => Ok(self.char_to_string(*scalar)),
            (StrOp::CharAt, [text, offset]) => Ok(self.char_at(*text, *offset)),
            (StrOp::LastChar, [text]) => Ok(self.last_char(*text)),
            (StrOp::Trimmed, [text]) => Ok(self.trimmed(*text)),
            (StrOp::Replace, [text, target, replacement]) => {
                Ok(self.replaced(*text, *target, *replacement))
            }
            (StrOp::ByteIndex, [text, needle]) => Ok(self.byte_index(*text, *needle)),
            (StrOp::ScalarCount, [text, bytes]) => Ok(self.scalar_count(*text, *bytes)),
            (StrOp::Hash, [text]) => Ok(self.string_hash(*text)),
            (StrOp::ByteIndexFrom, [text, needle, from]) => {
                let length = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let needle_len = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *needle, STRING_LEN);
                let remaining = self.builder.ins().isub(length, *from);
                let hay = self.builder.ins().iadd(*text, *from);
                let found = self.find(hay, remaining, *needle, needle_len);
                let missing = self.builder.ins().icmp_imm_s(IntCC::Equal, found, 0);
                let offset = self.builder.ins().isub(found, *text);
                let none = self.builder.ins().iconst(types::I64, -1);
                Ok(self.builder.ins().select(missing, none, offset))
            }
            (StrOp::ByteSlice, [text, start, end]) => {
                let length = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let ordered = self
                    .builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThanOrEqual, *start, *end);
                self.builder.ins().trapz(ordered, INDEX_OUT_OF_RANGE);
                let inside = self
                    .builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThanOrEqual, *end, length);
                self.builder.ins().trapz(inside, INDEX_OUT_OF_RANGE);
                Ok(self.slice(*text, *start, *end))
            }
            (StrOp::ScalarAt, [text, index]) => {
                let length = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let non_negative =
                    self.builder
                        .ins()
                        .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, *index, 0);
                self.builder.ins().trapz(non_negative, INDEX_OUT_OF_RANGE);
                let offset = self.forward_offset(*text, *index);
                let inside = self
                    .builder
                    .ins()
                    .icmp(IntCC::SignedLessThan, offset, length);
                self.builder.ins().trapz(inside, INDEX_OUT_OF_RANGE);
                Ok(self.char_at(*text, offset))
            }
            (StrOp::ScalarSlice, [text, low, high]) => {
                let length = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let non_negative =
                    self.builder
                        .ins()
                        .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, *low, 0);
                self.builder.ins().trapz(non_negative, INDEX_OUT_OF_RANGE);
                let ordered = self
                    .builder
                    .ins()
                    .icmp(IntCC::SignedLessThanOrEqual, *low, *high);
                self.builder.ins().trapz(ordered, INDEX_OUT_OF_RANGE);
                let total = self.scalar_count(*text, length);
                let inside = self
                    .builder
                    .ins()
                    .icmp(IntCC::SignedLessThanOrEqual, *high, total);
                self.builder.ins().trapz(inside, INDEX_OUT_OF_RANGE);
                let start = self.forward_offset(*text, *low);
                let end = self.forward_offset(*text, *high);
                Ok(self.slice(*text, start, end))
            }
            (StrOp::Prefix | StrOp::Suffix | StrOp::DropFirst | StrOp::DropLast, [text, count]) => {
                let non_negative =
                    self.builder
                        .ins()
                        .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, *count, 0);
                self.builder.ins().trapz(non_negative, UNREACHABLE);
                let length = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let zero = self.zero();
                Ok(match op {
                    StrOp::Prefix => {
                        let end = self.forward_offset(*text, *count);
                        self.slice(*text, zero, end)
                    }
                    StrOp::DropFirst => {
                        let start = self.forward_offset(*text, *count);
                        self.slice(*text, start, length)
                    }
                    StrOp::Suffix => {
                        let start = self.backward_offset(*text, *count);
                        self.slice(*text, start, length)
                    }
                    _ => {
                        let end = self.backward_offset(*text, *count);
                        self.slice(*text, zero, end)
                    }
                })
            }
            (StrOp::Reversed, [text]) => Ok(self.reversed_string(*text)),
            (StrOp::Uppercased, [text]) => Ok(self.map_ascii(*text, 97, 122, -32)),
            (StrOp::Lowercased, [text]) => Ok(self.map_ascii(*text, 65, 90, 32)),
            (StrOp::CharFromInt, [number]) => {
                self.require_scalar(*number);
                Ok(*number)
            }
            (StrOp::CharFromString, [text]) => {
                let zero = self.builder.ins().iconst(types::I64, 0);
                let scalar = self.char_at(*text, zero);
                let width = self.char_width(scalar);
                let length = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let exact = self.builder.ins().icmp(IntCC::Equal, length, width);
                self.builder.ins().trapz(exact, UNREACHABLE);
                Ok(scalar)
            }
            (StrOp::HasPrefix, [text, prefix]) => Ok(self.string_edge(*text, *prefix, false)),
            (StrOp::HasSuffix, [text, suffix]) => Ok(self.string_edge(*text, *suffix, true)),
            (StrOp::Contains, [text, needle]) => {
                let text_len = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *text, STRING_LEN);
                let needle_len = self
                    .builder
                    .ins()
                    .load(types::I64, flags, *needle, STRING_LEN);
                let mut sig = Signature::new(self.call_conv);
                for _ in 0..4 {
                    sig.params.push(AbiParam::new(types::I64));
                }
                sig.returns.push(AbiParam::new(types::I64));
                let memmem = self.import_func("memmem", sig, false);
                let call = self
                    .builder
                    .ins()
                    .call(memmem, &[*text, text_len, *needle, needle_len]);
                let found = self.builder.inst_results(call)[0];
                let present = self.builder.ins().icmp_imm_s(IntCC::NotEqual, found, 0);
                let empty = self.builder.ins().icmp_imm_s(IntCC::Equal, needle_len, 0);
                Ok(self.builder.ins().bor(present, empty))
            }
            _ => Err(CodegenError::from(
                "a string operation has the wrong operands",
            )),
        }
    }

    pub(super) fn char_width(&mut self, scalar: Value) -> Value {
        let below = |this: &mut Self, limit: i64| {
            this.builder
                .ins()
                .icmp_imm_s(IntCC::UnsignedLessThan, scalar, limit)
        };
        let one = self.builder.ins().iconst(types::I64, 1);
        let two = self.builder.ins().iconst(types::I64, 2);
        let three = self.builder.ins().iconst(types::I64, 3);
        let four = self.builder.ins().iconst(types::I64, 4);
        let wide = below(self, 0x10000);
        let upper = self.builder.ins().select(wide, three, four);
        let medium = below(self, 0x800);
        let middle = self.builder.ins().select(medium, two, upper);
        let narrow = below(self, 0x80);
        self.builder.ins().select(narrow, one, middle)
    }

    pub(super) fn char_to_string(&mut self, scalar: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let width = self.char_width(scalar);
        let result = self.alloc_string(width);
        let buffer = self.builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            8,
            3,
        ));
        let bytes = self.builder.ins().stack_addr(types::I64, buffer, 0);
        let is =
            |this: &mut Self, count: i64| this.builder.ins().icmp_imm_s(IntCC::Equal, width, count);
        let shifted = |this: &mut Self, amount: i64| this.builder.ins().ushr_imm_u(scalar, amount);
        let tail = |this: &mut Self, value: Value| {
            let low = this.builder.ins().band_imm_s(value, 0x3f);
            this.builder.ins().bor_imm_s(low, 0x80)
        };
        let marked =
            |this: &mut Self, value: Value, mark: i64| this.builder.ins().bor_imm_s(value, mark);
        let two = is(self, 2);
        let three = is(self, 3);
        let one = is(self, 1);
        let s6 = shifted(self, 6);
        let s12 = shifted(self, 12);
        let s18 = shifted(self, 18);
        let lead2 = marked(self, s6, 0xC0);
        let lead3 = marked(self, s12, 0xE0);
        let lead4 = marked(self, s18, 0xF0);
        let pick34 = self.builder.ins().select(three, lead3, lead4);
        let pick234 = self.builder.ins().select(two, lead2, pick34);
        let first = self.builder.ins().select(one, scalar, pick234);
        let t0 = tail(self, scalar);
        let t6 = tail(self, s6);
        let t12 = tail(self, s12);
        let second_wide = self.builder.ins().select(three, t6, t12);
        let second = self.builder.ins().select(two, t0, second_wide);
        let third = self.builder.ins().select(three, t0, t6);
        for (offset, value) in [(0, first), (1, second), (2, third), (3, t0)] {
            let byte = self.builder.ins().ireduce(types::I8, value);
            self.builder.ins().store(flags, byte, bytes, offset);
        }
        self.copy_bytes(result, bytes, width);
        result
    }

    pub(super) fn char_at(&mut self, text: Value, offset: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let at = self.builder.ins().iadd(text, offset);
        let load = |this: &mut Self, delta: i32| {
            let byte = this.builder.ins().load(types::I8, flags, at, delta);
            this.builder.ins().uextend(types::I64, byte)
        };
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I64);
        let multi = self.builder.create_block();
        let two = self.builder.create_block();
        let wide = self.builder.create_block();
        let three = self.builder.create_block();
        let four = self.builder.create_block();
        let b0 = load(self, 0);
        let ascii = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, b0, 0x80);
        self.builder
            .ins()
            .brif(ascii, done, &[BlockArg::Value(b0)], multi, &[]);
        self.builder.switch_to_block(multi);
        let short = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, b0, 0xE0);
        self.builder.ins().brif(short, two, &[], wide, &[]);
        self.builder.switch_to_block(two);
        let b1 = load(self, 1);
        let high = self.builder.ins().band_imm_s(b0, 0x1f);
        let high = self.builder.ins().ishl_imm_u(high, 6);
        let low = self.builder.ins().band_imm_s(b1, 0x3f);
        let value = self.builder.ins().bor(high, low);
        self.builder.ins().jump(done, &[BlockArg::Value(value)]);
        self.builder.switch_to_block(wide);
        let medium = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, b0, 0xF0);
        self.builder.ins().brif(medium, three, &[], four, &[]);
        self.builder.switch_to_block(three);
        let b1 = load(self, 1);
        let b2 = load(self, 2);
        let high = self.builder.ins().band_imm_s(b0, 0x0f);
        let high = self.builder.ins().ishl_imm_u(high, 12);
        let mid = self.builder.ins().band_imm_s(b1, 0x3f);
        let mid = self.builder.ins().ishl_imm_u(mid, 6);
        let low = self.builder.ins().band_imm_s(b2, 0x3f);
        let value = self.builder.ins().bor(high, mid);
        let value = self.builder.ins().bor(value, low);
        self.builder.ins().jump(done, &[BlockArg::Value(value)]);
        self.builder.switch_to_block(four);
        let b1 = load(self, 1);
        let b2 = load(self, 2);
        let b3 = load(self, 3);
        let high = self.builder.ins().band_imm_s(b0, 0x07);
        let high = self.builder.ins().ishl_imm_u(high, 18);
        let a = self.builder.ins().band_imm_s(b1, 0x3f);
        let a = self.builder.ins().ishl_imm_u(a, 12);
        let b = self.builder.ins().band_imm_s(b2, 0x3f);
        let b = self.builder.ins().ishl_imm_u(b, 6);
        let c = self.builder.ins().band_imm_s(b3, 0x3f);
        let value = self.builder.ins().bor(high, a);
        let value = self.builder.ins().bor(value, b);
        let value = self.builder.ins().bor(value, c);
        self.builder.ins().jump(done, &[BlockArg::Value(value)]);
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn find(
        &mut self,
        hay: Value,
        hay_len: Value,
        needle: Value,
        needle_len: Value,
    ) -> Value {
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..4 {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I64));
        let memmem = self.import_func("memmem", sig, false);
        let call = self
            .builder
            .ins()
            .call(memmem, &[hay, hay_len, needle, needle_len]);
        let found = self.builder.inst_results(call)[0];
        let empty = self.builder.ins().icmp_imm_s(IntCC::Equal, needle_len, 0);
        let nothing = self.zero();
        self.builder.ins().select(empty, nothing, found)
    }

    pub(super) fn byte_index(&mut self, text: Value, needle: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let needle_len = self
            .builder
            .ins()
            .load(types::I64, flags, needle, STRING_LEN);
        let found = self.find(text, length, needle, needle_len);
        let missing = self.builder.ins().icmp_imm_s(IntCC::Equal, found, 0);
        let offset = self.builder.ins().isub(found, text);
        let none = self.builder.ins().iconst(types::I64, -1);
        let empty = self.builder.ins().icmp_imm_s(IntCC::Equal, needle_len, 0);
        let zero = self.zero();
        let located = self.builder.ins().select(missing, none, offset);
        self.builder.ins().select(empty, zero, located)
    }

    pub(super) fn scalar_count(&mut self, text: Value, bytes: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        self.builder.append_block_param(header, types::I64);
        let body = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I64);
        let zero = self.zero();
        self.builder
            .ins()
            .jump(header, &[BlockArg::Value(zero), BlockArg::Value(zero)]);
        self.builder.switch_to_block(header);
        let index = self.builder.block_params(header)[0];
        let total = self.builder.block_params(header)[1];
        let more = self.builder.ins().icmp(IntCC::SignedLessThan, index, bytes);
        self.builder
            .ins()
            .brif(more, body, &[], done, &[BlockArg::Value(total)]);
        self.builder.switch_to_block(body);
        let address = self.builder.ins().iadd(text, index);
        let byte = self.builder.ins().load(types::I8, flags, address, 0);
        let byte = self.builder.ins().uextend(types::I64, byte);
        let marker = self.builder.ins().band_imm_s(byte, 0xC0);
        let lead = self.builder.ins().icmp_imm_s(IntCC::NotEqual, marker, 0x80);
        let lead = self.builder.ins().uextend(types::I64, lead);
        let next_total = self.builder.ins().iadd(total, lead);
        let next_index = self.builder.ins().iadd_imm_s(index, 1);
        self.builder.ins().jump(
            header,
            &[BlockArg::Value(next_index), BlockArg::Value(next_total)],
        );
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn is_space(&mut self, byte: Value) -> Value {
        let shifted = self.builder.ins().iadd_imm_s(byte, -9);
        let control = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, shifted, 5);
        let blank = self.builder.ins().icmp_imm_s(IntCC::Equal, byte, 32);
        self.builder.ins().bor(control, blank)
    }

    pub(super) fn trimmed(&mut self, text: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let zero = self.zero();
        let start = self.skip_spaces(text, zero, length, true);
        let end = self.skip_spaces(text, length, start, false);
        self.slice(text, start, end)
    }

    pub(super) fn skip_spaces(
        &mut self,
        text: Value,
        from: Value,
        limit: Value,
        forward: bool,
    ) -> Value {
        let flags = MemFlagsData::trusted();
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        let check = self.builder.create_block();
        let step = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I64);
        self.builder.ins().jump(header, &[BlockArg::Value(from)]);
        self.builder.switch_to_block(header);
        let position = self.builder.block_params(header)[0];
        let inside = if forward {
            self.builder
                .ins()
                .icmp(IntCC::SignedLessThan, position, limit)
        } else {
            self.builder
                .ins()
                .icmp(IntCC::SignedGreaterThan, position, limit)
        };
        self.builder
            .ins()
            .brif(inside, check, &[], done, &[BlockArg::Value(position)]);
        self.builder.switch_to_block(check);
        let at = if forward {
            position
        } else {
            self.builder.ins().iadd_imm_s(position, -1)
        };
        let address = self.builder.ins().iadd(text, at);
        let byte = self.builder.ins().load(types::I8, flags, address, 0);
        let byte = self.builder.ins().uextend(types::I64, byte);
        let space = self.is_space(byte);
        self.builder
            .ins()
            .brif(space, step, &[], done, &[BlockArg::Value(position)]);
        self.builder.switch_to_block(step);
        let next = if forward {
            self.builder.ins().iadd_imm_s(position, 1)
        } else {
            self.builder.ins().iadd_imm_s(position, -1)
        };
        self.builder.ins().jump(header, &[BlockArg::Value(next)]);
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }
}
