use super::*;

impl Signatures {
    pub fn collect(decls: &[Decl]) -> CResult<Self> {
        let mut sigs = Self {
            funcs: HashMap::new(),
            aliases: HashMap::new(),
            nested: false,
            operators: Vec::new(),
            struct_defs: Vec::new(),
            struct_def_ids: HashMap::new(),
            enum_defs: Vec::new(),
            enum_def_ids: HashMap::new(),
            protocols: standard_protocols(),
            assoc_types: Vec::new(),
            inits: HashMap::new(),
            body_inits: HashSet::new(),
            overloads: HashMap::new(),
            overloaded_methods: std::collections::HashSet::new(),
            primitive_conformances: Vec::new(),
            conditional: Vec::new(),
            builtin_aliases: Vec::new(),
            instances: RefCell::new(Instances::default()),
        };
        let mut protocol_decls: Vec<&ProtocolDecl> = Vec::new();
        for decl in decls {
            if let Decl::Protocol(p) = decl {
                sigs.register_protocol_name(p)?;
                protocol_decls.push(p);
            }
        }
        let mut normalized: Vec<Decl> = decls
            .iter()
            .filter(|decl| !matches!(decl, Decl::Extension(_)))
            .map(|decl| match decl {
                Decl::Struct(s)
                    if s.superclass().is_some_and(|parent| {
                        parent.args().is_empty() && sigs.protocols.contains_key(parent.name())
                    }) =>
                {
                    let mut names = vec![
                        s.superclass()
                            .map_or_else(String::new, |p| p.name().to_string()),
                    ];
                    names.extend(s.conformances().iter().cloned());
                    Decl::Struct(s.clone().without_superclass().with_conformances(names))
                }
                Decl::Struct(s)
                    if s.superclass()
                        .is_some_and(|parent| parent.name().contains('.')) =>
                {
                    let parent = s.superclass().cloned().unwrap_or_else(|| TypeRef::from(""));
                    let joined =
                        TypeRef::new(parent.name().replace('.', "$"), parent.args().to_vec());
                    Decl::Struct(s.clone().with_superclass(joined))
                }
                other => other.clone(),
            })
            .collect();
        for decl in decls {
            if let Decl::Extension(extension) = decl {
                sigs.merge_extension(&mut normalized, extension)?;
            }
        }
        infer_associated_types(&mut normalized);
        let decls = &normalized[..];
        sigs.register_enum_def(&optional_decl())?;
        sigs.register_enum_def(&result_decl())?;
        sigs.register_struct_def(&box_decl())?;
        sigs.register_struct_def(&array_decl())?;
        sigs.register_struct_def(&dictionary_decl())?;
        sigs.register_struct_def(&set_decl())?;
        sigs.register_struct_def(&cell_decl())?;
        for count in 2..=MAX_TUPLE {
            sigs.register_struct_def(&tuple_decl(count))?;
        }
        sigs.register_struct_def(&weak_cell_decl())?;
        sigs.register_struct_def(&unowned_cell_decl())?;
        sigs.register_struct_def(&meta_decl())?;
        sigs.register_struct_def(&string_index_decl())?;
        for count in 0..=MAX_PACK {
            sigs.register_struct_def(&pack_decl(count))?;
        }
        for decl in decls {
            match decl {
                Decl::Struct(s) => sigs.register_struct_def(s)?,
                Decl::Enum(e) => sigs.register_enum_def(e)?,
                Decl::Func(_) | Decl::Protocol(_) | Decl::Extension(_) | Decl::Alias(_) => {}
            }
        }
        for decl in decls {
            if let Decl::Alias(alias) = decl {
                sigs.register_alias(alias)?;
            }
        }
        sigs.check_alias_cycles()?;
        sigs.nested = sigs
            .struct_def_ids
            .keys()
            .chain(sigs.enum_def_ids.keys())
            .chain(sigs.aliases.keys())
            .any(|name| name.find('$').is_some_and(|at| at > 0));
        sigs.validate_protocol_names()?;
        for (def, decl) in sigs.enum_defs.clone().iter().enumerate() {
            if decl.generics().is_empty() {
                sigs.instantiate_enum(def, Vec::new(), &[], decl.line())?;
            }
        }
        for (def, decl) in sigs.struct_defs.clone().iter().enumerate() {
            if decl.generics().is_empty() {
                sigs.instantiate_struct(def, Vec::new(), &[], decl.line())?;
            }
        }
        sigs.instantiate_boxes()?;
        sigs.validate_inheritance(&protocol_decls)?;
        for decl in protocol_decls {
            sigs.resolve_protocol(decl)?;
        }
        for decl in decls {
            if let Decl::Func(func) = decl {
                sigs.register_func(func)?;
            }
        }
        for decl in decls {
            if let Decl::Func(func) = decl {
                sigs.check_override(func)?;
            }
        }
        sigs.collect_operators();
        sigs.check_conformances()?;
        Ok(sigs)
    }

    pub(super) fn collect_operators(&mut self) {
        let mut found: Vec<(String, Vec<Ty>, String)> = self
            .funcs
            .iter()
            .filter_map(|(name, sig)| {
                let op = operator_of_function(name)?;
                let operands = sig.params().iter().map(ParamSig::ty).collect();
                Some((op, operands, name.clone()))
            })
            .collect();
        found.sort_by(|a, b| a.2.cmp(&b.2));
        self.operators = found;
    }

    pub fn has_operator_functions(&self) -> bool {
        !self.operators.is_empty()
    }

    pub(super) fn is_generic_function(&self, function: &str) -> bool {
        self.funcs
            .get(function)
            .is_some_and(|sig| !sig.generics.is_empty())
    }

    pub(super) fn unifies(&self, function: &str, patterns: &[Ty], actual: &[Ty]) -> bool {
        let Some(sig) = self.funcs.get(function) else {
            return false;
        };
        let mut bound: Vec<Option<Ty>> = vec![None; sig.generics.len()];
        patterns.len() == actual.len()
            && patterns
                .iter()
                .zip(actual)
                .all(|(pattern, actual)| self.unify(*pattern, *actual, &mut bound))
    }

    pub fn inout_operator_function(&self, op: &str, first: Ty, arity: usize) -> Option<&str> {
        let inout = |function: &str| {
            self.funcs
                .get(function)
                .is_some_and(|sig| sig.params().first().is_some_and(ParamSig::is_inout))
        };
        let candidates = || {
            self.operators
                .iter()
                .filter(move |(name, params, function)| {
                    name == op && params.len() == arity && inout(function)
                })
        };
        candidates()
            .find(|(_, params, function)| params[0] == first && !self.is_generic_function(function))
            .or_else(|| {
                candidates().find(|(_, params, function)| {
                    self.is_generic_function(function)
                        && self.unifies(function, &params[..1], &[first])
                })
            })
            .map(|(_, _, function)| function.as_str())
    }

    pub fn operator_function(&self, op: &str, operands: &[Ty]) -> Option<&str> {
        let candidates = || {
            self.operators
                .iter()
                .filter(move |(name, params, _)| name == op && params.len() == operands.len())
        };
        candidates()
            .find(|(_, params, function)| params == operands && !self.is_generic_function(function))
            .or_else(|| {
                candidates().find(|(_, params, function)| {
                    self.is_generic_function(function) && self.unifies(function, params, operands)
                })
            })
            .or_else(|| {
                candidates().find(|(_, params, function)| {
                    !self.is_generic_function(function)
                        && params
                            .iter()
                            .zip(operands)
                            .all(|(param, operand)| self.operand_fits(*param, *operand))
                })
            })
            .map(|(_, _, function)| function.as_str())
    }

    fn operand_fits(&self, param: Ty, operand: Ty) -> bool {
        if param == operand
            || self.tuple_converts(operand, param)
            || self.tuple_shuffle(operand, param).is_some()
        {
            return true;
        }
        if let Some(protocol) = self.existential_protocol(param) {
            return !operand.is_class() && self.conforms(operand, &protocol)
                || self.is_subclass(operand, param);
        }
        match (self.func_parts(param), self.func_parts(operand)) {
            (Some((wanted, wanted_ret)), Some((given, given_ret))) => {
                wanted == given && self.operand_fits(wanted_ret, given_ret)
            }
            _ => false,
        }
    }

    pub(super) fn merge_extension(
        &mut self,
        decls: &mut [Decl],
        extension: &ExtensionDecl,
    ) -> CResult<()> {
        let name = extension.type_name();
        let line = extension.line();
        let merged = |own: &[String], more: &[String]| -> Vec<String> {
            let mut all = own.to_vec();
            for item in more {
                if !all.contains(item) {
                    all.push(item.clone());
                }
            }
            all
        };
        for decl in decls.iter_mut() {
            match decl {
                Decl::Struct(target) if target.name() == name => {
                    validate_where(extension, target.generics())?;
                    if self.conditional_conformance(extension)? {
                        return Ok(());
                    }
                    let conformances = merged(target.conformances(), extension.conformances());
                    let mut aliases = target.aliases().to_vec();
                    aliases.extend(extension.aliases().iter().cloned());
                    *target = target
                        .clone()
                        .with_conformances(conformances)
                        .with_aliases(aliases);
                    return Ok(());
                }
                Decl::Enum(target) if target.name() == name => {
                    validate_where(extension, target.generics())?;
                    if self.conditional_conformance(extension)? {
                        return Ok(());
                    }
                    let conformances = merged(target.conformances(), extension.conformances());
                    let mut aliases = target.aliases().to_vec();
                    aliases.extend(extension.aliases().iter().cloned());
                    *target = target
                        .clone()
                        .with_conformances(conformances)
                        .with_aliases(aliases);
                    return Ok(());
                }
                Decl::Protocol(_) if decl.name() == name => {
                    validate_where(extension, &[SELF_TYPE.to_string()])?;
                    if !extension.conformances().is_empty() || !extension.aliases().is_empty() {
                        return Err(CheckError::at(
                            line,
                            format!(
                                "an extension of the protocol '{name}' cannot declare conformances or type aliases yet"
                            ),
                        ));
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        let basic = match name {
            "Int" => Some(Ty::Int),
            "Double" => Some(Ty::Double),
            "Bool" => Some(Ty::Bool),
            "String" => Some(Ty::Str),
            "Character" | "UnicodeScalar" => Some(Ty::Char),
            _ => None,
        };
        if let Some(ty) = basic {
            validate_where(extension, &[])?;
            for (alias, target) in extension.aliases() {
                self.builtin_aliases
                    .push((name.to_string(), alias.clone(), target.clone()));
            }
            self.primitive_conformances
                .push((ty, extension.conformances().to_vec(), line));
            return Ok(());
        }
        let builtin: Option<&[&str]> = match name {
            ARRAY | SET => Some(&["Element"]),
            DICTIONARY => Some(&["Key", "Value"]),
            _ => None,
        };
        if let Some(generics) = builtin {
            let generics: Vec<String> = generics.iter().map(ToString::to_string).collect();
            validate_where(extension, &generics)?;
            for (alias, target) in extension.aliases() {
                self.builtin_aliases
                    .push((name.to_string(), alias.clone(), target.clone()));
            }
            if !extension.conformances().is_empty() {
                self.conditional.push(Conditional {
                    type_name: name.to_string(),
                    conformances: extension.conformances().to_vec(),
                    requirements: extension.requirements().to_vec(),
                    line,
                });
            }
            return Ok(());
        }
        if name == OPTIONAL {
            return Err(CheckError::at(
                line,
                format!("'{name}' cannot be extended yet"),
            ));
        }
        Err(CheckError::at(line, format!("unknown type '{name}'")))
    }

    pub(super) fn register_struct_def(&mut self, decl: &StructDecl) -> CResult<()> {
        if self.struct_def_ids.contains_key(decl.name())
            || self.enum_def_ids.contains_key(decl.name())
            || self.protocols.contains_key(decl.name())
        {
            return Err(CheckError::at(
                decl.line(),
                format!("duplicate type '{}'", decl.name()),
            ));
        }
        self.struct_def_ids
            .insert(decl.name().to_string(), self.struct_defs.len());
        self.struct_defs.push(decl.clone());
        Ok(())
    }

    pub(super) fn register_enum_def(&mut self, decl: &EnumDecl) -> CResult<()> {
        if self.struct_def_ids.contains_key(decl.name())
            || self.enum_def_ids.contains_key(decl.name())
            || self.protocols.contains_key(decl.name())
        {
            return Err(CheckError::at(
                decl.line(),
                format!("duplicate type '{}'", decl.name()),
            ));
        }
        self.enum_def_ids
            .insert(decl.name().to_string(), self.enum_defs.len());
        self.enum_defs.push(decl.clone());
        Ok(())
    }

    fn implied_bounds(&self, ty: &TypeRef, generic: &str, into: &mut Vec<String>) {
        if let Some(def) = self.struct_def_ids.get(ty.name()) {
            let decl = &self.struct_defs[*def];
            for (index, arg) in ty.args().iter().enumerate() {
                if arg.name() == generic && arg.args().is_empty() && index < decl.generics().len() {
                    for name in decl.bound(index) {
                        if !into.contains(name) {
                            into.push(name.clone());
                        }
                    }
                }
            }
        }
        for arg in ty.args() {
            self.implied_bounds(arg, generic, into);
        }
    }

    pub(super) fn register_func(&mut self, func: &FuncDecl) -> CResult<()> {
        if func.name() == FATAL_ERROR {
            return Err(CheckError::at(
                func.line(),
                format!("'{}' is a reserved function name", func.name()),
            ));
        }
        if self.struct_def_ids.contains_key(func.name())
            || self.enum_def_ids.contains_key(func.name())
        {
            return Err(CheckError::at(
                func.line(),
                format!("'{}' is already the name of a type", func.name()),
            ));
        }
        let owner = match func.owner() {
            Some(owner) => Some(self.member_owner(func, owner)?),
            None if func.is_mutating() || func.is_init() => {
                return Err(CheckError::at(
                    func.line(),
                    "'mutating' and 'init' belong inside a type",
                ));
            }
            None => None,
        };
        let mut owner_ty = owner.as_ref().map(|(ty, _)| *ty);
        let mut generics: Vec<String> = match &owner {
            Some((_, generics)) => {
                if let Some(name) = func.generics().iter().find(|g| generics.contains(g)) {
                    return Err(CheckError::at(
                        func.line(),
                        format!("'{name}' is already a type parameter of the enclosing type"),
                    ));
                }
                generics.iter().chain(func.generics()).cloned().collect()
            }
            None => func.generics().to_vec(),
        };
        let mut bounds = func
            .owner()
            .map(|owner| self.owner_bounds(owner))
            .unwrap_or_default();
        for index in 0..func.generics().len() {
            for name in func.bound(index) {
                self.require_bound(name, func.line())?;
            }
            let mut named: Vec<String> = func.bound(index).to_vec();
            for param in func.params() {
                self.implied_bounds(param.ty(), &func.generics()[index], &mut named);
            }
            bounds.push(self.expanded_bound(&named));
        }
        let mut packs: Vec<(usize, usize)> = Vec::new();
        for name in func.packs() {
            let Some(index) = generics.iter().position(|g| g == name) else {
                continue;
            };
            packs.push((index, generics.len()));
            generics.push(format!("$each.{name}"));
            let element_bound = std::mem::take(&mut bounds[index]);
            bounds.push(element_bound);
        }
        let owner_count = owner
            .as_ref()
            .map_or(0, |(_, owner_generics)| owner_generics.len());
        let owner_context = func
            .owner()
            .and_then(|name| self.struct_def_ids.get(name))
            .map_or(&[][..], |def| self.struct_defs[*def].context());
        let context: Vec<WhereRequirement> = func
            .context()
            .iter()
            .chain(owner_context)
            .cloned()
            .collect();
        let mut fixed: Vec<(usize, Ty)> = Vec::new();
        let protocol_owner = func.owner().is_some_and(|name| {
            self.protocols.contains_key(name)
                && !self.struct_def_ids.contains_key(name)
                && !self.enum_def_ids.contains_key(name)
        });
        let own_projection = |requirement: &WhereRequirement| {
            if protocol_owner && requirement.name() != SELF_TYPE {
                return true;
            }
            let own = |name: &str| generics[owner_count..].iter().any(|g| g == name);
            match requirement.name().split_once('.') {
                Some((base, _)) => own(base),
                None => {
                    own(requirement.name())
                        && matches!(requirement.constraint(), Constraint::SameType(_))
                }
            }
        };
        for requirement in context.iter().filter(|r| !own_projection(r)) {
            let Some(index) = generics[..owner_count]
                .iter()
                .position(|g| g == requirement.name())
            else {
                return Err(CheckError::at(
                    func.line(),
                    format!(
                        "'{}' is not a type parameter of this declaration",
                        requirement.name()
                    ),
                ));
            };
            match requirement.constraint() {
                Constraint::Conforms(names) => {
                    for name in names {
                        self.require_bound(name, func.line())?;
                    }
                    let more = self.expanded_bound(names);
                    for name in more {
                        if !bounds[index].contains(&name) {
                            bounds[index].push(name);
                        }
                    }
                }
                Constraint::SameType(_)
                    if func.owner().is_some_and(|o| self.protocols.contains_key(o)) =>
                {
                    return Err(CheckError::at(
                        func.line(),
                        "a same-type requirement on Self is not supported yet",
                    ));
                }
                Constraint::SameType(target) => {
                    let others: Vec<(String, Ty)> = scope_of(&generics)
                        .into_iter()
                        .filter(|(name, _)| name != &generics[index])
                        .collect();
                    let ty = self.resolve_type(target, &others, func.line()).map_err(|_| {
                        CheckError::at(
                            func.line(),
                            "a same-type requirement must name a type that does not mention the constrained parameter",
                        )
                    })?;
                    if fixed.iter().any(|(i, _)| *i == index) {
                        return Err(CheckError::at(
                            func.line(),
                            "a same-type requirement must name one concrete type",
                        ));
                    }
                    fixed.push((index, ty));
                }
            }
        }
        if let (Some(name), false) = (func.owner(), fixed.is_empty()) {
            let args: Vec<Ty> = (0..owner_count)
                .map(|i| {
                    fixed
                        .iter()
                        .find(|(index, _)| *index == i)
                        .map_or(Ty::Param(i), |(_, ty)| *ty)
                })
                .collect();
            owner_ty =
                Some(self.owner_instance(name, args, &generics[..owner_count], func.line())?);
        }
        let mut scope = self.member_scope(
            func.name(),
            func.owner(),
            &generics,
            &bounds,
            &fixed,
            func.line(),
        )?;
        let mut rewrites: Vec<(Ty, Ty)> = Vec::new();
        let mut projected_bounds: Vec<(Ty, Vec<String>)> = Vec::new();
        for requirement in context.iter().filter(|r| own_projection(r)) {
            let Some(target) = scope
                .iter()
                .find(|(name, _)| name == requirement.name())
                .map(|(_, ty)| *ty)
            else {
                return Err(CheckError::at(
                    func.line(),
                    format!(
                        "'{}' is not an associated type of a constraint of this function",
                        requirement.name()
                    ),
                ));
            };
            match requirement.constraint() {
                Constraint::Conforms(names) => {
                    for name in names {
                        self.require_protocol(name, func.line())?;
                    }
                    let expanded = self.expanded_bound(names);
                    if let Ty::Assoc(packed) = target {
                        let (index, ids) = Ty::assoc_parts(packed);
                        for protocol in &expanded {
                            let Some(sig) = self.protocols.get(protocol) else {
                                continue;
                            };
                            for item in sig.associated() {
                                if let Some(id) = self.assoc_id(protocol, item) {
                                    let mut deeper = ids.clone();
                                    deeper.push(id);
                                    self.push_projection(
                                        &mut scope,
                                        &format!("{}.{item}", requirement.name()),
                                        Ty::Param(index),
                                        &deeper,
                                    );
                                }
                            }
                        }
                        let path = format!("{}.Iterator.Element", requirement.name());
                        if expanded.iter().any(|p| p == SEQUENCE)
                            && let Some(element) = scope
                                .iter()
                                .find(|(name, _)| *name == path)
                                .map(|(_, ty)| *ty)
                        {
                            scope.push((format!("{}.Element", requirement.name()), element));
                        }
                    }
                    projected_bounds.push((target, expanded));
                }
                Constraint::SameType(other) => {
                    let to = self.resolve_type(other, &scope, func.line())?;
                    if !protocol_owner
                        && matches!(to, Ty::Param(_))
                        && !requirement.name().contains('.')
                    {
                        return Err(CheckError::at(
                            func.line(),
                            "a same-type requirement between two type parameters of the declaration itself is not supported yet",
                        ));
                    }
                    if to != target {
                        rewrites.push((target, to));
                    }
                }
            }
        }
        Self::apply_rewrites(&mut scope, &rewrites);
        for (ty, _) in &mut projected_bounds {
            *ty = Self::rewritten(*ty, &rewrites);
        }
        let receiver = owner_ty.filter(|_| !func.is_init() && !func.is_static());
        let receiver_param = receiver.map(|ty| match ty {
            Ty::Enum(id) if func.is_mutating() => self.enum_cell(id),
            other => other,
        });
        let mut params: Vec<ParamSig> = receiver_param
            .map(|ty| {
                let receiver = ParamSig::new(None, ty);
                if func.is_mutating() && is_basic(ty) {
                    receiver.as_inout()
                } else {
                    receiver
                }
            })
            .into_iter()
            .collect();
        for p in func.params() {
            let element = self.resolve_type(p.ty(), &scope, func.line())?;
            if p.is_pack() && !packs.iter().any(|(pack, _)| element == Ty::Param(*pack)) {
                return Err(CheckError::at(
                    func.line(),
                    "'repeat each' needs a type parameter pack",
                ));
            }
            let ty = if p.is_variadic() {
                self.array_of(element, func.line())?
            } else {
                element
            };
            params.push(ParamSig {
                label: p.label().map(str::to_string),
                ty,
                inout: p.is_inout(),
                autoclosure: p.is_autoclosure(),
                default: p.default().cloned(),
                variadic: p.is_variadic(),
                pack: p.is_pack(),
            });
        }
        let ret = match (func.ret(), owner_ty) {
            (_, Some(ty)) if func.is_init() => ty,
            (ty, _) => self.resolve_result(ty, &scope, func.line())?,
        };
        let ret = if func.is_failable() {
            self.optional_of(ret)?
        } else {
            ret
        };
        let (ret, thrown) = if func.is_throwing() {
            (self.result_of(ret, func.line())?, Some(ret))
        } else {
            (ret, None)
        };
        let sig = FuncSig {
            thrown,
            generics,
            bounds,
            fixed,
            params,
            ret,
            receiver: receiver.is_some(),
            mutating: func.is_mutating() && !receiver.is_some_and(Ty::is_class),
            rewrites,
            projected_bounds,
            packs,
        };
        if self.funcs.insert(func.name().to_string(), sig).is_some() {
            let kind = if func.is_init() {
                "initializer"
            } else {
                "function"
            };
            return Err(CheckError::at(
                func.line(),
                format!("duplicate {kind} '{}'", func.name()),
            ));
        }
        if let (false, None, Some((base, _))) =
            (func.is_init(), func.owner(), func.name().split_once('('))
        {
            self.overloads
                .entry(base.to_string())
                .or_default()
                .push(func.name().to_string());
        }
        if let (false, false, Some(owner)) = (func.is_init(), func.is_deinit(), func.owner())
            && let Some((base, _)) = func
                .name()
                .strip_prefix(owner)
                .and_then(|rest| rest.strip_prefix('.'))
                .and_then(|member| member.split_once('('))
            && (!base.starts_with('$') || base.ends_with("_subscript"))
        {
            self.overloaded_methods.insert(base.to_string());
        }
        if let (true, Some(owner)) = (func.is_init(), func.owner()) {
            if !func.is_in_extension() {
                self.body_inits.insert(owner.to_string());
            }
            self.inits
                .entry(owner.to_string())
                .or_default()
                .push(func.name().to_string());
        }
        Ok(())
    }
}
