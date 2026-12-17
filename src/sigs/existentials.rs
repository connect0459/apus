use super::*;

impl Signatures {
    pub fn type_arguments(&self, ty: Ty) -> Vec<Ty> {
        self.origin_of(ty)
            .map(|(_, _, args)| args)
            .unwrap_or_default()
    }

    pub fn existential_protocol(&self, ty: Ty) -> Option<String> {
        let Ty::Class(id) = ty else { return None };
        match self.instances.borrow().struct_origin.get(id.index())? {
            Origin::Existential(name) => Some(name.clone()),
            _ => None,
        }
    }

    pub fn existential(&self, protocol: &str, line: u32) -> CResult<Ty> {
        let members: Vec<&str> = if protocol == ANY || protocol == ANY_OBJECT {
            Vec::new()
        } else {
            composition_members(protocol).unwrap_or_else(|| vec![protocol])
        };
        for member in members {
            if member == ANY_OBJECT || self.class_named(member).is_some() {
                continue;
            }
            let sig = self
                .protocols
                .get(member)
                .ok_or_else(|| CheckError::at(line, format!("unknown protocol '{member}'")))?;
            let standard = member == EQUATABLE || member == COMPARABLE || member == HASHABLE;
            let mentions_self = sig.requirements().iter().any(|r| {
                !r.name().starts_with("init(")
                    && (self.has_param(r.ret())
                        || r.params().iter().any(|p| self.has_param(p.ty())))
            });
            if standard || (mentions_self && member != NUMERIC) {
                return Err(CheckError::at(
                    line,
                    format!(
                        "the protocol '{member}' can only be used as a constraint: it has associated types or requirements that mention Self"
                    ),
                ));
            }
        }
        let mut instances = self.instances.borrow_mut();
        if let Some(id) = instances.existentials.get(protocol) {
            return Ok(Ty::Class(*id));
        }
        let id = StructId::new(instances.structs.len());
        let fields = HEADER_FIELDS
            .iter()
            .map(|name| FieldSig {
                name: (*name).to_string(),
                ty: Ty::Int,
                mutable: true,
                unowned: false,
                weak: false,
            })
            .collect();
        instances.structs.push(Rc::new(StructSig {
            name: protocol.to_string(),
            fields,
        }));
        instances
            .struct_origin
            .push(Origin::Existential(protocol.to_string()));
        instances.existentials.insert(protocol.to_string(), id);
        Ok(Ty::Class(id))
    }

    pub fn box_of(&self, value: Ty, line: u32) -> CResult<Ty> {
        let def = self
            .struct_def_ids
            .get(BOX)
            .copied()
            .ok_or_else(|| CheckError::at(line, "internal error: no box class"))?;
        let id = self.instantiate_struct(def, vec![value], &[], line)?;
        Ok(self.struct_ty(def, id))
    }

    pub fn existential_conformers(&self, protocol: &str) -> CResult<Vec<Conformer>> {
        let mut found = Vec::new();
        for def in 0..self.struct_defs.len() {
            let decl = &self.struct_defs[def];
            if decl.name() == BOX || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_struct(def, Vec::new(), &[], decl.line())?;
            let ty = self.struct_ty(def, id);
            if !self.conforms(ty, protocol) {
                continue;
            }
            found.push(if ty.is_class() {
                Conformer::Class(ty)
            } else {
                Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, decl.line())?,
                }
            });
        }
        for def in 0..self.enum_defs.len() {
            let decl = &self.enum_defs[def];
            if decl.name() == OPTIONAL || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_enum(def, Vec::new(), &[], decl.line())?;
            let ty = self.enum_ty(id);
            if self.conforms(ty, protocol) {
                found.push(Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, decl.line())?,
                });
            }
        }
        for (ty, _, line) in &self.primitive_conformances {
            if self.conforms(*ty, protocol) {
                found.push(Conformer::Boxed {
                    value: *ty,
                    boxed: self.box_of(*ty, *line)?,
                });
            }
        }
        for ty in [Ty::Int, Ty::Bool, Ty::Str, Ty::Char] {
            let listed = found.iter().any(
                |conformer| matches!(conformer, Conformer::Boxed { value, .. } if *value == ty),
            );
            if !listed && self.conforms(ty, protocol) {
                found.push(Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, 0)?,
                });
            }
        }
        let generic = self.generic_conformers()?;
        if protocol == ANY {
            found.extend(generic);
        } else {
            found.extend(generic.into_iter().filter(|conformer| {
                let held = match conformer {
                    Conformer::Class(ty) => *ty,
                    Conformer::Boxed { value, .. } => *value,
                };
                self.conforms(held, protocol)
            }));
        }
        Ok(found)
    }

    fn generic_conformers(&self) -> CResult<Vec<Conformer>> {
        let (structs, enums) = {
            let instances = self.instances.borrow();
            let structs: Vec<(usize, StructId)> = instances
                .struct_origin
                .iter()
                .enumerate()
                .filter_map(|(index, origin)| match origin {
                    Origin::Struct { def, args }
                        if !args.is_empty() && !args.iter().any(|a| self.has_param(*a)) =>
                    {
                        Some((*def, StructId::new(index)))
                    }
                    _ => None,
                })
                .collect();
            let enums: Vec<(usize, EnumId)> = instances
                .enum_origin
                .iter()
                .enumerate()
                .filter(|(_, (_, args))| {
                    !args.is_empty() && !args.iter().any(|a| self.has_param(*a))
                })
                .map(|(index, (def, _))| (*def, EnumId::new(index)))
                .collect();
            (structs, enums)
        };
        let mut found: Vec<(String, Conformer)> = Vec::new();
        for (def, id) in structs {
            let decl = &self.struct_defs[def];
            if decl.name().starts_with('$') {
                continue;
            }
            let ty = self.struct_ty(def, id);
            let conformer = if ty.is_class() {
                Conformer::Class(ty)
            } else {
                Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, decl.line())?,
                }
            };
            found.push((self.type_name(ty), conformer));
        }
        for (def, id) in enums {
            let decl = &self.enum_defs[def];
            if decl.name().starts_with('$') || decl.name() == OPTIONAL {
                continue;
            }
            let ty = self.enum_ty(id);
            found.push((
                self.type_name(ty),
                Conformer::Boxed {
                    value: ty,
                    boxed: self.box_of(ty, decl.line())?,
                },
            ));
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.dedup_by(|a, b| a.0 == b.0);
        Ok(found.into_iter().map(|(_, conformer)| conformer).collect())
    }
}
