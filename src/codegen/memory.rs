use super::*;

impl Emitter<'_, '_> {
    pub(super) fn import_func(&mut self, name: &str, sig: Signature, colocated: bool) -> FuncRef {
        if let Some(existing) = self.symbols.funcs.get(name) {
            return *existing;
        }
        let index = u32::try_from(self.symbols.table.len()).unwrap_or(u32::MAX);
        self.symbols.table.push(SymbolRef::Func(name.to_string()));
        let signature = self.builder.func.import_signature(sig);
        let user = self
            .builder
            .func
            .declare_imported_user_function(UserExternalName {
                namespace: NAMESPACE_FUNC,
                index,
            });
        let func_ref = self.builder.func.import_function(ExtFuncData {
            name: ExternalName::user(user),
            signature,
            colocated,
            patchable: false,
        });
        self.symbols.funcs.insert(name.to_string(), func_ref);
        func_ref
    }

    pub(super) fn import_data(&mut self, name: &str) -> GlobalValue {
        if let Some(existing) = self.symbols.data.get(name) {
            return *existing;
        }
        let index = u32::try_from(self.symbols.table.len()).unwrap_or(u32::MAX);
        self.symbols.table.push(SymbolRef::Data(name.to_string()));
        let user = self
            .builder
            .func
            .declare_imported_user_function(UserExternalName {
                namespace: NAMESPACE_DATA,
                index,
            });
        let global = self
            .builder
            .func
            .create_global_value(GlobalValueData::Symbol {
                name: ExternalName::user(user),
                offset: Imm64::new(0),
                colocated: true,
                tls: false,
            });
        self.symbols.data.insert(name.to_string(), global);
        global
    }

    pub(super) fn data_address(&mut self, name: &str) -> Value {
        let global = self.import_data(name);
        self.builder.ins().symbol_value(types::I64, global)
    }

    pub(super) fn string_address(&mut self, text: &str) -> Value {
        let name = self.string_literal(text);
        let base = self.data_address(&name);
        self.builder.ins().iadd_imm_s(base, STRING_HEADER as i64)
    }

    pub(super) fn string_literal(&mut self, text: &str) -> String {
        let mut bytes = Vec::with_capacity(STRING_HEADER + text.len() + 1);
        bytes.extend_from_slice(&IMMORTAL.to_le_bytes());
        bytes.extend_from_slice(&i64::try_from(text.len()).unwrap_or(i64::MAX).to_le_bytes());
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
        let mut hasher = Fnv1a::new();
        hasher.write(&bytes);
        let name = format!("apus_str_{:016x}", hasher.finish());
        if !self.literals.iter().any(|l| l.name() == name) {
            self.literals.push(Literal::new(name.clone(), bytes));
        }
        name
    }

    pub(super) fn struct_fields(&self, ty: Ty) -> GResult<&[Ty]> {
        match ty {
            Ty::Struct(id) | Ty::Class(id) => self
                .structs
                .get(id.index())
                .map(TStruct::fields)
                .ok_or_else(|| CodegenError::from("unknown struct")),
            other => Err(CodegenError::from(format!("{other:?} is not a struct"))),
        }
    }

    pub(super) fn slot_start(&self, ty: Ty, index: usize) -> usize {
        match ty {
            Ty::Struct(id) | Ty::Class(id) => self
                .structs
                .get(id.index())
                .and_then(|s| s.starts().get(index).copied())
                .unwrap_or(index),
            _ => index,
        }
    }

    pub(super) fn store_field(
        &mut self,
        dest: Value,
        owner: Ty,
        index: usize,
        value: Value,
        value_ty: Ty,
    ) -> GResult<()> {
        let offset = field_offset(self.slot_start(owner, index));
        if value_ty.is_struct() {
            let target = self.builder.ins().iadd_imm_s(dest, i64::from(offset));
            return self.copy_struct(target, value, value_ty);
        }
        self.builder
            .ins()
            .store(MemFlagsData::trusted(), value, dest, offset);
        Ok(())
    }

    pub(super) fn alloc_struct(&mut self, ty: Ty) -> GResult<Value> {
        let count = u32::try_from(self.struct_fields(ty)?.len())?;
        let size = count.max(1) * FIELD_SIZE;
        let slot = self.builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            size,
            3,
        ));
        Ok(self.builder.ins().stack_addr(types::I64, slot, 0))
    }

    pub(super) fn alloc_object(&mut self, ty: Ty) -> GResult<Value> {
        let count = u32::try_from(self.struct_fields(ty)?.len())?;
        let size = i64::from(count.max(1) * FIELD_SIZE);
        let size = self.builder.ins().iconst(types::I64, size);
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

    pub(super) fn copy_struct(&mut self, dest: Value, src: Value, ty: Ty) -> GResult<()> {
        let fields = self.struct_fields(ty)?.to_vec();
        let flags = MemFlagsData::trusted();
        for (index, field) in fields.iter().enumerate() {
            let clif = slot_type(*field)
                .ok_or_else(|| CodegenError::from("a field has no representable type"))?;
            let offset = field_offset(index);
            let value = self.builder.ins().load(clif, flags, src, offset);
            self.builder.ins().store(flags, value, dest, offset);
        }
        Ok(())
    }
}
