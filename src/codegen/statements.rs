use super::*;

impl Emitter<'_, '_> {
    pub(super) fn stmts(&mut self, stmts: &[TStmt]) -> GResult<bool> {
        for stmt in stmts {
            if self.stmt(stmt)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn stmt(&mut self, stmt: &TStmt) -> GResult<bool> {
        match stmt {
            TStmt::ForPack { .. } => Err(CodegenError::from("a parameter pack was not expanded"))?,
            TStmt::Let { local, init } => {
                let value = self.value(init)?;
                let ty = self.local_types[local.index()];
                let stored = if ty.is_struct() {
                    let dest = self.alloc_struct(ty)?;
                    self.copy_struct(dest, value, ty)?;
                    dest
                } else {
                    value
                };
                self.builder.def_var(self.vars[local.index()], stored);
                Ok(false)
            }
            TStmt::Assign { local, value } => {
                let value = self.value(value)?;
                let ty = self.local_types[local.index()];
                let var = self.vars[local.index()];
                if ty.is_struct() {
                    let dest = self.builder.use_var(var);
                    self.copy_struct(dest, value, ty)?;
                } else {
                    self.builder.def_var(var, value);
                }
                Ok(false)
            }
            TStmt::AssignField {
                local,
                index,
                value,
            } => {
                let value_ty = value.ty();
                let value = self.value(value)?;
                let base = self.builder.use_var(self.vars[local.index()]);
                let owner = self.local_types[local.index()];
                self.store_field(base, owner, *index, value, value_ty)?;
                Ok(false)
            }
            TStmt::AssignPath { base, index, value } => {
                let value_ty = value.ty();
                let value = self.value(value)?;
                let owner = base.ty();
                let address = self.value(base)?;
                self.store_field(address, owner, *index, value, value_ty)?;
                Ok(false)
            }
            TStmt::Return(value) => {
                self.return_stmt(value.as_ref())?;
                Ok(true)
            }
            TStmt::If {
                cond,
                then_body,
                else_body,
            } => self.if_stmt(cond, then_body, else_body),
            TStmt::Break(depth) => {
                let target = self.jump_target(*depth)?;
                target.exit_used = true;
                let exit = target.exit;
                self.builder.ins().jump(exit, &[]);
                Ok(true)
            }
            TStmt::Continue(depth) => {
                let target = self.jump_target(*depth)?;
                target.next_used = true;
                let next = target
                    .next
                    .ok_or_else(|| CodegenError::from("continue outside a loop".to_string()))?;
                self.builder.ins().jump(next, &[]);
                Ok(true)
            }
            TStmt::Block(body) => self.block_stmt(body),
            TStmt::While { cond, body } => self.while_stmt(cond, body),
            TStmt::ForRange {
                local,
                lo,
                hi,
                inclusive,
                body,
            } => self.for_stmt(self.vars[local.index()], lo, hi, *inclusive, body),
            TStmt::Print(expr) => {
                self.print(expr)?;
                Ok(false)
            }
            TStmt::PrintPart(expr) => {
                let value = self.value(expr)?;
                self.print_text(value);
                Ok(false)
            }
            TStmt::Fatal(text) => {
                self.fatal(text);
                Ok(true)
            }
            TStmt::FatalText(expr) => {
                let text = self.value(expr)?;
                self.fatal_text(text);
                Ok(true)
            }
            TStmt::Eval(expr) => {
                self.expr(expr)?;
                Ok(false)
            }
            TStmt::Release(expr) => {
                let value = self.value(expr)?;
                self.release(value, expr.ty())?;
                Ok(false)
            }
            TStmt::Clear(local) => {
                let zero = self.builder.ins().iconst(types::I64, 0);
                self.builder.def_var(self.vars[local.index()], zero);
                Ok(false)
            }
            TStmt::Free(expr) => {
                let value = self.value(expr)?;
                self.free_pointer(value);
                Ok(false)
            }
            TStmt::DropTable { table, key, value } => {
                let table = self.value(table)?;
                self.drop_table(table, *key, *value)?;
                Ok(false)
            }
            TStmt::DropArray { array, elem } => {
                let array = self.value(array)?;
                self.drop_array(array, *elem)?;
                Ok(false)
            }
            TStmt::ReleaseUnowned(expr) => {
                let value = self.value(expr)?;
                let target = self.unowned_target(value, expr.ty());
                self.release_unowned(target)?;
                Ok(false)
            }
            TStmt::SetGlobal { name, value } => {
                let value = self.value(value)?;
                let address = self.data_address(&global_symbol(name));
                self.builder
                    .ins()
                    .store(MemFlagsData::trusted(), value, address, 0);
                Ok(false)
            }
        }
    }

    pub(super) fn return_stmt(&mut self, value: Option<&TExpr>) -> GResult<()> {
        match (value, self.sret) {
            (Some(expr), Some(sret)) => {
                let src = self.value(expr)?;
                self.copy_struct(sret, src, self.ret)?;
                self.builder.ins().return_(&[]);
            }
            (Some(expr), None) if self.ret == Ty::Void => {
                self.expr(expr)?;
                self.builder.ins().return_(&[]);
            }
            (Some(expr), None) => {
                let value = self.value(expr)?;
                self.builder.ins().return_(&[value]);
            }
            (None, _) => {
                self.builder.ins().return_(&[]);
            }
        }
        Ok(())
    }

    pub(super) fn if_stmt(
        &mut self,
        cond: &TExpr,
        then_body: &[TStmt],
        else_body: &[TStmt],
    ) -> GResult<bool> {
        let cond = self.value(cond)?;
        let then_block = self.builder.create_block();
        let else_block = self.builder.create_block();
        let merge = self.builder.create_block();
        self.builder
            .ins()
            .brif(cond, then_block, &[], else_block, &[]);
        let then_done = self.branch(then_block, then_body, merge)?;
        let else_done = self.branch(else_block, else_body, merge)?;
        self.builder.switch_to_block(merge);
        if then_done && else_done {
            self.builder.ins().trap(UNREACHABLE);
        }
        Ok(then_done && else_done)
    }

    pub(super) fn branch(&mut self, block: Block, body: &[TStmt], next: Block) -> GResult<bool> {
        self.builder.switch_to_block(block);
        let terminated = self.stmts(body)?;
        if !terminated {
            self.builder.ins().jump(next, &[]);
        }
        Ok(terminated)
    }

    pub(super) fn jump_target(&mut self, depth: usize) -> GResult<&mut JumpBlocks> {
        let index = self
            .jumps
            .len()
            .checked_sub(depth + 1)
            .ok_or_else(|| CodegenError::from("jump outside a loop or a switch".to_string()))?;
        Ok(&mut self.jumps[index])
    }

    pub(super) fn open_jump_scope(&mut self, exit: Block, next: Option<Block>) {
        self.jumps.push(JumpBlocks {
            exit,
            next,
            exit_used: false,
            next_used: false,
        });
    }

    pub(super) fn close_jump_scope(&mut self) -> GResult<JumpBlocks> {
        self.jumps
            .pop()
            .ok_or_else(|| CodegenError::from("unbalanced jump scope".to_string()))
    }

    pub(super) fn block_stmt(&mut self, body: &[TStmt]) -> GResult<bool> {
        let exit = self.builder.create_block();
        self.open_jump_scope(exit, None);
        let terminated = self.stmts(body)?;
        let scope = self.close_jump_scope()?;
        if !terminated {
            self.builder.ins().jump(exit, &[]);
        }
        self.builder.switch_to_block(exit);
        if terminated && !scope.exit_used {
            self.builder.ins().trap(UNREACHABLE);
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn while_stmt(&mut self, cond: &TExpr, body: &[TStmt]) -> GResult<bool> {
        let header = self.builder.create_block();
        let body_block = self.builder.create_block();
        let exit = self.builder.create_block();
        self.builder.ins().jump(header, &[]);
        self.builder.switch_to_block(header);
        let cond = self.value(cond)?;
        self.builder.ins().brif(cond, body_block, &[], exit, &[]);
        self.open_jump_scope(exit, Some(header));
        self.branch(body_block, body, header)?;
        self.close_jump_scope()?;
        self.builder.switch_to_block(exit);
        Ok(false)
    }

    pub(super) fn for_stmt(
        &mut self,
        var: Variable,
        lo: &TExpr,
        hi: &TExpr,
        inclusive: bool,
        body: &[TStmt],
    ) -> GResult<bool> {
        let lo = self.value(lo)?;
        let hi = self.value(hi)?;
        self.builder.def_var(var, lo);
        let header = self.builder.create_block();
        let body_block = self.builder.create_block();
        let exit = self.builder.create_block();
        self.builder.ins().jump(header, &[]);
        self.builder.switch_to_block(header);
        let current = self.builder.use_var(var);
        let cc = if inclusive {
            IntCC::SignedLessThanOrEqual
        } else {
            IntCC::SignedLessThan
        };
        let more = self.builder.ins().icmp(cc, current, hi);
        self.builder.ins().brif(more, body_block, &[], exit, &[]);
        let latch = self.builder.create_block();
        self.builder.switch_to_block(body_block);
        self.open_jump_scope(exit, Some(latch));
        let terminated = self.stmts(body)?;
        let scope = self.close_jump_scope()?;
        if !terminated {
            self.builder.ins().jump(latch, &[]);
        }
        if !terminated || scope.next_used {
            self.builder.switch_to_block(latch);
            let current = self.builder.use_var(var);
            if inclusive {
                let advance = self.builder.create_block();
                let at_end = self.builder.ins().icmp(IntCC::Equal, current, hi);
                self.builder.ins().brif(at_end, exit, &[], advance, &[]);
                self.builder.switch_to_block(advance);
            }
            let current = self.builder.use_var(var);
            let next = self.builder.ins().iadd_imm_s(current, 1);
            self.builder.def_var(var, next);
            self.builder.ins().jump(header, &[]);
        }
        self.builder.switch_to_block(exit);
        Ok(false)
    }
}
