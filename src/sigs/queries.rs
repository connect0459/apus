use super::*;

impl Signatures {
    pub fn struct_ty(&self, def: usize, id: StructId) -> Ty {
        if self.struct_defs[def].is_class() {
            Ty::Class(id)
        } else {
            Ty::Struct(id)
        }
    }

    pub fn enum_ty(&self, id: EnumId) -> Ty {
        match self.instances.borrow().enums[id.index()].layout {
            Some(layout) => Ty::Struct(layout),
            None => Ty::Enum(id),
        }
    }

    pub(super) fn enum_cell(&mut self, id: EnumId) -> Ty {
        let mut instances = self.instances.borrow_mut();
        if let Some(cell) = instances.cell_index.get(&id) {
            return Ty::Struct(*cell);
        }
        let name = format!("{}.self", instances.enums[id.index()].name);
        let cell = StructId::new(instances.structs.len());
        instances.structs.push(Rc::new(StructSig {
            name,
            fields: vec![FieldSig {
                name: "value".to_string(),
                ty: Ty::Int,
                mutable: true,
                unowned: false,
                weak: false,
            }],
        }));
        instances.struct_origin.push(Origin::EnumCell(id));
        instances.cell_owner.insert(cell, id);
        instances.cell_index.insert(id, cell);
        Ty::Struct(cell)
    }

    pub fn cell_enum(&self, ty: Ty) -> Option<Ty> {
        let Ty::Struct(cell) = ty else { return None };
        let id = self.instances.borrow().cell_owner.get(&cell).copied()?;
        Some(Ty::Enum(id))
    }

    pub fn enum_of(&self, ty: Ty) -> Option<Rc<EnumSig>> {
        let instances = self.instances.borrow();
        match ty {
            Ty::Enum(id) => instances.enums.get(id.index()).cloned(),
            Ty::Struct(layout) => {
                let id = instances.layout_owner.get(&layout)?;
                instances.enums.get(id.index()).cloned()
            }
            _ => None,
        }
    }

    pub fn struct_sig(&self, id: StructId) -> Option<Rc<StructSig>> {
        self.instances.borrow().structs.get(id.index()).cloned()
    }

    pub fn enum_sig(&self, id: EnumId) -> Option<Rc<EnumSig>> {
        self.instances.borrow().enums.get(id.index()).cloned()
    }

    pub fn func(&self, name: &str) -> Option<&FuncSig> {
        self.funcs.get(name)
    }

    pub fn field_default(&self, struct_name: &str, field: &str) -> Option<&Expr> {
        let def = self.struct_def_ids.get(struct_name)?;
        self.struct_defs
            .get(*def)?
            .fields()
            .iter()
            .find(|f| f.name() == field)?
            .default()
    }

    pub fn inherited_default(&self, ty: Ty, field: &str) -> Option<&Expr> {
        let mut current = self.superclass(ty);
        while let Some(parent) = current {
            let name = self.owner_name(parent)?;
            if let Some(default) = self.field_default(&name, field) {
                return Some(default);
            }
            current = self.superclass(parent);
        }
        None
    }

    pub fn superclass_name(&self, class_name: &str) -> Option<&str> {
        let def = self.struct_def_ids.get(class_name)?;
        self.struct_defs.get(*def)?.superclass().map(TypeRef::name)
    }

    pub fn has_field_defaults(&self, struct_name: &str) -> bool {
        self.struct_def_ids
            .get(struct_name)
            .and_then(|def| self.struct_defs.get(*def))
            .is_some_and(|decl| decl.fields().iter().any(|f| f.default().is_some()))
    }

    pub fn struct_def(&self, name: &str) -> Option<usize> {
        self.struct_def_ids.get(name).copied()
    }

    pub fn enum_def(&self, name: &str) -> Option<usize> {
        self.enum_def_ids.get(name).copied()
    }

    pub fn struct_sig_of_def(&self, def: usize) -> Option<String> {
        self.struct_defs.get(def).map(|d| d.name().to_string())
    }

    pub fn struct_generics(&self, def: usize) -> &[String] {
        self.struct_defs[def].generics()
    }

    pub fn enum_generics(&self, def: usize) -> &[String] {
        self.enum_defs[def].generics()
    }

    pub fn is_enum_ty(&self, ty: Ty) -> bool {
        self.enum_of(ty).is_some()
    }

    pub fn type_name(&self, ty: Ty) -> String {
        self.display(ty, &[])
    }

    pub fn optional_of(&self, ty: Ty) -> CResult<Ty> {
        let id = self.instantiate_enum(0, vec![ty], &[], 0)?;
        Ok(self.enum_ty(id))
    }

    pub fn array_element(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Struct, 1, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn custom_hash(&self, ty: Ty) -> Option<String> {
        let function = self.resolve_method(ty, "hash")?;
        let takes_hasher = self
            .func(&function)
            .is_some_and(|sig| sig.params().len() == 2 && sig.params()[1].label() == Some("into"));
        takes_hasher.then_some(function)
    }

    pub fn has_own_equality(&self, ty: Ty) -> bool {
        (matches!(ty, Ty::Struct(_)) || ty.is_class())
            && self.operator_function("==", &[ty, ty]).is_some()
    }

    pub fn hashable(&self, ty: Ty) -> bool {
        if self.custom_hash(ty).is_some() && self.has_own_equality(ty) {
            return true;
        }
        match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Char | Ty::Enum(_) | Ty::Param(_) => true,
            Ty::Class(_) => self
                .array_element(ty)
                .is_some_and(|element| self.hashable(element)),
            Ty::Struct(_) => match self.unwrapped(ty) {
                Some(inner) => self.hashable(inner),
                None => match self.payload_enum(ty) {
                    Some(sig) => sig
                        .cases()
                        .iter()
                        .all(|case| case.payload().iter().all(|t| self.hashable(*t))),
                    None => self.enum_of(ty).is_none() && self.equality_leaves(0, ty).is_ok(),
                },
            },
            _ => false,
        }
    }

    pub fn table_parts(&self, ty: Ty) -> Option<(Ty, Ty)> {
        match self.origin_of(ty)? {
            (Kind::Struct, 2, args) => Some((*args.first()?, *args.get(1)?)),
            (Kind::Struct, 3, args) => Some((*args.first()?, Ty::Void)),
            _ => None,
        }
    }

    pub fn is_declared_struct(&self, ty: Ty) -> bool {
        matches!(self.origin_of(ty), Some((Kind::Struct, def, _)) if def > LAST_BUILTIN_DEF)
    }

    pub fn instance_arguments(&self, ty: Ty, def: usize) -> Option<Vec<Ty>> {
        match self.origin_of(ty)? {
            (Kind::Struct, owner, args) if owner == def => Some(args),
            _ => None,
        }
    }

    pub fn is_set(&self, ty: Ty) -> bool {
        matches!(self.origin_of(ty), Some((Kind::Struct, 3, _)))
    }

    pub fn dictionary_of(&self, key: Ty, value: Ty, line: u32) -> CResult<Ty> {
        let id = self.instantiate_struct(2, vec![key, value], &[], line)?;
        Ok(self.struct_ty(2, id))
    }

    pub fn set_of(&self, element: Ty, line: u32) -> CResult<Ty> {
        let id = self.instantiate_struct(3, vec![element], &[], line)?;
        Ok(self.struct_ty(3, id))
    }

    pub fn array_of(&self, element: Ty, line: u32) -> CResult<Ty> {
        let id = self.instantiate_struct(1, vec![element], &[], line)?;
        Ok(self.struct_ty(1, id))
    }

    pub fn unwrapped(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Enum, 0, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn display(&self, ty: Ty, scope: &Scope) -> String {
        if let Some(inner) = self.unwrapped(ty) {
            return format!("{}?", self.display(inner, scope));
        }
        if let Some(elements) = self.tuple_elements(ty) {
            let labels = self.tuple_labels(ty).unwrap_or_default();
            let shown: Vec<String> = elements
                .iter()
                .enumerate()
                .map(|(index, e)| {
                    let text = self.display(*e, scope);
                    match labels.get(index).cloned().flatten() {
                        Some(label) => format!("{label}: {text}"),
                        None => text,
                    }
                })
                .collect();
            return format!("({})", shown.join(", "));
        }
        if let Some((params, ret)) = self.func_parts(ty) {
            let shown: Vec<String> = params.iter().map(|p| self.display(*p, scope)).collect();
            return format!("({}) -> {}", shown.join(", "), self.display(ret, scope));
        }
        if let Some(target) = self.meta_target(ty) {
            return format!("{}.Type", self.display(target, scope));
        }
        if let Some(element) = self.array_element(ty) {
            return format!("[{}]", self.display(element, scope));
        }
        if let Some((key, value)) = self.table_parts(ty) {
            return if self.is_set(ty) {
                format!("Set<{}>", self.display(key, scope))
            } else {
                format!(
                    "[{}: {}]",
                    self.display(key, scope),
                    self.display(value, scope)
                )
            };
        }
        match ty {
            Ty::Int => "Int".to_string(),
            Ty::Bool => "Bool".to_string(),
            Ty::Str => "String".to_string(),
            Ty::Char => "Character".to_string(),
            Ty::Double => "Double".to_string(),
            Ty::Void => "Void".to_string(),
            Ty::Param(index) => scope
                .iter()
                .find(|(_, t)| *t == Ty::Param(index))
                .map_or_else(|| format!("T{index}"), |(name, _)| name.clone()),
            Ty::Assoc(packed) => {
                let (index, ids) = Ty::assoc_parts(packed);
                scope.iter().find(|(_, t)| *t == ty).map_or_else(
                    || {
                        let names: Vec<&str> = ids
                            .iter()
                            .map(|id| self.assoc_types.get(*id).map_or("?", |(_, n)| n.as_str()))
                            .collect();
                        format!("T{index}.{}", names.join("."))
                    },
                    |(name, _)| name.clone(),
                )
            }
            Ty::Struct(id) | Ty::Class(id) => self
                .struct_sig(id)
                .map_or_else(String::new, |s| shown_name(&s.name)),
            Ty::Enum(id) => self
                .enum_sig(id)
                .map_or_else(String::new, |e| shown_name(&e.name)),
            Ty::Func(_) => "function".to_string(),
            Ty::Tag(index) => self
                .instances
                .borrow()
                .labels
                .get(index)
                .cloned()
                .unwrap_or_default(),
        }
    }

    pub(super) fn origin_of(&self, ty: Ty) -> Option<(Kind, usize, Vec<Ty>)> {
        let instances = self.instances.borrow();
        match ty {
            Ty::Struct(id) | Ty::Class(id) => match instances.struct_origin.get(id.index())? {
                Origin::Struct { def, args } => Some((Kind::Struct, *def, args.clone())),
                Origin::EnumLayout(owner) | Origin::EnumCell(owner) => {
                    let (def, args) = instances.enum_origin.get(owner.index())?;
                    Some((Kind::Enum, *def, args.clone()))
                }
                Origin::Existential(_) => None,
            },
            Ty::Enum(id) => {
                let (def, args) = instances.enum_origin.get(id.index())?;
                Some((Kind::Enum, *def, args.clone()))
            }
            _ => None,
        }
    }

    pub fn label_tag(&self, label: Option<&str>) -> Ty {
        let Some(text) = label.filter(|l| !l.is_empty()) else {
            return Ty::Tag(0);
        };
        let mut instances = self.instances.borrow_mut();
        if instances.labels.is_empty() {
            instances.labels.push(String::new());
        }
        if let Some(index) = instances.label_index.get(text) {
            return Ty::Tag(*index);
        }
        let index = instances.labels.len();
        instances.labels.push(text.to_string());
        instances.label_index.insert(text.to_string(), index);
        Ty::Tag(index)
    }

    pub fn pack_of(&self, elements: Vec<Ty>, line: u32) -> CResult<Ty> {
        if elements.len() > MAX_PACK {
            return Err(CheckError::at(
                line,
                format!("a parameter pack holds at most {MAX_PACK} values"),
            ));
        }
        let def = PACK_DEF + elements.len();
        let id = self.instantiate_struct(def, elements, &[], line)?;
        Ok(self.struct_ty(def, id))
    }

    pub fn pack_elements(&self, ty: Ty) -> Option<Vec<Ty>> {
        match self.origin_of(ty)? {
            (Kind::Struct, def, args) if (PACK_DEF..=PACK_DEF + MAX_PACK).contains(&def) => {
                Some(args)
            }
            _ => None,
        }
    }

    pub fn tuple_of(&self, elements: Vec<Ty>, line: u32) -> CResult<Ty> {
        let labels = vec![None; elements.len()];
        self.tuple_of_labeled(elements, &labels, line)
    }

    pub fn tuple_of_labeled(
        &self,
        elements: Vec<Ty>,
        labels: &[Option<String>],
        line: u32,
    ) -> CResult<Ty> {
        let def = TUPLE_DEF + elements.len().saturating_sub(2);
        let mut args = elements;
        args.extend(labels.iter().map(|l| self.label_tag(l.as_deref())));
        let id = self.instantiate_struct(def, args, &[], line)?;
        Ok(self.struct_ty(def, id))
    }

    pub fn is_instance_of(&self, ty: Ty, base: &str) -> bool {
        matches!(self.origin_of(ty), Some((Kind::Struct, def, _)) if self.struct_def(base) == Some(def))
    }

    pub fn tuple_elements(&self, ty: Ty) -> Option<Vec<Ty>> {
        match self.origin_of(ty)? {
            (Kind::Struct, def, args) if (TUPLE_DEF..TUPLE_DEF + MAX_TUPLE - 1).contains(&def) => {
                Some(args[..args.len() / 2].to_vec())
            }
            _ => None,
        }
    }

    pub fn tuple_labels(&self, ty: Ty) -> Option<Vec<Option<String>>> {
        match self.origin_of(ty)? {
            (Kind::Struct, def, args) if (TUPLE_DEF..TUPLE_DEF + MAX_TUPLE - 1).contains(&def) => {
                let instances = self.instances.borrow();
                Some(
                    args[args.len() / 2..]
                        .iter()
                        .map(|tag| match tag {
                            Ty::Tag(index) if *index > 0 => instances.labels.get(*index).cloned(),
                            _ => None,
                        })
                        .collect(),
                )
            }
            _ => None,
        }
    }

    pub fn tuple_converts(&self, from: Ty, to: Ty) -> bool {
        let (Some(have), Some(wanted)) = (self.tuple_elements(from), self.tuple_elements(to))
        else {
            return false;
        };
        let (Some(from), Some(to)) = (self.tuple_labels(from), self.tuple_labels(to)) else {
            return false;
        };
        have == wanted
            && to
                .iter()
                .zip(&from)
                .all(|(a, b)| a == b || a.is_none() || b.is_none())
    }

    pub fn tuple_shuffle(&self, from: Ty, to: Ty) -> Option<Vec<usize>> {
        let have = self.tuple_elements(from)?;
        let wanted = self.tuple_elements(to)?;
        let from = self.tuple_labels(from)?;
        let to = self.tuple_labels(to)?;
        if have.len() != wanted.len() || to.iter().chain(&from).any(Option::is_none) {
            return None;
        }
        let order: Vec<usize> = to
            .iter()
            .map(|label| from.iter().position(|other| other == label))
            .collect::<Option<_>>()?;
        let mut seen = order.clone();
        seen.sort_unstable();
        seen.dedup();
        (seen.len() == order.len() && order.iter().zip(&wanted).all(|(i, ty)| have[*i] == *ty))
            .then_some(order)
    }

    pub fn weak_cell_of(&self, class: Ty) -> Ty {
        let id = self
            .instantiate_struct(WEAK_CELL_DEF, vec![class], &[], 0)
            .unwrap_or(StructId::new(0));
        self.struct_ty(WEAK_CELL_DEF, id)
    }

    pub fn unowned_cell_of(&self, class: Ty) -> Ty {
        let id = self
            .instantiate_struct(UNOWNED_CELL_DEF, vec![class], &[], 0)
            .unwrap_or(StructId::new(0));
        self.struct_ty(UNOWNED_CELL_DEF, id)
    }

    pub fn cell_of(&self, ty: Ty) -> Ty {
        let id = self
            .instantiate_struct(CELL_DEF, vec![ty], &[], 0)
            .unwrap_or(StructId::new(0));
        self.struct_ty(CELL_DEF, id)
    }

    pub fn register_global(&self, name: &str, ty: Ty, mutable: bool) -> bool {
        let mut instances = self.instances.borrow_mut();
        if instances.globals.iter().any(|(n, _, _)| n == name) {
            return false;
        }
        instances.globals.push((name.to_string(), ty, mutable));
        true
    }

    pub fn global(&self, name: &str) -> Option<(Ty, bool)> {
        self.instances
            .borrow()
            .globals
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, ty, mutable)| (*ty, *mutable))
    }

    pub fn string_index(&self) -> CResult<Ty> {
        let id = self.instantiate_struct(STRING_INDEX_DEF, Vec::new(), &[], 0)?;
        Ok(self.struct_ty(STRING_INDEX_DEF, id))
    }

    pub fn meta_of(&self, ty: Ty) -> CResult<Ty> {
        let id = self.instantiate_struct(META_DEF, vec![ty], &[], 0)?;
        Ok(self.struct_ty(META_DEF, id))
    }

    pub fn box_target(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Struct, 0, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn runtime_name(&self, ty: Ty) -> String {
        if let Some(element) = self.array_element(ty) {
            format!("Array<{}>", self.type_name(element))
        } else if let Some((key, value)) = self.table_parts(ty) {
            if self.is_set(ty) {
                format!("Set<{}>", self.type_name(key))
            } else {
                format!(
                    "Dictionary<{}, {}>",
                    self.type_name(key),
                    self.type_name(value)
                )
            }
        } else if let Some(inner) = self.unwrapped(ty) {
            format!("Optional<{}>", self.type_name(inner))
        } else {
            self.type_name(ty)
        }
    }

    pub fn meta_converts(&self, from: Ty, to: Ty) -> bool {
        from == to
            || self.is_subclass(from, to)
            || self
                .existential_protocol(to)
                .is_some_and(|protocol| self.conforms(from, &protocol))
    }

    pub fn meta_target(&self, ty: Ty) -> Option<Ty> {
        match self.origin_of(ty)? {
            (Kind::Struct, META_DEF, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn cell_value(&self, cell: Ty) -> Option<Ty> {
        match self.origin_of(cell)? {
            (Kind::Struct, CELL_DEF, args) => args.first().copied(),
            _ => None,
        }
    }

    pub fn register_closure(&self, name: String, body: Rc<TFunc>) {
        self.instances.borrow_mut().closures.insert(name, body);
    }

    pub fn closure(&self, name: &str) -> Option<Rc<TFunc>> {
        self.instances.borrow().closures.get(name).cloned()
    }

    pub fn func_ty(&self, params: Vec<Ty>, ret: Ty) -> Ty {
        let mut instances = self.instances.borrow_mut();
        let key = (params, ret);
        if let Some(index) = instances.func_index.get(&key) {
            return Ty::Func(*index);
        }
        let index = instances.funcs.len();
        instances.funcs.push(key.clone());
        instances.func_index.insert(key, index);
        Ty::Func(index)
    }

    pub fn func_parts(&self, ty: Ty) -> Option<(Vec<Ty>, Ty)> {
        let Ty::Func(index) = ty else { return None };
        self.instances.borrow().funcs.get(index).cloned()
    }

    pub fn contains_func(&self, ty: Ty) -> bool {
        match ty {
            Ty::Func(_) => true,
            _ => self
                .origin_of(ty)
                .is_some_and(|(_, _, args)| args.iter().any(|a| self.contains_func(*a))),
        }
    }

    pub fn collect_params(&self, ty: Ty, out: &mut Vec<usize>) {
        if let Some((params, ret)) = self.func_parts(ty) {
            for param in params {
                self.collect_params(param, out);
            }
            self.collect_params(ret, out);
            return;
        }
        match ty {
            Ty::Param(index) => out.push(index),
            Ty::Assoc(packed) => out.push(Ty::assoc_parts(packed).0),
            _ => {
                if let Some((_, _, args)) = self.origin_of(ty) {
                    for arg in args {
                        self.collect_params(arg, out);
                    }
                }
            }
        }
    }

    pub fn subst_known(&self, ty: Ty, bound: &[Option<Ty>]) -> Option<Ty> {
        let mut used = Vec::new();
        self.collect_params(ty, &mut used);
        if used
            .iter()
            .any(|index| bound.get(*index).copied().flatten().is_none())
        {
            return None;
        }
        let args: Vec<Ty> = bound.iter().map(|b| b.unwrap_or(Ty::Void)).collect();
        self.subst(ty, &args, &[], 0).ok()
    }

    pub fn has_param(&self, ty: Ty) -> bool {
        if let Some((params, ret)) = self.func_parts(ty) {
            return params.iter().any(|p| self.has_param(*p)) || self.has_param(ret);
        }
        match ty {
            Ty::Param(_) | Ty::Assoc(_) => true,
            _ => self
                .origin_of(ty)
                .is_some_and(|(_, _, args)| args.iter().any(|a| self.has_param(*a))),
        }
    }
}
