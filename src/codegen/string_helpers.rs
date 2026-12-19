use super::*;

impl Emitter<'_, '_> {
    pub(super) fn replaced(&mut self, text: Value, target: Value, replacement: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let target_len = self
            .builder
            .ins()
            .load(types::I64, flags, target, STRING_LEN);
        let new_len = self
            .builder
            .ins()
            .load(types::I64, flags, replacement, STRING_LEN);
        let zero = self.zero();
        let count_header = self.builder.create_block();
        self.builder.append_block_param(count_header, types::I64);
        self.builder.append_block_param(count_header, types::I64);
        let count_done = self.builder.create_block();
        self.builder.append_block_param(count_done, types::I64);
        let count_next = self.builder.create_block();
        self.builder.append_block_param(count_next, types::I64);
        self.builder.append_block_param(count_next, types::I64);
        self.builder.ins().jump(
            count_header,
            &[BlockArg::Value(zero), BlockArg::Value(zero)],
        );
        self.builder.switch_to_block(count_header);
        let at = self.builder.block_params(count_header)[0];
        let seen = self.builder.block_params(count_header)[1];
        let rest = self.builder.ins().isub(length, at);
        let from = self.builder.ins().iadd(text, at);
        let hit = self.find(from, rest, target, target_len);
        let missing = self.builder.ins().icmp_imm_s(IntCC::Equal, hit, 0);
        let after_hit = self.builder.ins().isub(hit, text);
        let after_hit = self.builder.ins().iadd(after_hit, target_len);
        let next_seen = self.builder.ins().iadd_imm_s(seen, 1);
        self.builder.ins().brif(
            missing,
            count_done,
            &[BlockArg::Value(seen)],
            count_next,
            &[BlockArg::Value(after_hit), BlockArg::Value(next_seen)],
        );
        self.builder.switch_to_block(count_next);
        let next_at = self.builder.block_params(count_next)[0];
        let next_count = self.builder.block_params(count_next)[1];
        self.builder.ins().jump(
            count_header,
            &[BlockArg::Value(next_at), BlockArg::Value(next_count)],
        );
        self.builder.switch_to_block(count_done);
        let matches = self.builder.block_params(count_done)[0];
        let delta = self.builder.ins().isub(new_len, target_len);
        let growth = self.builder.ins().imul(matches, delta);
        let total = self.builder.ins().iadd(length, growth);
        let result = self.alloc_string(total);
        let fill_header = self.builder.create_block();
        self.builder.append_block_param(fill_header, types::I64);
        self.builder.append_block_param(fill_header, types::I64);
        let fill_hit = self.builder.create_block();
        let fill_tail = self.builder.create_block();
        let fill_done = self.builder.create_block();
        let start = self.zero();
        self.builder.ins().jump(
            fill_header,
            &[BlockArg::Value(start), BlockArg::Value(start)],
        );
        self.builder.switch_to_block(fill_header);
        let at = self.builder.block_params(fill_header)[0];
        let out = self.builder.block_params(fill_header)[1];
        let rest = self.builder.ins().isub(length, at);
        let from = self.builder.ins().iadd(text, at);
        let hit = self.find(from, rest, target, target_len);
        let missing = self.builder.ins().icmp_imm_s(IntCC::Equal, hit, 0);
        self.builder
            .ins()
            .brif(missing, fill_tail, &[], fill_hit, &[]);
        self.builder.switch_to_block(fill_tail);
        let to = self.builder.ins().iadd(result, out);
        self.copy_bytes(to, from, rest);
        self.builder.ins().jump(fill_done, &[]);
        self.builder.switch_to_block(fill_hit);
        let segment = self.builder.ins().isub(hit, from);
        let to = self.builder.ins().iadd(result, out);
        self.copy_bytes(to, from, segment);
        let out = self.builder.ins().iadd(out, segment);
        let to = self.builder.ins().iadd(result, out);
        self.copy_bytes(to, replacement, new_len);
        let out = self.builder.ins().iadd(out, new_len);
        let after = self.builder.ins().isub(hit, text);
        let after = self.builder.ins().iadd(after, target_len);
        self.builder
            .ins()
            .jump(fill_header, &[BlockArg::Value(after), BlockArg::Value(out)]);
        self.builder.switch_to_block(fill_done);
        result
    }

    pub(super) fn slice(&mut self, text: Value, start: Value, end: Value) -> Value {
        let length = self.builder.ins().isub(end, start);
        let result = self.alloc_string(length);
        let from = self.builder.ins().iadd(text, start);
        self.copy_bytes(result, from, length);
        result
    }

    pub(super) fn forward_offset(&mut self, text: Value, count: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        self.builder.append_block_param(header, types::I64);
        let check = self.builder.create_block();
        let step = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I64);
        let zero = self.zero();
        self.builder
            .ins()
            .jump(header, &[BlockArg::Value(zero), BlockArg::Value(zero)]);
        self.builder.switch_to_block(header);
        let offset = self.builder.block_params(header)[0];
        let seen = self.builder.block_params(header)[1];
        let wanted = self.builder.ins().icmp(IntCC::SignedLessThan, seen, count);
        self.builder
            .ins()
            .brif(wanted, check, &[], done, &[BlockArg::Value(offset)]);
        self.builder.switch_to_block(check);
        let inside = self
            .builder
            .ins()
            .icmp(IntCC::SignedLessThan, offset, length);
        self.builder
            .ins()
            .brif(inside, step, &[], done, &[BlockArg::Value(offset)]);
        self.builder.switch_to_block(step);
        let address = self.builder.ins().iadd(text, offset);
        let lead = self.builder.ins().load(types::I8, flags, address, 0);
        let lead = self.builder.ins().uextend(types::I64, lead);
        let one = self.builder.ins().iconst(types::I64, 1);
        let two = self.builder.ins().iconst(types::I64, 2);
        let three = self.builder.ins().iconst(types::I64, 3);
        let four = self.builder.ins().iconst(types::I64, 4);
        let wide = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, lead, 0xF0);
        let upper = self.builder.ins().select(wide, three, four);
        let medium = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, lead, 0xE0);
        let middle = self.builder.ins().select(medium, two, upper);
        let narrow = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, lead, 0x80);
        let width = self.builder.ins().select(narrow, one, middle);
        let next_offset = self.builder.ins().iadd(offset, width);
        let next_seen = self.builder.ins().iadd_imm_s(seen, 1);
        self.builder.ins().jump(
            header,
            &[BlockArg::Value(next_offset), BlockArg::Value(next_seen)],
        );
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn backward_offset(&mut self, text: Value, count: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        self.builder.append_block_param(header, types::I64);
        let check = self.builder.create_block();
        let step = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I64);
        let zero = self.zero();
        self.builder
            .ins()
            .jump(header, &[BlockArg::Value(length), BlockArg::Value(zero)]);
        self.builder.switch_to_block(header);
        let offset = self.builder.block_params(header)[0];
        let seen = self.builder.block_params(header)[1];
        let wanted = self.builder.ins().icmp(IntCC::SignedLessThan, seen, count);
        self.builder
            .ins()
            .brif(wanted, check, &[], done, &[BlockArg::Value(offset)]);
        self.builder.switch_to_block(check);
        let inside = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, offset, 0);
        self.builder
            .ins()
            .brif(inside, step, &[], done, &[BlockArg::Value(offset)]);
        self.builder.switch_to_block(step);
        let earlier = self.scalar_start_before(text, offset);
        let next_seen = self.builder.ins().iadd_imm_s(seen, 1);
        self.builder.ins().jump(
            header,
            &[BlockArg::Value(earlier), BlockArg::Value(next_seen)],
        );
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn last_char(&mut self, text: Value) -> Value {
        let start = self.last_start(text);
        self.char_at(text, start)
    }

    pub(super) fn last_start(&mut self, text: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        self.scalar_start_before(text, length)
    }

    pub(super) fn scalar_start_before(&mut self, text: Value, end: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        let back = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I64);
        let first = self.builder.ins().iadd_imm_s(end, -1);
        self.builder.ins().jump(header, &[BlockArg::Value(first)]);
        self.builder.switch_to_block(header);
        let start = self.builder.block_params(header)[0];
        let address = self.builder.ins().iadd(text, start);
        let byte = self.builder.ins().load(types::I8, flags, address, 0);
        let byte = self.builder.ins().uextend(types::I64, byte);
        let marker = self.builder.ins().band_imm_s(byte, 0xC0);
        let continuation = self.builder.ins().icmp_imm_s(IntCC::Equal, marker, 0x80);
        self.builder
            .ins()
            .brif(continuation, back, &[], done, &[BlockArg::Value(start)]);
        self.builder.switch_to_block(back);
        let earlier = self.builder.ins().iadd_imm_s(start, -1);
        self.builder.ins().jump(header, &[BlockArg::Value(earlier)]);
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn reversed_string(&mut self, text: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let result = self.alloc_string(length);
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        self.builder.append_block_param(header, types::I64);
        let body = self.builder.create_block();
        let exit = self.builder.create_block();
        let nothing = self.zero();
        self.builder
            .ins()
            .jump(header, &[BlockArg::Value(length), BlockArg::Value(nothing)]);
        self.builder.switch_to_block(header);
        let end = self.builder.block_params(header)[0];
        let written = self.builder.block_params(header)[1];
        let more = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, end, 0);
        self.builder.ins().brif(more, body, &[], exit, &[]);
        self.builder.switch_to_block(body);
        let start = self.scalar_start_before(text, end);
        let width = self.builder.ins().isub(end, start);
        let from = self.builder.ins().iadd(text, start);
        let to = self.builder.ins().iadd(result, written);
        self.copy_bytes(to, from, width);
        let next_written = self.builder.ins().iadd(written, width);
        self.builder.ins().jump(
            header,
            &[BlockArg::Value(start), BlockArg::Value(next_written)],
        );
        self.builder.switch_to_block(exit);
        result
    }

    pub(super) fn map_ascii(&mut self, text: Value, low: i64, high: i64, delta: i64) -> Value {
        let flags = MemFlagsData::trusted();
        let length = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let result = self.alloc_string(length);
        let header = self.builder.create_block();
        self.builder.append_block_param(header, types::I64);
        let body = self.builder.create_block();
        let exit = self.builder.create_block();
        let start = self.zero();
        self.builder.ins().jump(header, &[BlockArg::Value(start)]);
        self.builder.switch_to_block(header);
        let index = self.builder.block_params(header)[0];
        let more = self
            .builder
            .ins()
            .icmp(IntCC::SignedLessThan, index, length);
        self.builder.ins().brif(more, body, &[], exit, &[]);
        self.builder.switch_to_block(body);
        let source = self.builder.ins().iadd(text, index);
        let byte = self.builder.ins().load(types::I8, flags, source, 0);
        let wide = self.builder.ins().uextend(types::I64, byte);
        let shifted = self.builder.ins().iadd_imm_s(wide, -low);
        let inside =
            self.builder
                .ins()
                .icmp_imm_s(IntCC::UnsignedLessThan, shifted, high - low + 1);
        let changed = self.builder.ins().iadd_imm_s(wide, delta);
        let chosen = self.builder.ins().select(inside, changed, wide);
        let narrow = self.builder.ins().ireduce(types::I8, chosen);
        let target = self.builder.ins().iadd(result, index);
        self.builder.ins().store(flags, narrow, target, 0);
        let next = self.builder.ins().iadd_imm_s(index, 1);
        self.builder.ins().jump(header, &[BlockArg::Value(next)]);
        self.builder.switch_to_block(exit);
        result
    }

    pub(super) fn zero(&mut self) -> Value {
        self.builder.ins().iconst(types::I64, 0)
    }

    pub(super) fn require_scalar(&mut self, number: Value) {
        let in_range = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, number, 0x0011_0000);
        let shifted = self.builder.ins().iadd_imm_s(number, -0xD800);
        let surrogate = self
            .builder
            .ins()
            .icmp_imm_s(IntCC::UnsignedLessThan, shifted, 0x800);
        let allowed = self.builder.ins().bxor_imm_u(surrogate, 1);
        let valid = self.builder.ins().band(in_range, allowed);
        self.builder.ins().trapz(valid, UNREACHABLE);
    }

    pub(super) fn memcmp(&mut self, left: Value, right: Value, len: Value) -> Value {
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..3 {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let memcmp = self.import_func("memcmp", sig, false);
        let call = self.builder.ins().call(memcmp, &[left, right, len]);
        let result = self.builder.inst_results(call)[0];
        self.builder.ins().sextend(types::I64, result)
    }

    pub(super) fn string_edge(&mut self, text: Value, edge: Value, at_end: bool) -> Value {
        let flags = MemFlagsData::trusted();
        let text_len = self.builder.ins().load(types::I64, flags, text, STRING_LEN);
        let edge_len = self.builder.ins().load(types::I64, flags, edge, STRING_LEN);
        let fits = self
            .builder
            .ins()
            .icmp(IntCC::SignedGreaterThanOrEqual, text_len, edge_len);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let compared = self.builder.ins().select(fits, edge_len, zero);
        let start = if at_end {
            let offset = self.builder.ins().isub(text_len, edge_len);
            let safe = self.builder.ins().select(fits, offset, zero);
            self.builder.ins().iadd(text, safe)
        } else {
            text
        };
        let order = self.memcmp(start, edge, compared);
        let same = self.builder.ins().icmp_imm_s(IntCC::Equal, order, 0);
        self.builder.ins().band(fits, same)
    }

    pub(super) fn int_to_string(&mut self, number: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let size = self
            .builder
            .ins()
            .iconst(types::I64, STRING_HEADER as i64 + INT_BUFFER);
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I64));
        let malloc = self.import_func("malloc", sig, false);
        let call = self.builder.ins().call(malloc, &[size]);
        let block = self.builder.inst_results(call)[0];
        let one = self.builder.ins().iconst(types::I64, 1);
        self.builder.ins().store(flags, one, block, 0);
        let bytes = self.builder.ins().iadd_imm_s(block, STRING_HEADER as i64);
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..(3 + SNPRINTF_PADDING + 2) {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let snprintf = self.import_func("snprintf", sig, false);
        let capacity = self.builder.ins().iconst(types::I64, INT_BUFFER);
        let format = self.data_address(RUNTIME_FORMAT_PLAIN);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let mut args = vec![bytes, capacity, format];
        args.extend(std::iter::repeat_n(zero, SNPRINTF_PADDING));
        args.push(number);
        args.push(zero);
        let call = self.builder.ins().call(snprintf, &args);
        let written = self.builder.inst_results(call)[0];
        let written = self.builder.ins().sextend(types::I64, written);
        self.builder.ins().store(flags, written, block, 8);
        bytes
    }

    pub(super) fn double_to_string(&mut self, number: Value, precision: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let size = self
            .builder
            .ins()
            .iconst(types::I64, STRING_HEADER as i64 + DOUBLE_BUFFER);
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I64));
        let malloc = self.import_func("malloc", sig, false);
        let call = self.builder.ins().call(malloc, &[size]);
        let block = self.builder.inst_results(call)[0];
        let one = self.builder.ins().iconst(types::I64, 1);
        self.builder.ins().store(flags, one, block, 0);
        let bytes = self.builder.ins().iadd_imm_s(block, STRING_HEADER as i64);
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..(3 + SNPRINTF_PADDING + 2) {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let snprintf = self.import_func("snprintf", sig, false);
        let capacity = self.builder.ins().iconst(types::I64, DOUBLE_BUFFER);
        let format = self.data_address(RUNTIME_FORMAT_EXP);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let mut args = vec![bytes, capacity, format];
        args.extend(std::iter::repeat_n(zero, SNPRINTF_PADDING));
        args.push(precision);
        args.push(number);
        let call = self.builder.ins().call(snprintf, &args);
        let written = self.builder.inst_results(call)[0];
        let written = self.builder.ins().sextend(types::I64, written);
        self.builder.ins().store(flags, written, block, 8);
        bytes
    }

    pub(super) fn parse_double(&mut self, text: Value) -> Value {
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::F64));
        let strtod = self.import_func("strtod", sig, false);
        let end = self.builder.ins().iconst(types::I64, 0);
        let call = self.builder.ins().call(strtod, &[text, end]);
        let number = self.builder.inst_results(call)[0];
        self.bits_of(number)
    }

    pub(super) fn string_order(&mut self, left: Value, right: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let left_len = self.builder.ins().load(types::I64, flags, left, STRING_LEN);
        let right_len = self
            .builder
            .ins()
            .load(types::I64, flags, right, STRING_LEN);
        let shortest = self.builder.ins().smin(left_len, right_len);
        let bytes = self.memcmp(left, right, shortest);
        let lengths = self.builder.ins().isub(left_len, right_len);
        let differ = self.builder.ins().icmp_imm_s(IntCC::NotEqual, bytes, 0);
        self.builder.ins().select(differ, bytes, lengths)
    }

    pub(super) fn alloc_string(&mut self, len: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let size = self
            .builder
            .ins()
            .iadd_imm_s(len, (STRING_HEADER + 1) as i64);
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I64));
        let malloc = self.import_func("malloc", sig, false);
        let call = self.builder.ins().call(malloc, &[size]);
        let block = self.builder.inst_results(call)[0];
        let one = self.builder.ins().iconst(types::I64, 1);
        self.builder.ins().store(flags, one, block, 0);
        self.builder.ins().store(flags, len, block, 8);
        let bytes = self.builder.ins().iadd_imm_s(block, STRING_HEADER as i64);
        let end = self.builder.ins().iadd(bytes, len);
        let zero = self.builder.ins().iconst(types::I8, 0);
        self.builder.ins().store(flags, zero, end, 0);
        bytes
    }

    pub(super) fn copy_bytes(&mut self, destination: Value, source: Value, len: Value) {
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..3 {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I64));
        let memcpy = self.import_func("memcpy", sig, false);
        self.builder.ins().call(memcpy, &[destination, source, len]);
    }
}
