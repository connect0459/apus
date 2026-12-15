use super::*;

impl Emitter<'_, '_> {
    pub(super) fn counted_slots(&self, ty: Ty) -> GResult<Vec<(usize, Ty, bool)>> {
        let layout = match ty {
            Ty::Struct(id) | Ty::Class(id) => self.structs.get(id.index()),
            _ => None,
        };
        Ok(self
            .struct_fields(ty)?
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(f, Ty::Class(_) | Ty::Str | Ty::Func(_)))
            .map(|(index, f)| {
                let unowned = layout.is_some_and(|l| l.is_unowned_slot(index));
                (index, *f, unowned)
            })
            .collect())
    }

    pub(super) fn guarded(
        &mut self,
        pointer: Value,
        body: impl FnOnce(&mut Self) -> GResult<()>,
    ) -> GResult<()> {
        let live = self.builder.create_block();
        let done = self.builder.create_block();
        self.builder.ins().brif(pointer, live, &[], done, &[]);
        self.builder.switch_to_block(live);
        body(self)?;
        self.builder.ins().jump(done, &[]);
        self.builder.switch_to_block(done);
        Ok(())
    }

    pub(super) fn free_pointer(&mut self, value: Value) {
        let mut sig = Signature::new(self.call_conv);
        sig.params.push(AbiParam::new(types::I64));
        let free = self.import_func("free", sig, false);
        self.builder.ins().call(free, &[value]);
    }

    pub(super) fn unowned_target(&mut self, value: Value, ty: Ty) -> Value {
        if ty.is_struct() {
            let flags = MemFlagsData::trusted();
            self.builder
                .ins()
                .load(types::I64, flags, value, field_offset(1))
        } else {
            value
        }
    }

    pub(super) fn retain_unowned(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let offset = field_offset(UNOWNED_SLOT);
            let count = this.builder.ins().load(types::I64, flags, value, offset);
            let next = this.builder.ins().iadd_imm_s(count, 1);
            this.builder.ins().store(flags, next, value, offset);
            Ok(())
        })
    }

    pub(super) fn release_unowned(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let offset = field_offset(UNOWNED_SLOT);
            let count = this.builder.ins().load(types::I64, flags, value, offset);
            let next = this.builder.ins().iadd_imm_s(count, -1);
            this.builder.ins().store(flags, next, value, offset);
            let none_left = this.builder.ins().icmp_imm_s(IntCC::Equal, next, 0);
            let check = this.builder.create_block();
            let release = this.builder.create_block();
            let done = this.builder.create_block();
            this.builder.ins().brif(none_left, check, &[], done, &[]);
            this.builder.switch_to_block(check);
            let strong = this
                .builder
                .ins()
                .load(types::I64, flags, value, field_offset(RC_SLOT));
            let dead = this.builder.ins().icmp_imm_s(IntCC::Equal, strong, 0);
            this.builder.ins().brif(dead, release, &[], done, &[]);
            this.builder.switch_to_block(release);
            this.free_pointer(value);
            this.builder.ins().jump(done, &[]);
            this.builder.switch_to_block(done);
            Ok(())
        })
    }

    pub(super) fn load_unowned(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let offset = field_offset(RC_SLOT);
            let count = this.builder.ins().load(types::I64, flags, value, offset);
            this.builder.ins().trapz(count, UNOWNED_DEAD);
            let next = this.builder.ins().iadd_imm_s(count, 1);
            this.builder.ins().store(flags, next, value, offset);
            Ok(())
        })
    }

    pub(super) fn retain(&mut self, value: Value, ty: Ty) -> GResult<()> {
        match ty {
            Ty::Class(_) | Ty::Func(_) => self.retain_reference(value),
            Ty::Str => self.retain_string(value),
            Ty::Struct(_) => {
                for (field, slot_ty, unowned) in self.load_counted_slots(value, ty)? {
                    if unowned {
                        self.retain_unowned(field)?;
                    } else {
                        self.retain(field, slot_ty)?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub(super) fn release(&mut self, value: Value, ty: Ty) -> GResult<()> {
        match ty {
            Ty::Class(_) | Ty::Func(_) => self.release_reference(value),
            Ty::Str => self.release_string(value),
            Ty::Struct(_) => {
                if self.counted_slots(ty)?.is_empty() {
                    return Ok(());
                }
                self.guarded(value, |this| {
                    for (field, slot_ty, unowned) in this.load_counted_slots(value, ty)? {
                        if unowned {
                            this.release_unowned(field)?;
                        } else {
                            this.release(field, slot_ty)?;
                        }
                    }
                    Ok(())
                })
            }
            _ => Ok(()),
        }
    }

    pub(super) fn load_counted_slots(
        &mut self,
        value: Value,
        ty: Ty,
    ) -> GResult<Vec<(Value, Ty, bool)>> {
        let flags = MemFlagsData::trusted();
        Ok(self
            .counted_slots(ty)?
            .into_iter()
            .map(|(slot, slot_ty, unowned)| {
                let loaded = self
                    .builder
                    .ins()
                    .load(types::I64, flags, value, field_offset(slot));
                (loaded, slot_ty, unowned)
            })
            .collect())
    }

    pub(super) fn retain_string(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let count = this.builder.ins().load(types::I64, flags, value, STRING_RC);
            let immortal = this
                .builder
                .ins()
                .icmp_imm_s(IntCC::SignedLessThan, count, 0);
            let bump = this.builder.create_block();
            let merge = this.builder.create_block();
            this.builder.ins().brif(immortal, merge, &[], bump, &[]);
            this.builder.switch_to_block(bump);
            let next = this.builder.ins().iadd_imm_s(count, 1);
            this.builder.ins().store(flags, next, value, STRING_RC);
            this.builder.ins().jump(merge, &[]);
            this.builder.switch_to_block(merge);
            Ok(())
        })
    }

    pub(super) fn release_string(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let count = this.builder.ins().load(types::I64, flags, value, STRING_RC);
            let immortal = this
                .builder
                .ins()
                .icmp_imm_s(IntCC::SignedLessThan, count, 0);
            let counted = this.builder.create_block();
            let merge = this.builder.create_block();
            this.builder.ins().brif(immortal, merge, &[], counted, &[]);
            this.builder.switch_to_block(counted);
            let last = this.builder.ins().icmp_imm_s(IntCC::Equal, count, 1);
            let destroy = this.builder.create_block();
            let decrement = this.builder.create_block();
            this.builder.ins().brif(last, destroy, &[], decrement, &[]);
            this.builder.switch_to_block(destroy);
            let block = this.builder.ins().iadd_imm_s(value, i64::from(STRING_RC));
            this.free_pointer(block);
            this.builder.ins().jump(merge, &[]);
            this.builder.switch_to_block(decrement);
            let next = this.builder.ins().iadd_imm_s(count, -1);
            this.builder.ins().store(flags, next, value, STRING_RC);
            this.builder.ins().jump(merge, &[]);
            this.builder.switch_to_block(merge);
            Ok(())
        })
    }

    pub(super) fn retain_reference(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let offset = field_offset(RC_SLOT);
            let count = this.builder.ins().load(types::I64, flags, value, offset);
            let next = this.builder.ins().iadd_imm_s(count, 1);
            this.builder.ins().store(flags, next, value, offset);
            Ok(())
        })
    }

    pub(super) fn release_reference(&mut self, value: Value) -> GResult<()> {
        let flags = MemFlagsData::trusted();
        self.guarded(value, |this| {
            let offset = field_offset(RC_SLOT);
            let count = this.builder.ins().load(types::I64, flags, value, offset);
            let last = this.builder.ins().icmp_imm_s(IntCC::Equal, count, 1);
            let destroy = this.builder.create_block();
            let decrement = this.builder.create_block();
            let merge = this.builder.create_block();
            this.builder.ins().brif(last, destroy, &[], decrement, &[]);
            this.builder.switch_to_block(destroy);
            let descriptor =
                this.builder
                    .ins()
                    .load(types::I64, flags, value, field_offset(DESC_SLOT));
            let drop_fn = this.builder.ins().load(types::I64, flags, descriptor, 0);
            let mut sig = Signature::new(this.call_conv);
            sig.params.push(AbiParam::new(types::I64));
            let sig = this.builder.import_signature(sig);
            this.builder.ins().call_indirect(sig, drop_fn, &[value]);
            this.builder.ins().jump(merge, &[]);
            this.builder.switch_to_block(decrement);
            let next = this.builder.ins().iadd_imm_s(count, -1);
            this.builder.ins().store(flags, next, value, offset);
            this.builder.ins().jump(merge, &[]);
            this.builder.switch_to_block(merge);
            Ok(())
        })
    }
}
