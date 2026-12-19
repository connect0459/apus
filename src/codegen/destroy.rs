use super::*;

pub(super) const DESTROY: &str = "$destroy";
const DEPTH: &str = "$destroy_depth";
const PENDING: &str = "$destroy_pending";
const DEPTH_LIMIT: i64 = 4096;
const NODE_BYTES: i64 = 16;

impl Backend {
    pub(super) fn destroy_entry(&self) -> GResult<FuncEntry> {
        let mut ctx = Context::new();
        let mut builder_ctx = FunctionBuilderContext::new();
        let call_conv = self.isa.default_call_conv();
        let mut sig = Signature::new(call_conv);
        sig.params.push(AbiParam::new(types::I64));
        ctx.func.signature = sig;
        let target = self.isa.frontend_config();
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        let object = builder.block_params(entry)[0];
        let mut emitter = Emitter {
            call_conv,
            structs: &[],
            builder,
            vars: Vec::new(),
            local_types: Vec::new(),
            ret: Ty::Void,
            sret: None,
            symbols: Symbols::default(),
            literals: Vec::new(),
            jumps: Vec::new(),
        };
        emitter.destroy_body(object);
        emitter.builder.seal_all_blocks();
        let Emitter {
            builder,
            symbols,
            literals,
            ..
        } = emitter;
        builder.finalize(target);
        self.finish_entry(&mut ctx, symbol(DESTROY), symbols.table, literals)
    }
}

impl Emitter<'_, '_> {
    pub(super) fn call_destroy(&mut self, object: Value) {
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        let destroy = self.import_func(&symbol(DESTROY), sig, true);
        self.builder.ins().call(destroy, &[object]);
    }

    fn call_drop(&mut self, object: Value) {
        let flags = MemFlagsData::trusted();
        let descriptor =
            self.builder
                .ins()
                .load(types::I64, flags, object, field_offset(DESC_SLOT));
        let drop_fn = self.builder.ins().load(types::I64, flags, descriptor, 0);
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        let sig = self.builder.import_signature(sig);
        self.builder.ins().call_indirect(sig, drop_fn, &[object]);
    }

    fn destroy_body(&mut self, object: Value) {
        let flags = MemFlagsData::trusted();
        let depth_at = self.data_address(&global_symbol(DEPTH));
        let pending_at = self.data_address(&global_symbol(PENDING));
        let depth = self.builder.ins().load(types::I64, flags, depth_at, 0);
        let deep =
            self.builder
                .ins()
                .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, depth, DEPTH_LIMIT);
        let defer = self.builder.create_block();
        let run = self.builder.create_block();
        let drain = self.builder.create_block();
        let finished = self.builder.create_block();
        self.builder.ins().brif(deep, defer, &[], run, &[]);

        self.builder.switch_to_block(defer);
        let size = self.builder.ins().iconst(types::I64, NODE_BYTES);
        let node = self.malloc_bytes(size);
        let head = self.builder.ins().load(types::I64, flags, pending_at, 0);
        self.builder.ins().store(flags, object, node, 0);
        self.builder.ins().store(flags, head, node, 8);
        self.builder.ins().store(flags, node, pending_at, 0);
        self.builder.ins().jump(finished, &[]);

        self.builder.switch_to_block(run);
        let deeper = self.builder.ins().iadd_imm_s(depth, 1);
        self.builder.ins().store(flags, deeper, depth_at, 0);
        self.call_drop(object);
        self.builder.ins().store(flags, depth, depth_at, 0);
        self.builder.ins().brif(depth, finished, &[], drain, &[]);

        self.builder.switch_to_block(drain);
        let head = self.builder.ins().load(types::I64, flags, pending_at, 0);
        let pop = self.builder.create_block();
        self.builder.ins().brif(head, pop, &[], finished, &[]);
        self.builder.switch_to_block(pop);
        let next = self.builder.ins().load(types::I64, flags, head, 8);
        let queued = self.builder.ins().load(types::I64, flags, head, 0);
        self.builder.ins().store(flags, next, pending_at, 0);
        self.free_pointer(head);
        let one = self.builder.ins().iconst(types::I64, 1);
        self.builder.ins().store(flags, one, depth_at, 0);
        self.call_drop(queued);
        let zero = self.zero();
        self.builder.ins().store(flags, zero, depth_at, 0);
        self.builder.ins().jump(drain, &[]);

        self.builder.switch_to_block(finished);
        self.builder.ins().return_(&[]);
    }

    fn malloc_bytes(&mut self, size: Value) -> Value {
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::I64));
        let malloc = self.import_func("malloc", sig, false);
        let call = self.builder.ins().call(malloc, &[size]);
        self.builder.inst_results(call)[0]
    }
}
