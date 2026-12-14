use super::*;

impl<'a> FnCx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn for_table(
        &mut self,
        line: u32,
        table: TExpr,
        key: Ty,
        value: Ty,
        key_name: &str,
        value_name: Option<&str>,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let ty = table.ty();
        let held = self.temp(ty);
        let position = self.temp(Ty::Int);
        let index = self.temp(Ty::Int);
        self.scopes.push(HashMap::new());
        let result = self
            .declare(line, key_name, key, false)
            .and_then(|key_local| {
                let value_local = match value_name {
                    Some(name) => Some(self.declare(line, name, value, false)?),
                    None => None,
                };
                let entry = |op: DictOp, ty_of: Ty| {
                    table_op(
                        op,
                        key,
                        value,
                        vec![local(held, ty), local(index, Ty::Int)],
                        ty_of,
                    )
                };
                let mut inner = vec![TStmt::Let {
                    local: key_local,
                    init: entry(DictOp::Key, key),
                }];
                if let Some(value_local) = value_local {
                    inner.push(TStmt::Let {
                        local: value_local,
                        init: entry(DictOp::Value, value),
                    });
                }
                inner.extend(self.in_target(TargetKind::Loop, |cx| cx.block(body))?);
                Ok(TStmt::While {
                    cond: compare(
                        BinOp::Lt,
                        local(position, Ty::Int),
                        TExpr::Field {
                            base: Box::new(local(held, ty)),
                            index: DICT_USED,
                            ty: Ty::Int,
                        },
                    ),
                    body: vec![
                        TStmt::Let {
                            local: index,
                            init: local(position, Ty::Int),
                        },
                        step(position),
                        TStmt::If {
                            cond: entry(DictOp::Live, Ty::Bool),
                            then_body: inner,
                            else_body: Vec::new(),
                        },
                    ],
                })
            });
        self.scopes.pop();
        Ok(TStmt::If {
            cond: TExpr::Bool(true),
            then_body: vec![
                TStmt::Let {
                    local: held,
                    init: table,
                },
                TStmt::Let {
                    local: position,
                    init: TExpr::Int(0),
                },
                result?,
            ],
            else_body: Vec::new(),
        })
    }

    pub(super) fn collection_init(
        &mut self,
        line: u32,
        name: &str,
        explicit: Option<&[TypeRef]>,
        args: &[Arg],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let declared = match explicit {
            Some(list) if !list.is_empty() => Some(sigs.resolve_type(
                &TypeRef::new(name.to_string(), list.to_vec()),
                &self.scope,
                line,
            )?),
            _ => None,
        };
        let fits = |ty: Ty| match name {
            SET => sigs.is_set(ty),
            DICTIONARY => sigs.table_parts(ty).is_some() && !sigs.is_set(ty),
            _ => sigs.array_element(ty).is_some(),
        };
        let contextual = declared.or_else(|| expected.filter(|ty| fits(*ty)));
        if self.declares_init_for(name, args) {
            return self.init_call(line, name, args, contextual, explicit);
        }
        let unlabeled = |arg: &Arg| arg.label().is_none();
        match (name, args) {
            (DICTIONARY, []) => {
                let ty = contextual.ok_or_else(|| {
                    CheckError::at(
                        line,
                        "Dictionary needs its key and value types, such as '[String: Int]()'",
                    )
                })?;
                Ok(empty_table(sigs, ty))
            }
            (DICTIONARY, [pairs]) if pairs.label() == Some("uniqueKeysWithValues") => {
                let hint = contextual
                    .and_then(|ty| sigs.table_parts(ty))
                    .map(|(key, value)| sigs.tuple_of(vec![key, value], line))
                    .transpose()?
                    .map(|tuple| sigs.array_of(tuple, line))
                    .transpose()?;
                self.expected = hint;
                let source = self.value(pairs.value())?;
                let parts = sigs
                    .array_element(source.ty())
                    .and_then(|element| sigs.tuple_elements(element))
                    .filter(|parts| parts.len() == 2);
                let Some(parts) = parts else {
                    return Err(CheckError::at(
                        line,
                        format!(
                            "uniqueKeysWithValues needs an array of pairs, but found {}",
                            self.name_of(source.ty())
                        ),
                    ));
                };
                let ret = sigs.dictionary_of(parts[0], parts[1], line)?;
                Ok(TExpr::Call {
                    callee: FROM_PAIRS.to_string(),
                    type_args: vec![source.ty()],
                    args: vec![source],
                    ret,
                })
            }
            (DICTIONARY, [grouping, by])
                if grouping.label() == Some("grouping") && by.label() == Some("by") =>
            {
                self.expected = None;
                let source = self.value(grouping.value())?;
                let Some(element) = sigs.array_element(source.ty()) else {
                    return Err(CheckError::at(
                        line,
                        format!("cannot group {}", self.name_of(source.ty())),
                    ));
                };
                let function = self.callable(line, by, vec![element], None)?;
                let function_ty = function.ty();
                let Some((_, key)) = sigs.func_parts(function_ty) else {
                    return Err(CheckError::at(line, "internal error: not a function"));
                };
                let groups = sigs.array_of(element, line)?;
                let ret = sigs.dictionary_of(key, groups, line)?;
                Ok(TExpr::Call {
                    callee: EntryOp::Grouping.callee().to_string(),
                    type_args: vec![source.ty(), function_ty],
                    args: vec![source, function],
                    ret,
                })
            }
            (DICTIONARY, _) => Err(CheckError::at(
                line,
                "Dictionary takes no arguments, or 'grouping:' and 'by:'",
            )),
            (SET, []) => {
                let ty = contextual.ok_or_else(|| {
                    CheckError::at(line, "Set needs its element type, such as 'Set<Int>()'")
                })?;
                Ok(empty_table(sigs, ty))
            }
            (ARRAY, []) => {
                let ty = contextual.ok_or_else(|| {
                    CheckError::at(line, "Array needs its element type, such as '[Int]()'")
                })?;
                let element = self.array_target(line, ty)?;
                Ok(empty_array(sigs, ty, element))
            }
            (SET | ARRAY, [arg]) if unlabeled(arg) => {
                let hint = contextual.and_then(|ty| match name {
                    SET => sigs.table_parts(ty).map(|(element, _)| element),
                    _ => sigs.array_element(ty),
                });
                self.expected = match hint {
                    Some(element) => Some(sigs.array_of(element, line)?),
                    None => None,
                };
                let source = self.value(arg.value())?;
                self.collection_from(line, name, source, contextual)
            }
            (ARRAY, [value, count])
                if unlabeled(value)
                    || (value.label() == Some("repeating") && count.label() == Some("count")) =>
            {
                if value.label() != Some("repeating") || count.label() != Some("count") {
                    return Err(CheckError::at(
                        line,
                        "Array takes 'repeating:' and 'count:'",
                    ));
                }
                let hint = contextual.and_then(|ty| sigs.array_element(ty));
                self.expected = hint;
                let mut fill = self.value(value.value())?;
                let element = match hint {
                    Some(element) => {
                        fill = self.coerce(line, element, fill)?;
                        element
                    }
                    None => fill.ty(),
                };
                let ty = sigs.array_of(element, line)?;
                let total = self.int_value(count.value())?;
                Ok(TExpr::Call {
                    callee: REPEATING.to_string(),
                    type_args: vec![ty],
                    args: vec![fill, total],
                    ret: ty,
                })
            }
            (SET, _) => Err(CheckError::at(
                line,
                "Set takes one sequence of its elements",
            )),
            _ => Err(CheckError::at(
                line,
                "Array takes a set or an array, or 'repeating:' and 'count:'",
            )),
        }
    }

    pub(super) fn init_replaces_memberwise(&self, owner: &str, args: &[Arg]) -> bool {
        self.sigs.has_init(owner)
            && (self.sigs.has_init_in_body(owner)
                || self.sigs.enum_def(owner).is_some()
                || self.declares_init_for(owner, args))
    }

    pub(super) fn declares_init_for(&self, name: &str, args: &[Arg]) -> bool {
        self.sigs.initializers(name).iter().any(|init| {
            self.sigs.func(init).is_some_and(|sig| {
                let completed = complete_arguments(sig.params(), args);
                completed.len() == sig.params().len()
                    && sig
                        .params()
                        .iter()
                        .zip(completed.iter())
                        .all(|(param, arg)| param.label() == arg.label())
            })
        })
    }

    pub(super) fn collection_from(
        &mut self,
        line: u32,
        name: &str,
        source: TExpr,
        contextual: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let source = if self.is_lazy(source.ty()) {
            self.library_call(line, "_lazyToArray", name, vec![source], &[])?
        } else {
            source
        };
        let ty = source.ty();
        if name == SET {
            if sigs.is_set(ty) {
                return self.coerce(line, contextual.unwrap_or(ty), source);
            }
            let Some(element) = sigs.array_element(ty) else {
                return Err(CheckError::at(
                    line,
                    format!("Set cannot be built from {}", self.name_of(ty)),
                ));
            };
            let set = sigs.set_of(element, line)?;
            let built = TExpr::Call {
                callee: TO_SET.to_string(),
                type_args: vec![ty],
                args: vec![source],
                ret: set,
            };
            return self.coerce(line, contextual.unwrap_or(set), built);
        }
        if sigs.array_element(ty).is_some() {
            return self.coerce(line, contextual.unwrap_or(ty), source);
        }
        if let Some((element, _)) = sigs.table_parts(ty).filter(|_| sigs.is_set(ty)) {
            let array = sigs.array_of(element, line)?;
            let listing = TExpr::Call {
                callee: KEYS.to_string(),
                type_args: vec![ty],
                args: vec![source],
                ret: array,
            };
            return self.coerce(line, contextual.unwrap_or(array), listing);
        }
        Err(CheckError::at(
            line,
            format!("Array cannot be built from {}", self.name_of(ty)),
        ))
    }

    pub(super) fn set_operand(
        &mut self,
        line: u32,
        name: &str,
        label: Option<&str>,
        ty: Ty,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let usage = match label {
            Some(label) => format!("'{name}' takes one set with the label '{label}:'"),
            None => format!("'{name}' takes one unlabeled set"),
        };
        let [arg] = args else {
            return Err(CheckError::at(line, usage));
        };
        if arg.label() != label {
            return Err(CheckError::at(line, usage));
        }
        self.expected = Some(ty);
        let other = self.value(arg.value())?;
        self.coerce(line, ty, other)
    }

    pub(super) fn is_entry_closure(&self, name: &str, args: &[Arg]) -> bool {
        match (name, args) {
            ("mapValues" | "filter" | "forEach" | "allSatisfy", [_]) => true,
            ("contains", [arg]) => {
                arg.label() == Some("where") || matches!(arg.value().kind(), ExprKind::Closure(_))
            }
            _ => false,
        }
    }

    pub(super) fn dictionary_closure(
        &mut self,
        line: u32,
        receiver: TExpr,
        key: Ty,
        value: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let table = receiver.ty();
        let (op, params, expected_ret) = match name {
            "mapValues" => (EntryOp::MapValues, vec![value], None),
            "filter" => (EntryOp::Filter, vec![key, value], Some(Ty::Bool)),
            "forEach" => (EntryOp::ForEach, vec![key, value], Some(Ty::Void)),
            "allSatisfy" => (EntryOp::AllSatisfy, vec![key, value], Some(Ty::Bool)),
            _ => (EntryOp::ContainsWhere, vec![key, value], Some(Ty::Bool)),
        };
        if name != "contains" && args[0].label().is_some() {
            return Err(CheckError::at(line, format!("'{name}' takes a closure")));
        }
        let function = self.callable(line, &args[0], params, expected_ret)?;
        let function_ty = function.ty();
        let Some((_, result)) = sigs.func_parts(function_ty) else {
            return Err(CheckError::at(line, "internal error: not a function"));
        };
        let ret = match op {
            EntryOp::MapValues => {
                if result == Ty::Void {
                    return Err(CheckError::at(
                        line,
                        "mapValues needs a closure that returns a value",
                    ));
                }
                sigs.dictionary_of(key, result, line)?
            }
            EntryOp::Filter => table,
            EntryOp::ForEach => Ty::Void,
            _ => Ty::Bool,
        };
        Ok(TExpr::Call {
            callee: op.callee().to_string(),
            type_args: vec![table, function_ty],
            args: vec![receiver, function],
            ret,
        })
    }

    pub(super) fn set_closure_name(&self, name: &str, args: &[Arg]) -> bool {
        match (name, args) {
            ("map" | "filter" | "forEach" | "allSatisfy" | "compactMap" | "flatMap", [_])
            | ("reduce", [_, _]) => true,
            ("sorted" | "min" | "max", []) => true,
            ("sorted" | "min" | "max", [arg]) => {
                arg.label() == Some("by") || matches!(arg.value().kind(), ExprKind::Closure(_))
            }
            ("count", [arg]) => arg.label() == Some("where"),
            ("contains" | "first", [arg]) => {
                arg.label() == Some("where") || matches!(arg.value().kind(), ExprKind::Closure(_))
            }
            _ => false,
        }
    }

    pub(super) fn set_closure(
        &mut self,
        line: u32,
        receiver: TExpr,
        element: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        let set = receiver.ty();
        let array = sigs.array_of(element, line)?;
        let listing = TExpr::Call {
            callee: KEYS.to_string(),
            type_args: vec![set],
            args: vec![receiver],
            ret: array,
        };
        let Some(call) = self.array_closure_method(line, &listing, element, name, args)? else {
            return Err(CheckError::at(
                line,
                format!("{} has no method '{name}'", self.name_of(set)),
            ));
        };
        if name == "filter" {
            return Ok(TExpr::Call {
                callee: TO_SET.to_string(),
                type_args: vec![array],
                args: vec![call],
                ret: set,
            });
        }
        Ok(call)
    }

    pub(super) fn table_method(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        names: (Ty, Ty),
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let (key, value) = names;
        let ty = receiver.ty();
        let set = self.sigs.is_set(ty);
        match (set, name) {
            (false, "mapValues" | "filter" | "forEach" | "allSatisfy")
            | (false, "contains" | "first")
                if self.is_entry_closure(name, args) =>
            {
                self.dictionary_closure(line, receiver, key, value, name, args)
            }
            (true, _) if self.set_closure_name(name, args) => {
                self.set_closure(line, receiver, key, name, args)
            }
            (true, "union" | "intersection" | "subtracting" | "symmetricDifference") => {
                let op = match name {
                    "union" => SetOp::Union,
                    "intersection" => SetOp::Intersection,
                    "subtracting" => SetOp::Subtracting,
                    _ => SetOp::Symmetric,
                };
                let other = self.set_operand(line, name, None, ty, args)?;
                Ok(TExpr::Call {
                    callee: op.callee().to_string(),
                    type_args: vec![ty],
                    args: vec![receiver, other],
                    ret: ty,
                })
            }
            (
                true,
                "isSubset" | "isSuperset" | "isStrictSubset" | "isStrictSuperset" | "isDisjoint",
            ) => {
                let label = if name == "isDisjoint" { "with" } else { "of" };
                let other = self.set_operand(line, name, Some(label), ty, args)?;
                let (op, arguments) = match name {
                    "isSubset" => (SetOp::Subset, vec![receiver, other]),
                    "isSuperset" => (SetOp::Subset, vec![other, receiver]),
                    "isStrictSubset" => (SetOp::StrictSubset, vec![receiver, other]),
                    "isStrictSuperset" => (SetOp::StrictSubset, vec![other, receiver]),
                    _ => (SetOp::Disjoint, vec![receiver, other]),
                };
                Ok(TExpr::Call {
                    callee: op.callee().to_string(),
                    type_args: vec![ty],
                    args: arguments,
                    ret: Ty::Bool,
                })
            }
            (true, "contains") => {
                let [arg] = args else {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                }
                self.expected = Some(key);
                let wanted = self.value(arg.value())?;
                let wanted = self.coerce(line, key, wanted)?;
                Ok(compare(
                    BinOp::Ge,
                    table_op(DictOp::Find, key, value, vec![receiver, wanted], Ty::Int),
                    TExpr::Int(0),
                ))
            }
            (false, "removeValue") => {
                let usage = "removeValue takes the label 'forKey:'";
                let [arg] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if arg.label() != Some("forKey") {
                    return Err(CheckError::at(line, usage));
                }
                let found = self.lookup_entry(line, receiver, key, value, arg.value(), None)?;
                let nil = Expr::new(line, ExprKind::Nil);
                let after = self.update_stmts(
                    line,
                    base,
                    &Update::Entry {
                        key: arg.value(),
                        default: None,
                        op: None,
                        value: &nil,
                    },
                )?;
                Ok(TExpr::Then {
                    value: Box::new(found),
                    after,
                })
            }
            (false, "updateValue") => {
                let usage = "updateValue takes a value and the label 'forKey:'";
                let [new, at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if new.label().is_some() || at.label() != Some("forKey") {
                    return Err(CheckError::at(line, usage));
                }
                let found = self.lookup_entry(line, receiver, key, value, at.value(), None)?;
                let after = self.update_stmts(
                    line,
                    base,
                    &Update::Entry {
                        key: at.value(),
                        default: None,
                        op: None,
                        value: new.value(),
                    },
                )?;
                Ok(TExpr::Then {
                    value: Box::new(found),
                    after,
                })
            }
            (
                _,
                "insert"
                | "remove"
                | "removeAll"
                | "formUnion"
                | "formIntersection"
                | "subtract"
                | "formSymmetricDifference",
            ) => Err(CheckError::at(
                line,
                format!("'{name}' changes the collection: write it as a statement of its own"),
            )),
            _ => Err(CheckError::at(
                line,
                format!("{} has no method '{name}'", self.name_of(ty)),
            )),
        }
    }
}
