use super::*;

impl Signatures {
    pub fn instantiate_struct(
        &self,
        def: usize,
        args: Vec<Ty>,
        scope: &Scope,
        line: u32,
    ) -> CResult<StructId> {
        let key = (def, args);
        if let Some(id) = self.instances.borrow().struct_index.get(&key) {
            return Ok(*id);
        }
        let decl = &self.struct_defs[def];
        let name = self.instance_name(decl.name(), &key.1, scope);
        if decl.name() == ARRAY && key.1.first() == Some(&Ty::Void) {
            return Err(CheckError::at(line, "an array cannot hold Void"));
        }
        if (decl.name() == DICTIONARY || decl.name() == SET)
            && let Some(element) = key.1.first()
            && !self.hashable(*element)
        {
            return Err(CheckError::at(
                line,
                format!(
                    "{} cannot be a key: only values that can be compared and hashed can",
                    self.display(*element, scope)
                ),
            ));
        }
        if decl.name() == DICTIONARY && key.1.get(1) == Some(&Ty::Void) {
            return Err(CheckError::at(line, "a dictionary cannot hold Void"));
        }
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        self.check_type_bounds(&bounds, &key.1, decl.name(), line)?;
        self.check_type_same_types(decl, &key.1, line)?;
        if !self
            .instances
            .borrow_mut()
            .struct_pending
            .insert(key.clone())
        {
            return Err(CheckError::at(
                line,
                format!("a struct cannot contain itself: '{name}'"),
            ));
        }
        let reserved = decl.is_class().then(|| {
            let mut instances = self.instances.borrow_mut();
            let id = StructId::new(instances.structs.len());
            instances.structs.push(Rc::new(StructSig {
                name: name.clone(),
                fields: Vec::new(),
            }));
            instances.struct_origin.push(Origin::Struct {
                def,
                args: key.1.clone(),
            });
            instances.struct_index.insert(key.clone(), id);
            id
        });
        let fields = self.struct_fields(decl, &key.1, &name, scope, line);
        self.instances.borrow_mut().struct_pending.remove(&key);
        let (fields, superclass) = fields?;
        let mut instances = self.instances.borrow_mut();
        let id = match reserved {
            Some(id) => {
                instances.structs[id.index()] = Rc::new(StructSig { name, fields });
                id
            }
            None => {
                let id = StructId::new(instances.structs.len());
                instances.structs.push(Rc::new(StructSig { name, fields }));
                instances.struct_origin.push(Origin::Struct {
                    def,
                    args: key.1.clone(),
                });
                instances.struct_index.insert(key, id);
                id
            }
        };
        if let Some(parent) = superclass {
            instances.superclass.insert(id, parent);
        }
        Ok(id)
    }

    pub(super) fn struct_fields(
        &self,
        decl: &StructDecl,
        args: &[Ty],
        name: &str,
        scope: &Scope,
        line: u32,
    ) -> CResult<(Vec<FieldSig>, Option<StructId>)> {
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        let own_scope = self.type_scope(decl.name(), decl.generics(), &bounds, args);
        let at = if line == 0 { decl.line() } else { line };
        let mut fields: Vec<FieldSig> = Vec::new();
        let mut parent = None;
        if decl.is_class() {
            fields.extend(HEADER_FIELDS.iter().map(|name| FieldSig {
                name: (*name).to_string(),
                ty: Ty::Int,
                mutable: true,
                unowned: false,
                weak: false,
            }));
            if let Some(superclass) = decl.superclass() {
                let id = self.superclass_id(decl, superclass, &own_scope, at)?;
                let inherited = self.struct_sig(id).ok_or_else(|| {
                    CheckError::at(at, "internal error: unknown superclass layout")
                })?;
                fields.extend(inherited.members().map(|(_, f)| f.clone()));
                parent = Some(id);
            }
        }
        for field in decl.fields() {
            let ty = self.resolve_type(field.ty(), &own_scope, at)?;
            if fields.iter().any(|f| f.name == field.name()) {
                return Err(CheckError::at(
                    at,
                    format!("duplicate field '{}' in '{name}'", field.name()),
                ));
            }
            if field.is_weak() {
                let holds_class = self.unwrapped(ty).is_some_and(|inner| {
                    matches!(inner, Ty::Class(_) | Ty::Param(_) | Ty::Assoc(_))
                });
                if !holds_class || !field.is_mutable() {
                    return Err(CheckError::at(
                        at,
                        format!(
                            "'weak' needs a 'var' member of an optional class type, but '{}' in '{name}' is {}",
                            field.name(),
                            self.display(ty, scope)
                        ),
                    ));
                }
            }
            let holds_class = |ty: Ty| ty.is_class() || matches!(ty, Ty::Param(_) | Ty::Assoc(_));
            if field.is_unowned()
                && !holds_class(ty)
                && !self.unwrapped(ty).is_some_and(holds_class)
            {
                return Err(CheckError::at(
                    at,
                    format!(
                        "'unowned' needs a class type, but '{}' in '{name}' is {}",
                        field.name(),
                        self.display(ty, scope)
                    ),
                ));
            }
            fields.push(FieldSig {
                name: field.name().to_string(),
                ty,
                mutable: field.is_mutable(),
                unowned: field.is_unowned(),
                weak: field.is_weak(),
            });
        }
        Ok((fields, parent))
    }

    pub(super) fn superclass_id(
        &self,
        decl: &StructDecl,
        superclass: &TypeRef,
        scope: &Scope,
        at: u32,
    ) -> CResult<StructId> {
        let qualified = self.qualify(superclass.name(), scope);
        let name = qualified.as_deref().unwrap_or(superclass.name());
        let Some(def) = self.struct_def_ids.get(name).copied() else {
            return Err(CheckError::at(at, format!("unknown type '{name}'")));
        };
        let parent = &self.struct_defs[def];
        if !parent.is_class() {
            return Err(CheckError::at(
                at,
                format!(
                    "'{name}' is not a class, so '{}' cannot inherit from it",
                    decl.name()
                ),
            ));
        }
        if name == decl.name()
            || self
                .instances
                .borrow()
                .struct_pending
                .iter()
                .any(|(pending, _)| *pending == def)
        {
            return Err(CheckError::at(
                at,
                format!(
                    "'{}' cannot inherit from itself, directly or not",
                    decl.name()
                ),
            ));
        }
        match self.resolve_type(superclass, scope, at)? {
            Ty::Class(id) => Ok(id),
            _ => Err(CheckError::at(
                at,
                format!(
                    "'{name}' is not a class, so '{}' cannot inherit from it",
                    decl.name()
                ),
            )),
        }
    }

    pub fn hierarchy_has_generic(&self, ty: Ty) -> bool {
        let mut current = Some(ty).filter(|t| t.is_class());
        while let Some(t) = current {
            if let Some((Kind::Struct, def, _)) = self.origin_of(t)
                && !self.struct_defs[def].generics().is_empty()
            {
                return true;
            }
            current = self.superclass(t);
        }
        false
    }

    pub fn drop_name(&self, id: StructId) -> String {
        let name = self
            .struct_sig(id)
            .map_or_else(String::new, |s| s.name.clone());
        format!("{name}.$drop")
    }

    pub fn construct(&self, ty: Ty, members: Vec<TExpr>) -> TExpr {
        match ty {
            Ty::Class(id) => {
                let tag = i64::try_from(id.index()).unwrap_or(i64::MAX);
                let header = [
                    TExpr::Int(tag),
                    TExpr::Int(1),
                    TExpr::ClassDesc(ty),
                    TExpr::Int(0),
                ];
                let args = header.into_iter().chain(members).collect();
                TExpr::New { ty, args }
            }
            _ => TExpr::StructInit { ty, args: members },
        }
    }

    pub fn superclass(&self, ty: Ty) -> Option<Ty> {
        let Ty::Class(id) = ty else { return None };
        let parent = self.instances.borrow().superclass.get(&id).copied()?;
        Some(Ty::Class(parent))
    }

    pub fn is_subclass(&self, sub: Ty, sup: Ty) -> bool {
        if sub == sup {
            return true;
        }
        if let (Some(from), Some(to)) = (self.meta_target(sub), self.meta_target(sup)) {
            return self.meta_converts(from, to);
        }
        if let Some(protocol) = self.existential_protocol(sup) {
            if let Some(held) = self.existential_protocol(sub) {
                return self.existential_implies(&held, &protocol);
            }
            return sub.is_class()
                && (self.type_arguments(sub).is_empty()
                    || protocol == ANY
                    || protocol == ANY_OBJECT
                    || self.witness_slot(&protocol, None).is_some())
                && self.conforms(sub, &protocol);
        }
        let mut current = Some(sub);
        while let Some(ty) = current {
            if ty == sup {
                return true;
            }
            current = self.superclass(ty);
        }
        false
    }

    pub fn instantiate_enum(
        &self,
        def: usize,
        args: Vec<Ty>,
        scope: &Scope,
        line: u32,
    ) -> CResult<EnumId> {
        let key = (def, args);
        if let Some(id) = self.instances.borrow().enum_index.get(&key) {
            return Ok(*id);
        }
        let decl = &self.enum_defs[def];
        let name = self.instance_name(decl.name(), &key.1, scope);
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        self.check_type_bounds(&bounds, &key.1, decl.name(), line)?;
        if !self.instances.borrow_mut().enum_pending.insert(key.clone()) {
            return Err(CheckError::at(
                line,
                format!("an enum cannot contain itself: '{name}'"),
            ));
        }
        let cases = self.enum_cases(decl, &key.1, &name, line);
        self.instances.borrow_mut().enum_pending.remove(&key);
        let mut cases = cases?;
        let has_payload = decl.has_payload();
        let at = if line == 0 { decl.line() } else { line };
        let mut instances = self.instances.borrow_mut();
        let id = EnumId::new(instances.enums.len());
        let layout = if has_payload {
            let widest = cases.iter().map(|c| c.payload.len()).max().unwrap_or(0);
            let mut fields = vec![FieldSig {
                name: "tag".to_string(),
                ty: Ty::Int,
                mutable: false,
                unowned: false,
                weak: false,
            }];
            let mut string_slots: Vec<Option<usize>> = vec![None; widest];
            let mut extra = 0;
            for (slot, string_slot) in string_slots.iter_mut().enumerate() {
                let (ty, mixed) = Self::slot_plan(&cases, slot).ok_or_else(|| {
                    CheckError::at(
                        at,
                        format!(
                            "the payloads at position {slot} of '{name}' must have the same type when it is a class or a struct"
                        ),
                    )
                })?;
                if mixed {
                    *string_slot = Some(1 + widest + extra);
                    extra += 1;
                }
                fields.push(FieldSig {
                    name: format!("payload{slot}"),
                    ty,
                    mutable: false,
                    unowned: false,
                    weak: false,
                });
            }
            for (slot, string_slot) in string_slots.iter().enumerate() {
                if string_slot.is_some() {
                    fields.push(FieldSig {
                        name: format!("payload_string{slot}"),
                        ty: Ty::Str,
                        mutable: false,
                        unowned: false,
                        weak: false,
                    });
                }
            }
            for case in &mut cases {
                case.slots = case
                    .payload
                    .iter()
                    .enumerate()
                    .map(|(position, ty)| match (ty, string_slots[position]) {
                        (Ty::Str, Some(slot)) => slot,
                        _ => 1 + position,
                    })
                    .collect();
            }
            let layout = StructId::new(instances.structs.len());
            instances.structs.push(Rc::new(StructSig {
                name: name.clone(),
                fields,
            }));
            instances.struct_origin.push(Origin::EnumLayout(id));
            instances.layout_owner.insert(layout, id);
            Some(layout)
        } else {
            None
        };
        instances.enums.push(Rc::new(EnumSig {
            name,
            base_name: decl.name().to_string(),
            cases,
            has_payload,
            layout,
        }));
        instances.enum_origin.push((def, key.1.clone()));
        instances.enum_index.insert(key, id);
        Ok(id)
    }

    pub(super) fn slot_plan(cases: &[CaseSig], slot: usize) -> Option<(Ty, bool)> {
        let types: Vec<Ty> = cases
            .iter()
            .filter_map(|c| c.payload.get(slot).copied())
            .collect();
        let first = *types.first()?;
        if types.iter().all(|t| *t == first) {
            return Some((first, false));
        }
        let mixed = types.contains(&Ty::Str);
        let others: Vec<Ty> = types.into_iter().filter(|t| *t != Ty::Str).collect();
        let head = *others.first()?;
        if others.iter().all(|t| *t == head) {
            Some((head, mixed))
        } else if others
            .iter()
            .any(|t| matches!(t, Ty::Class(_) | Ty::Struct(_) | Ty::Func(_)))
        {
            None
        } else {
            Some((Ty::Int, mixed))
        }
    }

    pub(super) fn enum_cases(
        &self,
        decl: &EnumDecl,
        args: &[Ty],
        name: &str,
        line: u32,
    ) -> CResult<Vec<CaseSig>> {
        let bounds: Vec<Vec<String>> = (0..decl.generics().len())
            .map(|i| self.expanded_bound(decl.bound(i)))
            .collect();
        let own_scope = self.type_scope(decl.name(), decl.generics(), &bounds, args);
        let at = if line == 0 { decl.line() } else { line };
        let mut cases: Vec<CaseSig> = Vec::new();
        for case in decl.cases() {
            if cases.iter().any(|c| c.name == case.name()) {
                return Err(CheckError::at(
                    at,
                    format!("duplicate case '{}' in '{name}'", case.name()),
                ));
            }
            let mut payload = Vec::new();
            for tr in case.payload() {
                payload.push(self.resolve_type(tr, &own_scope, at)?);
            }
            let slots = (0..payload.len()).map(|position| 1 + position).collect();
            cases.push(CaseSig {
                name: case.name().to_string(),
                payload,
                slots,
                labels: case.labels().to_vec(),
            });
        }
        Ok(cases)
    }
}
