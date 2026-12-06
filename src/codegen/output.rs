use super::*;

impl Emitter<'_, '_> {
    pub(super) fn print(&mut self, expr: &TExpr) -> GResult<()> {
        let value = self.value(expr)?;
        match expr.ty() {
            Ty::Int => self.print_int(value),
            Ty::Bool => self.print_bool(value),
            Ty::Str => self.puts(value),
            other => return Err(CodegenError::from(format!("cannot print a {other:?}"))),
        }
        Ok(())
    }

    pub(super) fn print_int(&mut self, value: Value) {
        let format = self.data_address(RUNTIME_FORMAT_INT);
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..(2 + VARIADIC_PADDING) {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let printf = self.import_func("printf", sig, false);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let mut args = vec![format];
        args.extend(std::iter::repeat_n(zero, VARIADIC_PADDING));
        args.push(value);
        self.builder.ins().call(printf, &args);
    }

    pub(super) fn print_text(&mut self, value: Value) {
        let format = self.data_address(RUNTIME_FORMAT_TEXT);
        let mut sig = Signature::new(self.call_conv);
        for _ in 0..(2 + VARIADIC_PADDING) {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I32));
        let printf = self.import_func("printf", sig, false);
        let zero = self.builder.ins().iconst(types::I64, 0);
        let mut args = vec![format];
        args.extend(std::iter::repeat_n(zero, VARIADIC_PADDING));
        args.push(value);
        self.builder.ins().call(printf, &args);
    }

    pub(super) fn print_bool(&mut self, value: Value) {
        let yes = self.data_address(RUNTIME_TRUE);
        let no = self.data_address(RUNTIME_FALSE);
        let text = self.builder.ins().select(value, yes, no);
        self.puts(text);
    }

    pub(super) fn fatal(&mut self, text: &str) {
        let mut flush = Signature::new(self.call_conv);
        flush.params.push(AbiParam::new(types::I64));
        flush.returns.push(AbiParam::new(types::I32));
        let flush = self.import_func("fflush", flush, false);
        let everything = self.builder.ins().iconst(types::I64, 0);
        self.builder.ins().call(flush, &[everything]);
        let mut write = Signature::new(self.call_conv);
        write.params.push(AbiParam::new(types::I32));
        write.params.push(AbiParam::new(types::I64));
        write.params.push(AbiParam::new(types::I64));
        write.returns.push(AbiParam::new(types::I64));
        let write = self.import_func("write", write, false);
        let standard_error = self.builder.ins().iconst(types::I32, 2);
        let address = self.string_address(text);
        let length = self
            .builder
            .ins()
            .iconst(types::I64, i64::try_from(text.len()).unwrap_or(0));
        self.builder
            .ins()
            .call(write, &[standard_error, address, length]);
        self.builder.ins().trap(UNREACHABLE);
    }

    pub(super) fn write_stderr(&mut self, address: Value, length: Value) {
        let mut write = Signature::new(self.call_conv);
        write.params.push(AbiParam::new(types::I32));
        write.params.push(AbiParam::new(types::I64));
        write.params.push(AbiParam::new(types::I64));
        write.returns.push(AbiParam::new(types::I64));
        let write = self.import_func("write", write, false);
        let standard_error = self.builder.ins().iconst(types::I32, 2);
        self.builder
            .ins()
            .call(write, &[standard_error, address, length]);
    }

    pub(super) fn fatal_text(&mut self, text: Value) {
        let mut flush = Signature::new(self.call_conv);
        flush.params.push(AbiParam::new(types::I64));
        flush.returns.push(AbiParam::new(types::I32));
        let flush = self.import_func("fflush", flush, false);
        let everything = self.builder.ins().iconst(types::I64, 0);
        self.builder.ins().call(flush, &[everything]);
        let prefix = "Assertion failed: ";
        let address = self.string_address(prefix);
        let length = self
            .builder
            .ins()
            .iconst(types::I64, i64::try_from(prefix.len()).unwrap_or(0));
        self.write_stderr(address, length);
        let mut measure = Signature::new(self.call_conv);
        measure.params.push(AbiParam::new(types::I64));
        measure.returns.push(AbiParam::new(types::I64));
        let measure = self.import_func("strlen", measure, false);
        let call = self.builder.ins().call(measure, &[text]);
        let size = self.builder.inst_results(call)[0];
        self.write_stderr(text, size);
        let newline = self.string_address("\n");
        let one = self.builder.ins().iconst(types::I64, 1);
        self.write_stderr(newline, one);
        self.builder.ins().trap(UNREACHABLE);
    }

    pub(super) fn puts(&mut self, text: Value) {
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I32));
        let puts = self.import_func("puts", sig, false);
        self.builder.ins().call(puts, &[text]);
    }
}
