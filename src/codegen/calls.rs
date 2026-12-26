use super::*;

impl Emitter<'_, '_> {
    pub(super) fn virtual_call(
        &mut self,
        cases: &[(i64, String)],
        default: &str,
        args: &[TExpr],
        ret: Ty,
    ) -> GResult<Option<Value>> {
        let param_types: Vec<Ty> = args.iter().map(TExpr::ty).collect();
        let sig = signature(self.call_conv, &param_types, ret);
        let result_slot = if ret.is_struct() {
            Some(self.alloc_struct(ret)?)
        } else {
            None
        };
        let mut values: Vec<Value> = result_slot.into_iter().collect();
        for arg in args {
            values.push(self.value(arg)?);
        }
        let receiver = *values
            .get(usize::from(result_slot.is_some()))
            .ok_or_else(|| CodegenError::from("a virtual call has no receiver"))?;
        let tag = self
            .builder
            .ins()
            .load(types::I64, MemFlagsData::trusted(), receiver, 0);
        let merge = self.builder.create_block();
        let result_type = return_type(ret);
        if let Some(clif) = result_type {
            self.builder.append_block_param(merge, clif);
        }
        let targets = cases
            .iter()
            .map(|(id, callee)| (Some(*id), callee.as_str()))
            .chain(std::iter::once((None, default)));
        for (id, callee) in targets {
            let func_ref = self.import_func(&symbol(callee), sig.clone(), true);
            let next = match id {
                Some(id) => {
                    let hit = self.builder.create_block();
                    let next = self.builder.create_block();
                    let expected = self.builder.ins().iconst(types::I64, id);
                    let matches = self.builder.ins().icmp(IntCC::Equal, tag, expected);
                    self.builder.ins().brif(matches, hit, &[], next, &[]);
                    self.builder.switch_to_block(hit);
                    Some(next)
                }
                None => None,
            };
            let call = self.builder.ins().call(func_ref, &values);
            let result = result_type
                .and_then(|_| self.builder.inst_results(call).first().copied())
                .map(BlockArg::Value);
            self.builder.ins().jump(merge, result.as_slice());
            if let Some(next) = next {
                self.builder.switch_to_block(next);
            }
        }
        self.builder.switch_to_block(merge);
        Ok(result_slot.or_else(|| self.builder.block_params(merge).first().copied()))
    }

    pub(super) fn descriptor_address(&mut self, descriptor: &Descriptor) -> Value {
        for link in descriptor.chain() {
            if self.literals.iter().any(|l| l.name() == link.name()) {
                continue;
            }
            let slots = DESC_METHODS + link.methods().len();
            let mut relocs = vec![(0, SymbolRef::Func(symbol(link.drop())))];
            if let Some(parent) = link.parent() {
                let offset = u32::try_from(DESC_PARENT * 8).unwrap_or(0);
                relocs.push((offset, SymbolRef::Data(parent.name().to_string())));
            }
            for (index, method) in link.methods().iter().enumerate() {
                let offset = u32::try_from((DESC_METHODS + index) * 8).unwrap_or(0);
                relocs.push((offset, SymbolRef::Func(symbol(method))));
            }
            for (index, show) in link.shows().iter().enumerate() {
                let offset = u32::try_from((DESC_SHOW + index) * 8).unwrap_or(0);
                relocs.push((offset, SymbolRef::Func(symbol(show))));
            }
            let text = self.string_literal(link.type_name());
            relocs.push((
                u32::try_from(DESC_NAME * 8).unwrap_or(0),
                SymbolRef::Data(text),
            ));
            if !link.witnesses().is_empty() {
                let table = format!("{}$witness", link.name());
                let table_relocs = link
                    .witnesses()
                    .iter()
                    .enumerate()
                    .filter(|(_, symbol_name)| !symbol_name.is_empty())
                    .map(|(index, symbol_name)| {
                        (
                            u32::try_from(index * 8).unwrap_or(0),
                            SymbolRef::Func(symbol(symbol_name)),
                        )
                    })
                    .collect();
                self.literals.push(
                    Literal::new(table.clone(), vec![0; link.witnesses().len() * 8])
                        .with_relocs(table_relocs),
                );
                relocs.push((
                    u32::try_from(DESC_WITNESS * 8).unwrap_or(0),
                    SymbolRef::Data(table),
                ));
            }
            self.literals.push(
                Literal::new(link.name().to_string(), vec![0; slots * 8]).with_relocs(relocs),
            );
        }
        self.data_address(descriptor.name())
    }

    pub(super) fn table_call(
        &mut self,
        slot: usize,
        args: &[TExpr],
        ret: Ty,
    ) -> GResult<Option<Value>> {
        let param_types: Vec<Ty> = args.iter().map(TExpr::ty).collect();
        let sig = signature(self.call_conv, &param_types, ret);
        let result_slot = if ret.is_struct() {
            Some(self.alloc_struct(ret)?)
        } else {
            None
        };
        let mut values: Vec<Value> = result_slot.into_iter().collect();
        for arg in args {
            values.push(self.value(arg)?);
        }
        let receiver = *values
            .get(usize::from(result_slot.is_some()))
            .ok_or_else(|| CodegenError::from("a virtual call has no receiver"))?;
        let flags = MemFlagsData::trusted();
        let descriptor =
            self.builder
                .ins()
                .load(types::I64, flags, receiver, field_offset(DESC_SLOT));
        let entry = if slot >= SHOW_CALL {
            self.builder.ins().load(
                types::I64,
                flags,
                descriptor,
                field_offset(DESC_SHOW + slot - SHOW_CALL),
            )
        } else if slot >= WITNESS_CALL {
            let table =
                self.builder
                    .ins()
                    .load(types::I64, flags, descriptor, field_offset(DESC_WITNESS));
            self.builder
                .ins()
                .load(types::I64, flags, table, field_offset(slot - WITNESS_CALL))
        } else {
            self.builder.ins().load(
                types::I64,
                flags,
                descriptor,
                field_offset(DESC_METHODS + slot),
            )
        };
        let signature = self.builder.import_signature(sig);
        let call = self.builder.ins().call_indirect(signature, entry, &values);
        Ok(result_slot.or_else(|| self.builder.inst_results(call).first().copied()))
    }

    pub(super) fn witness_test(&mut self, object: Value, index: usize) -> Value {
        let flags = MemFlagsData::trusted();
        let probe = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I8);
        let descriptor =
            self.builder
                .ins()
                .load(types::I64, flags, object, field_offset(DESC_SLOT));
        let table =
            self.builder
                .ins()
                .load(types::I64, flags, descriptor, field_offset(DESC_WITNESS));
        let no = self.builder.ins().iconst(types::I8, 0);
        self.builder
            .ins()
            .brif(table, probe, &[], done, &[BlockArg::Value(no)]);
        self.builder.switch_to_block(probe);
        let entry = self
            .builder
            .ins()
            .load(types::I64, flags, table, field_offset(index));
        let present = self.builder.ins().icmp_imm_s(IntCC::NotEqual, entry, 0);
        self.builder.ins().jump(done, &[BlockArg::Value(present)]);
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn instance_of(&mut self, object: Value, target: Value) -> Value {
        let flags = MemFlagsData::trusted();
        let walk = self.builder.create_block();
        self.builder.append_block_param(walk, types::I64);
        let compare = self.builder.create_block();
        let step = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.append_block_param(done, types::I8);
        let first = self
            .builder
            .ins()
            .load(types::I64, flags, object, field_offset(DESC_SLOT));
        self.builder.ins().jump(walk, &[BlockArg::Value(first)]);
        self.builder.switch_to_block(walk);
        let current = self.builder.block_params(walk)[0];
        let no = self.builder.ins().iconst(types::I8, 0);
        self.builder
            .ins()
            .brif(current, compare, &[], done, &[BlockArg::Value(no)]);
        self.builder.switch_to_block(compare);
        let same = self.builder.ins().icmp(IntCC::Equal, current, target);
        let yes = self.builder.ins().iconst(types::I8, 1);
        self.builder
            .ins()
            .brif(same, done, &[BlockArg::Value(yes)], step, &[]);
        self.builder.switch_to_block(step);
        let parent = self
            .builder
            .ins()
            .load(types::I64, flags, current, field_offset(DESC_PARENT));
        self.builder.ins().jump(walk, &[BlockArg::Value(parent)]);
        self.builder.switch_to_block(done);
        self.builder.block_params(done)[0]
    }

    pub(super) fn call(&mut self, callee: &str, args: &[TExpr], ret: Ty) -> GResult<Option<Value>> {
        let param_types: Vec<Ty> = args.iter().map(TExpr::ty).collect();
        let sig = signature(self.call_conv, &param_types, ret);
        let func_ref = self.import_func(&symbol(callee), sig, true);
        let result_slot = if ret.is_struct() {
            Some(self.alloc_struct(ret)?)
        } else {
            None
        };
        let mut values: Vec<Value> = result_slot.into_iter().collect();
        for arg in args {
            values.push(self.value(arg)?);
        }
        let call = self.builder.ins().call(func_ref, &values);
        Ok(result_slot.or_else(|| self.builder.inst_results(call).first().copied()))
    }
}
