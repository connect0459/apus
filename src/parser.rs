use crate::ast::*;
use crate::items::{POSTFIX_KEY, operator_call_name};
use crate::lexer::{Assoc, OperatorToken, Piece, Spanned, TERNARY, Token};
use crate::limits::{MAX_DEPTH, MAX_NESTING};

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    line: u32,
    message: String,
}

impl ParseError {
    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

type PResult<T> = Result<T, ParseError>;

const KEYWORDS: [&str; 39] = [
    "throws",
    "throw",
    "try",
    "do",
    "catch",
    "defer",
    "func",
    "struct",
    "class",
    "enum",
    "init",
    "mutating",
    "nonmutating",
    "override",
    "deinit",
    "unowned",
    "weak",
    "nil",
    "guard",
    "as",
    "is",
    "case",
    "switch",
    "default",
    "var",
    "let",
    "if",
    "else",
    "while",
    "for",
    "in",
    "return",
    "break",
    "continue",
    "protocol",
    "associatedtype",
    "typealias",
    "true",
    "false",
];

fn is_name(token: &Token) -> bool {
    matches!(token, Token::Ident(s) if !KEYWORDS.contains(&s.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum LevelKind {
    Ops(usize),
    Coalesce,
    Cast,
    Range,
    Custom,
}

#[derive(Debug, Clone, Copy)]
struct Level {
    rank: i32,
    kind: LevelKind,
}

const BUILTIN_LEVELS: [Level; 9] = [
    Level {
        rank: 1000,
        kind: LevelKind::Ops(0),
    },
    Level {
        rank: 2000,
        kind: LevelKind::Ops(1),
    },
    Level {
        rank: 3000,
        kind: LevelKind::Ops(2),
    },
    Level {
        rank: 4000,
        kind: LevelKind::Coalesce,
    },
    Level {
        rank: 5000,
        kind: LevelKind::Cast,
    },
    Level {
        rank: 6000,
        kind: LevelKind::Range,
    },
    Level {
        rank: 7000,
        kind: LevelKind::Ops(3),
    },
    Level {
        rank: 8000,
        kind: LevelKind::Ops(4),
    },
    Level {
        rank: 9000,
        kind: LevelKind::Ops(5),
    },
];

fn collect_ranks(tokens: &[Spanned], ranks: &mut Vec<i32>) {
    for spanned in tokens {
        match spanned.token() {
            Token::Operator(op) if op.is_infix() => {
                if !ranks.contains(&op.rank()) {
                    ranks.push(op.rank());
                }
            }
            Token::Interp(pieces) => {
                for piece in pieces {
                    if let Piece::Code(code) = piece {
                        collect_ranks(code, ranks);
                    }
                }
            }
            _ => {}
        }
    }
}

fn levels_for(tokens: &[Spanned]) -> Vec<Level> {
    let mut ranks = Vec::new();
    collect_ranks(tokens, &mut ranks);
    let mut levels = BUILTIN_LEVELS.to_vec();
    ranks.sort_unstable();
    for rank in ranks {
        let joins = levels
            .iter()
            .any(|l| l.rank == rank && matches!(l.kind, LevelKind::Ops(_)));
        if joins {
            continue;
        }
        let at = levels
            .iter()
            .position(|l| l.rank > rank)
            .unwrap_or(levels.len());
        levels.insert(
            at,
            Level {
                rank,
                kind: LevelKind::Custom,
            },
        );
    }
    levels
}

const BINARY_LEVELS: [&[(&str, BinOp)]; 6] = [
    &[("||", BinOp::Or)],
    &[("&&", BinOp::And)],
    &[
        ("==", BinOp::Eq),
        ("!=", BinOp::Ne),
        ("===", BinOp::Is),
        ("!==", BinOp::IsNot),
        ("<=", BinOp::Le),
        (">=", BinOp::Ge),
        ("<", BinOp::Lt),
        (">", BinOp::Gt),
    ],
    &[
        ("+", BinOp::Add),
        ("-", BinOp::Sub),
        ("|", BinOp::BitOr),
        ("^", BinOp::BitXor),
    ],
    &[
        ("*", BinOp::Mul),
        ("/", BinOp::Div),
        ("%", BinOp::Rem),
        ("&", BinOp::BitAnd),
    ],
    &[("<<", BinOp::Shl), (">>", BinOp::Shr)],
];

const ASSIGN_OPS: [(&str, Option<BinOp>); 11] = [
    ("=", None),
    ("+=", Some(BinOp::Add)),
    ("-=", Some(BinOp::Sub)),
    ("*=", Some(BinOp::Mul)),
    ("/=", Some(BinOp::Div)),
    ("%=", Some(BinOp::Rem)),
    ("&=", Some(BinOp::BitAnd)),
    ("|=", Some(BinOp::BitOr)),
    ("^=", Some(BinOp::BitXor)),
    ("<<=", Some(BinOp::Shl)),
    (">>=", Some(BinOp::Shr)),
];

fn operator_function(text: &str) -> Option<BinOp> {
    Some(match text {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "%" => BinOp::Rem,
        "<" => BinOp::Lt,
        ">" => BinOp::Gt,
        "<=" => BinOp::Le,
        ">=" => BinOp::Ge,
        "==" => BinOp::Eq,
        "!=" => BinOp::Ne,
        "&&" => BinOp::And,
        "||" => BinOp::Or,
        "&" => BinOp::BitAnd,
        "|" => BinOp::BitOr,
        "^" => BinOp::BitXor,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        _ => return None,
    })
}

pub fn expr_as_type(expr: &Expr) -> Option<TypeRef> {
    match expr.kind() {
        ExprKind::Ident(name) => Some(TypeRef::from(name.as_str())),
        ExprKind::GenericName { name, type_args } => {
            Some(TypeRef::new(name.clone(), type_args.clone()))
        }
        ExprKind::Tuple(items, labels) => {
            let parts: Option<Vec<TypeRef>> = items.iter().map(expr_as_type).collect();
            Some(TypeRef::new(tuple_type_name(items.len(), labels), parts?))
        }
        ExprKind::ArrayLiteral(items) => match items.as_slice() {
            [element] => Some(TypeRef::new(
                "Array".to_string(),
                vec![expr_as_type(element)?],
            )),
            _ => None,
        },
        ExprKind::DictLiteral(pairs) => match pairs.as_slice() {
            [(key, value)] => Some(TypeRef::new(
                "Dictionary".to_string(),
                vec![expr_as_type(key)?, expr_as_type(value)?],
            )),
            _ => None,
        },
        _ => None,
    }
}

pub fn parse_item(tokens: &[Spanned]) -> PResult<Decl> {
    parse_with(tokens, false)
}

pub fn parse_signature(tokens: &[Spanned]) -> PResult<Decl> {
    parse_with(tokens, true)
}

fn parse_with(tokens: &[Spanned], header_only: bool) -> PResult<Decl> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        header_only,
        nesting: 0,
        depth: 0,
        no_trailing: false,
        levels: levels_for(tokens),
    };
    let decl = parser.decl()?;
    match parser.tokens.get(parser.pos) {
        Some(t) => Err(ParseError {
            line: t.line(),
            message: "unexpected token after the end of the item".to_string(),
        }),
        None => Ok(decl),
    }
}

struct Parser<'a> {
    tokens: &'a [Spanned],
    pos: usize,
    header_only: bool,
    nesting: usize,
    depth: usize,
    no_trailing: bool,
    levels: Vec<Level>,
}

impl Parser<'_> {
    fn enter(&mut self) -> PResult<()> {
        self.nesting += 1;
        if self.nesting > MAX_NESTING {
            return self.fail(&format!(
                "structure nesting level exceeded maximum of {MAX_NESTING}"
            ));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.nesting -= 1;
    }

    fn check_depth(&self, expression: usize) -> PResult<()> {
        if self.depth + expression > MAX_DEPTH {
            return self.fail(&format!(
                "nesting depth exceeded the maximum of {MAX_DEPTH}"
            ));
        }
        Ok(())
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(Spanned::token)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset).map(Spanned::token)
    }

    fn line(&self) -> u32 {
        self.tokens
            .get(self.pos)
            .or_else(|| self.tokens.last())
            .map_or(1, |t| t.line())
    }

    fn fail<T>(&self, message: &str) -> PResult<T> {
        Err(ParseError {
            line: self.line(),
            message: message.to_string(),
        })
    }

    fn on_same_line(&self) -> bool {
        match (
            self.pos.checked_sub(1).and_then(|i| self.tokens.get(i)),
            self.tokens.get(self.pos),
        ) {
            (Some(prev), Some(cur)) => prev.line() == cur.line(),
            _ => false,
        }
    }

    fn previous_is_closing_brace(&self) -> bool {
        self.pos
            .checked_sub(1)
            .and_then(|i| self.tokens.get(i))
            .is_some_and(|t| *t.token() == Token::Punct("}".to_string()))
    }

    fn is_punct(&self, p: &str) -> bool {
        matches!(self.peek(), Some(Token::Punct(s)) if s == p)
    }

    fn is_keyword(&self, k: &str) -> bool {
        matches!(self.peek(), Some(Token::Ident(s)) if s == k)
    }

    fn eat_punct(&mut self, p: &str) -> bool {
        let found = self.is_punct(p);
        if found {
            self.pos += 1;
        }
        found
    }

    fn eat_keyword(&mut self, k: &str) -> bool {
        let found = self.is_keyword(k);
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect_punct(&mut self, p: &str) -> PResult<()> {
        if self.eat_punct(p) {
            Ok(())
        } else {
            self.fail(&format!("expected '{p}'"))
        }
    }

    fn expect_keyword(&mut self, k: &str) -> PResult<()> {
        if self.eat_keyword(k) {
            Ok(())
        } else {
            self.fail(&format!("expected '{k}'"))
        }
    }

    fn peek_name(&self) -> Option<&str> {
        match self.peek() {
            Some(Token::Ident(s)) if !KEYWORDS.contains(&s.as_str()) => Some(s),
            _ => None,
        }
    }

    fn peek_word(&self) -> Option<&str> {
        match self.peek() {
            Some(Token::Ident(s)) => Some(s),
            _ => None,
        }
    }

    fn name(&mut self) -> PResult<String> {
        match self.peek_name().map(str::to_string) {
            Some(n) => {
                self.pos += 1;
                Ok(n)
            }
            None => self.fail("expected a name"),
        }
    }

    fn on_new_line_before_dot(&self) -> bool {
        !self.on_same_line()
    }

    fn function_type(&mut self) -> PResult<TypeRef> {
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
            parts.push(self.type_ref()?);
        }
        self.leave();
        self.expect_punct(")")?;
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

    fn type_ref(&mut self) -> PResult<TypeRef> {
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
            TypeRef::new(name, args)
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
            let wraps = if self.eat_punct("??") {
                2
            } else if self.eat_punct("?") {
                1
            } else {
                break;
            };
            for _ in 0..wraps {
                ty = TypeRef::new("Optional".to_string(), vec![ty]);
            }
        }
        Ok(ty)
    }

    fn type_args(&mut self) -> PResult<Vec<TypeRef>> {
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

    fn generic_params(&mut self) -> PResult<(Vec<String>, Vec<Vec<String>>)> {
        if !self.eat_punct("<") {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut names = Vec::new();
        let mut bounds = Vec::new();
        loop {
            let name = self.name()?;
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

    fn where_requirements(&mut self) -> PResult<Vec<WhereRequirement>> {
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

    fn where_clause(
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
                (Some(_), Constraint::SameType(_)) => {
                    return self.fail(
                        "a same-type requirement on a type parameter of the declaration itself is not supported yet",
                    );
                }
                (None, _) => context.push(requirement),
            }
        }
        Ok(context)
    }

    fn reject_context(&self, context: &[WhereRequirement]) -> PResult<()> {
        match context.first() {
            Some(requirement) => self.fail(&format!(
                "'{}' is not a type parameter of this declaration",
                requirement.name()
            )),
            None => Ok(()),
        }
    }

    fn alias_decl(&mut self, line: u32) -> PResult<AliasDecl> {
        let name = self.name()?;
        let (generics, bounds) = self.generic_params()?;
        if bounds.iter().any(|bound| !bound.is_empty()) {
            return self.fail("a type alias cannot constrain its type parameters");
        }
        self.expect_punct("=")?;
        let target = self.type_ref()?;
        Ok(AliasDecl::new(line, name, generics, target))
    }

    fn type_alias(&mut self) -> PResult<(String, TypeRef)> {
        let name = self.name()?;
        self.expect_punct("=")?;
        Ok((name, self.type_ref()?))
    }

    fn class_inheritance(&mut self) -> PResult<(Option<TypeRef>, Vec<String>)> {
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

    fn conformance_list(&mut self) -> PResult<Vec<String>> {
        let mut names = Vec::new();
        if self.eat_punct(":") {
            names.push(self.name()?);
            while self.eat_punct(",") {
                names.push(self.name()?);
            }
        }
        Ok(names)
    }

    fn extension_decl(&mut self, line: u32) -> PResult<ExtensionDecl> {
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

    fn protocol_decl(&mut self, line: u32) -> PResult<ProtocolDecl> {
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
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                break;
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
                self.end_of_statement()?;
                continue;
            }
            let requirement_line = self.line();
            if self.eat_keyword("var") {
                requirements.extend(self.property_requirement(requirement_line)?);
                self.end_of_statement()?;
                continue;
            }
            if self.eat_keyword("subscript") {
                requirements.extend(self.subscript_requirement(requirement_line)?);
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
            let requirement = self.requirement(requirement_line)?;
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
        Ok(ProtocolDecl::new(line, name, requirements)
            .with_associated(associated)
            .with_associated_bounds(associated_bounds)
            .with_inherited(inherited, class_only))
    }

    fn property_requirement(&mut self, line: u32) -> PResult<Vec<FuncDecl>> {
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

    fn subscript_requirement(&mut self, line: u32) -> PResult<Vec<FuncDecl>> {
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
        let mut found = vec![FuncDecl::new(
            line,
            "$get_subscript".to_string(),
            params.clone(),
            Some(ty.clone()),
            Vec::new(),
        )];
        if writable {
            params.push(Param::new(None, "newValue".to_string(), ty));
            found.push(
                FuncDecl::new(line, "$set_subscript".to_string(), params, None, Vec::new())
                    .as_mutating(),
            );
        }
        Ok(found)
    }

    fn init_requirement(&mut self, line: u32) -> PResult<FuncDecl> {
        self.expect_punct("(")?;
        let mut params = Vec::new();
        while !self.is_punct(")") {
            if !params.is_empty() {
                self.expect_punct(",")?;
            }
            params.push(self.param(params.len())?);
        }
        self.expect_punct(")")?;
        if self.is_punct("{") {
            return self.fail("a protocol requirement cannot have a body");
        }
        let name = init_shape(&params);
        Ok(FuncDecl::new(line, name, params, None, Vec::new()).as_init())
    }

    fn requirement(&mut self, line: u32) -> PResult<FuncDecl> {
        let name = self.name()?;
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
        Ok(FuncDecl::new(line, name, params, ret, Vec::new()))
    }

    fn decl(&mut self) -> PResult<Decl> {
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

    fn with_implicit_return(ret: Option<&TypeRef>, body: Vec<Stmt>) -> Vec<Stmt> {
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
                if matches!(callee.as_str(), "print" | "fatalError" | "assert" | "precondition")
        );
        if !returns_value || statement_call {
            return body;
        }
        vec![Stmt::new(only.line(), StmtKind::Return(Some(expr.clone())))]
    }

    fn func_decl(&mut self, line: u32) -> PResult<FuncDecl> {
        let name = self.name()?;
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
        let body = if self.header_only {
            self.pos = self.tokens.len();
            Vec::new()
        } else {
            self.block()?
        };
        let setter = name.starts_with("$set_")
            || name.starts_with("$modify_")
            || name.starts_with("$willSet_")
            || name.starts_with("$didSet_");
        let body = Self::with_implicit_return(ret.as_ref(), body);
        let decl = FuncDecl::new(line, name, params, ret, body)
            .with_generics(generics)
            .with_bounds(bounds)
            .with_context(context);
        let decl = if throwing { decl.as_throwing() } else { decl };
        Ok(if setter { decl.as_mutating() } else { decl })
    }

    fn deinit_decl(&mut self, line: u32) -> PResult<FuncDecl> {
        let body = if self.header_only {
            self.pos = self.tokens.len();
            Vec::new()
        } else {
            self.block()?
        };
        Ok(FuncDecl::new(line, "deinit".to_string(), Vec::new(), None, body).as_deinit())
    }

    fn init_decl(&mut self, line: u32) -> PResult<FuncDecl> {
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
        if self.is_keyword("throws") {
            return self.fail("a throwing initializer is not supported yet");
        }
        let body = if self.header_only {
            self.pos = self.tokens.len();
            Vec::new()
        } else {
            self.block()?
        };
        Ok(FuncDecl::new(line, "init".to_string(), params, None, body)
            .with_generics(generics)
            .with_bounds(bounds)
            .as_init())
    }

    fn param(&mut self, position: usize) -> PResult<Param> {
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
        let inout = matches!(self.peek(), Some(Token::Ident(w)) if w == "inout")
            && !matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "," || p == ")");
        if inout {
            self.pos += 1;
        }
        let ty = self.type_ref()?;
        let variadic = self.eat_punct("...");
        let mut param = Param::new(label, name, ty);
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

    fn struct_decl(&mut self, line: u32, class: bool) -> PResult<StructDecl> {
        let name = self.name()?;
        let (generics, mut bounds) = self.generic_params()?;
        let (superclass, inherited) = if class {
            self.class_inheritance()?
        } else {
            (None, self.conformance_list()?)
        };
        let context = self.where_clause(&generics, &mut bounds)?;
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
                    unowned = true;
                } else if self.eat_keyword("weak") {
                    weak = true;
                } else {
                    break;
                }
            }
            if unowned && !class {
                return self.fail("'unowned' applies only to a member of a class");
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
                    _ => {
                        return self.fail(&format!("give the member '{}' a type", names[0]));
                    }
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
            .with_conformances(inherited)
            .with_aliases(aliases);
        let decl = match superclass {
            Some(superclass) => decl.with_superclass(superclass),
            None => decl,
        };
        Ok(if class { decl.as_class() } else { decl })
    }

    fn enum_decl(&mut self, line: u32) -> PResult<EnumDecl> {
        let name = self.name()?;
        let (generics, mut bounds) = self.generic_params()?;
        let conformances = self.conformance_list()?;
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

    fn payload_label(&mut self) -> PResult<Option<String>> {
        let labeled = self.peek_name().is_some()
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
        if !labeled {
            return Ok(None);
        }
        let label = self.name()?;
        self.expect_punct(":")?;
        Ok(Some(label))
    }

    fn enum_case_decl(&mut self) -> PResult<EnumCaseDecl> {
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

    fn switch_kind(&mut self) -> PResult<StmtKind> {
        let subject = self.header_expr()?;
        self.expect_punct("{")?;
        let mut cases = Vec::new();
        let outer = self.depth;
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                self.depth = outer;
                return Ok(StmtKind::Switch { subject, cases });
            }
            self.depth += 1;
            self.check_depth(0)?;
            cases.push(self.switch_case()?);
        }
    }

    fn at_value_pattern(&self) -> bool {
        match self.peek() {
            Some(Token::Int(_) | Token::Str(_)) => true,
            Some(Token::Punct(p)) => p == "-",
            Some(Token::Ident(s)) => {
                s == "true"
                    || s == "false"
                    || (!KEYWORDS.contains(&s.as_str())
                        && !matches!(self.peek_at(1), Some(Token::Punct(p)) if p == "."))
            }
            _ => false,
        }
    }

    fn at_enum_pattern(&self) -> bool {
        match self.peek() {
            Some(Token::Punct(p)) => p == ".",
            Some(Token::Ident(s)) => {
                !KEYWORDS.contains(&s.as_str())
                    && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ".")
            }
            _ => false,
        }
    }

    fn tuple_pattern(&mut self) -> PResult<Vec<TuplePart>> {
        self.expect_punct("(")?;
        let mut parts = Vec::new();
        while !self.is_punct(")") {
            if !parts.is_empty() {
                self.expect_punct(",")?;
            }
            if self.is_keyword("_") {
                self.pos += 1;
                parts.push(TuplePart::Wild);
            } else if self.eat_keyword("let") {
                parts.push(TuplePart::Bind(self.name()?));
            } else if self.is_punct("(") {
                self.enter()?;
                let nested = self.tuple_pattern();
                self.leave();
                parts.push(TuplePart::Tuple(nested?));
            } else if self.at_enum_pattern() {
                parts.push(TuplePart::Enum(self.pattern(None)?));
            } else {
                parts.push(TuplePart::Value(self.range_expr()?));
            }
        }
        self.expect_punct(")")?;
        if !(2..=MAX_TUPLE).contains(&parts.len()) {
            return self.fail("a tuple pattern has two to five elements");
        }
        Ok(parts)
    }

    fn switch_case(&mut self) -> PResult<SwitchCase> {
        let line = self.line();
        let mut guard = None;
        let label = if self.eat_keyword("default") {
            CaseLabel::Default
        } else if self.eat_keyword("case") {
            let label = self.case_label()?;
            if self.eat_keyword("where") {
                guard = Some(self.header_expr()?);
            }
            label
        } else {
            return self.fail("expected 'case' or 'default' in a switch body");
        };
        self.expect_punct(":")?;
        let mut body = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.is_punct("}") || self.is_keyword("case") || self.is_keyword("default") {
                return Ok(SwitchCase::new(line, label, body).with_guard(guard));
            }
            if self.peek().is_none() {
                return self.fail("unterminated switch, expected '}'");
            }
            self.push_statement(&mut body)?;
            self.end_of_statement()?;
        }
    }

    fn pattern(&mut self, shared: Option<bool>) -> PResult<Pattern> {
        let type_name = if self.is_punct(".") {
            None
        } else {
            Some(self.name()?)
        };
        self.expect_punct(".")?;
        let case = self.name()?;
        let mut labels = Vec::new();
        let mut mutable = Vec::new();
        let bindings = if self.eat_punct("(") {
            let mut bindings = Vec::new();
            loop {
                labels.push(self.payload_label()?);
                let (name, is_mutable) = self.binding(shared)?;
                bindings.push(name);
                mutable.push(is_mutable);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.expect_punct(")")?;
            Some(bindings)
        } else {
            None
        };
        Ok(Pattern::new(type_name, case, bindings)
            .with_labels(labels)
            .with_mutable(mutable))
    }

    fn binding(&mut self, shared: Option<bool>) -> PResult<(Option<String>, bool)> {
        if matches!(self.peek(), Some(Token::Ident(s)) if s == "_") {
            self.pos += 1;
            return Ok((None, false));
        }
        let mutable = match shared {
            Some(mutable) => mutable,
            None if self.eat_keyword("let") => false,
            None if self.eat_keyword("var") => true,
            None => return self.fail("expected 'let' or 'var'"),
        };
        Ok((Some(self.name()?), mutable))
    }

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.enter()?;
        self.depth += 1;
        self.check_depth(0)?;
        let stmts = self.block_statements();
        self.depth -= 1;
        self.leave();
        stmts
    }

    fn block_statements(&mut self) -> PResult<Vec<Stmt>> {
        self.expect_punct("{")?;
        self.statements_until_close()
    }

    fn statements_until_close(&mut self) -> PResult<Vec<Stmt>> {
        let mut stmts = Vec::new();
        loop {
            while self.eat_punct(";") {}
            if self.eat_punct("}") {
                return Ok(stmts);
            }
            if self.peek().is_none() {
                return self.fail("unterminated block, expected '}'");
            }
            self.push_statement(&mut stmts)?;
            self.end_of_statement()?;
        }
    }

    fn push_statement(&mut self, out: &mut Vec<Stmt>) -> PResult<()> {
        let first = self.stmt()?;
        let StmtKind::Let {
            name,
            mutable,
            ty,
            init,
        } = first.kind()
        else {
            out.push(first);
            return Ok(());
        };
        if !(self.is_punct(",") && self.on_same_line()) {
            out.push(first);
            return Ok(());
        }
        let mutable = *mutable;
        let line = first.line();
        let mut declarators = vec![(name.clone(), ty.clone(), init.clone())];
        while self.eat_punct(",") {
            let name = self.name()?;
            let ty = if self.eat_punct(":") {
                Some(self.type_ref()?)
            } else {
                None
            };
            let init = if self.eat_punct("=") {
                Some(self.expr()?)
            } else {
                None
            };
            declarators.push((name, ty, init));
        }
        let mut shared: Option<TypeRef> = None;
        for (_, ty, init) in declarators.iter_mut().rev() {
            match (&*ty, &*init) {
                (Some(own), _) => shared = Some(own.clone()),
                (None, None) => *ty = shared.clone(),
                (None, Some(_)) => {}
            }
        }
        for (name, ty, init) in declarators {
            out.push(Stmt::new(
                line,
                StmtKind::Let {
                    name,
                    mutable,
                    ty,
                    init,
                },
            ));
        }
        Ok(())
    }

    fn end_of_statement(&self) -> PResult<()> {
        let ended = self.is_punct(";")
            || self.is_punct("}")
            || self.peek().is_none()
            || !self.on_same_line()
            || self.previous_is_closing_brace();
        if ended {
            Ok(())
        } else {
            self.fail("expected a newline or ';' between statements")
        }
    }

    fn do_kind(&mut self) -> PResult<StmtKind> {
        let body = self.block()?;
        let mut catches = Vec::new();
        while self.eat_keyword("catch") {
            let kind = if self.is_punct("{") || self.is_keyword("where") {
                CatchKind::All(None)
            } else if self.eat_keyword("is") {
                CatchKind::Is(self.type_ref()?, None)
            } else if self.eat_keyword("let") {
                let name = self.name()?;
                if self.eat_keyword("as") {
                    CatchKind::Is(self.type_ref()?, Some(name))
                } else {
                    CatchKind::All(Some(name))
                }
            } else {
                let pattern = self.pattern(None)?;
                if self.eat_keyword("as") {
                    let ty = self.name()?;
                    CatchKind::Case(pattern.with_type_name(ty))
                } else {
                    CatchKind::Case(pattern)
                }
            };
            let guard = if self.eat_keyword("where") {
                Some(self.header_expr()?)
            } else {
                None
            };
            let mut catch = Catch::new(kind, self.block()?);
            if let Some(guard) = guard {
                catch = catch.with_guard(guard);
            }
            catches.push(catch);
        }
        Ok(StmtKind::Do { body, catches })
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        let line = self.line();
        let kind = if self.eat_keyword("func") {
            StmtKind::LocalFunc(Box::new(self.func_decl(line)?))
        } else if self.is_keyword("var") || self.is_keyword("let") {
            self.let_kind()?
        } else if self.eat_keyword("if") {
            self.if_kind()?
        } else if self.eat_keyword("switch") {
            self.switch_kind()?
        } else if self.eat_keyword("guard") {
            let mut conditions = self.condition_list()?;
            self.expect_keyword("else")?;
            let else_body = self.block()?;
            match (conditions.len(), conditions.pop()) {
                (1, Some(Condition::Expr(cond))) => StmtKind::Guard { cond, else_body },
                (
                    1,
                    Some(Condition::Let {
                        name,
                        mutable,
                        value,
                    }),
                ) => StmtKind::GuardLet {
                    name,
                    mutable,
                    value,
                    else_body,
                },
                (_, last) => {
                    conditions.extend(last);
                    StmtKind::GuardConds {
                        conditions,
                        else_body,
                    }
                }
            }
        } else if self.eat_keyword("while") {
            let mut conditions = self.condition_list()?;
            let body = self.block()?;
            match (conditions.len(), conditions.pop()) {
                (1, Some(Condition::Expr(cond))) => StmtKind::While { cond, body },
                (
                    1,
                    Some(Condition::Let {
                        name,
                        mutable,
                        value,
                    }),
                ) => StmtKind::WhileLet {
                    name,
                    mutable,
                    value,
                    body,
                },
                (_, last) => {
                    conditions.extend(last);
                    StmtKind::WhileConds { conditions, body }
                }
            }
        } else if self.eat_keyword("for") {
            if self.eat_punct("(") {
                let key = self.name()?;
                self.expect_punct(",")?;
                let value = self.name()?;
                self.expect_punct(")")?;
                self.expect_keyword("in")?;
                let iter = self.header_expr()?;
                let body = self.filtered_block(line)?;
                StmtKind::ForPair {
                    key,
                    value,
                    iter,
                    body,
                }
            } else {
                let var = self.name()?;
                self.expect_keyword("in")?;
                let iter = self.header_expr()?;
                let body = self.filtered_block(line)?;
                StmtKind::For { var, iter, body }
            }
        } else if self.eat_keyword("break") {
            StmtKind::Break(self.jump_label())
        } else if self.eat_keyword("continue") {
            StmtKind::Continue(self.jump_label())
        } else if self.peek_name().is_some()
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":")
        {
            return self.labeled_stmt(line);
        } else if self.eat_keyword("throw") {
            StmtKind::Throw(self.expr()?)
        } else if self.eat_keyword("defer") {
            StmtKind::Defer(self.block()?)
        } else if self.eat_keyword("do") {
            self.do_kind()?
        } else if self.eat_keyword("return") {
            let has_value = self.on_same_line() && !self.is_punct("}") && !self.is_punct(";");
            StmtKind::Return(if has_value { Some(self.expr()?) } else { None })
        } else {
            self.expr_or_assign_kind()?
        };
        Ok(Stmt::new(line, kind))
    }

    fn filtered_block(&mut self, line: u32) -> PResult<Vec<Stmt>> {
        if !self.eat_keyword("where") {
            return self.block();
        }
        let cond = self.header_expr()?;
        let body = self.block()?;
        Ok(vec![Stmt::new(
            line,
            StmtKind::If {
                cond,
                then_body: body,
                else_body: None,
            },
        )])
    }

    fn jump_label(&mut self) -> Option<String> {
        if self.on_same_line() {
            self.name().ok()
        } else {
            None
        }
    }

    fn labeled_stmt(&mut self, line: u32) -> PResult<Stmt> {
        let label = self.name()?;
        self.expect_punct(":")?;
        if !(self.is_keyword("while") || self.is_keyword("for") || self.is_keyword("switch")) {
            return self.fail("a label must precede a 'while', 'for' or 'switch' statement");
        }
        let stmt = self.stmt()?;
        Ok(Stmt::new(
            line,
            StmtKind::Labeled {
                label,
                stmt: Box::new(stmt),
            },
        ))
    }

    fn let_kind(&mut self) -> PResult<StmtKind> {
        let mutable = self.is_keyword("var");
        self.pos += 1;
        if self.eat_punct("(") {
            let mut names = Vec::new();
            while !self.is_punct(")") {
                if !names.is_empty() {
                    self.expect_punct(",")?;
                }
                if self.is_keyword("_") {
                    self.pos += 1;
                    names.push(None);
                } else {
                    names.push(Some(self.name()?));
                }
            }
            self.expect_punct(")")?;
            if let [Some(name)] = names.as_slice() {
                let name = name.clone();
                self.expect_punct("=")?;
                let init = self.expr()?;
                return Ok(StmtKind::Let {
                    name,
                    mutable,
                    ty: None,
                    init: Some(init),
                });
            }
            if !(2..=MAX_TUPLE).contains(&names.len()) {
                return self.fail("a tuple pattern names two to five elements");
            }
            self.expect_punct("=")?;
            let init = self.expr()?;
            return Ok(StmtKind::LetTuple {
                names,
                mutable,
                init,
            });
        }
        let name = self.name()?;
        let ty = if self.eat_punct(":") {
            Some(self.type_ref()?)
        } else {
            None
        };
        let init = if self.eat_punct("=") {
            Some(self.expr()?)
        } else {
            None
        };
        Ok(StmtKind::Let {
            name,
            mutable,
            ty,
            init,
        })
    }

    fn type_case_label(&mut self) -> PResult<Option<CaseLabel>> {
        if self.is_keyword("is") {
            let mut cases = Vec::new();
            loop {
                self.expect_keyword("is")?;
                cases.push(TypeCase::new(self.type_ref()?, None));
                if !self.eat_punct(",") {
                    break;
                }
            }
            return Ok(Some(CaseLabel::Types(cases)));
        }
        let binds = (self.is_keyword("let") || self.is_keyword("var"))
            && self.peek_at(1).is_some_and(is_name)
            && matches!(self.peek_at(2), Some(Token::Ident(w)) if w == "as");
        if !binds {
            return Ok(None);
        }
        let mutable = self.is_keyword("var");
        self.pos += 1;
        let name = self.name()?;
        self.expect_keyword("as")?;
        let ty = self.type_ref()?;
        Ok(Some(CaseLabel::Types(vec![TypeCase::new(
            ty,
            Some((name, mutable)),
        )])))
    }

    fn case_label(&mut self) -> PResult<CaseLabel> {
        if let Some(label) = self.type_case_label()? {
            return Ok(label);
        }
        Ok(if self.is_punct("(") {
            let mut alternatives = vec![self.tuple_pattern()?];
            while self.eat_punct(",") {
                alternatives.push(self.tuple_pattern()?);
            }
            CaseLabel::Tuples(alternatives)
        } else if self.at_value_pattern() {
            let mut values = vec![self.range_expr()?];
            while self.eat_punct(",") {
                values.push(self.range_expr()?);
            }
            CaseLabel::Values(values)
        } else {
            let shared = if self.eat_keyword("let") {
                Some(false)
            } else if self.eat_keyword("var") {
                Some(true)
            } else {
                None
            };
            let mut patterns = vec![self.pattern(shared)?];
            while self.eat_punct(",") {
                patterns.push(self.pattern(None)?);
            }
            CaseLabel::Patterns(patterns)
        })
    }

    fn condition(&mut self) -> PResult<Condition> {
        if self.eat_keyword("case") {
            let label = self.case_label()?;
            self.expect_punct("=")?;
            let subject = self.header_expr()?;
            return Ok(Condition::Case { label, subject });
        }
        if self.is_keyword("let") || self.is_keyword("var") {
            let mutable = self.is_keyword("var");
            self.pos += 1;
            let name = self.name()?;
            self.expect_punct("=")?;
            let value = self.header_expr()?;
            return Ok(Condition::Let {
                name,
                mutable,
                value,
            });
        }
        Ok(Condition::Expr(self.header_expr()?))
    }

    fn condition_list(&mut self) -> PResult<Vec<Condition>> {
        let mut list = Vec::new();
        loop {
            let condition = self.condition()?;
            let is_case = matches!(condition, Condition::Case { .. });
            list.push(condition);
            if is_case && self.eat_keyword("where") {
                list.push(Condition::Expr(self.header_expr()?));
            }
            if !self.eat_punct(",") {
                return Ok(list);
            }
        }
    }

    fn if_kind(&mut self) -> PResult<StmtKind> {
        let mut conditions = self.condition_list()?;
        let then_body = self.block()?;
        let else_body = if self.eat_keyword("else") {
            let line = self.line();
            if self.eat_keyword("if") {
                self.depth += 1;
                self.check_depth(0)?;
                let nested = self.if_kind();
                self.depth -= 1;
                Some(vec![Stmt::new(line, nested?)])
            } else {
                Some(self.block()?)
            }
        } else {
            None
        };
        Ok(match (conditions.len(), conditions.pop()) {
            (1, Some(Condition::Expr(cond))) => StmtKind::If {
                cond,
                then_body,
                else_body,
            },
            (
                1,
                Some(Condition::Let {
                    name,
                    mutable,
                    value,
                }),
            ) => StmtKind::IfLet {
                name,
                mutable,
                value,
                then_body,
                else_body,
            },
            (1, Some(Condition::Case { label, subject })) => StmtKind::IfCase {
                label,
                subject,
                then_body,
                else_body,
            },
            (_, last) => {
                conditions.extend(last);
                StmtKind::IfConds {
                    conditions,
                    then_body,
                    else_body,
                }
            }
        })
    }

    fn expr_or_assign_kind(&mut self) -> PResult<StmtKind> {
        let target = self.expr()?;
        let op = ASSIGN_OPS
            .iter()
            .find(|(p, _)| self.on_same_line() && self.is_punct(p));
        let Some((_, op)) = op else {
            return Ok(StmtKind::Expr(target));
        };
        if !matches!(
            target.kind(),
            ExprKind::Ident(_)
                | ExprKind::Member { .. }
                | ExprKind::Index { .. }
                | ExprKind::IndexDefault { .. }
                | ExprKind::OptionalChain { .. }
                | ExprKind::Tuple(..)
        ) {
            return self
                .fail("the left side of an assignment must be a variable, a member or an element");
        }
        self.pos += 1;
        let value = self.expr()?;
        Ok(StmtKind::Assign {
            target,
            op: *op,
            value,
        })
    }

    fn expr(&mut self) -> PResult<Expr> {
        let expr = self.ternary()?;
        self.check_depth(expr.depth())?;
        Ok(expr)
    }

    fn ternary(&mut self) -> PResult<Expr> {
        let cond = self.binary(0)?;
        if !self.is_punct(TERNARY) {
            return Ok(cond);
        }
        self.pos += 1;
        self.enter()?;
        let branches = self.ternary_branches();
        self.leave();
        let (then, otherwise) = branches?;
        let line = cond.line();
        Ok(Expr::new(
            line,
            ExprKind::Ternary {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
        ))
    }

    fn ternary_branches(&mut self) -> PResult<(Expr, Expr)> {
        let then = self.expr()?;
        self.expect_punct(":")?;
        let otherwise = self.expr()?;
        Ok((then, otherwise))
    }

    fn operator_call(op: &str, operands: Vec<Expr>) -> Expr {
        let line = operands.first().map_or(0, Expr::line);
        Expr::new(
            line,
            ExprKind::Call {
                callee: operator_call_name(op),
                args: operands.into_iter().map(|e| Arg::new(None, e)).collect(),
            },
        )
    }

    fn binary(&mut self, level: usize) -> PResult<Expr> {
        let Some(&Level { rank, kind }) = self.levels.get(level) else {
            return self.unary();
        };
        match kind {
            LevelKind::Coalesce => return self.coalesce(level),
            LevelKind::Cast => return self.cast(level),
            LevelKind::Range => return self.range(level),
            LevelKind::Ops(_) | LevelKind::Custom => {}
        }
        let mut lhs = self.binary(level + 1)?;
        loop {
            if let LevelKind::Ops(table) = kind
                && let Some(op) = self.binary_op_at(table)
            {
                self.pos += 1;
                let rhs = self.binary(level + 1)?;
                let line = lhs.line();
                lhs = Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    },
                );
                self.check_depth(lhs.depth())?;
                continue;
            }
            let Some(op) = self.custom_infix_at(rank) else {
                break;
            };
            self.pos += 1;
            let rhs = match op.assoc() {
                Assoc::Right => {
                    self.enter()?;
                    let rhs = self.binary(level);
                    self.leave();
                    rhs?
                }
                _ => self.binary(level + 1)?,
            };
            lhs = Self::operator_call(op.text(), vec![lhs, rhs]);
            self.check_depth(lhs.depth())?;
            if op.assoc() == Assoc::None && self.custom_infix_at(rank).is_some() {
                return self.fail(&format!(
                    "'{}' is non-associative: use parentheses to group the operators",
                    op.text()
                ));
            }
        }
        Ok(lhs)
    }

    fn starts_operand(token: Option<&Token>) -> bool {
        match token {
            Some(Token::Ident(word)) => {
                !KEYWORDS.contains(&word.as_str())
                    || matches!(word.as_str(), "nil" | "true" | "false")
            }
            Some(Token::Int(_) | Token::Str(_) | Token::Interp(_) | Token::Operator(_)) => true,
            Some(Token::Punct(p)) => p == "(" || p == "[" || p == "-" || p == "!" || p == "~",
            None => false,
        }
    }

    fn custom_infix_at(&self, rank: i32) -> Option<OperatorToken> {
        if !self.on_same_line() {
            return None;
        }
        let Some(Token::Operator(op)) = self.peek() else {
            return None;
        };
        let infix = op.is_infix()
            && op.rank() == rank
            && (!op.is_postfix() || Self::starts_operand(self.peek_at(1)));
        infix.then(|| op.clone())
    }

    fn binary_op_at(&self, table: usize) -> Option<BinOp> {
        if !self.on_same_line() {
            return None;
        }
        BINARY_LEVELS[table]
            .iter()
            .find(|(p, _)| self.is_punct(p))
            .map(|(_, op)| *op)
    }

    fn coalesce(&mut self, level: usize) -> PResult<Expr> {
        let lhs = self.binary(level + 1)?;
        if self.on_same_line() && self.is_punct("??") {
            self.pos += 1;
            self.enter()?;
            let rhs = self.coalesce(level);
            self.leave();
            let rhs = rhs?;
            let line = lhs.line();
            return Ok(Expr::new(
                line,
                ExprKind::Coalesce {
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
            ));
        }
        Ok(lhs)
    }

    fn cast(&mut self, level: usize) -> PResult<Expr> {
        let mut lhs = self.binary(level + 1)?;
        while self.on_same_line() {
            let line = lhs.line();
            let (forced, checked) = if self.eat_keyword("is") {
                (false, false)
            } else if self.eat_keyword("as") {
                if self.eat_punct("?") {
                    (false, true)
                } else if self.eat_punct("!") {
                    (true, true)
                } else {
                    let ty = self.type_ref()?;
                    lhs = Expr::new(
                        line,
                        ExprKind::Coerce {
                            expr: Box::new(lhs),
                            ty,
                        },
                    );
                    self.check_depth(lhs.depth())?;
                    continue;
                }
            } else {
                break;
            };
            let name = self.name()?;
            let args = if self.is_punct("<") {
                self.type_args()?
            } else {
                Vec::new()
            };
            lhs = Expr::new(
                line,
                ExprKind::Cast {
                    expr: Box::new(lhs),
                    ty: TypeRef::new(name, args),
                    forced,
                    checked,
                },
            );
            self.check_depth(lhs.depth())?;
        }
        Ok(lhs)
    }

    fn range_expr(&mut self) -> PResult<Expr> {
        let level = self
            .levels
            .iter()
            .position(|l| l.kind == LevelKind::Range)
            .unwrap_or(0);
        self.range(level)
    }

    fn range(&mut self, level: usize) -> PResult<Expr> {
        let lo = self.binary(level + 1)?;
        let inclusive = if !self.on_same_line() {
            return Ok(lo);
        } else if self.is_punct("..<") {
            false
        } else if self.is_punct("...") {
            true
        } else {
            return Ok(lo);
        };
        self.pos += 1;
        let hi = self.binary(level + 1)?;
        let line = lo.line();
        Ok(Expr::new(
            line,
            ExprKind::Range {
                lo: Box::new(lo),
                hi: Box::new(hi),
                inclusive,
            },
        ))
    }

    fn unary(&mut self) -> PResult<Expr> {
        let line = self.line();
        if self.eat_keyword("try") {
            let kind = if self.eat_punct("?") {
                TryKind::Optional
            } else if self.eat_punct("!") {
                TryKind::Force
            } else {
                TryKind::Propagate
            };
            self.enter()?;
            let operand = self.ternary();
            self.leave();
            return Ok(Expr::new(
                line,
                ExprKind::Try {
                    kind,
                    expr: Box::new(operand?),
                },
            ));
        }
        if self.is_punct("&")
            && !matches!(
                self.peek_at(1),
                Some(Token::Punct(next)) if next == ")" || next == ","
            )
        {
            self.pos += 1;
            self.enter()?;
            let operand = self.unary();
            self.leave();
            return Ok(Expr::new(line, ExprKind::InOut(Box::new(operand?))));
        }
        if let Some(Token::Operator(op)) = self.peek() {
            let op = op.clone();
            if !op.is_prefix() {
                return self.fail(&format!(
                    "'{}' is not declared as a prefix operator",
                    op.text()
                ));
            }
            self.pos += 1;
            self.enter()?;
            let operand = self.unary();
            self.leave();
            let mut call = Self::operator_call(op.text(), vec![operand?]);
            call = Expr::new(line, call.kind().clone());
            return Ok(call);
        }
        let alone = matches!(
            self.peek_at(1),
            Some(Token::Punct(next)) if next == ")" || next == ","
        );
        let op = if self.is_punct("-") && alone {
            None
        } else if self.is_punct("-") {
            Some(UnaryOp::Neg)
        } else if self.is_punct("!") {
            Some(UnaryOp::Not)
        } else if self.is_punct("~") {
            Some(UnaryOp::BitNot)
        } else {
            None
        };
        match op {
            Some(op) => {
                self.pos += 1;
                self.enter()?;
                let operand = self.unary();
                self.leave();
                let operand = operand?;
                Ok(Expr::new(
                    line,
                    ExprKind::Unary {
                        op,
                        expr: Box::new(operand),
                    },
                ))
            }
            None => self.postfix(),
        }
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let expr = self.primary()?;
        self.postfix_rest(expr)
    }

    fn postfix_rest(&mut self, mut expr: Expr) -> PResult<Expr> {
        while self.on_same_line() {
            let line = expr.line();
            if let ExprKind::Ident(name) = expr.kind() {
                let name = name.clone();
                if let Some(type_args) = self.generic_name_args() {
                    expr = Expr::new(line, ExprKind::GenericName { name, type_args });
                    continue;
                }
            }
            if let Some(Token::Operator(op)) = self.peek()
                && op.is_postfix()
                && !(op.is_infix() && Self::starts_operand(self.peek_at(1)))
            {
                let key = format!("{POSTFIX_KEY}{}", op.text());
                self.pos += 1;
                expr = Self::operator_call(&key, vec![expr]);
                self.check_depth(expr.depth())?;
            } else if self.is_punct("!") {
                self.pos += 1;
                expr = Expr::new(line, ExprKind::Unwrap(Box::new(expr)));
            } else if self.is_punct("?")
                && matches!(
                    self.tokens.get(self.pos + 1).map(Spanned::token),
                    Some(Token::Punct(p)) if p == "." || p == "["
                )
            {
                self.pos += 1;
                self.enter()?;
                let link = self.postfix_rest(Expr::new(line, ExprKind::ChainValue));
                self.leave();
                return Ok(Expr::new(
                    line,
                    ExprKind::OptionalChain {
                        subject: Box::new(expr),
                        link: Box::new(link?),
                    },
                ));
            } else if self.eat_punct(".") {
                let name = if self.eat_keyword("init") {
                    "init".to_string()
                } else if let Some(Token::Int(position)) = self.peek() {
                    let text = position.to_string();
                    self.pos += 1;
                    text
                } else {
                    self.name()?
                };
                if name.starts_with(|c: char| c.is_uppercase())
                    && let ExprKind::GenericName {
                        name: outer,
                        type_args: outer_args,
                    } = expr.kind()
                {
                    let start = self.pos;
                    let own_args = if self.is_punct("<") && self.on_same_line() {
                        self.generic_name_args()
                    } else {
                        Some(Vec::new())
                    };
                    if let Some(own_args) = own_args {
                        let mut type_args = outer_args.clone();
                        type_args.extend(own_args);
                        expr = Expr::new(
                            line,
                            ExprKind::GenericName {
                                name: format!("{outer}.{name}"),
                                type_args,
                            },
                        );
                        continue;
                    }
                    self.pos = start;
                }
                if self.is_punct("<") && self.on_same_line() {
                    let start = self.pos;
                    if let Some(type_args) = self.generic_name_args()
                        && self.is_punct("(")
                    {
                        let args = self.args()?;
                        expr = Expr::new(
                            line,
                            ExprKind::GenericMemberCall {
                                base: Box::new(expr),
                                name,
                                type_args,
                                args,
                            },
                        );
                        self.check_depth(expr.depth())?;
                        continue;
                    }
                    self.pos = start;
                }
                expr = Expr::new(
                    line,
                    ExprKind::Member {
                        base: Box::new(expr),
                        name,
                    },
                );
            } else if self.is_punct("[") {
                self.pos += 1;
                self.enter()?;
                let parsed = self.subscript_arguments();
                self.leave();
                let (mut items, labels) = parsed?;
                self.expect_punct("]")?;
                let defaulted = items.len() == 2
                    && labels[0].is_none()
                    && labels[1].as_deref() == Some("default");
                if defaulted {
                    let default = items.remove(1);
                    let index = items.remove(0);
                    expr = Expr::new(
                        line,
                        ExprKind::IndexDefault {
                            base: Box::new(expr),
                            index: Box::new(index),
                            default: Box::new(default),
                        },
                    );
                    self.check_depth(expr.depth())?;
                    continue;
                }
                let index = if items.len() == 1 && labels[0].is_none() {
                    items.remove(0)
                } else {
                    Expr::new(line, ExprKind::Tuple(items, labels))
                };
                expr = Expr::new(
                    line,
                    ExprKind::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    },
                );
                self.check_depth(expr.depth())?;
            } else if self.is_punct("{") && !self.no_trailing && self.trailing_target(&expr) {
                let closure = self.closure_expr(self.line())?;
                let arg = Arg::new(None, closure);
                expr = match expr.into_kind() {
                    ExprKind::Member { base, name } => Expr::new(
                        line,
                        ExprKind::MemberCall {
                            base,
                            name,
                            args: vec![arg],
                        },
                    ),
                    ExprKind::Ident(callee) => Expr::new(
                        line,
                        ExprKind::Call {
                            callee,
                            args: vec![arg],
                        },
                    ),
                    ExprKind::Call { callee, mut args } => {
                        args.push(arg);
                        Expr::new(line, ExprKind::Call { callee, args })
                    }
                    ExprKind::ImplicitMember {
                        name,
                        args: Some(mut args),
                    } => {
                        args.push(arg);
                        Expr::new(
                            line,
                            ExprKind::ImplicitMember {
                                name,
                                args: Some(args),
                            },
                        )
                    }
                    ExprKind::MemberCall {
                        base,
                        name,
                        mut args,
                    } => {
                        args.push(arg);
                        Expr::new(line, ExprKind::MemberCall { base, name, args })
                    }
                    other => Expr::new(line, other),
                };
            } else if self.is_punct("(") {
                let args = self.args()?;
                if matches!(
                    expr.kind(),
                    ExprKind::ArrayLiteral(_) | ExprKind::DictLiteral(_)
                ) {
                    let Some(ty) = expr_as_type(&expr) else {
                        return self
                            .fail("only a named function or a collection type can be called");
                    };
                    expr = Expr::new(line, ExprKind::TypeCall { ty, args });
                    self.check_depth(expr.depth())?;
                    continue;
                }
                expr = match expr.into_kind() {
                    ExprKind::Member { base, name } => {
                        Expr::new(line, ExprKind::MemberCall { base, name, args })
                    }
                    ExprKind::GenericName { name, type_args } => Expr::new(
                        line,
                        ExprKind::GenericCall {
                            callee: name,
                            type_args,
                            args,
                        },
                    ),
                    ExprKind::Ident(callee) => Expr::new(line, ExprKind::Call { callee, args }),
                    other @ (ExprKind::Index { .. }
                    | ExprKind::Call { .. }
                    | ExprKind::MemberCall { .. }
                    | ExprKind::Apply { .. }
                    | ExprKind::Unwrap(_)) => Expr::new(
                        line,
                        ExprKind::Apply {
                            func: Box::new(Expr::new(line, other)),
                            args,
                        },
                    ),
                    _ => return self.fail("only a named function can be called"),
                };
            } else {
                break;
            }
            self.check_depth(expr.depth())?;
        }
        Ok(expr)
    }

    fn trailing_target(&self, expr: &Expr) -> bool {
        matches!(
            expr.kind(),
            ExprKind::Member { .. }
                | ExprKind::Ident(_)
                | ExprKind::Call { .. }
                | ExprKind::MemberCall { .. }
                | ExprKind::ImplicitMember { args: Some(_), .. }
        ) && self.on_same_line()
    }

    fn generic_name_args(&mut self) -> Option<Vec<TypeRef>> {
        if !self.is_punct("<") {
            return None;
        }
        let start = self.pos;
        let parsed = self
            .type_args()
            .ok()
            .filter(|_| self.on_same_line() && (self.is_punct(".") || self.is_punct("(")));
        if parsed.is_none() {
            self.pos = start;
        }
        parsed
    }

    fn subscript_arguments(&mut self) -> PResult<(Vec<Expr>, Vec<Option<String>>)> {
        let mut items = Vec::new();
        let mut labels = Vec::new();
        if self.is_punct("]") {
            return Ok((items, labels));
        }
        loop {
            let labeled = self.peek_word().is_some()
                && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
            if labeled {
                labels.push(self.peek_word().map(str::to_string));
                self.pos += 2;
            } else {
                labels.push(None);
            }
            items.push(self.expr()?);
            if !self.eat_punct(",") {
                return Ok((items, labels));
            }
        }
    }

    fn tuple_label(&mut self) -> Option<String> {
        let labeled = self.peek_name().is_some()
            && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
        if !labeled {
            return None;
        }
        let label = self.peek_name().map(str::to_string);
        self.pos += 2;
        label
    }

    fn closure_signature(
        &mut self,
        allow_empty: bool,
    ) -> Option<(Vec<ClosureParam>, Option<TypeRef>)> {
        let start = self.pos;
        if allow_empty && self.eat_keyword("in") {
            return Some((Vec::new(), None));
        }
        let parsed = self.try_closure_signature();
        if parsed.is_none() {
            self.pos = start;
        }
        parsed
    }

    fn try_closure_signature(&mut self) -> Option<(Vec<ClosureParam>, Option<TypeRef>)> {
        let mut params = Vec::new();
        let mut ret = None;
        if self.eat_punct("(") {
            while !self.is_punct(")") {
                if !params.is_empty() && !self.eat_punct(",") {
                    return None;
                }
                let name = self.peek_name()?.to_string();
                self.pos += 1;
                let ty = if self.eat_punct(":") {
                    Some(self.type_ref().ok()?)
                } else {
                    None
                };
                params.push(ClosureParam::new(name, ty));
            }
            self.pos += 1;
            if self.eat_punct("->") {
                ret = Some(self.type_ref().ok()?);
            }
        } else {
            loop {
                let name = self.peek_name()?.to_string();
                self.pos += 1;
                params.push(ClosureParam::new(name, None));
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        self.eat_keyword("in").then_some((params, ret))
    }

    fn capture_list(&mut self) -> Option<Vec<CaptureEntry>> {
        let start = self.pos;
        let parsed = self.try_capture_list();
        if parsed.is_none() {
            self.pos = start;
        }
        parsed
    }

    fn try_capture_list(&mut self) -> Option<Vec<CaptureEntry>> {
        if !self.eat_punct("[") {
            return None;
        }
        let mut entries = Vec::new();
        loop {
            let kind = if self.eat_keyword("weak") {
                CaptureKind::Weak
            } else if self.eat_keyword("unowned") {
                CaptureKind::Unowned
            } else {
                CaptureKind::Strong
            };
            let name = match self.peek() {
                Some(Token::Ident(text)) => text.clone(),
                _ => return None,
            };
            self.pos += 1;
            let mut entry = CaptureEntry::new(name, kind);
            if self.eat_punct("=") {
                entry = entry.with_value(self.expr().ok()?);
            }
            entries.push(entry);
            if !self.eat_punct(",") {
                break;
            }
        }
        if !self.eat_punct("]") {
            return None;
        }
        let ahead_is_signature =
            self.is_keyword("in") || self.is_punct("(") || self.peek_name().is_some();
        ahead_is_signature.then_some(entries)
    }

    fn closure_expr(&mut self, line: u32) -> PResult<Expr> {
        self.expect_punct("{")?;
        let captures = self.capture_list().unwrap_or_default();
        let had_captures = !captures.is_empty();
        let signature = self.closure_signature(had_captures);
        self.enter()?;
        self.depth += 1;
        self.check_depth(0)?;
        let before = std::mem::replace(&mut self.no_trailing, false);
        let body = self.statements_until_close();
        self.no_trailing = before;
        self.depth -= 1;
        self.leave();
        let body = body?;
        let (params, ret) = match signature {
            Some((params, ret)) => (Some(params), ret),
            None => (None, None),
        };
        Ok(Expr::new(
            line,
            ExprKind::Closure(Box::new(
                ClosureExpr::new(params, ret, body).with_captures(captures),
            )),
        ))
    }

    fn header_expr(&mut self) -> PResult<Expr> {
        let before = std::mem::replace(&mut self.no_trailing, true);
        let expr = self.expr();
        self.no_trailing = before;
        expr
    }

    fn args(&mut self) -> PResult<Vec<Arg>> {
        self.enter()?;
        let before = std::mem::replace(&mut self.no_trailing, false);
        let args = self.argument_list();
        self.no_trailing = before;
        self.leave();
        args
    }

    fn argument_list(&mut self) -> PResult<Vec<Arg>> {
        self.expect_punct("(")?;
        let mut args = Vec::new();
        while !self.is_punct(")") {
            if !args.is_empty() {
                self.expect_punct(",")?;
            }
            let labeled = self.peek_word().is_some()
                && matches!(self.peek_at(1), Some(Token::Punct(p)) if p == ":");
            let label = if labeled {
                let l = self.peek_word().map(str::to_string).unwrap_or_default();
                self.pos += 1;
                self.expect_punct(":")?;
                Some(l)
            } else {
                None
            };
            args.push(Arg::new(label, self.expr()?));
        }
        self.expect_punct(")")?;
        Ok(args)
    }

    fn interpolation(&mut self, line: u32, pieces: &[Piece]) -> PResult<Expr> {
        let mut joined: Option<Expr> = None;
        for piece in pieces {
            let part = match piece {
                Piece::Text(text) => Expr::new(line, ExprKind::Str(text.clone())),
                Piece::Code(code) => {
                    self.enter()?;
                    let mut inner = Parser {
                        tokens: code,
                        pos: 0,
                        header_only: self.header_only,
                        nesting: self.nesting,
                        depth: self.depth,
                        no_trailing: false,
                        levels: levels_for(code),
                    };
                    let value = inner.expr();
                    self.leave();
                    let value = value?;
                    if inner.pos < code.len() {
                        return inner.fail("unexpected token in a string interpolation");
                    }
                    Expr::new(
                        line,
                        ExprKind::Call {
                            callee: "String".to_string(),
                            args: vec![Arg::new(None, value)],
                        },
                    )
                }
            };
            joined = Some(match joined {
                None => part,
                Some(before) => Expr::new(
                    line,
                    ExprKind::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(before),
                        rhs: Box::new(part),
                    },
                ),
            });
            if let Some(expr) = &joined {
                self.check_depth(expr.depth())?;
            }
        }
        Ok(joined.unwrap_or_else(|| Expr::new(line, ExprKind::Str(String::new()))))
    }

    fn collection_literal(&mut self, line: u32) -> PResult<Expr> {
        if self.is_punct("]") {
            return Ok(Expr::new(line, ExprKind::ArrayLiteral(Vec::new())));
        }
        if self.eat_punct(":") {
            return Ok(Expr::new(line, ExprKind::DictLiteral(Vec::new())));
        }
        let first = self.expr()?;
        if self.eat_punct(":") {
            let mut pairs = vec![(first, self.expr()?)];
            while self.eat_punct(",") {
                if self.is_punct("]") {
                    break;
                }
                let key = self.expr()?;
                self.expect_punct(":")?;
                pairs.push((key, self.expr()?));
            }
            return Ok(Expr::new(line, ExprKind::DictLiteral(pairs)));
        }
        let mut items = vec![first];
        while self.eat_punct(",") {
            if self.is_punct("]") {
                break;
            }
            items.push(self.expr()?);
        }
        Ok(Expr::new(line, ExprKind::ArrayLiteral(items)))
    }

    fn primary(&mut self) -> PResult<Expr> {
        let line = self.line();
        let kind = match self.peek() {
            Some(Token::Int(n)) => ExprKind::Int(*n),
            Some(Token::Str(s)) => ExprKind::Str(s.clone()),
            Some(Token::Ident(s)) if s == "true" => ExprKind::Bool(true),
            Some(Token::Ident(s)) if s == "false" => ExprKind::Bool(false),
            Some(Token::Ident(s)) if s == "nil" => ExprKind::Nil,
            Some(Token::Ident(s)) if !KEYWORDS.contains(&s.as_str()) => ExprKind::Ident(s.clone()),
            Some(Token::Punct(p)) if p == "." => {
                self.pos += 1;
                let name = if self.peek_word() == Some("init") {
                    self.pos += 1;
                    "init".to_string()
                } else {
                    self.name()?
                };
                let args = if self.is_punct("(") && self.on_same_line() {
                    Some(self.args()?)
                } else {
                    None
                };
                return Ok(Expr::new(line, ExprKind::ImplicitMember { name, args }));
            }
            Some(Token::Interp(pieces)) => {
                let pieces = pieces.clone();
                self.pos += 1;
                return self.interpolation(line, &pieces);
            }
            Some(Token::Punct(p)) if p == "{" => return self.closure_expr(line),
            Some(Token::Punct(p))
                if operator_function(p).is_some()
                    && matches!(self.peek_at(1), Some(Token::Punct(next)) if next == ")" || next == ",") =>
            {
                let Some(op) = operator_function(p) else {
                    return self.fail("expected an expression");
                };
                self.pos += 1;
                let operand = |index: &str| Expr::new(line, ExprKind::Ident(index.to_string()));
                let body = Expr::new(
                    line,
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(operand("$0")),
                        rhs: Box::new(operand("$1")),
                    },
                );
                return Ok(Expr::new(
                    line,
                    ExprKind::Closure(Box::new(ClosureExpr::new(
                        None,
                        None,
                        vec![Stmt::new(line, StmtKind::Expr(body))],
                    ))),
                ));
            }
            Some(Token::Punct(p)) if p == "$" => {
                if let Some(Token::Int(n)) = self.peek_at(1) {
                    let name = format!("${n}");
                    self.pos += 2;
                    return Ok(Expr::new(line, ExprKind::Ident(name)));
                }
                return self.fail("expected an expression");
            }
            Some(Token::Punct(p)) if p == "[" => {
                self.pos += 1;
                self.enter()?;
                let literal = self.collection_literal(line);
                self.leave();
                let literal = literal?;
                self.expect_punct("]")?;
                return Ok(literal);
            }
            Some(Token::Punct(p))
                if p == "("
                    && matches!(self.peek_at(1), Some(Token::Punct(close)) if close == ")") =>
            {
                self.pos += 2;
                return Ok(Expr::new(line, ExprKind::Tuple(Vec::new(), Vec::new())));
            }
            Some(Token::Punct(p)) if p == "(" => {
                self.pos += 1;
                self.enter()?;
                let mut labels = Vec::new();
                let first_label = self.tuple_label();
                labels.push(first_label);
                let inner = self.expr();
                let mut rest = Vec::new();
                if inner.is_ok() {
                    while self.eat_punct(",") {
                        labels.push(self.tuple_label());
                        match self.expr() {
                            Ok(next) => rest.push(next),
                            Err(error) => {
                                self.leave();
                                return Err(error);
                            }
                        }
                    }
                }
                self.leave();
                let inner = inner?;
                self.expect_punct(")")?;
                if rest.is_empty() && labels[0].is_none() {
                    return Ok(inner);
                }
                if rest.is_empty() {
                    return self.fail("a tuple has at least two elements");
                }
                if rest.len() >= MAX_TUPLE {
                    return self.fail("a tuple has at most five elements");
                }
                let mut items = vec![inner];
                items.extend(rest);
                return Ok(Expr::new(line, ExprKind::Tuple(items, labels)));
            }
            _ => return self.fail("expected an expression"),
        };
        self.pos += 1;
        Ok(Expr::new(line, kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn try_parse(src: &str) -> Result<Decl, ParseError> {
        parse_item(&lex(src).unwrap())
    }

    fn func(src: &str) -> FuncDecl {
        match try_parse(src).unwrap() {
            Decl::Func(f) => f,
            other => panic!("expected a func, got {other:?}"),
        }
    }

    fn operator_body(declarations: &str, src: &str) -> Vec<Stmt> {
        let tokens = lex(&format!("{declarations}\nfunc f() {{\n{src}\n}}")).unwrap();
        let skip = declarations.lines().count() * 3;
        match parse_item(&tokens[skip..]).unwrap() {
            Decl::Func(f) => f.body().to_vec(),
            other => panic!("expected a func, got {other:?}"),
        }
    }

    fn operator_expr(declarations: &str, src: &str) -> Expr {
        match operator_body(declarations, &format!("let x = {src}"))
            .remove(0)
            .kind()
        {
            StmtKind::Let { init: Some(e), .. } => e.clone(),
            other => panic!("expected a let with initializer, got {other:?}"),
        }
    }

    fn operator_call(op: &str, args: Vec<Expr>) -> Expr {
        ex(ExprKind::Call {
            callee: crate::items::operator_call_name(op),
            args: args.into_iter().map(|a| Arg::new(None, a)).collect(),
        })
    }

    fn body(src: &str) -> Vec<Stmt> {
        func(&format!("func f() {{\n{src}\n}}")).body().to_vec()
    }

    fn expr(src: &str) -> Expr {
        match body(&format!("let x = {src}")).remove(0).kind() {
            StmtKind::Let { init: Some(e), .. } => e.clone(),
            other => panic!("expected a let with initializer, got {other:?}"),
        }
    }

    fn ex(kind: ExprKind) -> Expr {
        Expr::new(0, kind)
    }

    fn st(kind: StmtKind) -> Stmt {
        Stmt::new(0, kind)
    }

    fn int(n: i64) -> Expr {
        ex(ExprKind::Int(n))
    }

    fn closure_of(expression: &Expr) -> &ClosureExpr {
        match expression.kind() {
            ExprKind::Closure(closure) => closure,
            other => panic!("expected a closure, got {other:?}"),
        }
    }

    #[test]
    fn a_condition_list_mixes_expressions_bindings_and_patterns() {
        match body("if let a = x, case .some(let b) = y, a > b { }")[0].kind() {
            StmtKind::IfConds { conditions, .. } => {
                assert!(matches!(conditions[0], Condition::Let { .. }));
                assert!(matches!(conditions[1], Condition::Case { .. }));
                assert!(matches!(conditions[2], Condition::Expr(_)));
            }
            other => panic!("expected a condition list, got {other:?}"),
        }
        assert!(matches!(
            body("guard case .a = x else { return }")[0].kind(),
            StmtKind::GuardConds { .. }
        ));
        assert!(matches!(
            body("while case .a = x, n > 0 { }")[0].kind(),
            StmtKind::WhileConds { .. }
        ));
        assert!(matches!(
            body("if a, b { }")[0].kind(),
            StmtKind::IfConds { .. }
        ));
        assert!(matches!(body("if a { }")[0].kind(), StmtKind::If { .. }));
        assert!(matches!(
            body("guard let a = x else { return }")[0].kind(),
            StmtKind::GuardLet { .. }
        ));
    }

    #[test]
    fn if_case_takes_a_pattern_an_equals_sign_and_a_subject() {
        let stmts = body("if case .circle(let r) = shape { use(r) } else { other() }");
        match stmts[0].kind() {
            StmtKind::IfCase {
                label: CaseLabel::Patterns(patterns),
                else_body,
                ..
            } => {
                assert_eq!(patterns.len(), 1);
                assert!(else_body.is_some());
            }
            other => panic!("expected an if case, got {other:?}"),
        }
        assert!(matches!(
            body("if case (0, let y) = t { }")[0].kind(),
            StmtKind::IfCase {
                label: CaseLabel::Tuples(_),
                ..
            }
        ));
        assert!(matches!(
            body("if case 1...5 = n { }")[0].kind(),
            StmtKind::IfCase {
                label: CaseLabel::Values(_),
                ..
            }
        ));
    }

    #[test]
    fn a_closure_lists_its_parameters_before_in() {
        let e = expr("{ a, b in a + b }");
        let closure = closure_of(&e);
        let names: Vec<&str> = closure
            .params()
            .map(|p| p.iter().map(ClosureParam::name).collect())
            .unwrap_or_default();
        assert_eq!(names, vec!["a", "b"]);
        assert_eq!(closure.body().len(), 1);
    }

    #[test]
    fn a_closure_may_annotate_its_parameters_and_result() {
        let e = expr("{ (a: Int, b: Int) -> Int in a + b }");
        let closure = closure_of(&e);
        let params = closure.params().unwrap();
        assert_eq!(params[0].ty(), Some(&TypeRef::from("Int")));
        assert_eq!(closure.ret(), Some(&TypeRef::from("Int")));
    }

    #[test]
    fn a_closure_without_in_has_no_parameter_list_and_dollar_names_are_identifiers() {
        let e = expr("{ $0 + $1 }");
        let closure = closure_of(&e);
        assert!(closure.params().is_none());
        assert_eq!(
            closure.body()[0].kind(),
            &StmtKind::Expr(ex(ExprKind::Binary {
                op: BinOp::Add,
                lhs: Box::new(ex(ExprKind::Ident("$0".to_string()))),
                rhs: Box::new(ex(ExprKind::Ident("$1".to_string()))),
            }))
        );
    }

    #[test]
    fn a_closure_after_a_call_or_a_member_is_its_last_argument() {
        match expr("xs.map { $0 }").kind() {
            ExprKind::MemberCall { name, args, .. } => {
                assert_eq!(name, "map");
                assert_eq!(args.len(), 1);
            }
            other => panic!("{other:?}"),
        }
        match expr("apply(1) { $0 }").kind() {
            ExprKind::Call { callee, args } => {
                assert_eq!(callee, "apply");
                assert_eq!(args.len(), 2);
            }
            other => panic!("{other:?}"),
        }
        match expr("run { }").kind() {
            ExprKind::Call { args, .. } => assert_eq!(args.len(), 1),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_brace_after_a_condition_opens_the_body_and_not_a_closure() {
        let stmts = body(
            "if ready { go() }\nwhile ready { stop() }\nfor x in xs { use(x) }\nguard ready else { return }",
        );
        assert_eq!(stmts.len(), 4);
        assert!(matches!(stmts[0].kind(), StmtKind::If { .. }));
        assert!(matches!(stmts[2].kind(), StmtKind::For { .. }));
    }

    #[test]
    fn a_function_type_names_its_parameters_and_result() {
        let f = func("func f(a: (Int, String) -> Bool, b: () -> Void) {\n}");
        assert_eq!(
            f.params()[0].ty(),
            &TypeRef::new(
                "->".to_string(),
                vec![
                    TypeRef::from("Int"),
                    TypeRef::from("String"),
                    TypeRef::from("Bool")
                ]
            )
        );
        assert_eq!(
            f.params()[1].ty(),
            &TypeRef::new("->".to_string(), vec![TypeRef::from("Void")])
        );
    }

    #[test]
    fn a_function_may_be_declared_inside_a_body() {
        let stmts = body("func add(_ a: Int) -> Int { return a + 1 }\nlet x = add(2)");
        assert!(matches!(stmts[0].kind(), StmtKind::LocalFunc(_)));
        assert_eq!(stmts.len(), 2);
    }

    #[test]
    fn a_dictionary_literal_lists_key_value_pairs() {
        assert_eq!(
            expr("[1: 2, 3: 4]"),
            ex(ExprKind::DictLiteral(vec![
                (int(1), int(2)),
                (int(3), int(4))
            ]))
        );
        assert_eq!(expr("[:]"), ex(ExprKind::DictLiteral(Vec::new())));
    }

    #[test]
    fn a_dictionary_type_names_its_key_and_value() {
        let f = func("func f(a: [String: Int], b: [Int: [Int]]) {\n}");
        let array = |inner: TypeRef| TypeRef::new("Array".to_string(), vec![inner]);
        let dict = |k: TypeRef, v: TypeRef| TypeRef::new("Dictionary".to_string(), vec![k, v]);
        assert_eq!(
            f.params()[0].ty(),
            &dict(TypeRef::from("String"), TypeRef::from("Int"))
        );
        assert_eq!(
            f.params()[1].ty(),
            &dict(TypeRef::from("Int"), array(TypeRef::from("Int")))
        );
    }

    #[test]
    fn a_for_loop_may_name_the_key_and_the_value() {
        assert_eq!(
            body("for (k, v) in d { }"),
            vec![st(StmtKind::ForPair {
                key: "k".to_string(),
                value: "v".to_string(),
                iter: ex(ExprKind::Ident("d".to_string())),
                body: vec![],
            })]
        );
    }

    #[test]
    fn an_array_literal_lists_its_elements() {
        assert_eq!(
            expr("[1, 2, 3]"),
            ex(ExprKind::ArrayLiteral(vec![int(1), int(2), int(3)]))
        );
        assert_eq!(expr("[]"), ex(ExprKind::ArrayLiteral(Vec::new())));
    }

    #[test]
    fn a_subscript_indexes_the_expression_before_it_on_the_same_line() {
        assert_eq!(
            expr("a[1 + 2]"),
            ex(ExprKind::Index {
                base: Box::new(ex(ExprKind::Ident("a".to_string()))),
                index: Box::new(ex(ExprKind::Binary {
                    op: BinOp::Add,
                    lhs: Box::new(int(1)),
                    rhs: Box::new(int(2)),
                })),
            })
        );
    }

    #[test]
    fn a_bracket_on_the_next_line_starts_a_new_array_literal() {
        let stmts = body("let a = b\n[1]");
        assert_eq!(stmts.len(), 2);
    }

    #[test]
    fn an_array_type_in_brackets_means_array_of_its_element() {
        let f = func("func f(a: [Int], b: [[String]]) -> [Bool] {\n}");
        assert_eq!(
            f.params()[0].ty(),
            &TypeRef::new("Array".to_string(), vec![TypeRef::from("Int")])
        );
        assert_eq!(
            f.params()[1].ty(),
            &TypeRef::new(
                "Array".to_string(),
                vec![TypeRef::new(
                    "Array".to_string(),
                    vec![TypeRef::from("String")]
                )]
            )
        );
        assert_eq!(
            f.ret(),
            Some(&TypeRef::new(
                "Array".to_string(),
                vec![TypeRef::from("Bool")]
            ))
        );
    }

    #[test]
    fn an_optional_array_and_an_array_of_optionals_are_both_written() {
        let f = func("func f(a: [Int]?, b: [Int?]) {\n}");
        let array = |inner: TypeRef| TypeRef::new("Array".to_string(), vec![inner]);
        let optional = |inner: TypeRef| TypeRef::new("Optional".to_string(), vec![inner]);
        assert_eq!(f.params()[0].ty(), &optional(array(TypeRef::from("Int"))));
        assert_eq!(f.params()[1].ty(), &array(optional(TypeRef::from("Int"))));
    }

    #[test]
    fn nil_coalescing_binds_looser_than_addition_and_tighter_than_comparison() {
        assert_eq!(
            expr("a ?? b + 1 == c"),
            bin(
                BinOp::Eq,
                ex(ExprKind::Coalesce {
                    lhs: Box::new(id("a")),
                    rhs: Box::new(bin(BinOp::Add, id("b"), int(1))),
                }),
                id("c")
            )
        );
    }

    #[test]
    fn nil_coalescing_associates_to_the_right() {
        let e = expr("a ?? b ?? c");
        let ExprKind::Coalesce { lhs, rhs } = e.kind() else {
            panic!("expected a coalescing");
        };
        assert_eq!(lhs.kind(), &ExprKind::Ident("a".to_string()));
        assert!(matches!(rhs.kind(), ExprKind::Coalesce { .. }));
    }

    #[test]
    fn a_question_mark_before_a_dot_starts_a_chain_that_runs_to_the_end_of_the_postfix() {
        let e = expr("a?.b?.m(1).c");
        let ExprKind::OptionalChain { subject, link } = e.kind() else {
            panic!("expected an optional chain");
        };
        assert_eq!(subject.kind(), &ExprKind::Ident("a".to_string()));
        let ExprKind::OptionalChain { subject, link } = link.kind() else {
            panic!("expected a nested chain");
        };
        assert!(matches!(subject.kind(), ExprKind::Member { .. }));
        let ExprKind::Member { base, name } = link.kind() else {
            panic!("expected a member read after the call");
        };
        assert_eq!(name, "c");
        assert!(matches!(base.kind(), ExprKind::MemberCall { .. }));
    }

    #[test]
    fn an_exclamation_mark_after_a_value_unwraps_it() {
        assert_eq!(expr("a!"), ex(ExprKind::Unwrap(Box::new(id("a")))));
    }

    #[test]
    fn nil_is_a_literal_and_not_a_name() {
        assert_eq!(expr("nil"), ex(ExprKind::Nil));
        assert!(try_parse("func f() { let nil = 1 }").is_err());
    }

    #[test]
    fn a_question_mark_after_a_type_makes_it_optional() {
        let f = func("func f(_ x: Int??) -> Node? { }");
        let param = &f.params()[0];
        assert_eq!(param.ty().name(), "Optional");
        assert_eq!(param.ty().args()[0].name(), "Optional");
        assert_eq!(f.ret().map(|t| t.name()), Some("Optional"));
    }

    #[test]
    fn if_var_and_while_var_bind_a_mutable_name() {
        let stmts = body("if var v = x { }\nwhile var w = y { }");
        assert!(matches!(
            stmts[0].kind(),
            StmtKind::IfLet { mutable: true, .. }
        ));
        assert!(matches!(
            stmts[1].kind(),
            StmtKind::WhileLet { mutable: true, .. }
        ));
        let lets = body("if let v = x { }\nwhile let w = y { }");
        assert!(matches!(
            lets[0].kind(),
            StmtKind::IfLet { mutable: false, .. }
        ));
        assert!(matches!(
            lets[1].kind(),
            StmtKind::WhileLet { mutable: false, .. }
        ));
    }

    #[test]
    fn guard_takes_a_condition_or_a_binding_and_an_else_body() {
        let stmts = body(
            "guard x > 0 else { return }\nguard let v = y else { return }\nguard var w = z else { return }",
        );
        assert!(matches!(stmts[0].kind(), StmtKind::Guard { .. }));
        assert!(matches!(
            stmts[1].kind(),
            StmtKind::GuardLet { mutable: false, .. }
        ));
        assert!(matches!(
            stmts[2].kind(),
            StmtKind::GuardLet { mutable: true, .. }
        ));
    }

    #[test]
    fn guard_needs_an_else_body() {
        assert!(try_parse("func f() { guard x > 0 { } }").is_err());
    }

    #[test]
    fn casts_bind_tighter_than_nil_coalescing_and_looser_than_range() {
        let e = expr("a as? B ?? c");
        let ExprKind::Coalesce { lhs, .. } = e.kind() else {
            panic!("expected a coalescing");
        };
        assert!(matches!(
            lhs.kind(),
            ExprKind::Cast {
                forced: false,
                checked: true,
                ..
            }
        ));
    }

    #[test]
    fn is_as_question_and_as_exclamation_differ_in_their_flags() {
        for (src, forced, checked) in [
            ("a is B", false, false),
            ("a as? B", false, true),
            ("a as! B", true, true),
        ] {
            let e = expr(src);
            let ExprKind::Cast {
                forced: f,
                checked: c,
                ty,
                ..
            } = e.kind()
            else {
                panic!("expected a cast");
            };
            assert_eq!((*f, *c), (forced, checked), "{src}");
            assert_eq!(ty.name(), "B");
        }
    }

    #[test]
    fn a_plain_as_coerces_to_a_type() {
        let e = expr("a as [Int]");
        let ExprKind::Coerce { ty, .. } = e.kind() else {
            panic!("expected a coercion");
        };
        assert_eq!(ty.name(), "Array");
    }

    #[test]
    fn if_let_binds_a_name_to_an_expression() {
        let stmts = body("if let v = x {\n print(v)\n} else if let w = y {\n print(w)\n}");
        let StmtKind::IfLet {
            name, else_body, ..
        } = stmts[0].kind()
        else {
            panic!("expected an if let");
        };
        assert_eq!(name, "v");
        let chained = else_body.as_ref().expect("an else branch");
        assert!(matches!(chained[0].kind(), StmtKind::IfLet { .. }));
    }

    #[test]
    fn a_class_may_name_a_superclass() {
        let Decl::Struct(class) = try_parse("class B: A { var y: Int }").unwrap() else {
            panic!("expected a class");
        };
        assert_eq!(class.superclass(), Some(&TypeRef::from("A")));
        assert_eq!(class.fields().len(), 1);
    }

    #[test]
    fn a_var_member_of_an_optional_type_defaults_to_nil() {
        let Decl::Struct(class) = try_parse(
            "class A { var next: A?\n weak var back: A?\n var hops: Int??\n var n: Int }",
        )
        .unwrap() else {
            panic!("expected a class");
        };
        let defaults: Vec<bool> = class
            .fields()
            .iter()
            .map(|f| f.default().is_some_and(|d| d.kind() == &ExprKind::Nil))
            .collect();
        assert_eq!(defaults, [true, true, true, false]);
    }

    #[test]
    fn a_let_member_of_an_optional_type_has_no_default() {
        let Decl::Struct(s) = try_parse("struct S { let a: Int?\n var b: [Int?] }").unwrap() else {
            panic!("expected a struct");
        };
        assert!(s.fields().iter().all(|f| f.default().is_none()));
    }

    #[test]
    fn a_written_default_replaces_the_nil_default_of_an_optional_member() {
        let Decl::Struct(s) = try_parse("struct S { var a: Int? = 3 }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(
            s.fields()[0].default().map(|d| d.kind()),
            Some(&ExprKind::Int(3))
        );
    }

    #[test]
    fn a_class_has_no_superclass_by_default() {
        let Decl::Struct(class) = try_parse("class A { var x: Int }").unwrap() else {
            panic!("expected a class");
        };
        assert_eq!(class.superclass(), None);
    }

    #[test]
    fn the_name_after_a_struct_is_a_conformance_and_never_a_superclass() {
        let Decl::Struct(s) = try_parse("struct S: A { var x: Int }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(s.superclass(), None);
        assert_eq!(s.conformances(), ["A"]);
    }

    #[test]
    fn override_marks_an_initializer_as_overriding() {
        let Decl::Func(f) = try_parse("override init(x: Int) { }").unwrap() else {
            panic!("expected a function");
        };
        assert!(f.is_init() && f.is_override());
        assert_eq!(f.params().len(), 1);
    }

    #[test]
    fn nonmutating_marks_a_function_that_does_not_change_its_value() {
        assert!(!func("nonmutating func f() { }").is_mutating());
        assert!(func("mutating func f() { }").is_mutating());
        assert!(try_parse("nonmutating f() { }").is_err());
    }

    #[test]
    fn override_marks_a_function_as_overriding() {
        let f = func("override func f() { }");
        assert!(f.is_override());
        assert!(!func("func f() { }").is_override());
    }

    #[test]
    fn override_must_be_followed_by_func_or_init() {
        assert!(try_parse("override var x: Int").is_err());
        assert!(try_parse("override class C { }").is_err());
    }

    #[test]
    fn unowned_marks_a_class_member() {
        let Decl::Struct(class) = try_parse("class C { unowned var p: P\n var n: Int }").unwrap()
        else {
            panic!("expected a class");
        };
        assert!(class.fields()[0].is_unowned());
        assert!(!class.fields()[1].is_unowned());
    }

    #[test]
    fn weak_marks_a_class_member() {
        let Decl::Struct(class) = try_parse("class C { weak var p: P?\n var n: Int }").unwrap()
        else {
            panic!("expected a class");
        };
        assert!(class.fields()[0].is_weak());
        assert!(!class.fields()[1].is_weak());
    }

    #[test]
    fn weak_is_rejected_in_a_struct() {
        assert!(try_parse("struct S { weak var p: P? }").is_err());
    }

    #[test]
    fn weak_and_unowned_cannot_be_combined() {
        assert!(try_parse("class C { weak unowned var p: P? }").is_err());
        assert!(try_parse("class C { unowned weak var p: P? }").is_err());
    }

    #[test]
    fn unowned_is_rejected_in_a_struct() {
        assert!(try_parse("struct S { unowned var p: P }").is_err());
    }

    #[test]
    fn unowned_must_be_followed_by_var_or_let() {
        assert!(try_parse("class C { unowned p: P }").is_err());
    }

    #[test]
    fn deinit_declares_a_member_without_parameters() {
        let f = func("deinit { print(1) }");
        assert!(f.is_deinit());
        assert_eq!(f.name(), "deinit");
        assert!(f.params().is_empty());
        assert!(!func("func f() { }").is_deinit());
    }

    #[test]
    fn deinit_cannot_take_parameters() {
        assert!(try_parse("deinit(x: Int) { }").is_err());
    }

    #[test]
    fn deinit_cannot_be_used_as_a_name() {
        assert!(try_parse("func f() { let deinit = 1 }").is_err());
    }

    #[test]
    fn super_init_parses_as_a_member_call_on_super() {
        let e = expr("super.init(x: 1)");
        let ExprKind::MemberCall { base, name, args } = e.kind() else {
            panic!("expected a member call");
        };
        assert_eq!(base.kind(), &ExprKind::Ident("super".to_string()));
        assert_eq!(name, "init");
        assert_eq!(args.len(), 1);
    }

    #[test]
    fn init_after_a_dot_on_any_value_is_a_member_call_for_the_checker_to_judge() {
        let e = expr("a.init()");
        assert!(matches!(e.kind(), ExprKind::MemberCall { name, .. } if name == "init"));
    }

    fn declared(declarations: &str, src: &str) -> Result<Expr, ParseError> {
        let tokens = lex(&format!("{declarations}\nfunc f() {{\nlet x = {src}\n}}")).unwrap();
        let items = crate::items::split_items(&tokens).unwrap();
        let item = items
            .iter()
            .find(|i| i.kind() == crate::items::ItemKind::Func)
            .unwrap();
        match parse_item(item.tokens())? {
            Decl::Func(f) => match f.body()[0].kind() {
                StmtKind::Let { init: Some(e), .. } => Ok(e.clone()),
                other => panic!("expected a let with initializer, got {other:?}"),
            },
            other => panic!("expected a func, got {other:?}"),
        }
    }

    const BETWEEN: &str = "precedencegroup Between {\n  associativity: right\n  higherThan: AdditionPrecedence\n  lowerThan: MultiplicationPrecedence\n}\ninfix operator ^^: Between";

    #[test]
    fn a_custom_group_between_two_standard_groups_binds_between_them() {
        assert_eq!(
            declared(BETWEEN, "a + b ^^ c * d").unwrap(),
            bin(
                BinOp::Add,
                id("a"),
                operator_call("^^", vec![id("b"), bin(BinOp::Mul, id("c"), id("d"))])
            )
        );
    }

    #[test]
    fn a_right_associative_group_groups_to_the_right() {
        assert_eq!(
            declared(BETWEEN, "a ^^ b ^^ c").unwrap(),
            operator_call(
                "^^",
                vec![id("a"), operator_call("^^", vec![id("b"), id("c")])]
            )
        );
    }

    #[test]
    fn an_operator_in_the_addition_group_shares_its_level_with_plus() {
        let decl = "infix operator <+>: AdditionPrecedence";
        assert_eq!(
            declared(decl, "a + b <+> c").unwrap(),
            operator_call("<+>", vec![bin(BinOp::Add, id("a"), id("b")), id("c")])
        );
        assert_eq!(
            declared(decl, "a <+> b * c").unwrap(),
            operator_call("<+>", vec![id("a"), bin(BinOp::Mul, id("b"), id("c"))])
        );
    }

    #[test]
    fn an_operator_of_a_group_without_associativity_cannot_be_chained() {
        let decl =
            "precedencegroup Flat {\n  higherThan: AdditionPrecedence\n}\ninfix operator <=>: Flat";
        assert!(declared(decl, "a <=> b <=> c").is_err());
        assert!(declared(decl, "(a <=> b) <=> c").is_ok());
    }

    #[test]
    fn a_group_that_binds_tighter_than_every_standard_group_still_parses() {
        let decl = "precedencegroup Top {\n  associativity: left\n  higherThan: BitwiseShiftPrecedence\n}\ninfix operator **: Top";
        assert_eq!(
            declared(decl, "a * b ** c").unwrap(),
            bin(
                BinOp::Mul,
                id("a"),
                operator_call("**", vec![id("b"), id("c")])
            )
        );
    }

    #[test]
    fn a_group_below_the_default_precedence_still_parses() {
        let decl = "precedencegroup Low {\n  associativity: left\n  lowerThan: DefaultPrecedence\n}\ninfix operator <<<: Low\ninfix operator <+>";
        assert_eq!(
            declared(decl, "a <+> b <<< c").unwrap(),
            operator_call(
                "<<<",
                vec![operator_call("<+>", vec![id("a"), id("b")]), id("c")]
            )
        );
    }

    fn postfix_call(op: &str, operand: Expr) -> Expr {
        operator_call(&format!("{}{op}", crate::items::POSTFIX_KEY), vec![operand])
    }

    #[test]
    fn a_postfix_operator_applies_to_the_operand_before_it() {
        let decl = "postfix operator ++";
        assert_eq!(
            declared(decl, "a++ + 1").unwrap(),
            bin(BinOp::Add, postfix_call("++", id("a")), int(1))
        );
        assert_eq!(
            declared(decl, "a.b++").unwrap(),
            postfix_call("++", member(id("a"), "b"))
        );
        assert_eq!(
            declared(decl, "a++++").unwrap(),
            postfix_call("++", postfix_call("++", id("a")))
        );
    }

    #[test]
    fn a_prefix_operator_must_be_declared_as_prefix() {
        assert!(declared("postfix operator ++", "++a").is_err());
        assert!(declared("prefix operator ++", "++a").is_ok());
    }

    #[test]
    fn a_symbol_that_is_both_infix_and_postfix_is_told_apart_by_the_next_token() {
        let decl = "infix operator ++\npostfix operator ++";
        assert_eq!(
            declared(decl, "a ++ b").unwrap(),
            operator_call("++", vec![id("a"), id("b")])
        );
        assert_eq!(declared(decl, "a++").unwrap(), postfix_call("++", id("a")));
    }

    #[test]
    fn a_custom_infix_operator_applies_to_its_two_operands() {
        assert_eq!(
            operator_expr("infix operator <+>", "a <+> b"),
            operator_call("<+>", vec![id("a"), id("b")])
        );
    }

    #[test]
    fn a_custom_infix_operator_binds_looser_than_every_builtin_binary_operator() {
        assert_eq!(
            operator_expr("infix operator <+>", "a + 1 <+> b || c"),
            operator_call(
                "<+>",
                vec![
                    bin(BinOp::Add, id("a"), int(1)),
                    bin(BinOp::Or, id("b"), id("c"))
                ]
            )
        );
    }

    #[test]
    fn custom_infix_operators_associate_to_the_left() {
        assert_eq!(
            operator_expr("infix operator <+>", "a <+> b <+> c"),
            operator_call(
                "<+>",
                vec![operator_call("<+>", vec![id("a"), id("b")]), id("c")]
            )
        );
    }

    #[test]
    fn a_custom_prefix_operator_applies_to_the_operand_that_follows() {
        assert_eq!(
            operator_expr("prefix operator !!", "!!a + 1"),
            bin(BinOp::Add, operator_call("!!", vec![id("a")]), int(1))
        );
    }

    #[test]
    fn a_function_may_declare_that_it_throws() {
        assert!(func("func f() throws -> Int { return 1 }").is_throwing());
        assert!(!func("func f() -> Int { return 1 }").is_throwing());
        assert!(func("func f() throws { }").is_throwing());
    }

    #[test]
    fn rethrows_and_a_throwing_initializer_are_rejected_with_a_message() {
        assert!(try_parse("func f() rethrows { }").is_err());
        assert!(try_parse("struct S { init() throws { } }").is_err());
    }

    #[test]
    fn try_covers_the_expression_to_its_right() {
        assert_eq!(
            expr("try f() + 1"),
            ex(ExprKind::Try {
                kind: TryKind::Propagate,
                expr: Box::new(bin(
                    BinOp::Add,
                    ex(ExprKind::Call {
                        callee: "f".to_string(),
                        args: Vec::new()
                    }),
                    int(1)
                )),
            })
        );
    }

    #[test]
    fn try_may_be_optional_or_forced() {
        let kind = |src: &str| match expr(src).kind() {
            ExprKind::Try { kind, .. } => *kind,
            other => panic!("expected try, got {other:?}"),
        };
        assert_eq!(kind("try? f()"), TryKind::Optional);
        assert_eq!(kind("try! f()"), TryKind::Force);
        assert_eq!(kind("try f()"), TryKind::Propagate);
    }

    #[test]
    fn throw_takes_an_expression() {
        assert_eq!(
            body("throw E.bad"),
            vec![st(StmtKind::Throw(member(id("E"), "bad")))]
        );
    }

    #[test]
    fn defer_holds_a_block() {
        let found = body("defer { a = 1 }");
        assert!(matches!(found[0].kind(), StmtKind::Defer(inner) if inner.len() == 1));
    }

    #[test]
    fn a_do_statement_lists_its_catch_clauses() {
        let found = body(
            "do { f() } catch E.bad(let n) { a = n } catch let e as F { } catch is G { } catch let e { } catch { }",
        );
        let StmtKind::Do { body, catches } = found[0].kind() else {
            panic!("expected do");
        };
        assert_eq!(body.len(), 1);
        let kinds: Vec<&CatchKind> = catches.iter().map(Catch::kind).collect();
        assert!(matches!(kinds[0], CatchKind::Case(_)));
        assert!(matches!(kinds[1], CatchKind::Is(_, Some(name)) if name == "e"));
        assert!(matches!(kinds[2], CatchKind::Is(_, None)));
        assert!(matches!(kinds[3], CatchKind::All(Some(_))));
        assert!(matches!(kinds[4], CatchKind::All(None)));
    }

    #[test]
    fn a_do_statement_may_have_no_catch_clause() {
        let found = body("do { f() }");
        assert!(matches!(found[0].kind(), StmtKind::Do { catches, .. } if catches.is_empty()));
    }

    #[test]
    fn a_subscript_with_several_arguments_or_a_label_indexes_with_a_tuple() {
        let ExprKind::Index { index, .. } = expr("g[1, at: 2]").into_kind() else {
            panic!("expected an index");
        };
        let ExprKind::Tuple(items, labels) = index.kind() else {
            panic!("expected a tuple of arguments");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(labels, &[None, Some("at".to_string())]);
        let ExprKind::Index { index, .. } = expr("g[at: 2]").into_kind() else {
            panic!("expected an index");
        };
        assert!(matches!(index.kind(), ExprKind::Tuple(items, _) if items.len() == 1));
    }

    #[test]
    fn a_subscript_with_one_unlabeled_argument_keeps_it_as_the_index() {
        let ExprKind::Index { index, .. } = expr("g[1]").into_kind() else {
            panic!("expected an index");
        };
        assert_eq!(*index, ex(ExprKind::Int(1)));
    }

    #[test]
    fn a_type_followed_by_dot_type_is_a_metatype() {
        let found = func("func f(_ a: T.Type, _ b: [Int].Type?, _ c: Outer.Inner.Type) { }");
        let shown: Vec<String> = found
            .params()
            .iter()
            .map(|p| format!("{:?}", p.ty()))
            .collect();
        assert!(
            shown[0].contains("$Meta") && shown[0].contains("\"T\""),
            "{shown:?}"
        );
        assert!(
            shown[1].contains("Optional") && shown[1].contains("$Meta"),
            "{shown:?}"
        );
        assert!(
            shown[2].contains("$Meta") && shown[2].contains("Outer.Inner"),
            "{shown:?}"
        );
    }

    #[test]
    fn an_associated_type_may_have_requirements() {
        let p = protocol(
            "protocol Box {\n  associatedtype Item: Equatable & Shape\n  associatedtype Plain\n  associatedtype Other: Shape\n}",
        );
        assert_eq!(p.associated(), ["Item", "Plain", "Other"]);
        assert_eq!(
            p.associated_bounds(),
            [
                vec!["Equatable".to_string(), "Shape".to_string()],
                Vec::<String>::new(),
                vec!["Shape".to_string()],
            ]
        );
    }

    #[test]
    fn the_empty_parentheses_are_the_void_type_and_the_unit_value() {
        assert_eq!(
            func("func f(_ d: ()) -> () { }").params()[0].ty(),
            &TypeRef::from("Void")
        );
        assert_eq!(
            func("func f() -> () { }").ret(),
            Some(&TypeRef::from("Void"))
        );
        assert_eq!(expr("()"), ex(ExprKind::Tuple(Vec::new(), Vec::new())));
    }

    #[test]
    fn a_function_type_may_take_or_return_the_empty_tuple() {
        let found = func("func f(_ g: (Int) -> (), _ h: () -> ()) { }");
        let params = found.params();
        assert_eq!(
            params[0].ty(),
            &TypeRef::new(
                "->".to_string(),
                vec![TypeRef::from("Int"), TypeRef::from("Void")]
            )
        );
        assert_eq!(
            params[1].ty(),
            &TypeRef::new("->".to_string(), vec![TypeRef::from("Void")])
        );
    }

    #[test]
    fn the_empty_tuple_may_be_a_type_argument() {
        let found = func("func f(_ h: Holder<()>) { }");
        assert_eq!(
            found.params()[0].ty(),
            &TypeRef::new("Holder".to_string(), vec![TypeRef::from("Void")])
        );
    }

    #[test]
    fn a_type_alias_names_a_type() {
        let Decl::Alias(alias) = try_parse("typealias Interval = (lo: Int, hi: Int)").unwrap()
        else {
            panic!("expected an alias");
        };
        assert_eq!(alias.name(), "Interval");
        assert!(alias.generics().is_empty());
        assert_eq!(alias.target().args().len(), 2);
    }

    #[test]
    fn a_type_alias_may_take_type_parameters_and_name_a_function_type() {
        let Decl::Alias(pair) = try_parse("typealias Pair<T> = (T, T)").unwrap() else {
            panic!("expected an alias");
        };
        assert_eq!(pair.generics(), ["T"]);
        let Decl::Alias(callback) = try_parse("typealias Callback<T> = (T) -> ()").unwrap() else {
            panic!("expected an alias");
        };
        assert_eq!(callback.target().name(), "->");
        let Decl::Alias(boxed) = try_parse("typealias IntBox = Box<Int>").unwrap() else {
            panic!("expected an alias");
        };
        assert_eq!(
            boxed.target(),
            &TypeRef::new("Box".to_string(), vec![TypeRef::from("Int")])
        );
    }

    #[test]
    fn a_type_alias_cannot_constrain_its_type_parameters() {
        assert!(try_parse("typealias Pair<T: Shape> = (T, T)").is_err());
        assert!(try_parse("typealias Broken").is_err());
    }

    #[test]
    fn a_case_may_test_a_type_or_bind_a_value_cast_to_a_type() {
        let found = body(
            "switch x {\ncase is A, is B: f()\ncase let a as C: f()\ncase var d as D: f()\ndefault: f()\n}",
        );
        let StmtKind::Switch { cases, .. } = found[0].kind() else {
            panic!("expected a switch");
        };
        let types = |at: usize| match cases[at].label() {
            CaseLabel::Types(found) => found.clone(),
            other => panic!("expected types, got {other:?}"),
        };
        assert_eq!(types(0).len(), 2);
        assert_eq!(types(0)[1].ty(), &TypeRef::from("B"));
        assert_eq!(types(1)[0].binding(), Some(("a", false)));
        assert_eq!(types(2)[0].binding(), Some(("d", true)));
    }

    #[test]
    fn a_pattern_may_bind_a_payload_with_var() {
        let found = body(
            "switch x {\ncase .some(var v): f()\ncase .pair(let a, var b): f()\ncase var .triple(a, b, c): f()\ndefault: f()\n}",
        );
        let StmtKind::Switch { cases, .. } = found[0].kind() else {
            panic!("expected a switch");
        };
        let pattern = |at: usize| match cases[at].label() {
            CaseLabel::Patterns(found) => found[0].clone(),
            other => panic!("expected patterns, got {other:?}"),
        };
        assert!(pattern(0).is_mutable(0));
        assert!(!pattern(1).is_mutable(0) && pattern(1).is_mutable(1));
        assert!((0..3).all(|i| pattern(2).is_mutable(i)));
    }

    #[test]
    fn if_case_may_test_a_type() {
        let found = body("if case is A = x { f() }\nif case let a as B = x { f() }");
        assert!(matches!(
            found[0].kind(),
            StmtKind::IfCase {
                label: CaseLabel::Types(_),
                ..
            } | StmtKind::IfConds { .. }
        ));
    }

    #[test]
    fn identity_operators_bind_like_equality() {
        let e = expr("a === b && c !== d");
        assert_eq!(
            e,
            bin(
                BinOp::And,
                bin(BinOp::Is, id("a"), id("b")),
                bin(BinOp::IsNot, id("c"), id("d"))
            )
        );
    }

    fn id(s: &str) -> Expr {
        ex(ExprKind::Ident(s.to_string()))
    }

    fn bin(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
        ex(ExprKind::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        })
    }

    fn unary(op: UnaryOp, e: Expr) -> Expr {
        ex(ExprKind::Unary {
            op,
            expr: Box::new(e),
        })
    }

    fn member(base: Expr, name: &str) -> Expr {
        ex(ExprKind::Member {
            base: Box::new(base),
            name: name.to_string(),
        })
    }

    fn range(lo: Expr, hi: Expr, inclusive: bool) -> Expr {
        ex(ExprKind::Range {
            lo: Box::new(lo),
            hi: Box::new(hi),
            inclusive,
        })
    }

    fn declare(name: &str, mutable: bool, ty: Option<&str>, init: Option<Expr>) -> Stmt {
        st(StmtKind::Let {
            name: name.to_string(),
            mutable,
            ty: ty.map(TypeRef::from),
            init,
        })
    }

    fn assign(target: Expr, op: Option<BinOp>, value: Expr) -> Stmt {
        st(StmtKind::Assign { target, op, value })
    }

    fn param(label: Option<&str>, name: &str, ty: &str) -> Param {
        Param::new(label.map(str::to_string), name.to_string(), ty.to_string())
    }

    fn field(name: &str, mutable: bool, ty: &str) -> Field {
        Field::new(name.to_string(), mutable, ty.to_string())
    }

    #[test]
    fn parameters_without_a_label_are_marked_by_an_underscore() {
        assert_eq!(
            func("func f(_ a: Int) { }").params(),
            vec![param(None, "a", "Int")]
        );
    }

    #[test]
    fn a_parameter_name_doubles_as_its_label_unless_renamed() {
        assert_eq!(
            func("func f(a: Int, outer inner: Bool) { }").params(),
            vec![
                param(Some("a"), "a", "Int"),
                param(Some("outer"), "inner", "Bool")
            ]
        );
    }

    #[test]
    fn a_declaration_is_known_by_its_name() {
        assert_eq!(try_parse("func f() { }").unwrap().name(), "f");
        assert_eq!(try_parse("struct P { }").unwrap().name(), "P");
    }

    #[test]
    fn a_class_declaration_is_a_struct_declaration_marked_as_a_class() {
        let Decl::Struct(class) = try_parse("class C { var x: Int }").unwrap() else {
            panic!("expected a class");
        };
        assert!(class.is_class());
        assert_eq!(class.fields().len(), 1);
        let Decl::Struct(plain) = try_parse("struct C { var x: Int }").unwrap() else {
            panic!("expected a struct");
        };
        assert!(!plain.is_class());
    }

    #[test]
    fn a_function_is_neither_mutating_nor_an_initializer_by_default() {
        let f = func("func f() { }");
        assert!(!f.is_mutating());
        assert!(!f.is_init());
        assert_eq!(f.owner(), None);
    }

    #[test]
    fn mutating_marks_a_function_as_mutating() {
        let f = func("mutating func f() { }");
        assert!(f.is_mutating());
        assert_eq!(f.name(), "f");
    }

    #[test]
    fn an_initializer_is_a_function_named_init_without_a_result() {
        let f = func("init(x: Int, y: Int) { self.x = x }");
        assert!(f.is_init());
        assert_eq!(f.name(), "init");
        assert_eq!(f.params().len(), 2);
        assert_eq!(f.ret(), None);
        assert_eq!(f.body().len(), 1);
    }

    #[test]
    fn an_initializer_records_the_type_parameters_it_declares() {
        assert_eq!(func("init<T>(x: T) { }").generics(), ["T"]);
    }

    #[test]
    fn mutating_must_be_followed_by_func() {
        assert!(try_parse("mutating init() { }").is_err());
    }

    #[test]
    fn giving_a_function_an_owner_qualifies_its_name() {
        let f = func("func bump() { }").with_owner("Counter");
        assert_eq!(f.owner(), Some("Counter"));
        assert_eq!(f.name(), "Counter.bump");
    }

    #[test]
    fn a_signature_parse_of_an_initializer_skips_its_body() {
        let Decl::Func(f) = parse_signature(&lex("init(x: Int) { self.x = x }").unwrap()).unwrap()
        else {
            panic!("expected a func");
        };
        assert!(f.is_init());
        assert!(f.body().is_empty());
    }

    #[test]
    fn init_and_mutating_cannot_be_used_as_names() {
        assert!(try_parse("func f() { let init = 1 }").is_err());
        assert!(try_parse("func f() { let mutating = 1 }").is_err());
    }

    #[test]
    fn a_function_remembers_the_line_it_starts_on() {
        assert_eq!(func("\n\nfunc f() { }").line(), 3);
    }

    #[test]
    fn a_struct_remembers_the_line_it_starts_on() {
        let Decl::Struct(s) = try_parse("\nstruct P { }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(s.line(), 2);
    }

    #[test]
    fn a_return_type_is_optional() {
        assert_eq!(func("func f() { }").ret(), None);
        assert_eq!(
            func("func f() -> Int { return 1 }").ret(),
            Some(&TypeRef::from("Int"))
        );
    }

    #[test]
    fn struct_fields_remember_whether_they_are_mutable() {
        let Decl::Struct(s) = try_parse("struct P { var x: Int; let y: Bool }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(s.name(), "P");
        assert_eq!(
            s.fields(),
            vec![field("x", true, "Int"), field("y", false, "Bool")]
        );
    }

    #[test]
    fn struct_fields_may_be_separated_by_newlines() {
        let Decl::Struct(s) = try_parse("struct P {\n var x: Int\n var y: Int\n}").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(s.fields().len(), 2);
    }

    #[test]
    fn declarations_may_omit_the_type_or_the_initializer() {
        assert_eq!(
            body("var a = 1\nlet b: Int = 2\nvar c: Int"),
            vec![
                declare("a", true, None, Some(int(1))),
                declare("b", false, Some("Int"), Some(int(2))),
                declare("c", true, Some("Int"), None),
            ]
        );
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        assert_eq!(
            expr("1 + 2 * 3"),
            bin(BinOp::Add, int(1), bin(BinOp::Mul, int(2), int(3)))
        );
    }

    #[test]
    fn bitwise_and_binds_like_multiplication_and_or_and_xor_like_addition() {
        assert_eq!(
            expr("1 | 2 & 3"),
            bin(BinOp::BitOr, int(1), bin(BinOp::BitAnd, int(2), int(3)))
        );
        assert_eq!(
            expr("1 | 2 ^ 3"),
            bin(BinOp::BitXor, bin(BinOp::BitOr, int(1), int(2)), int(3))
        );
        assert_eq!(
            expr("1 + 2 & 3"),
            bin(BinOp::Add, int(1), bin(BinOp::BitAnd, int(2), int(3)))
        );
    }

    #[test]
    fn a_shift_binds_tighter_than_multiplication_and_looser_than_the_operand() {
        assert_eq!(
            expr("1 + 2 << 3"),
            bin(BinOp::Add, int(1), bin(BinOp::Shl, int(2), int(3)))
        );
        assert_eq!(
            expr("2 * 3 >> 1"),
            bin(BinOp::Mul, int(2), bin(BinOp::Shr, int(3), int(1)))
        );
    }

    #[test]
    fn bitwise_results_compare_after_the_bitwise_operation() {
        assert_eq!(
            expr("a & 1 == 0"),
            bin(BinOp::Eq, bin(BinOp::BitAnd, id("a"), int(1)), int(0))
        );
    }

    #[test]
    fn bitwise_not_is_a_prefix_operator() {
        assert_eq!(
            expr("~a & b"),
            bin(BinOp::BitAnd, unary(UnaryOp::BitNot, id("a")), id("b"))
        );
    }

    #[test]
    fn assignment_may_combine_with_a_bitwise_operator() {
        assert_eq!(
            body("a &= 1\na |= 2\na ^= 3\na <<= 4\na >>= 5"),
            vec![
                assign(id("a"), Some(BinOp::BitAnd), int(1)),
                assign(id("a"), Some(BinOp::BitOr), int(2)),
                assign(id("a"), Some(BinOp::BitXor), int(3)),
                assign(id("a"), Some(BinOp::Shl), int(4)),
                assign(id("a"), Some(BinOp::Shr), int(5)),
            ]
        );
    }

    #[test]
    fn an_in_out_argument_is_not_a_bitwise_and() {
        assert!(try_parse("func f() { g(&x) }").is_ok());
    }

    #[test]
    fn binary_operators_of_equal_precedence_associate_to_the_left() {
        assert_eq!(
            expr("1 - 2 - 3"),
            bin(BinOp::Sub, bin(BinOp::Sub, int(1), int(2)), int(3))
        );
    }

    #[test]
    fn parentheses_override_precedence() {
        assert_eq!(
            expr("(1 + 2) * 3"),
            bin(BinOp::Mul, bin(BinOp::Add, int(1), int(2)), int(3))
        );
    }

    #[test]
    fn comparison_binds_looser_than_arithmetic_and_logic_looser_still() {
        assert_eq!(
            expr("a + 1 < b || c && d"),
            bin(
                BinOp::Or,
                bin(BinOp::Lt, bin(BinOp::Add, id("a"), int(1)), id("b")),
                bin(BinOp::And, id("c"), id("d")),
            )
        );
    }

    #[test]
    fn unary_operators_apply_to_the_operand_that_follows() {
        assert_eq!(
            expr("-a * !b"),
            bin(
                BinOp::Mul,
                unary(UnaryOp::Neg, id("a")),
                unary(UnaryOp::Not, id("b")),
            )
        );
    }

    #[test]
    fn literals_cover_integers_booleans_and_strings() {
        assert_eq!(expr("true"), ex(ExprKind::Bool(true)));
        assert_eq!(expr("false"), ex(ExprKind::Bool(false)));
        assert_eq!(expr("\"hi\""), ex(ExprKind::Str("hi".to_string())));
    }

    #[test]
    fn calls_carry_optional_argument_labels() {
        assert_eq!(
            expr("P(x: 1, 2)"),
            ex(ExprKind::Call {
                callee: "P".to_string(),
                args: vec![
                    Arg::new(Some("x".to_string()), int(1)),
                    Arg::new(None, int(2))
                ],
            })
        );
    }

    #[test]
    fn member_access_chains_to_the_left() {
        assert_eq!(expr("a.b.c"), member(member(id("a"), "b"), "c"));
    }

    #[test]
    fn ranges_are_half_open_or_closed_and_bind_looser_than_addition() {
        assert_eq!(
            expr("0..<n + 1"),
            range(int(0), bin(BinOp::Add, id("n"), int(1)), false)
        );
        assert_eq!(expr("1...3"), range(int(1), int(3), true));
    }

    #[test]
    fn assignment_may_combine_with_an_arithmetic_operator() {
        assert_eq!(
            body("s = 1\ns += 2\np.x *= 3"),
            vec![
                assign(id("s"), None, int(1)),
                assign(id("s"), Some(BinOp::Add), int(2)),
                assign(member(id("p"), "x"), Some(BinOp::Mul), int(3)),
            ]
        );
    }

    #[test]
    fn only_variables_and_members_can_be_assigned() {
        assert!(try_parse("func f() { 1 = 2 }").is_err());
    }

    #[test]
    fn if_chains_nest_else_if_inside_the_else_branch() {
        let stmts = body("if a { return 1 } else if b { return 2 } else { return 3 }");
        let StmtKind::If {
            else_body: Some(outer_else),
            ..
        } = stmts[0].kind()
        else {
            panic!("expected an if with else");
        };
        let StmtKind::If {
            else_body: Some(inner_else),
            ..
        } = outer_else[0].kind()
        else {
            panic!("expected a nested if with else");
        };
        assert_eq!(inner_else, &vec![st(StmtKind::Return(Some(int(3))))]);
    }

    #[test]
    fn while_loops_take_a_condition_and_a_body() {
        assert_eq!(
            body("while a < 3 { a += 1 }"),
            vec![st(StmtKind::While {
                cond: bin(BinOp::Lt, id("a"), int(3)),
                body: vec![assign(id("a"), Some(BinOp::Add), int(1))],
            })]
        );
    }

    #[test]
    fn for_loops_iterate_a_variable_over_a_range() {
        assert_eq!(
            body("for k in 0..<3 { }"),
            vec![st(StmtKind::For {
                var: "k".to_string(),
                iter: range(int(0), int(3), false),
                body: vec![],
            })]
        );
    }

    #[test]
    fn return_takes_a_value_only_when_one_follows_on_the_same_line() {
        assert_eq!(body("return"), vec![st(StmtKind::Return(None))]);
        assert_eq!(
            body("return\n1"),
            vec![st(StmtKind::Return(None)), st(StmtKind::Expr(int(1)))]
        );
        assert_eq!(body("return 1"), vec![st(StmtKind::Return(Some(int(1))))]);
    }

    #[test]
    fn break_and_continue_take_a_label_only_when_one_follows_on_the_same_line() {
        assert_eq!(body("break"), vec![st(StmtKind::Break(None))]);
        assert_eq!(body("continue"), vec![st(StmtKind::Continue(None))]);
        assert_eq!(
            body("break outer"),
            vec![st(StmtKind::Break(Some("outer".to_string())))]
        );
        assert_eq!(
            body("continue outer"),
            vec![st(StmtKind::Continue(Some("outer".to_string())))]
        );
        assert_eq!(
            body("break\nouter"),
            vec![st(StmtKind::Break(None)), st(StmtKind::Expr(id("outer")))]
        );
    }

    #[test]
    fn a_label_names_the_loop_or_switch_that_follows_it() {
        assert_eq!(
            body("outer: while true { }"),
            vec![st(StmtKind::Labeled {
                label: "outer".to_string(),
                stmt: Box::new(st(StmtKind::While {
                    cond: ex(ExprKind::Bool(true)),
                    body: vec![],
                })),
            })]
        );
        assert_eq!(
            body("outer: for k in 0..<3 { }"),
            vec![st(StmtKind::Labeled {
                label: "outer".to_string(),
                stmt: Box::new(st(StmtKind::For {
                    var: "k".to_string(),
                    iter: range(int(0), int(3), false),
                    body: vec![],
                })),
            })]
        );
    }

    #[test]
    fn a_label_must_precede_a_loop_or_a_switch() {
        assert!(
            try_parse("func f() { outer: return }")
                .unwrap_err()
                .message()
                .contains("label")
        );
    }

    #[test]
    fn statements_are_separated_by_newlines_or_semicolons() {
        assert_eq!(body("a = 1; b = 2\nc = 3").len(), 3);
    }

    #[test]
    fn two_statements_on_one_line_need_a_separator() {
        assert!(try_parse("func f() { a = 1 b = 2 }").is_err());
    }

    #[test]
    fn an_expression_ends_at_the_end_of_its_line() {
        assert_eq!(
            body("let a = 1\n-2"),
            vec![
                declare("a", false, None, Some(int(1))),
                st(StmtKind::Expr(unary(UnaryOp::Neg, int(2)))),
            ]
        );
    }

    fn protocol(src: &str) -> ProtocolDecl {
        match try_parse(src).unwrap() {
            Decl::Protocol(p) => p,
            other => panic!("expected a protocol, got {other:?}"),
        }
    }

    #[test]
    fn a_protocol_lists_method_requirements_without_bodies() {
        let p = protocol(
            "protocol Shape {\n  func area() -> Int\n  mutating func grow(by: Int)\n  func same(_ other: Self) -> Bool\n}",
        );
        assert_eq!(p.name(), "Shape");
        let names: Vec<&str> = p.requirements().iter().map(|r| r.name()).collect();
        assert_eq!(names, ["area", "grow", "same"]);
        assert!(!p.requirements()[0].is_mutating());
        assert!(p.requirements()[1].is_mutating());
        assert_eq!(p.requirements()[0].ret(), Some(&TypeRef::from("Int")));
        assert_eq!(p.requirements()[2].params()[0].ty(), &TypeRef::from("Self"));
    }

    #[test]
    fn an_empty_protocol_is_allowed() {
        assert!(protocol("protocol Marker { }").requirements().is_empty());
    }

    #[test]
    fn a_protocol_requirement_cannot_have_a_body() {
        assert!(try_parse("protocol P {\n  func f() { }\n}").is_err());
    }

    #[test]
    fn a_type_lists_the_protocols_it_conforms_to() {
        let Decl::Struct(s) = try_parse("struct S: P, Q { var x: Int }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(s.conformances(), ["P", "Q"]);
        assert_eq!(s.superclass(), None);
        let Decl::Enum(e) = try_parse("enum E: P { case a }").unwrap() else {
            panic!("expected an enum");
        };
        assert_eq!(e.conformances(), ["P"]);
    }

    #[test]
    fn the_first_name_after_a_class_is_its_superclass_and_the_rest_are_protocols() {
        let Decl::Struct(c) = try_parse("class C: Base, P { var x: Int }").unwrap() else {
            panic!("expected a class");
        };
        assert_eq!(c.superclass(), Some(&TypeRef::from("Base")));
        assert_eq!(c.conformances(), ["P"]);
    }

    #[test]
    fn type_parameters_may_be_constrained_by_protocols() {
        let f = func("func f<T: P & Q, U>(_ x: T, _ y: U) { }");
        assert_eq!(f.generics(), ["T", "U"]);
        assert_eq!(f.bound(0), ["P", "Q"]);
        assert!(f.bound(1).is_empty());
        let Decl::Struct(s) = try_parse("struct Box<T: P> { var v: T }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(s.bound(0), ["P"]);
        let Decl::Enum(e) = try_parse("enum Opt<T: P> { case none }").unwrap() else {
            panic!("expected an enum");
        };
        assert_eq!(e.bound(0), ["P"]);
    }

    #[test]
    fn a_protocol_may_require_initializers() {
        let p = protocol("protocol P {\n  init()\n  init(n: Int, _ s: String)\n  func f()\n}");
        let names: Vec<&str> = p.requirements().iter().map(FuncDecl::name).collect();
        assert_eq!(names, ["init()", "init(n:Int,_:String)", "f"]);
        assert!(p.requirements()[0].is_init());
        assert!(!p.requirements()[2].is_init());
    }

    #[test]
    fn a_protocol_initializer_requirement_has_no_body() {
        assert!(try_parse("protocol P {\n  init() { }\n}").is_err());
    }

    #[test]
    fn a_protocol_declares_associated_types() {
        let p = protocol(
            "protocol Container {\n  associatedtype Item\n  associatedtype Index\n  func first() -> Item\n}",
        );
        assert_eq!(p.associated(), ["Item", "Index"]);
        assert_eq!(p.requirements().len(), 1);
        assert_eq!(p.requirements()[0].ret(), Some(&TypeRef::from("Item")));
    }

    #[test]
    fn a_type_binds_associated_types_with_typealias() {
        let Decl::Struct(s) =
            try_parse("struct S: Container {\n  typealias Item = Int\n  var v: Int\n}").unwrap()
        else {
            panic!("expected a struct");
        };
        assert_eq!(s.aliases(), [("Item".to_string(), TypeRef::from("Int"))]);
        assert_eq!(s.fields().len(), 1);
        let Decl::Enum(e) =
            try_parse("enum E: Container {\n  typealias Item = Bool\n  case a\n}").unwrap()
        else {
            panic!("expected an enum");
        };
        assert_eq!(e.aliases(), [("Item".to_string(), TypeRef::from("Bool"))]);
        assert_eq!(e.cases().len(), 1);
    }

    #[test]
    fn a_type_may_name_the_associated_type_of_a_type_parameter() {
        let f = func("func head<C: Container>(_ c: C) -> C.Item { }");
        assert_eq!(f.ret(), Some(&TypeRef::from("C.Item")));
        let optional = func("func head<C: Container>(_ c: C) -> C.Item? { }");
        assert_eq!(
            optional.ret(),
            Some(&TypeRef::new(
                "Optional".to_string(),
                vec![TypeRef::from("C.Item")]
            ))
        );
    }

    fn parse_on_a_large_stack(src: String) -> Result<(), ParseError> {
        crate::limits::run_with_large_stack(move || try_parse(&src).map(|_| ()))
            .expect("the parser thread starts")
    }

    #[test]
    fn nested_parentheses_are_limited_like_swift_structure_nesting() {
        let nested = |depth: usize| {
            format!(
                "func f() {{ let x = {}1{} }}",
                "(".repeat(depth),
                ")".repeat(depth)
            )
        };
        assert!(parse_on_a_large_stack(nested(200)).is_ok());
        let error = parse_on_a_large_stack(nested(300)).unwrap_err();
        assert!(
            error
                .message()
                .contains("structure nesting level exceeded maximum of 256"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn nested_blocks_are_limited_like_swift_structure_nesting() {
        let nested = |depth: usize| {
            format!(
                "func f() {{ {}{} }}",
                "if true { ".repeat(depth),
                "}".repeat(depth)
            )
        };
        assert!(parse_on_a_large_stack(nested(200)).is_ok());
        let error = parse_on_a_large_stack(nested(300)).unwrap_err();
        assert!(error.message().contains("structure nesting level"));
    }

    #[test]
    fn a_chain_of_prefix_operators_counts_as_nesting() {
        let source = format!("func f() {{ let x = {}1 }}", "- ".repeat(300));
        let error = parse_on_a_large_stack(source).unwrap_err();
        assert!(error.message().contains("structure nesting level"));
    }

    #[test]
    fn a_long_chain_of_operators_is_accepted_up_to_the_depth_limit() {
        let chain =
            |terms: usize| format!("func f() {{ let x = {} }}", vec!["1"; terms].join(" + "));
        assert!(parse_on_a_large_stack(chain(7000)).is_ok());
        let error = parse_on_a_large_stack(chain(9000)).unwrap_err();
        assert!(
            error
                .message()
                .contains("nesting depth exceeded the maximum of 8000"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn a_long_chain_of_member_accesses_counts_toward_the_depth_limit() {
        let chain = |links: usize| format!("func f() {{ let x = a{} }}", ".b".repeat(links));
        assert!(parse_on_a_large_stack(chain(7000)).is_ok());
        assert!(parse_on_a_large_stack(chain(9000)).is_err());
    }

    #[test]
    fn a_long_else_if_chain_counts_toward_the_depth_limit() {
        let chain = |links: usize| {
            format!(
                "func f() {{ if a {{ }}{} }}",
                " else if a { }".repeat(links)
            )
        };
        assert!(parse_on_a_large_stack(chain(7000)).is_ok());
        assert!(parse_on_a_large_stack(chain(9000)).is_err());
    }

    #[test]
    fn a_switch_with_very_many_cases_counts_toward_the_depth_limit() {
        let cases = |count: usize| {
            let mut body = String::new();
            for n in 0..count {
                body.push_str(&format!("case {n}: break\n"));
            }
            format!("func f() {{ switch a {{\n{body}default: break\n}} }}")
        };
        assert!(parse_on_a_large_stack(cases(7000)).is_ok());
        assert!(parse_on_a_large_stack(cases(9000)).is_err());
    }

    #[test]
    fn a_statement_deep_in_blocks_adds_its_expression_depth_to_the_block_depth() {
        let source = format!(
            "func f() {{ {}let x = {}{} }}",
            "if true { ".repeat(200),
            vec!["1"; 7900].join(" + "),
            "}".repeat(200)
        );
        assert!(parse_on_a_large_stack(source).is_err());
    }

    #[test]
    fn a_method_call_may_carry_explicit_type_arguments() {
        assert_eq!(
            expr("a.map<Int, Bool>(1)"),
            ex(ExprKind::GenericMemberCall {
                base: Box::new(id("a")),
                name: "map".to_string(),
                type_args: vec![TypeRef::from("Int"), TypeRef::from("Bool")],
                args: vec![Arg::new(None, int(1))],
            })
        );
    }

    #[test]
    fn a_comparison_after_a_member_is_not_taken_for_type_arguments() {
        assert_eq!(
            expr("a.b < c"),
            bin(BinOp::Lt, member(id("a"), "b"), id("c"))
        );
        assert_eq!(
            expr("a.b < c.d"),
            bin(BinOp::Lt, member(id("a"), "b"), member(id("c"), "d"))
        );
    }

    #[test]
    fn type_arguments_may_be_followed_by_a_member_chain_on_the_result() {
        let call = expr("a.map<Int>(1).x");
        let ExprKind::Member { base, name } = call.kind() else {
            panic!("expected a member access");
        };
        assert_eq!(name, "x");
        assert!(matches!(base.kind(), ExprKind::GenericMemberCall { .. }));
    }

    #[test]
    fn an_interpolated_string_is_a_concatenation_of_text_and_string_conversions() {
        let text = |s: &str| ex(ExprKind::Str(s.to_string()));
        let conversion = |inner: Expr| {
            ex(ExprKind::Call {
                callee: "String".to_string(),
                args: vec![Arg::new(None, inner)],
            })
        };
        assert_eq!(
            expr("\"a\\(x)b\""),
            bin(
                BinOp::Add,
                bin(BinOp::Add, text("a"), conversion(id("x"))),
                text("b")
            )
        );
        assert_eq!(expr("\"\\(x)\""), conversion(id("x")));
        assert_eq!(
            expr("\"\\(1 + 2)\""),
            conversion(bin(BinOp::Add, int(1), int(2)))
        );
    }

    #[test]
    fn a_leading_dot_names_an_enum_case_whose_type_comes_from_the_context() {
        assert_eq!(
            expr(".red"),
            ex(ExprKind::ImplicitMember {
                name: "red".to_string(),
                args: None,
            })
        );
        assert_eq!(
            expr(".circle(5)"),
            ex(ExprKind::ImplicitMember {
                name: "circle".to_string(),
                args: Some(vec![Arg::new(None, int(5))]),
            })
        );
        assert_eq!(
            expr(".rect(.red, 2)"),
            ex(ExprKind::ImplicitMember {
                name: "rect".to_string(),
                args: Some(vec![
                    Arg::new(
                        None,
                        ex(ExprKind::ImplicitMember {
                            name: "red".to_string(),
                            args: None,
                        })
                    ),
                    Arg::new(None, int(2))
                ]),
            })
        );
    }

    #[test]
    fn an_implicit_member_may_be_compared() {
        assert_eq!(
            expr("c == .red"),
            bin(
                BinOp::Eq,
                id("c"),
                ex(ExprKind::ImplicitMember {
                    name: "red".to_string(),
                    args: None,
                })
            )
        );
    }

    #[test]
    fn a_class_may_inherit_from_an_instance_of_a_generic_class() {
        let Decl::Struct(c) = try_parse("class D<T>: Base<T>, P { var x: Int }").unwrap() else {
            panic!("expected a class");
        };
        assert_eq!(c.generics(), ["T"]);
        assert_eq!(
            c.superclass(),
            Some(&TypeRef::new("Base".to_string(), vec![TypeRef::from("T")]))
        );
        assert_eq!(c.conformances(), ["P"]);
        let Decl::Struct(e) = try_parse("class E: Base<Int> { var x: Int }").unwrap() else {
            panic!("expected a class");
        };
        assert_eq!(
            e.superclass(),
            Some(&TypeRef::new(
                "Base".to_string(),
                vec![TypeRef::from("Int")]
            ))
        );
    }

    #[test]
    fn an_enum_case_may_label_its_payload_values() {
        let Decl::Enum(e) =
            try_parse("enum S { case rect(width: Int, height: Int)\ncase tag(Int, name: String)\ncase plain(Int) }")
                .unwrap()
        else {
            panic!("expected an enum");
        };
        assert_eq!(
            e.cases()[0].labels(),
            [Some("width".to_string()), Some("height".to_string())]
        );
        assert_eq!(e.cases()[1].labels(), [None, Some("name".to_string())]);
        assert_eq!(e.cases()[2].labels(), [None]);
        assert_eq!(
            e.cases()[1].payload(),
            [TypeRef::from("Int"), TypeRef::from("String")]
        );
    }

    #[test]
    fn a_pattern_may_repeat_the_labels_of_the_payload() {
        let stmts = body(
            "switch s {\ncase .rect(width: let w, height: _):\nprint(1)\ncase .tag(let a, let b):\nprint(2)\ndefault:\nprint(3)\n}",
        );
        let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
            panic!("expected a switch");
        };
        let CaseLabel::Patterns(first) = cases[0].label() else {
            panic!("expected patterns");
        };
        assert_eq!(
            first[0].labels(),
            [Some("width".to_string()), Some("height".to_string())]
        );
        assert_eq!(
            first[0].bindings(),
            Some(&[Some("w".to_string()), None][..])
        );
        let CaseLabel::Patterns(second) = cases[1].label() else {
            panic!("expected patterns");
        };
        assert_eq!(second[0].labels(), [None, None]);
    }

    #[test]
    fn keywords_cannot_be_used_as_names() {
        assert!(try_parse("func f() { let while = 1 }").is_err());
    }

    #[test]
    fn boolean_literals_cannot_be_used_as_names() {
        assert!(try_parse("func f() { let false = 1 }").is_err());
        assert!(try_parse("func f() { let true = 1 }").is_err());
    }

    #[test]
    fn tokens_after_the_closing_brace_are_rejected() {
        let mut tokens = lex("func f() { }").unwrap();
        tokens.extend(lex("x").unwrap());
        assert!(parse_item(&tokens).is_err());
    }

    #[test]
    fn errors_report_the_line_of_the_offending_token() {
        let err = try_parse("func f() {\n  let a = \n  )\n}").unwrap_err();
        assert_eq!(err.line(), 3);
    }

    #[test]
    fn a_block_without_its_closing_brace_is_an_error() {
        assert!(try_parse("func f() { let a = 1").is_err());
    }

    #[test]
    fn statements_remember_the_line_they_start_on() {
        let lines: Vec<u32> = body("a = 1\n\nb = 2").iter().map(Stmt::line).collect();
        assert_eq!(lines, vec![2, 4]);
    }

    #[test]
    fn expressions_remember_the_line_they_start_on() {
        let stmts = body("a = 1\nb = a + 2");
        let StmtKind::Assign { value, .. } = stmts[1].kind() else {
            panic!("expected an assignment");
        };
        let ExprKind::Binary { lhs, rhs, .. } = value.kind() else {
            panic!("expected a binary expression");
        };
        assert_eq!((value.line(), lhs.line(), rhs.line()), (3, 3, 3));
    }

    #[test]
    fn an_operand_may_continue_on_the_next_line_after_its_operator() {
        let stmts = body("let a = 1 +\n  2");
        let StmtKind::Let {
            init: Some(value), ..
        } = stmts[0].kind()
        else {
            panic!("expected a declaration");
        };
        let ExprKind::Binary { lhs, rhs, .. } = value.kind() else {
            panic!("expected a binary expression");
        };
        assert_eq!((lhs.line(), rhs.line()), (2, 3));
    }

    #[test]
    fn nodes_with_the_same_shape_are_equal_whatever_their_lines() {
        assert_eq!(
            Expr::new(1, ExprKind::Int(7)),
            Expr::new(9, ExprKind::Int(7))
        );
        assert_ne!(
            Expr::new(1, ExprKind::Int(7)),
            Expr::new(1, ExprKind::Int(8))
        );
    }

    #[test]
    fn a_signature_parse_ignores_the_body() {
        let decl =
            parse_signature(&lex("func f(a: Int) -> Bool { this is not code }").unwrap()).unwrap();
        match decl {
            Decl::Func(f) => {
                assert_eq!(f.name(), "f");
                assert_eq!(f.params().len(), 1);
                assert_eq!(f.ret(), Some(&TypeRef::from("Bool")));
                assert!(f.body().is_empty());
            }
            other => panic!("expected a func, got {other:?}"),
        }
    }

    #[test]
    fn a_signature_parse_of_a_struct_keeps_its_fields() {
        let decl = parse_signature(&lex("struct P { var x: Int }").unwrap()).unwrap();
        assert_eq!(
            decl,
            parse_item(&lex("struct P { var x: Int }").unwrap()).unwrap()
        );
    }

    #[test]
    fn an_enum_lists_its_cases_across_case_lines() {
        let decl = try_parse("enum Color {\n  case red, green\n  case blue\n}").unwrap();
        assert_eq!(
            decl,
            Decl::Enum(EnumDecl::new(
                1,
                "Color".to_string(),
                vec![
                    EnumCaseDecl::new("red".into(), vec![]),
                    EnumCaseDecl::new("green".into(), vec![]),
                    EnumCaseDecl::new("blue".into(), vec![]),
                ]
            ))
        );
    }

    #[test]
    fn an_enum_body_accepts_only_cases() {
        assert!(try_parse("enum Color { var x: Int }").is_err());
    }

    #[test]
    fn a_case_may_list_literals_and_ranges() {
        let stmts = body(
            "switch n {\ncase 1, -2:\nprint(1)\ncase 3...5, 6..<8:\nprint(2)\ncase \"a\":\nprint(3)\ncase true:\nprint(4)\ndefault:\nprint(5)\n}",
        );
        let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
            panic!("expected a switch");
        };
        assert_eq!(
            *cases[0].label(),
            CaseLabel::Values(vec![int(1), unary(UnaryOp::Neg, int(2))])
        );
        assert_eq!(
            *cases[1].label(),
            CaseLabel::Values(vec![
                range(int(3), int(5), true),
                range(int(6), int(8), false)
            ])
        );
        assert_eq!(
            *cases[2].label(),
            CaseLabel::Values(vec![ex(ExprKind::Str("a".to_string()))])
        );
        assert_eq!(
            *cases[3].label(),
            CaseLabel::Values(vec![ex(ExprKind::Bool(true))])
        );
    }

    #[test]
    fn a_switch_has_case_labels_a_default_and_bodies() {
        let stmts = body("switch c {\ncase .red, Color.green:\nprint(1)\ndefault:\nprint(2)\n}");
        let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
            panic!("expected a switch");
        };
        assert_eq!(cases.len(), 2);
        assert_eq!(
            *cases[0].label(),
            CaseLabel::Patterns(vec![
                Pattern::new(None, "red".into(), None),
                Pattern::new(Some("Color".into()), "green".into(), None),
            ])
        );
        assert_eq!(cases[0].body().len(), 1);
        assert_eq!(*cases[1].label(), CaseLabel::Default);
    }

    #[test]
    fn a_switch_case_may_have_an_empty_body() {
        let stmts = body("switch c {\ncase .red:\ndefault:\n}");
        let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
            panic!("expected a switch");
        };
        assert!(cases[0].body().is_empty());
    }

    #[test]
    fn a_statement_directly_in_a_switch_body_is_an_error() {
        assert!(try_parse("func f() { switch c { print(1) } }").is_err());
    }

    #[test]
    fn enum_cases_may_carry_payload_types() {
        let decl = try_parse("enum Shape { case circle(Int), rect(Int, Int), none }").unwrap();
        let Decl::Enum(shape) = decl else {
            panic!("expected an enum");
        };
        assert!(shape.has_payload());
        assert_eq!(
            shape.cases()[1].payload(),
            [TypeRef::from("Int"), TypeRef::from("Int")]
        );
        assert!(shape.cases()[2].payload().is_empty());
    }

    #[test]
    fn a_pattern_binds_payload_values_or_ignores_them() {
        let stmts = body("switch s {\ncase .rect(let w, _):\nprint(w)\ndefault:\nprint(0)\n}");
        let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
            panic!("expected a switch");
        };
        let CaseLabel::Patterns(patterns) = cases[0].label() else {
            panic!("expected patterns");
        };
        assert_eq!(
            patterns[0].bindings(),
            Some(&[Some("w".to_string()), None][..])
        );
    }

    #[test]
    fn calling_a_member_parses_as_a_member_call() {
        let call = expr("Shape.circle(5)");
        let ExprKind::MemberCall { name, args, .. } = call.kind() else {
            panic!("expected a member call");
        };
        assert_eq!(name, "circle");
        assert_eq!(args.len(), 1);
    }

    #[test]
    fn declarations_list_their_type_parameters() {
        assert_eq!(
            func("func id<T, U>(_ x: T) -> T { return x }").generics(),
            ["T", "U"]
        );
        let Decl::Struct(boxed) = try_parse("struct Box<T> { var value: T }").unwrap() else {
            panic!("expected a struct");
        };
        assert_eq!(boxed.generics(), ["T"]);
        let Decl::Enum(maybe) = try_parse("enum Maybe<T> { case some(T), none }").unwrap() else {
            panic!("expected an enum");
        };
        assert_eq!(maybe.generics(), ["T"]);
    }

    #[test]
    fn a_duplicate_type_parameter_is_an_error() {
        assert!(try_parse("func f<T, T>() { }").is_err());
    }

    #[test]
    fn type_positions_accept_type_arguments_including_nested_ones() {
        let decl = func("func f(_ x: Box<Maybe<Int>>) -> Pair<Int, Bool> { }");
        assert_eq!(decl.params()[0].ty().to_string(), "Box<Maybe<Int>>");
        assert_eq!(decl.ret().unwrap().to_string(), "Pair<Int,Bool>");
    }

    #[test]
    fn a_name_with_type_arguments_before_a_call_or_member_is_generic() {
        let call = expr("Box<Int>(value: 1)");
        let ExprKind::GenericCall {
            callee, type_args, ..
        } = call.kind()
        else {
            panic!("expected a generic call");
        };
        assert_eq!(callee, "Box");
        assert_eq!(type_args.len(), 1);
        let member = expr("Maybe<Int>.none");
        let ExprKind::Member { base, .. } = member.kind() else {
            panic!("expected a member");
        };
        assert!(matches!(base.kind(), ExprKind::GenericName { .. }));
    }

    #[test]
    fn comparisons_are_not_mistaken_for_type_arguments() {
        let e = expr("a < b");
        assert!(matches!(e.kind(), ExprKind::Binary { .. }));
        let e = expr("a < b && c > (d)");
        assert!(matches!(e.kind(), ExprKind::Binary { .. }));
    }

    #[test]
    fn a_keyword_may_label_an_argument_and_a_parameter() {
        assert_eq!(
            func("func f(while p: Int) { }").params(),
            vec![param(Some("while"), "p", "Int")]
        );
        let call = expr("xs.prefix(while: f)");
        let ExprKind::MemberCall { args, .. } = call.kind() else {
            panic!("expected a method call");
        };
        assert_eq!(args[0].label(), Some("while"));
    }

    #[test]
    fn a_parameter_may_be_an_underscore_with_only_a_type() {
        let decl = func("func f(_: Int, _ x: Int, _: Bool) { }");
        let names: Vec<&str> = decl.params().iter().map(|p| p.name()).collect();
        assert_eq!(names, ["$unnamed0", "x", "$unnamed2"]);
        assert!(decl.params().iter().all(|p| p.label().is_none()));
    }

    #[test]
    fn several_names_in_one_declaration_share_the_type_that_follows_them() {
        let stmts = body("var a, b: Int\nlet c = 1, d = 2");
        let shown: Vec<(String, Option<String>, bool)> = stmts
            .iter()
            .map(|s| match s.kind() {
                StmtKind::Let { name, ty, init, .. } => (
                    name.clone(),
                    ty.as_ref().map(|t| t.to_string()),
                    init.is_some(),
                ),
                other => panic!("expected a declaration, found {other:?}"),
            })
            .collect();
        assert_eq!(
            shown,
            vec![
                ("a".to_string(), Some("Int".to_string()), false),
                ("b".to_string(), Some("Int".to_string()), false),
                ("c".to_string(), None, true),
                ("d".to_string(), None, true),
            ]
        );
    }

    #[test]
    fn a_struct_declares_several_members_with_one_type() {
        let Decl::Struct(decl) = try_parse("struct P { var x, y: Int\n let z: Bool }").unwrap()
        else {
            panic!("expected a struct");
        };
        let names: Vec<&str> = decl.fields().iter().map(|f| f.name()).collect();
        assert_eq!(names, ["x", "y", "z"]);
    }

    #[test]
    fn an_inout_parameter_and_an_ampersand_argument_are_parsed() {
        let decl = func("func f(_ a: inout Int, b: Int) { }");
        let flags: Vec<bool> = decl.params().iter().map(|p| p.is_inout()).collect();
        assert_eq!(flags, [true, false]);
        assert_eq!(decl.params()[0].ty().to_string(), "Int");
        let call = expr("f(&x, y)");
        let ExprKind::Call { args, .. } = call.kind() else {
            panic!("expected a call");
        };
        assert!(matches!(args[0].value().kind(), ExprKind::InOut(_)));
        assert!(matches!(args[1].value().kind(), ExprKind::Ident(_)));
    }
}
