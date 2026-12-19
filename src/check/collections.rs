use super::*;

pub(super) fn chain_names<'e>(link: &'e Expr, names: &mut Vec<&'e str>) -> bool {
    match link.kind() {
        ExprKind::ChainValue => true,
        ExprKind::Member { base, name } => {
            if !chain_names(base, names) {
                return false;
            }
            names.push(name);
            true
        }
        _ => false,
    }
}

pub(super) fn collection_mutator(name: &str) -> bool {
    matches!(
        name,
        "append"
            | "insert"
            | "remove"
            | "removeLast"
            | "removeAll"
            | "sort"
            | "formUnion"
            | "formIntersection"
            | "subtract"
            | "formSymmetricDifference"
    )
}

pub(super) fn collection_statement_update<'e>(
    name: &'e str,
    args: &'e [Arg],
    set: bool,
) -> Option<Update<'e>> {
    Some(match name {
        "append" => Update::Append(args),
        "insert" if set => Update::SetInsert(args),
        "insert" => Update::Insert(args),
        "remove" if set => Update::SetRemove(args),
        "remove" => Update::Remove(args),
        "removeAll" => Update::RemoveAll(args),
        "sort" => Update::Sort(args),
        "formUnion" => Update::Algebra(SetOp::Union, name, args),
        "formIntersection" => Update::Algebra(SetOp::Intersection, name, args),
        "subtract" => Update::Algebra(SetOp::Subtracting, name, args),
        "formSymmetricDifference" => Update::Algebra(SetOp::Symmetric, name, args),
        "removeLast" => Update::RemoveLast(args),
        _ => return None,
    })
}

impl<'a> FnCx<'a> {
    pub(super) fn tuple_literal(
        &mut self,
        line: u32,
        items: &[Expr],
        labels: &[Option<String>],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let hint = expected
            .and_then(|ty| self.sigs.tuple_elements(ty))
            .filter(|elements| elements.len() == items.len());
        let mut final_labels = labels.to_vec();
        if hint.is_some()
            && let Some(wanted) = expected.and_then(|ty| self.sigs.tuple_labels(ty))
        {
            for (written, declared) in labels.iter().zip(&wanted) {
                if let (Some(a), Some(b)) = (written, declared)
                    && a != b
                {
                    return Err(CheckError::at(
                        line,
                        format!("the tuple label '{a}' does not match the expected label '{b}'"),
                    ));
                }
            }
            final_labels = wanted;
        }
        let mut values = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            self.expected = hint.as_ref().map(|h| h[index]);
            let mut value = self.value(item)?;
            if let Some(h) = &hint {
                value = self.coerce(item.line(), h[index], value)?;
            }
            values.push(value);
        }
        let element_types = match &hint {
            Some(wanted) => wanted.clone(),
            None => values.iter().map(TExpr::ty).collect(),
        };
        let ty = self
            .sigs
            .tuple_of_labeled(element_types, &final_labels, line)?;
        Ok(TExpr::StructInit { ty, args: values })
    }

    pub(super) fn assign_tuple(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let ExprKind::Tuple(targets, _) = target.kind() else {
            return Ok(());
        };
        if op.is_some() {
            return Err(CheckError::at(
                line,
                "a tuple can only be assigned with '=', not with a compound operator",
            ));
        }
        let held = self.value(value)?;
        let Some(elements) = self.sigs.tuple_elements(held.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} is not a tuple", self.name_of(held.ty())),
            ));
        };
        if elements.len() != targets.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "this assigns {} element(s), but the tuple has {}",
                    targets.len(),
                    elements.len()
                ),
            ));
        }
        let name = format!("$assign{}", self.locals.len());
        let local = self.declare(line, &name, held.ty(), false)?;
        out.push(TStmt::Let { local, init: held });
        for (index, place) in targets.iter().enumerate() {
            if matches!(place.kind(), ExprKind::Ident(n) if n == "_") {
                continue;
            }
            let part = Expr::new(
                line,
                ExprKind::Member {
                    base: Box::new(Expr::new(line, ExprKind::Ident(name.clone()))),
                    name: index.to_string(),
                },
            );
            out.push(self.assign(line, place, None, &part)?);
        }
        Ok(())
    }

    pub(super) fn let_tuple(
        &mut self,
        line: u32,
        names: &[Option<String>],
        mutable: bool,
        init: &Expr,
        out: &mut Vec<TStmt>,
    ) -> CResult<()> {
        let value = self.value(init)?;
        let Some(elements) = self.sigs.tuple_elements(value.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} is not a tuple", self.name_of(value.ty())),
            ));
        };
        if elements.len() != names.len() {
            return Err(CheckError::at(
                line,
                format!(
                    "this pattern names {} element(s), but the tuple has {}",
                    names.len(),
                    elements.len()
                ),
            ));
        }
        let ty = value.ty();
        let held = self.temp(ty);
        out.push(TStmt::Let {
            local: held,
            init: value,
        });
        for (index, (name, element)) in names.iter().zip(&elements).enumerate() {
            let Some(name) = name else { continue };
            let local = self.declare(line, name, *element, mutable)?;
            out.push(TStmt::Let {
                local,
                init: TExpr::Field {
                    base: Box::new(TExpr::Local(held, ty)),
                    index,
                    ty: *element,
                },
            });
        }
        Ok(())
    }

    pub(super) fn through_optionals(&self, expected: Option<Ty>) -> Option<Ty> {
        let mut ty = expected?;
        while let Some(inner) = self.sigs.unwrapped(ty) {
            ty = inner;
        }
        let collection =
            self.sigs.array_element(ty).is_some() || self.sigs.table_parts(ty).is_some();
        Some(if collection { ty } else { expected? })
    }

    pub(super) fn array_literal(
        &mut self,
        line: u32,
        items: &[Expr],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        if let Some(ty) = expected
            && self.sigs.is_set(ty)
        {
            return self.set_literal(line, items, ty);
        }
        let erased = match expected.and_then(|ty| self.sigs.existential_protocol(ty)) {
            Some(protocol) if matches!(protocol.as_str(), SEQUENCE | "Collection") => {
                Some(self.sigs.existential(ANY, line)?)
            }
            _ => None,
        };
        let mut element = erased.or_else(|| expected.and_then(|ty| self.sigs.array_element(ty)));
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            self.expected = element;
            let mut value = self.value(item)?;
            match element {
                Some(ty) => value = self.coerce(item.line(), ty, value)?,
                None => element = Some(value.ty()),
            }
            values.push(value);
        }
        let Some(element) = element else {
            return Err(CheckError::at(
                line,
                "an empty array needs a type from its context, such as 'let x: [Int] = []'",
            ));
        };
        let ty = self.sigs.array_of(element, line)?;
        let count = i64::try_from(values.len()).unwrap_or(i64::MAX);
        let buffer = TExpr::ArrayOp {
            op: ArrayOp::Buffer,
            elem: element,
            args: values,
            ty: Ty::Int,
        };
        Ok(self
            .sigs
            .construct(ty, vec![TExpr::Int(count), TExpr::Int(count), buffer]))
    }

    pub(super) fn has_subscript_accessor(&mut self, ty: Ty, name: &str) -> bool {
        let sigs = self.sigs;
        if sigs.resolve_method(ty, name).is_some()
            || sigs.extension_method(ty, name, &self.bounds).is_some()
        {
            return true;
        }
        let bound = self.bound_of(ty);
        self.property_requirement(ty, name)
            || !sigs
                .method_candidates(ty, name, &bound, &self.bounds)
                .is_empty()
    }

    pub(super) fn takes_user_subscript(&mut self, ty: Ty, index: &Expr) -> bool {
        let sigs = self.sigs;
        let builtin =
            ty == Ty::Str || sigs.array_element(ty).is_some() || sigs.table_parts(ty).is_some();
        let labeled = matches!(index.kind(), ExprKind::Tuple(_, labels) if labels.iter().any(Option::is_some));
        (!builtin || labeled) && self.has_subscript_accessor(ty, "$get_subscript")
    }

    pub(super) fn subscript_arguments(index: &Expr) -> Vec<Arg> {
        match index.kind() {
            ExprKind::Tuple(items, _) if items.is_empty() => Vec::new(),
            ExprKind::Tuple(items, labels) => items
                .iter()
                .zip(labels)
                .map(|(item, label)| Arg::new(label.clone(), item.clone()))
                .collect(),
            _ => vec![Arg::new(None, index.clone())],
        }
    }

    pub(super) fn subscript_assign(
        &mut self,
        line: u32,
        target: &Expr,
        op: Option<BinOp>,
        value: &Expr,
    ) -> CResult<Option<TStmt>> {
        let ExprKind::Index { base, index } = target.kind() else {
            return Ok(None);
        };
        if let Some(ty) = self.param_static_target(line, base)
            && self
                .sigs
                .find_requirement(&self.bound_of(ty), "$sget_subscript")
                .is_some()
        {
            if self
                .sigs
                .find_requirement(&self.bound_of(ty), "$sset_subscript")
                .is_none()
            {
                return Err(CheckError::at(
                    line,
                    "cannot assign through a static subscript: it is get-only",
                ));
            }
            let new_value = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(target.clone()),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let mut args = Self::subscript_arguments(index);
            args.push(Arg::new(None, new_value));
            let call = self.static_witness_call(line, ty, "$sset_subscript", &args)?;
            return Ok(Some(TStmt::Eval(call)));
        }
        if let Some(getter) = self.static_getter(base, "subscript") {
            let setter = getter.replace(".$sget_", ".$sset_");
            if self.sigs.func(&setter).is_none() {
                return Err(CheckError::at(
                    line,
                    "cannot assign through a static subscript: it is get-only",
                ));
            }
            let new_value = match op {
                None => value.clone(),
                Some(op) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(target.clone()),
                        rhs: Box::new(value.clone()),
                    },
                ),
            };
            let mut args = Self::subscript_arguments(index);
            args.push(Arg::new(None, new_value));
            let call = self.call(line, &setter, &args, None)?;
            return Ok(Some(TStmt::Eval(call)));
        }
        let Ok(subject) = self.value(base) else {
            return Ok(None);
        };
        if !self.takes_user_subscript(subject.ty(), index) {
            return Ok(None);
        }
        if !self.has_subscript_accessor(subject.ty(), "$set_subscript") {
            return Err(CheckError::at(
                line,
                format!(
                    "cannot assign through the subscript of {}: it is get-only",
                    self.name_of(subject.ty())
                ),
            ));
        }
        let new_value = match op {
            None => value.clone(),
            Some(op) => Expr::new(
                line,
                ExprKind::Binary {
                    op,
                    lhs: Box::new(target.clone()),
                    rhs: Box::new(value.clone()),
                },
            ),
        };
        let mut args = Self::subscript_arguments(index);
        args.push(Arg::new(None, new_value));
        let call = Expr::new(
            line,
            ExprKind::MemberCall {
                base: base.clone(),
                name: "$set_subscript".to_string(),
                args,
            },
        );
        self.expr_stmt(&call).map(Some)
    }

    pub(super) fn subscript(&mut self, line: u32, base: &Expr, index: &Expr) -> CResult<TExpr> {
        if let Some(ty) = self.param_static_target(line, base)
            && self
                .sigs
                .find_requirement(&self.bound_of(ty), "$sget_subscript")
                .is_some()
        {
            let args = Self::subscript_arguments(index);
            return self.static_witness_call(line, ty, "$sget_subscript", &args);
        }
        if let Some(getter) = self.static_getter(base, "subscript") {
            let args = Self::subscript_arguments(index);
            return self.call(line, &getter, &args, None);
        }
        let array = self.value(base)?;
        if self.takes_user_subscript(array.ty(), index) {
            let args = Self::subscript_arguments(index);
            return self.method_call(line, base, "$get_subscript", &args, None, None);
        }
        if array.ty() == Ty::Str {
            return self.string_subscript(array, index);
        }
        if let Some((key, value)) = self.sigs.table_parts(array.ty())
            && !self.sigs.is_set(array.ty())
        {
            return self.lookup_entry(line, array, key, value, index, None);
        }
        let Some(elem) = self.sigs.array_element(array.ty()) else {
            return Err(CheckError::at(
                line,
                format!("{} cannot be subscripted", self.name_of(array.ty())),
            ));
        };
        let position = self.int_value(index)?;
        Ok(TExpr::ArrayOp {
            op: ArrayOp::Get,
            elem,
            args: vec![array, position],
            ty: elem,
        })
    }

    pub(super) fn dict_literal(
        &mut self,
        line: u32,
        pairs: &[(Expr, Expr)],
        expected: Option<Ty>,
    ) -> CResult<TExpr> {
        let hint = expected
            .and_then(|ty| self.sigs.table_parts(ty))
            .filter(|_| expected.is_some_and(|ty| !self.sigs.is_set(ty)));
        let mut key = hint.map(|(key, _)| key);
        let mut value = hint.map(|(_, value)| value);
        let mut entries = Vec::with_capacity(pairs.len());
        for (key_expr, value_expr) in pairs {
            self.expected = key;
            let mut k = self.value(key_expr)?;
            match key {
                Some(ty) => k = self.coerce(key_expr.line(), ty, k)?,
                None => key = Some(k.ty()),
            }
            self.expected = value;
            let mut v = self.value(value_expr)?;
            match value {
                Some(ty) => v = self.coerce(value_expr.line(), ty, v)?,
                None => value = Some(v.ty()),
            }
            entries.push((k, v));
        }
        let (Some(key), Some(value)) = (key, value) else {
            return Err(CheckError::at(
                line,
                "an empty dictionary needs a type from its context, such as 'let x: [String: Int] = [:]'",
            ));
        };
        let ty = self.sigs.dictionary_of(key, value, line)?;
        let mut table = empty_table(self.sigs, ty);
        for (k, v) in entries {
            table = table_op(DictOp::Set, key, value, vec![table, k, v], ty);
        }
        Ok(table)
    }

    pub(super) fn set_literal(&mut self, line: u32, items: &[Expr], ty: Ty) -> CResult<TExpr> {
        let (element, _) = self
            .sigs
            .table_parts(ty)
            .ok_or_else(|| CheckError::at(line, "internal error: not a set"))?;
        let mut table = empty_table(self.sigs, ty);
        for item in items {
            self.expected = Some(element);
            let value = self.value(item)?;
            let value = self.coerce(item.line(), element, value)?;
            table = table_op(DictOp::Set, element, Ty::Void, vec![table, value], ty);
        }
        Ok(table)
    }

    pub(super) fn lookup_entry(
        &mut self,
        line: u32,
        table: TExpr,
        key: Ty,
        value: Ty,
        key_expr: &Expr,
        default: Option<&Expr>,
    ) -> CResult<TExpr> {
        self.expected = Some(key);
        let wanted = self.value(key_expr)?;
        let wanted = self.coerce(line, key, wanted)?;
        let ty = table.ty();
        let held = self.temp(ty);
        let at = self.temp(Ty::Int);
        let found = table_op(
            DictOp::Find,
            key,
            value,
            vec![
                TExpr::Bind {
                    local: held,
                    init: Box::new(table),
                },
                wanted,
            ],
            Ty::Int,
        );
        let missing = compare(
            BinOp::Lt,
            TExpr::Bind {
                local: at,
                init: Box::new(found),
            },
            TExpr::Int(0),
        );
        let stored = table_op(
            DictOp::Value,
            key,
            value,
            vec![local(held, ty), local(at, Ty::Int)],
            value,
        );
        match default {
            None => {
                let optional = self.sigs.optional_of(value)?;
                Ok(TExpr::Select {
                    cond: Box::new(missing),
                    then: Box::new(self.none_of(optional)),
                    otherwise: Box::new(TExpr::StructInit {
                        ty: optional,
                        args: vec![TExpr::Int(SOME_CASE as i64), stored],
                    }),
                    ty: optional,
                })
            }
            Some(default) => {
                self.expected = Some(value);
                let fallback = self.value(default)?;
                let fallback = self.coerce(line, value, fallback)?;
                Ok(TExpr::Select {
                    cond: Box::new(missing),
                    then: Box::new(fallback),
                    otherwise: Box::new(stored),
                    ty: value,
                })
            }
        }
    }

    pub(super) fn for_pair(
        &mut self,
        line: u32,
        key_name: &str,
        value_name: &str,
        iter: &Expr,
        body: &[Stmt],
    ) -> CResult<TStmt> {
        let table = self.value(iter)?;
        if let Some(element) = self.sigs.array_element(table.ty())
            && let Some(parts) = self.sigs.tuple_elements(element)
            && parts.len() == 2
        {
            return self.for_tuples(line, key_name, value_name, table, element, &parts, body);
        }
        match self.sigs.table_parts(table.ty()) {
            Some((key, value)) if !self.sigs.is_set(table.ty()) => {
                self.for_table(line, table, key, value, key_name, Some(value_name), body)
            }
            _ => Err(CheckError::at(
                line,
                "a loop over (a, b) needs a dictionary or an array of pairs",
            )),
        }
    }
}
