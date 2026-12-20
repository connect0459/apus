use super::*;

impl Parser<'_> {
    pub(super) fn protocol_decl(&mut self, line: u32) -> PResult<ProtocolDecl> {
        let name = self.name()?;
        let mut primary: Vec<String> = Vec::new();
        if self.eat_punct("<") {
            loop {
                primary.push(self.name()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_punct(">")?;
        }
        let mut inherited = Vec::new();
        let mut class_only = false;
        if self.eat_punct(":") {
            loop {
                if self.eat_keyword("class") || self.eat_keyword("AnyObject") {
                    class_only = true;
                } else {
                    inherited.push(self.name()?);
                }
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        let context = if self.eat_keyword("where") {
            self.where_requirements()?
        } else {
            Vec::new()
        };
        self.expect_punct("{")?;
        let mut requirements = Vec::new();
        let mut associated: Vec<String> = Vec::new();
        let mut associated_bounds: Vec<Vec<String>> = Vec::new();
        let mut associated_defaults: Vec<Option<TypeRef>> = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                break;
            }
            if self.eat_keyword("typealias") {
                let (alias, target) = self.type_alias()?;
                self.protocol_aliases.push((alias, target));
                self.end_of_statement()?;
                continue;
            }
            if self.eat_keyword("associatedtype") {
                let item = self.name()?;
                if associated.contains(&item) {
                    return self.fail(&format!("duplicate associated type '{item}'"));
                }
                associated.push(item);
                let mut bound = Vec::new();
                if self.eat_punct(":") {
                    bound.push(self.name()?);
                    while self.eat_punct("&") {
                        bound.push(self.name()?);
                    }
                }
                associated_bounds.push(bound);
                associated_defaults.push(if self.eat_punct("=") {
                    Some(self.type_ref()?)
                } else {
                    None
                });
                self.end_of_statement()?;
                continue;
            }
            let requirement_line = self.line();
            let is_static = self.eat_keyword("static");
            if is_static && self.eat_keyword("subscript") {
                requirements.extend(self.subscript_requirement(requirement_line, true)?);
                self.end_of_statement()?;
                continue;
            }
            if self.eat_keyword("var") {
                requirements.extend(self.property_requirement(requirement_line)?);
                self.end_of_statement()?;
                continue;
            }
            if self.eat_keyword("subscript") {
                requirements.extend(self.subscript_requirement(requirement_line, false)?);
                self.end_of_statement()?;
                continue;
            }
            if self.eat_keyword("init") {
                requirements.push(self.init_requirement(requirement_line)?);
                self.end_of_statement()?;
                continue;
            }
            let mutating = self.eat_keyword("mutating");
            self.expect_keyword("func")?;
            let requirement = self.requirement(requirement_line, is_static)?;
            requirements.push(if mutating {
                requirement.as_mutating()
            } else {
                requirement
            });
            self.end_of_statement()?;
        }
        for requirement in &context {
            let target = requirement
                .name()
                .strip_prefix("Self.")
                .unwrap_or(requirement.name());
            let Constraint::Conforms(protocols) = requirement.constraint() else {
                continue;
            };
            if target == "Self" {
                inherited.extend(protocols.iter().cloned());
            } else if let Some(index) = associated.iter().position(|a| a == target) {
                associated_bounds[index].extend(protocols.iter().cloned());
            }
        }
        if let Some(missing) = primary.iter().find(|p| !associated.contains(p)) {
            return self.fail(&format!(
                "the primary associated type '{missing}' is not declared with 'associatedtype'"
            ));
        }
        self.protocol_aliases.clear();
        Ok(ProtocolDecl::new(line, name, requirements)
            .with_associated(associated)
            .with_associated_bounds(associated_bounds)
            .with_associated_defaults(associated_defaults)
            .with_inherited(inherited, class_only))
    }

    pub(super) fn property_requirement(&mut self, line: u32) -> PResult<Vec<FuncDecl>> {
        let name = self.name()?;
        self.expect_punct(":")?;
        let ty = self.type_ref()?;
        self.expect_punct("{")?;
        let mut readable = false;
        let mut writable = false;
        loop {
            self.eat_keyword("mutating");
            self.eat_keyword("nonmutating");
            if self.eat_keyword("get") {
                readable = true;
            } else if self.eat_keyword("set") {
                writable = true;
            } else {
                break;
            }
        }
        self.expect_punct("}")?;
        if !readable {
            return self.fail("a property requirement needs 'get'");
        }
        let mut found = vec![FuncDecl::new(
            line,
            format!("$get_{name}"),
            Vec::new(),
            Some(ty.clone()),
            Vec::new(),
        )];
        if writable {
            let param = Param::new(None, "newValue".to_string(), ty);
            found.push(
                FuncDecl::new(line, format!("$set_{name}"), vec![param], None, Vec::new())
                    .as_mutating(),
            );
        }
        Ok(found)
    }

    pub(super) fn subscript_requirement(
        &mut self,
        line: u32,
        is_static: bool,
    ) -> PResult<Vec<FuncDecl>> {
        let (getter, setter) = if is_static {
            ("$sget_subscript", "$sset_subscript")
        } else {
            ("$get_subscript", "$set_subscript")
        };
        let (generics, bounds) = self.generic_params()?;
        self.expect_punct("(")?;
        let mut params = Vec::new();
        while !self.is_punct(")") {
            if !params.is_empty() {
                self.expect_punct(",")?;
            }
            let single = self.peek_name().is_some()
                && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
            let param = self.param(params.len())?;
            params.push(if single { param.unlabeled() } else { param });
        }
        self.expect_punct(")")?;
        self.expect_punct("->")?;
        let ty = self.type_ref()?;
        self.expect_punct("{")?;
        let mut readable = false;
        let mut writable = false;
        loop {
            self.eat_keyword("mutating");
            self.eat_keyword("nonmutating");
            if self.eat_keyword("get") {
                readable = true;
            } else if self.eat_keyword("set") {
                writable = true;
            } else {
                break;
            }
        }
        self.expect_punct("}")?;
        if !readable {
            return self.fail("a subscript requirement needs 'get'");
        }
        let mut found = vec![
            FuncDecl::new(
                line,
                getter.to_string(),
                params.clone(),
                Some(ty.clone()),
                Vec::new(),
            )
            .with_generics(generics.clone())
            .with_bounds(bounds.clone()),
        ];
        if writable {
            params.push(Param::new(None, "newValue".to_string(), ty));
            found.push(
                FuncDecl::new(line, setter.to_string(), params, None, Vec::new())
                    .with_generics(generics)
                    .with_bounds(bounds)
                    .as_mutating(),
            );
        }
        Ok(found)
    }

    pub(super) fn init_requirement(&mut self, line: u32) -> PResult<FuncDecl> {
        let failable = self.eat_punct("?");
        self.expect_punct("(")?;
        let mut params = Vec::new();
        while !self.is_punct(")") {
            if !params.is_empty() {
                self.expect_punct(",")?;
            }
            params.push(self.param(params.len())?);
        }
        self.expect_punct(")")?;
        let throwing = self.eat_keyword("throws");
        if self.is_punct("{") {
            return self.fail("a protocol requirement cannot have a body");
        }
        let name = init_shape(&params);
        let decl = FuncDecl::new(line, name, params, None, Vec::new()).as_init();
        let decl = if throwing { decl.as_throwing() } else { decl };
        Ok(if failable { decl.as_failable() } else { decl })
    }

    pub(super) fn requirement(&mut self, line: u32, is_static: bool) -> PResult<FuncDecl> {
        let name = self.name()?;
        let name = if is_static {
            format!("$sfn_{name}")
        } else {
            name
        };
        let (generics, bounds) = self.generic_params()?;
        self.expect_punct("(")?;
        let mut params = Vec::new();
        while !self.is_punct(")") {
            if !params.is_empty() {
                self.expect_punct(",")?;
            }
            params.push(self.param(params.len())?);
        }
        self.expect_punct(")")?;
        let ret = if self.eat_punct("->") {
            Some(self.type_ref()?)
        } else {
            None
        };
        if self.is_punct("{") {
            return self.fail("a protocol requirement cannot have a body");
        }
        Ok(FuncDecl::new(line, name, params, ret, Vec::new())
            .with_generics(generics)
            .with_bounds(bounds))
    }
}
