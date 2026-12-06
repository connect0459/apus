use super::*;

impl<'a> FnCx<'a> {
    pub(super) fn array_method(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        elem: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        if let Some(call) = self.array_closure_method(line, &receiver, elem, name, args)? {
            return Ok(call);
        }
        if let Some(call) = self.array_library_method(line, &receiver, name, args)? {
            return Ok(call);
        }
        if name == "enumerated" {
            if !args.is_empty() {
                return Err(CheckError::at(line, "enumerated takes no arguments"));
            }
            let tuple = self.sigs.tuple_of_labeled(
                vec![Ty::Int, elem],
                &[Some("offset".to_string()), Some("element".to_string())],
                line,
            )?;
            let ret = self.sigs.array_of(tuple, line)?;
            return Ok(TExpr::Call {
                callee: ENUMERATED.to_string(),
                type_args: vec![receiver.ty()],
                args: vec![receiver],
                ret,
            });
        }
        match name {
            "contains" => {
                let [arg] = args else {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                };
                if arg.label().is_some() {
                    return Err(CheckError::at(line, "contains takes one unlabeled value"));
                }
                self.expected = Some(elem);
                let value = self.value(arg.value())?;
                let value = self.coerce(line, elem, value)?;
                let ty = receiver.ty();
                self.equality_of(line, elem, TExpr::Zero(elem), TExpr::Zero(elem))?;
                Ok(TExpr::Call {
                    callee: CONTAINS.to_string(),
                    type_args: vec![ty],
                    args: vec![receiver, value],
                    ret: Ty::Bool,
                })
            }
            "joined" => self.array_joined(line, receiver, args),
            "removeLast" | "popLast" | "remove" => {
                self.array_taking(line, base, receiver, elem, name, args)
            }
            "append" | "insert" | "removeAll" => Err(CheckError::at(
                line,
                format!("'{name}' changes the array: write it as a statement of its own"),
            )),
            _ => Err(CheckError::at(
                line,
                format!("{} has no method '{name}'", self.name_of(receiver.ty())),
            )),
        }
    }

    pub(super) fn callable(
        &mut self,
        line: u32,
        arg: &Arg,
        params: Vec<Ty>,
        ret: Option<Ty>,
    ) -> CResult<TExpr> {
        let sigs = self.sigs;
        if let ExprKind::Closure(closure) = arg.value().kind() {
            return self.closure_value(line, closure, Some(params), ret);
        }
        self.expected = ret.map(|r| sigs.func_ty(params.clone(), r));
        let value = self.value(arg.value())?;
        let Some((got_params, got_ret)) = sigs.func_parts(value.ty()) else {
            return Err(CheckError::at(
                line,
                format!(
                    "expected a function, but found {}",
                    self.name_of(value.ty())
                ),
            ));
        };
        if got_params != params || ret.is_some_and(|r| r != got_ret) {
            let shown = sigs.func_ty(params, ret.unwrap_or(got_ret));
            return Err(CheckError::at(
                line,
                format!(
                    "expected {}, but found {}",
                    self.name_of(shown),
                    self.name_of(value.ty())
                ),
            ));
        }
        Ok(value)
    }

    pub(super) fn array_closure_method(
        &mut self,
        line: u32,
        receiver: &TExpr,
        elem: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<Option<TExpr>> {
        let sigs = self.sigs;
        let array = receiver.ty();
        let closure_arg = |arg: &Arg, label: &str| {
            arg.label() == Some(label)
                || (arg.label().is_none() && matches!(arg.value().kind(), ExprKind::Closure(_)))
        };
        let operation = match (name, args) {
            ("map", [_]) => Some(HofOp::Map),
            ("filter", [_]) => Some(HofOp::Filter),
            ("forEach", [_]) => Some(HofOp::ForEach),
            ("allSatisfy", [_]) => Some(HofOp::AllSatisfy),
            ("reduce", [_, _]) => Some(HofOp::Reduce),
            ("contains", [arg]) if closure_arg(arg, "where") => Some(HofOp::ContainsWhere),
            ("first", [arg]) if closure_arg(arg, "where") => Some(HofOp::FirstWhere),
            ("firstIndex", [arg]) if closure_arg(arg, "where") => Some(HofOp::FirstIndexWhere),
            ("sorted", [arg]) if closure_arg(arg, "by") => Some(HofOp::SortedBy),
            ("sorted", []) => Some(HofOp::Sorted),
            ("compactMap", [_]) => Some(HofOp::CompactMap),
            ("flatMap", [_]) => Some(HofOp::FlatMap),
            ("count", [arg]) if closure_arg(arg, "where") => Some(HofOp::CountWhere),
            ("min", [arg]) if closure_arg(arg, "by") => Some(HofOp::MinBy),
            ("max", [arg]) if closure_arg(arg, "by") => Some(HofOp::MaxBy),
            ("min", []) => Some(HofOp::Min),
            ("max", []) => Some(HofOp::Max),
            _ => None,
        };
        let Some(op) = operation else {
            return Ok(None);
        };
        let usage = format!("'{name}' takes a closure");
        let unlabeled_only = matches!(
            op,
            HofOp::Map
                | HofOp::Filter
                | HofOp::ForEach
                | HofOp::AllSatisfy
                | HofOp::CompactMap
                | HofOp::FlatMap
        );
        if unlabeled_only && args.iter().any(|a| a.label().is_some()) {
            return Err(CheckError::at(line, usage));
        }
        let (extra, closure_at) = match op {
            HofOp::Reduce if args[0].label() == Some("into") => {
                let initial = self.value(args[0].value())?;
                (Some(initial), 1)
            }
            HofOp::Reduce => {
                if args[0].label().is_some() || args[1].label().is_some() {
                    return Err(CheckError::at(
                        line,
                        "reduce takes an initial value and a closure",
                    ));
                }
                let initial = self.value(args[0].value())?;
                (Some(initial), 1)
            }
            _ => (None, 0),
        };
        let (callable_args, ret): (Vec<Ty>, Option<Ty>) = match op {
            HofOp::Map => (vec![elem], None),
            HofOp::Filter
            | HofOp::ContainsWhere
            | HofOp::FirstWhere
            | HofOp::FirstIndexWhere
            | HofOp::AllSatisfy => (vec![elem], Some(Ty::Bool)),
            HofOp::ForEach => (vec![elem], Some(Ty::Void)),
            HofOp::CompactMap | HofOp::FlatMap => (vec![elem], None),
            HofOp::CountWhere => (vec![elem], Some(Ty::Bool)),
            HofOp::SortedBy | HofOp::MinBy | HofOp::MaxBy => (vec![elem, elem], Some(Ty::Bool)),
            HofOp::Reduce => {
                let initial = extra.as_ref().map_or(Ty::Void, TExpr::ty);
                (vec![initial, elem], Some(initial))
            }
            HofOp::Sorted | HofOp::Min | HofOp::Max => (Vec::new(), None),
        };
        if matches!(op, HofOp::Sorted | HofOp::Min | HofOp::Max) {
            if !matches!(elem, Ty::Int | Ty::Char | Ty::Str) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "{name}() needs elements that can be ordered, but {} cannot: use {name}(by:)",
                        self.name_of(elem)
                    ),
                ));
            }
            let ret = if op == HofOp::Sorted {
                array
            } else {
                sigs.optional_of(elem)?
            };
            return Ok(Some(TExpr::Call {
                callee: op.callee().to_string(),
                type_args: vec![array],
                args: vec![receiver.clone()],
                ret,
            }));
        }
        let function = if op == HofOp::Reduce && args[0].label() == Some("into") {
            let ExprKind::Closure(closure) = args[1].value().kind() else {
                return Err(CheckError::at(
                    line,
                    "reduce(into:) takes a closure that changes its first parameter",
                ));
            };
            let initial = extra.as_ref().map_or(Ty::Void, TExpr::ty);
            self.closure_into(line, closure, initial, elem)?
        } else {
            self.callable(line, &args[closure_at], callable_args, ret)?
        };
        let function_ty = function.ty();
        let Some((_, result)) = sigs.func_parts(function_ty) else {
            return Err(CheckError::at(line, "internal error: not a function"));
        };
        let ret = match op {
            HofOp::Map => {
                if result == Ty::Void {
                    return Err(CheckError::at(
                        line,
                        "map needs a closure that returns a value",
                    ));
                }
                sigs.array_of(result, line)?
            }
            HofOp::Filter | HofOp::SortedBy => array,
            HofOp::Reduce => result,
            HofOp::ForEach => Ty::Void,
            HofOp::ContainsWhere | HofOp::AllSatisfy => Ty::Bool,
            HofOp::FirstWhere | HofOp::MinBy | HofOp::MaxBy => sigs.optional_of(elem)?,
            HofOp::FirstIndexWhere => sigs.optional_of(Ty::Int)?,
            HofOp::Sorted | HofOp::Min | HofOp::Max => array,
            HofOp::CompactMap => {
                let Some(inner) = sigs.unwrapped(result) else {
                    return Err(CheckError::at(
                        line,
                        "compactMap needs a closure that returns an optional",
                    ));
                };
                sigs.array_of(inner, line)?
            }
            HofOp::FlatMap => {
                if sigs.array_element(result).is_none() {
                    return Err(CheckError::at(
                        line,
                        "flatMap needs a closure that returns an array",
                    ));
                }
                result
            }
            HofOp::CountWhere => Ty::Int,
        };
        let mut arguments = vec![receiver.clone()];
        arguments.extend(extra);
        arguments.push(function);
        Ok(Some(TExpr::Call {
            callee: op.callee().to_string(),
            type_args: vec![array, function_ty],
            args: arguments,
            ret,
        }))
    }

    pub(super) fn array_taking(
        &mut self,
        line: u32,
        base: &Expr,
        receiver: TExpr,
        elem: Ty,
        name: &str,
        args: &[Arg],
    ) -> CResult<TExpr> {
        let ty = receiver.ty();
        let get = |array: TExpr, position: TExpr| TExpr::ArrayOp {
            op: ArrayOp::Get,
            elem,
            args: vec![array, position],
            ty: elem,
        };
        match name {
            "remove" => {
                let usage = "remove takes 'at:' with a position";
                let [at] = args else {
                    return Err(CheckError::at(line, usage));
                };
                if at.label() != Some("at") {
                    return Err(CheckError::at(line, usage));
                }
                let position = self.int_value(at.value())?;
                let held = self.temp(Ty::Int);
                let value = get(
                    receiver,
                    TExpr::Bind {
                        local: held,
                        init: Box::new(position),
                    },
                );
                let after = self.update_stmts(line, base, &Update::Remove(args))?;
                Ok(TExpr::Then {
                    value: Box::new(value),
                    after,
                })
            }
            _ => {
                if !args.is_empty() {
                    return Err(CheckError::at(line, format!("{name} takes no arguments")));
                }
                let held = self.temp(ty);
                let last = TExpr::Binary {
                    op: BinOp::Sub,
                    lhs: Box::new(array_count(held, ty)),
                    rhs: Box::new(TExpr::Int(1)),
                };
                let bound = TExpr::Bind {
                    local: held,
                    init: Box::new(receiver),
                };
                let removal = self.update_stmts(line, base, &Update::RemoveLast(args))?;
                if name == "removeLast" {
                    return Ok(TExpr::Then {
                        value: Box::new(get(bound, last)),
                        after: removal,
                    });
                }
                let optional = self.sigs.optional_of(elem)?;
                let empty = TExpr::Binary {
                    op: BinOp::Eq,
                    lhs: Box::new(TExpr::Field {
                        base: Box::new(bound),
                        index: ARRAY_COUNT,
                        ty: Ty::Int,
                    }),
                    rhs: Box::new(TExpr::Int(0)),
                };
                let value = TExpr::Select {
                    cond: Box::new(empty),
                    then: Box::new(self.none_of(optional)),
                    otherwise: Box::new(TExpr::StructInit {
                        ty: optional,
                        args: vec![
                            TExpr::Int(SOME_CASE as i64),
                            get(TExpr::Local(held, ty), last),
                        ],
                    }),
                    ty: optional,
                };
                let present = TExpr::Binary {
                    op: BinOp::Ne,
                    lhs: Box::new(TExpr::Field {
                        base: Box::new(self.value(base)?),
                        index: ARRAY_COUNT,
                        ty: Ty::Int,
                    }),
                    rhs: Box::new(TExpr::Int(0)),
                };
                Ok(TExpr::Then {
                    value: Box::new(value),
                    after: vec![TStmt::If {
                        cond: present,
                        then_body: removal,
                        else_body: Vec::new(),
                    }],
                })
            }
        }
    }

    pub(super) fn array_end(&mut self, array: TExpr, elem: Ty, first: bool) -> CResult<TExpr> {
        let optional = self.sigs.optional_of(elem)?;
        let ty = array.ty();
        let held = self.temp(ty);
        let position = if first {
            TExpr::Int(0)
        } else {
            TExpr::Binary {
                op: BinOp::Sub,
                lhs: Box::new(array_count(held, ty)),
                rhs: Box::new(TExpr::Int(1)),
            }
        };
        Ok(TExpr::Select {
            cond: Box::new(TExpr::Binary {
                op: BinOp::Eq,
                lhs: Box::new(TExpr::Field {
                    base: Box::new(TExpr::Bind {
                        local: held,
                        init: Box::new(array),
                    }),
                    index: ARRAY_COUNT,
                    ty: Ty::Int,
                }),
                rhs: Box::new(TExpr::Int(0)),
            }),
            then: Box::new(self.none_of(optional)),
            otherwise: Box::new(TExpr::StructInit {
                ty: optional,
                args: vec![
                    TExpr::Int(SOME_CASE as i64),
                    TExpr::ArrayOp {
                        op: ArrayOp::Get,
                        elem,
                        args: vec![TExpr::Local(held, ty), position],
                        ty: elem,
                    },
                ],
            }),
            ty: optional,
        })
    }
}
