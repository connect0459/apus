use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn name_of(&self, ty: Ty) -> String {
        self.sigs.display(ty, &self.scope)
    }

    pub(super) fn expect(&self, line: u32, expected: Ty, found: Ty) -> CResult<()> {
        if expected == found || self.sigs.is_subclass(found, expected) {
            Ok(())
        } else {
            Err(CheckError::at(
                line,
                format!(
                    "expected {}, but found {}",
                    self.name_of(expected),
                    self.name_of(found)
                ),
            ))
        }
    }

    pub(super) fn convertible(&self, expected: Ty, found: Ty) -> bool {
        expected == found
            || self.sigs.is_subclass(found, expected)
            || self
                .class_bound(found)
                .is_some_and(|class| self.sigs.is_subclass(class, expected))
            || self.boxable(expected, found)
            || self
                .sigs
                .unwrapped(expected)
                .is_some_and(|inner| self.convertible(inner, found))
    }

    pub(super) fn temp(&mut self, ty: Ty) -> LocalId {
        let local = LocalId::new(self.locals.len());
        self.locals.push(ty);
        local
    }

    pub(super) fn declare(
        &mut self,
        line: u32,
        name: &str,
        ty: Ty,
        mutable: bool,
    ) -> CResult<LocalId> {
        let local = LocalId::new(self.locals.len());
        let Some(scope) = self.scopes.last_mut() else {
            return Err(CheckError::at(line, "internal error: no open scope"));
        };
        if scope.contains_key(name) {
            return Err(CheckError::at(
                line,
                format!("'{name}' is already declared in this scope"),
            ));
        }
        scope.insert(name.to_string(), Binding { local, ty, mutable });
        self.locals.push(ty);
        Ok(local)
    }

    pub(super) fn lookup(&self, name: &str, line: u32) -> CResult<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .ok_or_else(|| CheckError::at(line, format!("cannot find '{name}' in scope")))
    }

    pub(super) fn lookup_unshadowed(&self, name: &str, line: u32) -> CResult<Binding> {
        let binding = self.lookup(name, line)?;
        let is_global = self.scopes[1..]
            .iter()
            .all(|scope| !scope.contains_key(name));
        if is_global && self.implicit_member(line, name).is_some() {
            return Err(CheckError::at(
                line,
                format!("cannot find '{name}' in scope"),
            ));
        }
        Ok(binding)
    }

    pub(super) fn declare_global(&mut self, name: &str, ty: Ty, mutable: bool) -> CResult<LocalId> {
        let local = LocalId::new(self.locals.len());
        self.locals.push(ty);
        self.scopes[0].insert(name.to_string(), Binding { local, ty, mutable });
        self.globals.push((local, name.to_string()));
        Ok(local)
    }

    pub(super) fn top_level_block(&mut self, stmts: &[Stmt]) -> CResult<Vec<TStmt>> {
        self.scopes.push(HashMap::new());
        let mut checked = Vec::with_capacity(stmts.len());
        let mut result = Ok(());
        for stmt in stmts {
            result = match stmt.kind() {
                StmtKind::Let { .. } => self.global_declaration(stmt, &mut checked),
                _ => self.lower_stmt(stmt, &mut checked),
            };
            if result.is_err() {
                break;
            }
        }
        self.scopes.pop();
        result.map(|()| checked)
    }

    pub(super) fn global_declaration(&mut self, stmt: &Stmt, out: &mut Vec<TStmt>) -> CResult<()> {
        let line = stmt.line();
        let StmtKind::Let { name, mutable, .. } = stmt.kind() else {
            return Err(CheckError::at(line, "internal error: not a declaration"));
        };
        let mut lowered = Vec::new();
        self.lower_stmt(stmt, &mut lowered)?;
        let binding = self.lookup(name, line)?;
        if let Some(scope) = self.scopes.last_mut() {
            scope.remove(name);
        }
        let position = lowered
            .iter()
            .rposition(|s| matches!(s, TStmt::Let { local, .. } if *local == binding.local))
            .ok_or_else(|| CheckError::at(line, "internal error: a declaration has no value"))?;
        if !self.sigs.register_global(name, binding.ty, *mutable) {
            return Err(CheckError::at(
                line,
                format!("'{name}' is already declared in this scope"),
            ));
        }
        let cell = self.sigs.cell_of(binding.ty);
        self.declare_global(name, binding.ty, *mutable)?;
        let after = lowered.split_off(position + 1);
        let Some(TStmt::Let { init, .. }) = lowered.pop() else {
            return Err(CheckError::at(
                line,
                "internal error: a declaration has no value",
            ));
        };
        out.extend(lowered);
        out.push(TStmt::AssignPath {
            base: TExpr::GlobalCell {
                name: name.clone(),
                ty: cell,
            },
            index: crate::tir::HEADER_SLOTS,
            value: init,
        });
        out.extend(after);
        Ok(())
    }

    pub(super) fn block(&mut self, stmts: &[Stmt]) -> CResult<Vec<TStmt>> {
        self.scopes.push(HashMap::new());
        self.defers.push(Vec::new());
        let frame = self.defers.len() - 1;
        let visible = self.templates.len();
        let mut checked = Vec::with_capacity(stmts.len());
        let mut result = self.hoist_local_functions(stmts, &mut checked);
        if result.is_ok() {
            for stmt in stmts {
                result = self.lower_stmt(stmt, &mut checked);
                if result.is_err() {
                    break;
                }
            }
        }
        if result.is_ok()
            && !self.defers[frame].is_empty()
            && !matches!(
                checked.last(),
                Some(TStmt::Return(_) | TStmt::Break(_) | TStmt::Continue(_) | TStmt::Fatal(_))
            )
        {
            result = self.run_defers(frame, &mut checked);
        }
        self.defers.truncate(frame);
        self.scopes.pop();
        self.templates.truncate(visible);
        result.map(|()| checked)
    }

    pub(super) fn hoist_local_functions(
        &mut self,
        stmts: &[Stmt],
        checked: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let mut funcs: Vec<(usize, &FuncDecl)> = Vec::new();
        for (index, stmt) in stmts.iter().enumerate() {
            let StmtKind::LocalFunc(func) = stmt.kind() else {
                continue;
            };
            if func.generics().is_empty() {
                funcs.push((index, &**func));
            } else {
                self.templates
                    .push((func.name().to_string(), Rc::new((**func).clone())));
            }
        }
        let mut hoisted: Vec<(usize, &FuncDecl)> = Vec::new();
        for (index, func) in &funcs {
            let needed = funcs
                .iter()
                .filter(|(earlier, _)| earlier < index)
                .any(|(_, other)| {
                    crate::free::names_in(other.body())
                        .iter()
                        .any(|n| n == func.name())
                });
            if needed {
                hoisted.push((*index, *func));
            }
        }
        for (index, func) in &hoisted {
            let line = stmts[*index].line();
            let (parameters, labels, ret) = self.local_signature(line, func)?;
            let ty = self
                .sigs
                .func_ty(parameters.iter().map(|(_, ty)| *ty).collect(), ret);
            let local = self.declare(line, func.name(), ty, false)?;
            self.labels.insert(local, labels);
            checked.push(TStmt::Let {
                local,
                init: TExpr::Zero(ty),
            });
            self.hoisted.push(local);
        }
        for (index, func) in &hoisted {
            let mut unsafe_names = vec![func.name().to_string()];
            loop {
                let before = unsafe_names.len();
                for (earlier, other) in &funcs {
                    if earlier < index
                        && !unsafe_names.iter().any(|n| n == other.name())
                        && crate::free::names_in(other.body())
                            .iter()
                            .any(|n| unsafe_names.contains(n))
                    {
                        unsafe_names.push(other.name().to_string());
                    }
                }
                if unsafe_names.len() == before {
                    break;
                }
            }
            for stmt in &stmts[..*index] {
                if matches!(stmt.kind(), StmtKind::LocalFunc(_)) {
                    continue;
                }
                let used = crate::free::names_in(std::slice::from_ref(stmt));
                if let Some(name) = used.iter().find(|n| unsafe_names.contains(n)) {
                    return Err(CheckError::at(
                        stmt.line(),
                        format!(
                            "'{name}' is used before the local function '{}' that it needs is declared",
                            func.name()
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn in_target<R>(
        &mut self,
        kind: TargetKind,
        check: impl FnOnce(&mut Self) -> CResult<R>,
    ) -> CResult<R> {
        let label = self.pending_label.take();
        self.targets.push(Target {
            label,
            kind,
            frames: self.defers.len(),
        });
        let result = check(self);
        self.targets.pop();
        result
    }

    pub(super) fn jump_depth(
        &self,
        line: u32,
        keyword: &str,
        label: Option<&str>,
    ) -> CResult<usize> {
        let is_continue = keyword == "continue";
        let mut candidates = self.targets.iter().rev().enumerate();
        match label {
            Some(label) => {
                let found = candidates.find(|(_, t)| t.label.as_deref() == Some(label));
                match found {
                    Some((_, t)) if is_continue && t.kind == TargetKind::Switch => {
                        Err(CheckError::at(
                            line,
                            format!("'continue' cannot target '{label}': it labels a switch"),
                        ))
                    }
                    Some((depth, _)) => Ok(depth),
                    None => Err(CheckError::at(
                        line,
                        format!("cannot find the label '{label}' for '{keyword}'"),
                    )),
                }
            }
            None => candidates
                .find(|(_, t)| {
                    t.kind != TargetKind::Do && (!is_continue || t.kind == TargetKind::Loop)
                })
                .map(|(depth, _)| depth)
                .ok_or_else(|| {
                    let place = if is_continue {
                        "a loop"
                    } else {
                        "a loop or a switch"
                    };
                    CheckError::at(line, format!("'{keyword}' is only allowed inside {place}"))
                }),
        }
    }

    pub(super) fn has_compound_operator(&mut self, target: &Expr, op: BinOp) -> bool {
        if !self.sigs.has_operator_functions() {
            return false;
        }
        let Ok(value) = self.value(target) else {
            return false;
        };
        let symbol = format!("{}=", op.symbol());
        self.sigs
            .inout_operator_function(&symbol, value.ty(), 2)
            .is_some()
    }

    pub(super) fn lower_stmt(&mut self, stmt: &Stmt, out: &mut Vec<TStmt>) -> CResult<()> {
        let outer = std::mem::take(&mut self.prelude);
        let mark = out.len();
        let result = self.lower_stmt_inner(stmt, out);
        let mine = std::mem::replace(&mut self.prelude, outer);
        result?;
        if !mine.is_empty() {
            if matches!(
                stmt.kind(),
                StmtKind::While { .. } | StmtKind::WhileConds { .. } | StmtKind::WhileLet { .. }
            ) {
                return Err(CheckError::at(
                    stmt.line(),
                    "'try' cannot appear in the condition of a loop",
                ));
            }
            out.splice(mark..mark, mine);
        }
        Ok(())
    }

    pub(super) fn has_defers(&self) -> bool {
        self.defers.iter().any(|frame| !frame.is_empty())
    }

    pub(super) fn run_defers(&mut self, from: usize, out: &mut Vec<TStmt>) -> CResult<()> {
        let saved = self.defers.split_off(from.min(self.defers.len()));
        let mut result = Ok(());
        'frames: for frame in saved.iter().rev() {
            for body in frame.iter().rev() {
                match self.block(body) {
                    Ok(lowered) => out.push(TStmt::Block(lowered)),
                    Err(error) => {
                        result = Err(error);
                        break 'frames;
                    }
                }
            }
        }
        self.defers.extend(saved);
        result
    }

    pub(super) fn return_after_defers(
        &mut self,
        line: u32,
        value: Option<TExpr>,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        if !self.has_defers() {
            out.push(TStmt::Return(value));
            return Ok(());
        }
        let value = match value {
            Some(expr) => {
                let name = self.fresh_name("$ret");
                let local = self.declare(line, &name, expr.ty(), false)?;
                let ty = expr.ty();
                out.push(TStmt::Let { local, init: expr });
                Some(TExpr::Local(local, ty))
            }
            None => None,
        };
        self.run_defers(0, out)?;
        out.push(TStmt::Return(value));
        Ok(())
    }
}
