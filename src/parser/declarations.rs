use super::*;

impl Parser<'_> {
    pub(super) fn alias_decl(&mut self, line: u32) -> PResult<AliasDecl> {
        let name = self.name()?;
        let (generics, bounds) = self.generic_params()?;
        if bounds.iter().any(|bound| !bound.is_empty()) {
            return self.fail("a type alias cannot constrain its type parameters");
        }
        self.expect_punct("=")?;
        let target = self.type_ref()?;
        Ok(AliasDecl::new(line, name, generics, target))
    }

    pub(super) fn type_alias(&mut self) -> PResult<(String, TypeRef)> {
        let name = self.name()?;
        self.expect_punct("=")?;
        Ok((name, self.type_ref()?))
    }

    pub(super) fn class_inheritance(&mut self) -> PResult<(Option<TypeRef>, Vec<String>)> {
        if !self.eat_punct(":") {
            return Ok((None, Vec::new()));
        }
        let superclass = self.type_ref()?;
        let mut names = Vec::new();
        while self.eat_punct(",") {
            names.push(self.name()?);
        }
        Ok((Some(superclass), names))
    }

    pub(super) fn conformance_list(&mut self) -> PResult<Vec<String>> {
        let mut names = Vec::new();
        if self.eat_punct(":") {
            names.push(self.name()?);
            while self.eat_punct(",") {
                names.push(self.name()?);
            }
        }
        Ok(names)
    }

    pub(super) fn extension_decl(&mut self, line: u32) -> PResult<ExtensionDecl> {
        let name = self.name()?;
        if self.is_punct("<") {
            return self.fail("an extension names its type without type arguments");
        }
        let conformances = self.conformance_list()?;
        let requirements = if self.eat_keyword("where") {
            self.where_requirements()?
        } else {
            Vec::new()
        };
        self.expect_punct("{")?;
        let mut aliases = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                break;
            }
            if self.eat_keyword("typealias") {
                aliases.push(self.type_alias()?);
                self.end_of_statement()?;
                continue;
            }
            return self
                .fail("an extension cannot declare stored properties; add methods with 'func'");
        }
        Ok(ExtensionDecl::new(
            line,
            name,
            conformances,
            aliases,
            requirements,
        ))
    }

    pub(super) fn decl(&mut self) -> PResult<Decl> {
        let line = self.line();
        if self.eat_keyword("override") {
            if self.eat_keyword("init") {
                return self.init_decl(line).map(|f| Decl::Func(f.as_override()));
            }
            self.expect_keyword("func")?;
            self.func_decl(line).map(|f| Decl::Func(f.as_override()))
        } else if self.eat_keyword("mutating") {
            self.expect_keyword("func")?;
            self.func_decl(line).map(|f| Decl::Func(f.as_mutating()))
        } else if self.eat_keyword("nonmutating") {
            self.expect_keyword("func")?;
            self.func_decl(line).map(|f| Decl::Func(f.as_nonmutating()))
        } else if self.eat_keyword("init") {
            self.init_decl(line).map(Decl::Func)
        } else if self.eat_keyword("deinit") {
            self.deinit_decl(line).map(Decl::Func)
        } else if self.eat_keyword("func") {
            self.func_decl(line).map(Decl::Func)
        } else if self.eat_keyword("struct") {
            self.struct_decl(line, false).map(Decl::Struct)
        } else if self.eat_keyword("class") {
            self.struct_decl(line, true).map(Decl::Struct)
        } else if self.eat_keyword("enum") {
            self.enum_decl(line).map(Decl::Enum)
        } else if self.eat_keyword("protocol") {
            self.protocol_decl(line).map(Decl::Protocol)
        } else if self.eat_keyword("extension") {
            self.extension_decl(line).map(Decl::Extension)
        } else if self.eat_keyword("typealias") {
            self.alias_decl(line).map(Decl::Alias)
        } else {
            self.fail(
                "expected 'func', 'struct', 'class', 'enum', 'protocol', 'extension' or 'typealias'",
            )
        }
    }

    pub(super) fn with_implicit_return(ret: Option<&TypeRef>, body: Vec<Stmt>) -> Vec<Stmt> {
        let returns_value = ret.is_some_and(|ty| !matches!(ty.name(), "Void" | "()" | "Never"));
        let [only] = body.as_slice() else {
            return body;
        };
        let StmtKind::Expr(expr) = only.kind() else {
            return body;
        };
        let statement_call = matches!(
            expr.kind(),
            ExprKind::Call { callee, .. }
                if matches!(callee.as_str(), "print"
                        | "fatalError"
                        | "preconditionFailure"
                        | "assert"
                        | "precondition")
        );
        if !returns_value || statement_call {
            return body;
        }
        vec![Stmt::new(only.line(), StmtKind::Return(Some(expr.clone())))]
    }

    pub(super) fn func_decl(&mut self, line: u32) -> PResult<FuncDecl> {
        let name = self.name()?;
        let (generics, bounds) = self.generic_params_with_packs()?;
        let packs = std::mem::take(&mut self.packs);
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
        if self.is_keyword("rethrows") {
            return self.fail("'rethrows' is not supported yet");
        }
        let ret = if self.eat_punct("->") {
            Some(self.type_ref()?)
        } else {
            None
        };
        let mut bounds = bounds;
        let context = self.where_clause(&generics, &mut bounds)?;
        let outer = self
            .function_name
            .replace(Self::display_name(&name, &params));
        let body = if self.header_only {
            self.pos = self.tokens.len();
            Ok(Vec::new())
        } else {
            self.block()
        };
        self.function_name = outer;
        let body = body?;
        let setter = name.starts_with("$set_")
            || name.starts_with("$modify_")
            || name.starts_with("$willSet_")
            || name.starts_with("$didSet_");
        let body = Self::with_implicit_return(ret.as_ref(), body);
        let decl = FuncDecl::new(line, name, params, ret, body)
            .with_generics(generics)
            .with_bounds(bounds)
            .with_context(context)
            .with_packs(packs);
        let decl = if throwing { decl.as_throwing() } else { decl };
        Ok(if setter { decl.as_mutating() } else { decl })
    }

    fn display_name(name: &str, params: &[Param]) -> String {
        let shown = [
            "$get_",
            "$set_",
            "$modify_",
            "$willSet_",
            "$didSet_",
            "$read_",
        ]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix));
        if let Some(property) = shown {
            return property.to_string();
        }
        if name.starts_with(crate::items::TOP_LEVEL) {
            return "main".to_string();
        }
        let name = name.strip_prefix("$sfn_").unwrap_or(name);
        let labels: String = params
            .iter()
            .map(|p| format!("{}:", p.label().unwrap_or("_")))
            .collect();
        format!("{name}({labels})")
    }

    pub(super) fn deinit_decl(&mut self, line: u32) -> PResult<FuncDecl> {
        let body = if self.header_only {
            self.pos = self.tokens.len();
            Vec::new()
        } else {
            self.block()?
        };
        Ok(FuncDecl::new(line, "deinit".to_string(), Vec::new(), None, body).as_deinit())
    }

    pub(super) fn init_decl(&mut self, line: u32) -> PResult<FuncDecl> {
        let failable = self.eat_punct("?");
        let (generics, mut bounds) = self.generic_params()?;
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
        let context = self.where_clause(&generics, &mut bounds)?;
        let outer = self
            .function_name
            .replace(Self::display_name("init", &params));
        let body = if self.header_only {
            self.pos = self.tokens.len();
            Ok(Vec::new())
        } else {
            self.block()
        };
        self.function_name = outer;
        let body = body?;
        let decl = FuncDecl::new(line, "init".to_string(), params, None, body)
            .with_generics(generics)
            .with_bounds(bounds)
            .with_context(context)
            .as_init();
        let decl = if throwing { decl.as_throwing() } else { decl };
        Ok(if failable { decl.as_failable() } else { decl })
    }

    pub(super) fn param(&mut self, position: usize) -> PResult<Param> {
        let first = match self.peek() {
            Some(Token::Ident(s)) if s == "_" => {
                self.pos += 1;
                None
            }
            Some(Token::Ident(s))
                if KEYWORDS.contains(&s.as_str()) && self.peek_at(1).is_some_and(is_name) =>
            {
                let label = s.clone();
                self.pos += 1;
                Some(label)
            }
            _ => Some(self.name()?),
        };
        let (label, name) = match (first, self.peek_name().is_some()) {
            (first, true) => (first, self.name()?),
            (Some(n), false) => (Some(n.clone()), n),
            (None, false) if self.is_punct(":") => (None, format!("$unnamed{position}")),
            (None, false) => return self.fail("expected a parameter name after '_'"),
        };
        self.expect_punct(":")?;
        while matches!(self.peek(), Some(Token::Ident(w)) if matches!(w.as_str(), "__owned" | "__shared"))
        {
            self.pos += 1;
        }
        let inout = matches!(self.peek(), Some(Token::Ident(w)) if w == "inout")
            && !matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "," || p == ")");
        if inout {
            self.pos += 1;
        }
        let autoclosure = matches!(self.peek(), Some(Token::Ident(w)) if w == "@autoclosure");
        if autoclosure {
            self.pos += 1;
        }
        let pack = self.is_keyword("repeat")
            && matches!(self.peek_at(1), Some(Token::Ident(w)) if w == "each");
        if pack {
            self.pos += 2;
        }
        let ty = self.type_ref()?;
        let variadic = self.eat_punct("...");
        let mut param = Param::new(label, name, ty);
        if pack {
            param = param.as_pack();
        }
        if autoclosure {
            param = param.as_autoclosure();
        }
        if variadic {
            if inout {
                return self.fail("an inout parameter cannot be variadic");
            }
            param = param.as_variadic();
        }
        if self.eat_punct("=") {
            param = param.with_default(self.expr()?);
        }
        Ok(if inout { param.as_inout() } else { param })
    }

    pub(super) fn struct_decl(&mut self, line: u32, class: bool) -> PResult<StructDecl> {
        let name = self.name()?;
        let (generics, mut bounds) = self.generic_params()?;
        let (superclass, inherited) = if class {
            self.class_inheritance()?
        } else {
            (None, self.conformance_list()?)
        };
        let (fixed, context): (Vec<WhereRequirement>, Vec<WhereRequirement>) = self
            .where_clause(&generics, &mut bounds)?
            .into_iter()
            .partition(|r| generics.iter().any(|g| g == r.name()));
        self.reject_context(&context)?;
        self.expect_punct("{")?;
        let mut fields = Vec::new();
        let mut aliases = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                break;
            }
            if self.eat_keyword("typealias") {
                aliases.push(self.type_alias()?);
                self.end_of_statement()?;
                continue;
            }
            if self.is_keyword("static") {
                return self.fail("a static stored property or method is not supported yet");
            }
            let mut unowned = false;
            let mut weak = false;
            loop {
                if self.eat_keyword("unowned") {
                    self.unowned_safety()?;
                    unowned = true;
                } else if self.eat_keyword("weak") {
                    weak = true;
                } else {
                    break;
                }
            }
            if weak && !class {
                return self.fail("'weak' applies only to a member of a class");
            }
            if weak && unowned {
                return self.fail("a member cannot be both 'weak' and 'unowned'");
            }
            let mutable = if self.eat_keyword("var") {
                true
            } else if self.eat_keyword("let") {
                false
            } else {
                return self.fail("expected 'var' or 'let' in a struct or class body");
            };
            let mut names = vec![self.name()?];
            while self.eat_punct(",") {
                names.push(self.name()?);
            }
            let declared = if self.is_punct("=") {
                None
            } else {
                self.expect_punct(":")?;
                Some(self.type_ref()?)
            };
            let default = if self.eat_punct("=") {
                Some(self.expr()?)
            } else {
                None
            };
            let implicit_nil = default.is_none()
                && mutable
                && declared.as_ref().is_some_and(|ty| ty.name() == "Optional");
            let default = if implicit_nil {
                Some(Expr::new(self.line(), ExprKind::Nil))
            } else {
                default
            };
            if default.is_some() && !implicit_nil && names.len() > 1 {
                return self.fail("a member with a default value is declared with one name");
            }
            let ty = match (declared, &default) {
                (Some(ty), _) => ty,
                (None, Some(value)) => match value.kind() {
                    ExprKind::Int(_) => TypeRef::from("Int"),
                    ExprKind::Bool(_) => TypeRef::from("Bool"),
                    ExprKind::Str(_) => TypeRef::from("String"),
                    other => match constructed_type(other) {
                        Some(ty) => ty,
                        None => {
                            return self.fail(&format!("give the member '{}' a type", names[0]));
                        }
                    },
                },
                (None, None) => return self.fail("expected ':'"),
            };
            for field_name in names {
                let field = Field::new(field_name, mutable, ty.clone());
                let field = match &default {
                    Some(value) => field.with_default(value.clone()),
                    None => field,
                };
                let field = if unowned { field.as_unowned() } else { field };
                fields.push(if weak { field.as_weak() } else { field });
            }
            self.end_of_statement()?;
        }
        let decl = StructDecl::new(line, name, fields)
            .with_generics(generics)
            .with_bounds(bounds)
            .with_context(fixed)
            .with_conformances(inherited)
            .with_aliases(aliases);
        let decl = match superclass {
            Some(superclass) => decl.with_superclass(superclass),
            None => decl,
        };
        Ok(if class { decl.as_class() } else { decl })
    }

    pub(super) fn enum_decl(&mut self, line: u32) -> PResult<EnumDecl> {
        let name = self.name()?;
        let (generics, mut bounds) = self.generic_params()?;
        let mut conformances = self.conformance_list()?;
        if conformances
            .first()
            .is_some_and(|first| matches!(first.as_str(), "Int" | "String"))
        {
            conformances.remove(0);
        }
        let context = self.where_clause(&generics, &mut bounds)?;
        self.reject_context(&context)?;
        self.expect_punct("{")?;
        let mut cases = Vec::new();
        let mut aliases = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                break;
            }
            if self.eat_keyword("typealias") {
                aliases.push(self.type_alias()?);
                self.end_of_statement()?;
                continue;
            }
            self.expect_keyword("case")?;
            cases.push(self.enum_case_decl()?);
            while self.eat_punct(",") {
                cases.push(self.enum_case_decl()?);
            }
            self.end_of_statement()?;
        }
        Ok(EnumDecl::new(line, name, cases)
            .with_generics(generics)
            .with_bounds(bounds)
            .with_conformances(conformances)
            .with_aliases(aliases))
    }

    pub(super) fn payload_label(&mut self) -> PResult<Option<String>> {
        let labeled = self.peek_name().is_some()
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
        if !labeled {
            return Ok(None);
        }
        let label = self.name()?;
        self.expect_punct(":")?;
        Ok(Some(label))
    }

    pub(super) fn enum_case_decl(&mut self) -> PResult<EnumCaseDecl> {
        let name = self.name()?;
        let mut payload = Vec::new();
        let mut labels = Vec::new();
        if self.eat_punct("(") {
            loop {
                labels.push(self.payload_label()?);
                payload.push(self.type_ref()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_punct(")")?;
        }
        Ok(EnumCaseDecl::new(name, payload).with_labels(labels))
    }
}

fn constructed_type(kind: &ExprKind) -> Option<TypeRef> {
    let starts_uppercase = |name: &str| name.chars().next().is_some_and(char::is_uppercase);
    match kind {
        ExprKind::Call { callee, .. } if starts_uppercase(callee) => {
            Some(TypeRef::from(callee.as_str()))
        }
        ExprKind::GenericCall {
            callee, type_args, ..
        } if starts_uppercase(callee) => Some(TypeRef::new(callee.clone(), type_args.clone())),
        ExprKind::TypeCall { ty, .. } => Some(ty.clone()),
        _ => None,
    }
}
