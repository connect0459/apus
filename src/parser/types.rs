use super::*;

impl Parser<'_> {
    pub(super) fn function_type(&mut self) -> PResult<TypeRef> {
        self.expect_punct("(")?;
        self.enter()?;
        let mut parts = Vec::new();
        let mut labels = Vec::new();
        while !self.is_punct(")") {
            if !parts.is_empty() {
                self.expect_punct(",")?;
            }
            let labeled = self.peek_name().is_some()
                && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
            let ignored = self.is_keyword("_")
                && (matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":")
                    || (self.peek_at(1).is_some_and(is_name)
                        && matches!(self.peek_at(2), Some(Token::Punct(p)) if p == ":")));
            if labeled {
                labels.push(Some(self.name()?));
                self.expect_punct(":")?;
            } else if ignored {
                self.pos += 1;
                if !self.is_punct(":") {
                    self.pos += 1;
                }
                self.expect_punct(":")?;
                labels.push(None);
            } else {
                labels.push(None);
            }
            parts.push(self.parameter_type_ref()?);
        }
        self.leave();
        self.expect_punct(")")?;
        if self.is_keyword("throws")
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "->")
        {
            self.pos += 1;
            return self.throwing_function_type(parts);
        }
        if !self.is_punct("->") && parts.is_empty() {
            return Ok(TypeRef::from("Void"));
        }
        if !self.is_punct("->") && parts.len() == 1 && labels[0].is_none() {
            return Ok(parts.remove(0));
        }
        if !self.is_punct("->") && (2..=MAX_TUPLE).contains(&parts.len()) {
            return Ok(TypeRef::new(tuple_type_name(parts.len(), &labels), parts));
        }
        self.expect_punct("->")?;
        parts.push(self.type_ref()?);
        Ok(TypeRef::new("->".to_string(), parts))
    }

    fn throwing_function_type(&mut self, mut parts: Vec<TypeRef>) -> PResult<TypeRef> {
        self.expect_punct("->")?;
        parts.push(self.type_ref()?);
        Ok(TypeRef::new("->throws".to_string(), parts))
    }

    pub(super) fn parameter_type_ref(&mut self) -> PResult<TypeRef> {
        while matches!(self.peek(), Some(Token::Ident(w)) if matches!(w.as_str(), "__owned" | "__shared"))
        {
            self.pos += 1;
        }
        if self.eat_keyword("inout") {
            return Ok(TypeRef::new("inout".to_string(), vec![self.type_ref()?]));
        }
        self.type_ref()
    }

    pub(super) fn type_ref(&mut self) -> PResult<TypeRef> {
        let ty = self.type_ref_written()?;
        Ok(self.with_protocol_aliases(ty))
    }

    fn with_protocol_aliases(&self, ty: TypeRef) -> TypeRef {
        if self.protocol_aliases.is_empty() {
            return ty;
        }
        if ty.args().is_empty()
            && let Some((_, target)) = self.protocol_aliases.iter().find(|(n, _)| n == ty.name())
        {
            return target.clone();
        }
        let args = ty
            .args()
            .iter()
            .map(|a| self.with_protocol_aliases(a.clone()))
            .collect();
        TypeRef::new(ty.name().to_string(), args)
    }

    fn type_ref_written(&mut self) -> PResult<TypeRef> {
        if self.is_keyword("any") && self.peek_at(1).is_some_and(is_name) {
            self.pos += 1;
        }
        let mut ty = if self.is_punct("(") {
            self.function_type()?
        } else if self.eat_punct("[") {
            self.enter()?;
            let element = self.type_ref();
            let value = match &element {
                Ok(_) if self.eat_punct(":") => Some(self.type_ref()),
                _ => None,
            };
            self.leave();
            let element = element?;
            self.expect_punct("]")?;
            match value {
                Some(value) => TypeRef::new("Dictionary".to_string(), vec![element, value?]),
                None => TypeRef::new("Array".to_string(), vec![element]),
            }
        } else {
            let mut name = self.name()?;
            while self.is_punct(".")
                && !self.on_new_line_before_dot()
                && !matches!(self.peek_at(1), Some(Token::Ident(w)) if w == "Type")
            {
                self.pos += 1;
                name = format!("{name}.{}", self.name()?);
            }
            let mut args = if self.is_punct("<") {
                self.type_args()?
            } else {
                Vec::new()
            };
            while !args.is_empty()
                && self.is_punct(".")
                && !self.on_new_line_before_dot()
                && matches!(self.peek_at(1), Some(Token::Ident(w)) if w != "Type")
            {
                self.pos += 1;
                name = format!("{name}.{}", self.name()?);
                if self.is_punct("<") {
                    args.extend(self.type_args()?);
                }
            }
            if name == "KeyPath" && args.len() == 2 {
                TypeRef::new("->".to_string(), args)
            } else {
                TypeRef::new(name, args)
            }
        };
        if self.is_punct("&") && self.peek_at(1).is_some_and(is_name) {
            let mut members = vec![ty.name().to_string()];
            while self.is_punct("&") && self.peek_at(1).is_some_and(is_name) {
                self.pos += 1;
                members.push(self.name()?);
                if self.is_punct("<") {
                    self.type_args()?;
                }
            }
            ty = TypeRef::from(composition_name(&members).as_str());
        }
        loop {
            if self.is_punct(".") && matches!(self.peek_at(1), Some(Token::Ident(w)) if w == "Type")
            {
                self.pos += 2;
                ty = TypeRef::new("$Meta".to_string(), vec![ty]);
                continue;
            }
            if !(self.eat_punct("?") || self.eat_punct("!")) {
                break;
            }
            ty = TypeRef::new("Optional".to_string(), vec![ty]);
        }
        Ok(ty)
    }

    pub(super) fn type_args(&mut self) -> PResult<Vec<TypeRef>> {
        self.expect_punct("<")?;
        self.enter()?;
        let mut args = vec![self.type_ref()?];
        while self.eat_punct(",") {
            args.push(self.type_ref()?);
        }
        self.leave();
        self.expect_punct(">")?;
        Ok(args)
    }

    pub(super) fn generic_params(&mut self) -> PResult<(Vec<String>, Vec<Vec<String>>)> {
        let params = self.generic_params_with_packs()?;
        if !std::mem::take(&mut self.packs).is_empty() {
            return self.fail("parameter packs are only supported on functions yet");
        }
        Ok(params)
    }

    pub(super) fn generic_params_with_packs(&mut self) -> PResult<(Vec<String>, Vec<Vec<String>>)> {
        self.packs.clear();
        if !self.eat_punct("<") {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut names = Vec::new();
        let mut bounds = Vec::new();
        loop {
            let pack = self.is_keyword("each") && self.peek_at(1).is_some_and(is_name);
            if pack {
                self.pos += 1;
            }
            let name = self.name()?;
            if pack {
                self.packs.push(name.clone());
            }
            if names.contains(&name) {
                return self.fail("duplicate generic parameter");
            }
            names.push(name);
            let mut bound = Vec::new();
            if self.eat_punct(":") {
                bound.push(self.name()?);
                while self.eat_punct("&") {
                    bound.push(self.name()?);
                }
            }
            bounds.push(bound);
            if !self.eat_punct(",") {
                break;
            }
        }
        self.expect_punct(">")?;
        Ok((names, bounds))
    }

    pub(super) fn where_requirements(&mut self) -> PResult<Vec<WhereRequirement>> {
        let mut found = Vec::new();
        loop {
            let mut name = self.name()?;
            while self.eat_punct(".") {
                name = format!("{name}.{}", self.name()?);
            }
            if self.eat_punct("==") {
                let ty = self.type_ref()?;
                found.push(WhereRequirement::new(name, Constraint::SameType(ty)));
            } else {
                self.expect_punct(":")?;
                let mut protocols = vec![self.name()?];
                while self.eat_punct("&") {
                    protocols.push(self.name()?);
                }
                found.push(WhereRequirement::new(name, Constraint::Conforms(protocols)));
            }
            if !self.eat_punct(",") {
                return Ok(found);
            }
        }
    }

    pub(super) fn where_clause(
        &mut self,
        generics: &[String],
        bounds: &mut Vec<Vec<String>>,
    ) -> PResult<Vec<WhereRequirement>> {
        if !self.eat_keyword("where") {
            return Ok(Vec::new());
        }
        bounds.resize(generics.len(), Vec::new());
        let mut context = Vec::new();
        for requirement in self.where_requirements()? {
            let own = generics.iter().position(|g| g == requirement.name());
            match (own, requirement.constraint()) {
                (Some(index), Constraint::Conforms(protocols)) => {
                    bounds[index].extend(protocols.iter().cloned());
                }
                (Some(_), Constraint::SameType(_)) => context.push(requirement),
                (None, _) => context.push(requirement),
            }
        }
        Ok(context)
    }

    pub(super) fn reject_context(&self, context: &[WhereRequirement]) -> PResult<()> {
        match context.first() {
            Some(requirement) => self.fail(&format!(
                "'{}' is not a type parameter of this declaration",
                requirement.name()
            )),
            None => Ok(()),
        }
    }
}
