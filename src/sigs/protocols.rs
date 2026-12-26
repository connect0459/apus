use super::*;

impl Signatures {
    pub(super) fn conditional_conformance(&mut self, extension: &ExtensionDecl) -> CResult<bool> {
        if extension.requirements().is_empty() || extension.conformances().is_empty() {
            return Ok(false);
        }
        if !extension.aliases().is_empty() {
            return Err(CheckError::at(
                extension.line(),
                "a conditional conformance cannot declare a type alias yet",
            ));
        }
        self.conditional.push(Conditional {
            type_name: extension.type_name().to_string(),
            conformances: extension.conformances().to_vec(),
            requirements: extension.requirements().to_vec(),
            line: extension.line(),
        });
        Ok(true)
    }

    pub(super) fn instantiate_boxes(&self) -> CResult<()> {
        for def in 0..self.struct_defs.len() {
            let decl = &self.struct_defs[def];
            if decl.name() == BOX || decl.is_class() || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_struct(def, Vec::new(), &[], decl.line())?;
            self.box_of(self.struct_ty(def, id), decl.line())?;
        }
        for def in 0..self.enum_defs.len() {
            let decl = &self.enum_defs[def];
            if decl.name() == OPTIONAL || !decl.generics().is_empty() {
                continue;
            }
            let id = self.instantiate_enum(def, Vec::new(), &[], decl.line())?;
            self.box_of(self.enum_ty(id), decl.line())?;
        }
        for ty in [Ty::Int, Ty::Double, Ty::Bool, Ty::Str, Ty::Char] {
            self.box_of(ty, 0)?;
        }
        Ok(())
    }

    pub(super) fn register_protocol_name(&mut self, decl: &ProtocolDecl) -> CResult<()> {
        if decl.name() == EQUATABLE
            || decl.name() == COMPARABLE
            || decl.name() == HASHABLE
            || decl.name() == ENCODABLE
            || decl.name() == DECODABLE
            || decl.name() == CODABLE
            || decl.name() == CASE_ITERABLE
            || decl.name() == NUMERIC
        {
            return Err(CheckError::at(
                decl.line(),
                format!(
                    "'{}' is a standard protocol and cannot be declared again",
                    decl.name()
                ),
            ));
        }
        let placeholder = ProtocolSig {
            name: decl.name().to_string(),
            requirements: Vec::new(),
            associated: decl.associated().to_vec(),
            associated_bounds: decl.associated_bounds().to_vec(),
            inherits: decl.inherited().to_vec(),
            class_only: decl.is_class_only(),
        };
        if self
            .protocols
            .insert(decl.name().to_string(), placeholder)
            .is_some()
        {
            return Err(CheckError::at(
                decl.line(),
                format!("duplicate protocol '{}'", decl.name()),
            ));
        }
        for name in decl.associated() {
            self.assoc_types
                .push((decl.name().to_string(), name.clone()));
        }
        Ok(())
    }

    pub(super) fn require_protocol(&self, name: &str, line: u32) -> CResult<()> {
        if self.protocols.contains_key(name) {
            Ok(())
        } else if self.struct_def_ids.contains_key(name) || self.enum_def_ids.contains_key(name) {
            Err(CheckError::at(line, format!("'{name}' is not a protocol")))
        } else {
            Err(CheckError::at(line, format!("unknown protocol '{name}'")))
        }
    }

    pub fn class_named(&self, name: &str) -> Option<Ty> {
        let def = *self.struct_def_ids.get(name)?;
        if !self.struct_defs[def].is_class() {
            return None;
        }
        self.resolve_type(&TypeRef::from(name), &[], 0).ok()
    }

    pub(super) fn require_bound(&self, name: &str, line: u32) -> CResult<()> {
        if self.class_named(name).is_some() {
            return Ok(());
        }
        if let Some(members) = composition_members(name) {
            for member in members {
                self.require_bound(member, line)?;
            }
            return Ok(());
        }
        self.require_protocol(name, line)
    }

    pub(super) fn validate_inheritance(&self, decls: &[&ProtocolDecl]) -> CResult<()> {
        for decl in decls {
            for name in decl.inherited() {
                self.require_protocol(name, decl.line())?;
            }
        }
        for decl in decls {
            let mut seen: Vec<&str> = Vec::new();
            let mut stack: Vec<&str> = decl.inherited().iter().map(String::as_str).collect();
            while let Some(name) = stack.pop() {
                if name == decl.name() {
                    return Err(CheckError::at(
                        decl.line(),
                        format!(
                            "protocol '{}' inherits from itself (an inheritance cycle)",
                            decl.name()
                        ),
                    ));
                }
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name);
                if let Some(parent) = self.protocols.get(name) {
                    stack.extend(parent.inherits.iter().map(String::as_str));
                }
            }
        }
        Ok(())
    }

    pub fn bound_depth(&self, bound: &[String]) -> usize {
        self.protocol_closure(bound).len()
    }

    pub fn protocol_closure<'s>(&'s self, names: &'s [String]) -> Vec<&'s str> {
        let mut found: Vec<&str> = Vec::new();
        let mut stack: Vec<&str> = names.iter().rev().map(String::as_str).collect();
        while let Some(name) = stack.pop() {
            if found.contains(&name) {
                continue;
            }
            if let Some(members) = composition_members(name) {
                stack.extend(members.into_iter().rev());
                continue;
            }
            found.push(name);
            if let Some(protocol) = self.protocols.get(name) {
                stack.extend(protocol.inherits.iter().rev().map(String::as_str));
            }
        }
        found
    }

    /// The protocols that a class descriptor answers for itself: those that a
    /// generic type conforms to, whose instances no list built while compiling
    /// one function can be sure to hold.
    pub fn witness_layout(&self) -> Vec<(String, Vec<String>)> {
        let mut names: Vec<String> = Vec::new();
        let generic_structs = self
            .struct_defs
            .iter()
            .filter(|decl| !decl.generics().is_empty());
        let generic_enums = self
            .enum_defs
            .iter()
            .filter(|decl| !decl.generics().is_empty());
        let mut declared: Vec<(&str, &[String])> = generic_enums
            .map(|decl| (decl.name(), decl.conformances()))
            .collect();
        for decl in generic_structs {
            declared.extend(self.with_superclasses(decl));
            if decl.is_class() && !names.iter().any(|n| n == ANY_OBJECT) {
                names.push(ANY_OBJECT.to_string());
            }
        }
        for (type_name, conformances) in declared {
            let mut found: Vec<&str> = self.protocol_closure(conformances);
            for conditional in &self.conditional {
                if conditional.type_name == type_name {
                    found.extend(self.protocol_closure(&conditional.conformances));
                }
            }
            for name in found {
                if !names.iter().any(|n| n == name) && self.is_witness_capable(name) {
                    names.push(name.to_string());
                }
            }
        }
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let mut methods: Vec<String> = Vec::new();
                for member in self.protocol_closure(std::slice::from_ref(&name)) {
                    if let Some(protocol) = self.protocols.get(member) {
                        for requirement in protocol.requirements() {
                            if !methods.iter().any(|m| m == requirement.name()) {
                                methods.push(requirement.name().to_string());
                            }
                        }
                    }
                }
                (name, methods)
            })
            .collect()
    }

    fn with_superclasses<'a>(&'a self, decl: &'a StructDecl) -> Vec<(&'a str, &'a [String])> {
        let mut found = vec![(decl.name(), decl.conformances())];
        let mut current = decl.superclass();
        while let Some(parent) = current
            .and_then(|parent| self.struct_def_ids.get(parent.name()))
            .map(|def| &self.struct_defs[*def])
        {
            if found.len() > self.struct_defs.len() {
                break;
            }
            found.push((parent.name(), parent.conformances()));
            current = parent.superclass();
        }
        found
    }

    pub(super) fn is_witness_capable(&self, name: &str) -> bool {
        let Some(sig) = self.protocols.get(name) else {
            return false;
        };
        name != EQUATABLE
            && name != COMPARABLE
            && !sig.requirements().iter().any(|r| {
                !r.name().starts_with("init(")
                    && (self.has_param(r.ret())
                        || r.params().iter().any(|p| self.has_param(p.ty())))
            })
    }

    pub fn witness_slot(&self, protocol: &str, method: Option<&str>) -> Option<usize> {
        let mut base = 0;
        for (name, methods) in self.witness_layout() {
            if name == protocol {
                return match method {
                    None => Some(base),
                    Some(method) => methods
                        .iter()
                        .position(|m| m == method)
                        .map(|i| base + 1 + i),
                };
            }
            base += 1 + methods.len();
        }
        None
    }

    pub fn witness_size(&self) -> usize {
        self.witness_layout()
            .iter()
            .map(|(_, methods)| 1 + methods.len())
            .sum()
    }

    pub(super) fn is_protocol_type(&self, name: &str) -> bool {
        name == ANY
            || name == ANY_OBJECT
            || self.protocols.contains_key(name)
            || composition_members(name).is_some_and(|members| {
                members.iter().all(|m| {
                    *m == ANY_OBJECT
                        || self.protocols.contains_key(*m)
                        || self.class_named(m).is_some()
                })
            })
    }

    pub(super) fn existential_implies(&self, held: &str, wanted: &str) -> bool {
        if wanted == ANY {
            return true;
        }
        let held_names = [held.to_string()];
        let have = self.protocol_closure(&held_names);
        let wanted_names = [wanted.to_string()];
        self.protocol_closure(&wanted_names)
            .iter()
            .all(|name| have.contains(name))
    }

    pub fn expanded_bound(&self, names: &[String]) -> Vec<String> {
        self.protocol_closure(names)
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    pub(super) fn validate_protocol_names(&self) -> CResult<()> {
        for decl in &self.struct_defs {
            for name in decl.conformances() {
                self.require_protocol(name, decl.line())?;
            }
            for index in 0..decl.generics().len() {
                for name in decl.bound(index) {
                    self.require_bound(name, decl.line())?;
                }
            }
        }
        for (_, conformances, line) in &self.primitive_conformances {
            for name in conformances {
                self.require_protocol(name, *line)?;
            }
        }
        for decl in &self.enum_defs {
            for name in decl.conformances() {
                self.require_protocol(name, decl.line())?;
            }
            for index in 0..decl.generics().len() {
                for name in decl.bound(index) {
                    self.require_bound(name, decl.line())?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn resolve_protocol(&mut self, decl: &ProtocolDecl) -> CResult<()> {
        let mut scope = vec![(SELF_TYPE.to_string(), Ty::Param(0))];
        for name in decl.associated() {
            if let Some(id) = self.assoc_id(decl.name(), name) {
                scope.push((name.clone(), Ty::assoc(0, id)));
            }
        }
        let mut requirements: Vec<Requirement> = Vec::new();
        for requirement in decl.requirements() {
            if requirements.iter().any(|r| r.name == requirement.name()) {
                return Err(CheckError::at(
                    requirement.line(),
                    format!("duplicate requirement '{}'", requirement.name()),
                ));
            }
            if requirement.is_init() && !requirement.generics().is_empty() {
                return Err(CheckError::at(
                    requirement.line(),
                    "an initializer requirement cannot declare type parameters yet",
                ));
            }
            let mut scope = scope.clone();
            for (index, name) in requirement.generics().iter().enumerate() {
                if scope.iter().any(|(known, _)| known == name) {
                    return Err(CheckError::at(
                        requirement.line(),
                        format!("'{name}' is already a type of the protocol"),
                    ));
                }
                scope.push((name.clone(), Ty::Param(index + 1)));
            }
            let mut method_bounds: Vec<Vec<String>> = vec![Vec::new()];
            for index in 0..requirement.generics().len() {
                for name in requirement.bound(index) {
                    self.require_bound(name, requirement.line())?;
                }
                method_bounds.push(self.expanded_bound(requirement.bound(index)));
            }
            let mut params = Vec::new();
            for param in requirement.params() {
                if param.is_variadic() {
                    return Err(CheckError::at(
                        requirement.line(),
                        "a protocol requirement cannot have a variadic parameter yet",
                    ));
                }
                if param.default().is_some() {
                    return Err(CheckError::at(
                        requirement.line(),
                        "a protocol requirement cannot have a default value for a parameter",
                    ));
                }
                if param.is_inout() {
                    return Err(CheckError::at(
                        requirement.line(),
                        "a protocol requirement cannot have an inout parameter yet",
                    ));
                }
                params.push(ParamSig {
                    label: param.label().map(str::to_string),
                    ty: self.resolve_type(param.ty(), &scope, requirement.line())?,
                    inout: false,
                    autoclosure: false,
                    default: None,
                    variadic: false,
                    pack: false,
                });
            }
            let ret = if requirement.is_init() {
                Ty::Param(0)
            } else {
                self.resolve_result(requirement.ret(), &scope, requirement.line())?
            };
            let ret = if requirement.is_failable() {
                self.optional_of(ret)?
            } else {
                ret
            };
            let ret = if requirement.is_throwing() {
                self.result_of(ret, requirement.line())?
            } else {
                ret
            };
            if let Some((base, _)) = requirement.name().split_once('(')
                && !requirement.is_init()
            {
                self.overloaded_methods.insert(base.to_string());
            }
            requirements.push(Requirement {
                name: requirement.name().to_string(),
                params,
                ret,
                mutating: requirement.is_mutating(),
                generics: requirement.generics().to_vec(),
                bounds: if requirement.generics().is_empty() {
                    Vec::new()
                } else {
                    method_bounds
                },
            });
        }
        self.protocols.insert(
            decl.name().to_string(),
            ProtocolSig {
                name: decl.name().to_string(),
                requirements,
                associated: decl.associated().to_vec(),
                associated_bounds: decl.associated_bounds().to_vec(),
                inherits: decl.inherited().to_vec(),
                class_only: decl.is_class_only(),
            },
        );
        Ok(())
    }
}
