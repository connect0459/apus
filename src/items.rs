use crate::hash::Fnv1a;
use crate::lexer::{Piece, Spanned, Token};

pub const TOP_LEVEL: &str = "$top-level";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Func,
    Struct,
    Enum,
    Protocol,
    Method,
    Extension,
    Alias,
}

#[derive(Debug, Clone)]
pub struct Item {
    kind: ItemKind,
    name: String,
    tokens: Vec<Spanned>,
    hash: u64,
    signature_hash: u64,
    generic: bool,
    owner: Option<String>,
    top_level: bool,
}

impl Item {
    pub fn is_top_level(&self) -> bool {
        self.top_level
    }

    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    pub fn is_generic(&self) -> bool {
        self.generic
    }

    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn tokens(&self) -> &[Spanned] {
        &self.tokens
    }

    pub fn hash(&self) -> u64 {
        self.hash
    }

    pub fn signature_hash(&self) -> u64 {
        self.signature_hash
    }
}

pub fn signature_digest(items: &[Item]) -> u64 {
    let mut hasher = Fnv1a::new();
    for item in items {
        hasher.write(&item.signature_hash().to_le_bytes());
    }
    hasher.finish()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitError {
    line: u32,
    message: String,
}

impl SplitError {
    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

const ACCESS_MODIFIERS: [&str; 9] = [
    "public",
    "private",
    "internal",
    "fileprivate",
    "open",
    "package",
    "final",
    "convenience",
    "required",
];

const IGNORED_ATTRIBUTES: [&str; 13] = [
    "inline",
    "inlinable",
    "usableFromInline",
    "discardableResult",
    "escaping",
    "frozen",
    "_eagerMove",
    "_optimize",
    "_transparent",
    "_alwaysEmitIntoClient",
    "_semantics",
    "_effects",
    "_noAllocation",
];

const ATTRIBUTES_WITH_ARGUMENTS: [&str; 4] = ["inline", "_optimize", "_semantics", "_effects"];

const DECLARATION_WORDS: [&str; 21] = [
    "func",
    "var",
    "let",
    "struct",
    "class",
    "enum",
    "protocol",
    "init",
    "deinit",
    "typealias",
    "extension",
    "mutating",
    "nonmutating",
    "override",
    "static",
    "subscript",
    "lazy",
    "weak",
    "unowned",
    "indirect",
    "associatedtype",
];

fn is_word(token: &Token, words: &[&str]) -> bool {
    matches!(token, Token::Ident(w) if words.contains(&w.as_str()))
}

fn starts_declaration(tokens: &[Spanned], at: usize) -> bool {
    at == 0
        || tokens[at - 1].line() != tokens[at].line()
        || matches!(tokens[at - 1].token(), Token::Punct(p) if p == "{" || p == "}" || p == ";")
}

fn skip_access_modifiers(tokens: &[Spanned], mut at: usize) -> usize {
    while at < tokens.len() && is_word(tokens[at].token(), &ACCESS_MODIFIERS) {
        at += 1;
        let setter = [
            Token::Punct("(".into()),
            Token::Ident("set".into()),
            Token::Punct(")".into()),
        ];
        if tokens.len() >= at + 3
            && tokens[at..at + 3]
                .iter()
                .zip(&setter)
                .all(|(t, expected)| t.token() == expected)
        {
            at += 3;
        }
    }
    at
}

fn skip_attribute(tokens: &[Spanned], at: usize) -> Option<usize> {
    let Token::Ident(word) = tokens[at].token() else {
        return None;
    };
    let name = word.strip_prefix('@')?;
    if !IGNORED_ATTRIBUTES.contains(&name) {
        return None;
    }
    let mut end = at + 1;
    let same_line = |end: usize| {
        tokens
            .get(end)
            .is_some_and(|t| t.line() == tokens[at].line())
    };
    if ATTRIBUTES_WITH_ARGUMENTS.contains(&name)
        && same_line(end)
        && matches!(tokens[end].token(), Token::Punct(p) if p == "(")
    {
        let mut depth = 0usize;
        while end < tokens.len() {
            match tokens[end].token() {
                Token::Punct(p) if p == "(" => depth += 1,
                Token::Punct(p) if p == ")" => {
                    depth -= 1;
                    if depth == 0 {
                        end += 1;
                        break;
                    }
                }
                _ => {}
            }
            end += 1;
        }
    }
    Some(end)
}

fn without_modifiers(tokens: &[Spanned]) -> Vec<Spanned> {
    let mut kept = Vec::with_capacity(tokens.len());
    let mut at = 0;
    let mut after_attribute = false;
    while at < tokens.len() {
        if let Some(end) = skip_attribute(tokens, at) {
            at = end;
            after_attribute = true;
            continue;
        }
        let starts = after_attribute || starts_declaration(tokens, at);
        after_attribute = false;
        if starts && is_word(tokens[at].token(), &ACCESS_MODIFIERS) {
            let mut after = skip_access_modifiers(tokens, at);
            while let Some(end) = skip_attribute(tokens, after) {
                after = end;
            }
            if tokens
                .get(after)
                .is_some_and(|t| is_word(t.token(), &DECLARATION_WORDS))
            {
                at = after;
                continue;
            }
        }
        kept.push(tokens[at].clone());
        at += 1;
    }
    kept
}

pub const OPERATOR_PREFIX: &str = "$op";

pub fn operator_function_name(op: &str, types: &[String]) -> String {
    let hex: String = op.bytes().map(|b| format!("{b:02x}")).collect();
    let types: Vec<String> = types
        .iter()
        .map(|ty| {
            ty.chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '_' {
                        c.to_string()
                    } else {
                        format!("${:x}", c as u32)
                    }
                })
                .collect()
        })
        .collect();
    format!("{OPERATOR_PREFIX}{hex}${}", types.join("_"))
}

pub const POSTFIX_KEY: &str = "postfix ";
pub const OPERATOR_CALL_PREFIX: &str = "$opcall";

pub fn operator_call_name(op: &str) -> String {
    let hex: String = op.bytes().map(|b| format!("{b:02x}")).collect();
    format!("{OPERATOR_CALL_PREFIX}{hex}")
}

pub fn operator_of_call(name: &str) -> Option<String> {
    let hex = name.strip_prefix(OPERATOR_CALL_PREFIX)?;
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

pub fn operator_of_function(name: &str) -> Option<String> {
    let rest = name.strip_prefix(OPERATOR_PREFIX)?;
    let hex = &rest[..rest.find('$')?];
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

fn token_text(token: &Token) -> String {
    match token {
        Token::Ident(s) | Token::Punct(s) => s.clone(),
        Token::Operator(op) => op.text().to_string(),
        Token::Int(n) => n.to_string(),
        Token::Str(s) => s.clone(),
        Token::Interp(_) => String::new(),
    }
}

fn parameter_types(tokens: &[Spanned], open: usize) -> Result<(Vec<String>, usize), SplitError> {
    let mut depth = 0usize;
    let mut types: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    for (j, t) in tokens.iter().enumerate().skip(open) {
        match t.token() {
            Token::Punct(p) if p == "(" || p == "[" || p == "<" => {
                depth += 1;
                if depth > 1
                    && let Some(text) = current.as_mut()
                {
                    text.push_str(p);
                }
            }
            Token::Punct(p) if p == ")" || p == "]" || p == ">" => {
                depth = depth.saturating_sub(1);
                if depth == 0 && p == ")" {
                    types.extend(current.take());
                    return Ok((types, j));
                }
                if let Some(text) = current.as_mut() {
                    text.push_str(p);
                }
            }
            Token::Punct(p) if p == "," && depth == 1 => types.extend(current.take()),
            Token::Punct(p) if p == ":" && depth == 1 && current.is_none() => {
                current = Some(String::new());
            }
            other => {
                if let Some(text) = current.as_mut() {
                    text.push_str(&token_text(other));
                }
            }
        }
    }
    Err(SplitError {
        line: tokens[open].line(),
        message: "unbalanced '('".to_string(),
    })
}

fn unlabeled_parameters(list: &[Spanned]) -> Vec<Spanned> {
    let mut out = Vec::with_capacity(list.len() + 2);
    let mut depth = 0usize;
    let mut starts = false;
    for (at, token) in list.iter().enumerate() {
        match token.token() {
            Token::Punct(p) if p == "(" || p == "[" || p == "<" => {
                depth += 1;
                starts = depth == 1;
                out.push(token.clone());
                continue;
            }
            Token::Punct(p) if p == ")" || p == "]" || p == ">" => depth = depth.saturating_sub(1),
            Token::Punct(p) if p == "," && depth == 1 => {
                starts = true;
                out.push(token.clone());
                continue;
            }
            _ => {}
        }
        if starts {
            starts = false;
            let named = matches!(token.token(), Token::Ident(n) if n != "_")
                && list
                    .get(at + 1)
                    .is_some_and(|next| is_punct(next.token(), ":"));
            if named {
                out.push(Spanned::new(Token::Ident("_".to_string()), token.line()));
            }
        }
        out.push(token.clone());
    }
    out
}

fn rename_operator_functions(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
    let mut out: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut postfix = false;
    let mut i = 0;
    while i < tokens.len() {
        if is_word(tokens[i].token(), &["precedencegroup"])
            && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(_)))
            && tokens.get(i + 2).is_some_and(|t| is_punct(t.token(), "{"))
        {
            i = closing_brace(tokens, i + 2)? + 1;
            continue;
        }
        if is_word(tokens[i].token(), &["prefix", "infix", "postfix"])
            && tokens
                .get(i + 1)
                .is_some_and(|t| is_word(t.token(), &["func"]))
        {
            postfix = is_word(tokens[i].token(), &["postfix"]);
            i += 1;
            continue;
        }
        if is_word(tokens[i].token(), &["infix", "prefix", "postfix"])
            && tokens
                .get(i + 1)
                .is_some_and(|t| is_word(t.token(), &["operator"]))
        {
            i += 3;
            if tokens.get(i).is_some_and(|t| is_punct(t.token(), ":"))
                && tokens.get(i + 1).is_some_and(|t| {
                    matches!(t.token(), Token::Ident(_)) && t.line() == tokens[i].line()
                })
            {
                i += 2;
            }
            continue;
        }
        if is_word(tokens[i].token(), &["func"])
            && let Some(operator) = match tokens.get(i + 1).map(Spanned::token) {
                Some(Token::Punct(op)) => Some(op.clone()),
                Some(Token::Operator(op)) => Some(op.text().to_string()),
                _ => None,
            }
        {
            let op = &if postfix {
                format!("{POSTFIX_KEY}{operator}")
            } else {
                operator
            };
            postfix = false;
            let line = tokens[i + 1].line();
            let mut open = i + 2;
            if tokens.get(open).is_some_and(|t| is_punct(t.token(), "<")) {
                let mut depth = 0usize;
                let mut at = open;
                while at < tokens.len() {
                    if is_punct(tokens[at].token(), "<") {
                        depth += 1;
                    } else if is_punct(tokens[at].token(), ">") {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    at += 1;
                }
                if at >= tokens.len() {
                    return Err(SplitError {
                        line,
                        message: "unbalanced '<' in the type parameters of an operator function"
                            .to_string(),
                    });
                }
                open = at + 1;
            }
            if !tokens.get(open).is_some_and(|t| is_punct(t.token(), "(")) {
                return Err(SplitError {
                    line,
                    message: "expected '(' after the name of an operator function".to_string(),
                });
            }
            let (types, close) = parameter_types(tokens, open)?;
            out.push(tokens[i].clone());
            out.push(Spanned::new(
                Token::Ident(operator_function_name(op, &types)),
                line,
            ));
            out.extend(tokens[i + 2..open].iter().cloned());
            out.extend(unlabeled_parameters(&tokens[open..=close]));
            i = close + 1;
            continue;
        }
        out.push(tokens[i].clone());
        i += 1;
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum FrameKind {
    Type,
    Func,
    Protocol,
}

struct Frame {
    kind: FrameKind,
    name: String,
    depth: usize,
    fixed: Vec<(String, Vec<Spanned>)>,
    generics: Vec<Spanned>,
}

fn generic_parameters(tokens: &[Spanned], at: usize) -> Vec<Spanned> {
    if !tokens.get(at).is_some_and(|t| is_punct(t.token(), "<")) {
        return Vec::new();
    }
    let mut depth = 0usize;
    for (offset, token) in tokens[at..].iter().enumerate() {
        if is_punct(token.token(), "<") {
            depth += 1;
        } else if is_punct(token.token(), ">") {
            depth -= 1;
            if depth == 0 {
                return tokens[at + 1..at + offset].to_vec();
            }
        }
    }
    Vec::new()
}

fn with_owner_parameters(block: &mut Vec<Spanned>, owner: &[Spanned]) {
    if owner.is_empty() || block.len() < 3 {
        return;
    }
    let line = block[1].line();
    let mut inserted = owner.to_vec();
    if is_punct(block[2].token(), "<") {
        inserted.push(Spanned::new(Token::Punct(",".to_string()), line));
        block.splice(3..3, inserted);
    } else {
        inserted.insert(0, Spanned::new(Token::Punct("<".to_string()), line));
        inserted.push(Spanned::new(Token::Punct(">".to_string()), line));
        block.splice(2..2, inserted);
    }
}

fn fixed_parameters(header: &[Spanned]) -> Vec<(String, Vec<Spanned>)> {
    let Some(start) = header
        .iter()
        .position(|t| matches!(t.token(), Token::Ident(k) if k == "where"))
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for clause in header[start + 1..].split(|t| is_punct(t.token(), ",")) {
        if let [first, equals, rest @ ..] = clause
            && let Token::Ident(name) = first.token()
            && is_punct(equals.token(), "==")
            && !rest.is_empty()
        {
            found.push((name.clone(), rest.to_vec()));
        }
    }
    found
}

fn substitute_parameters(block: &mut Vec<Spanned>, fixed: &[(String, Vec<Spanned>)]) {
    if fixed.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(block.len());
    for (index, token) in block.iter().enumerate() {
        let after_dot = index > 0 && is_punct(block[index - 1].token(), ".");
        match token.token() {
            Token::Ident(name) if !after_dot => {
                match fixed.iter().find(|(parameter, _)| parameter == name) {
                    Some((_, replacement)) => out.extend(replacement.iter().cloned()),
                    None => out.push(token.clone()),
                }
            }
            _ => out.push(token.clone()),
        }
    }
    *block = out;
}

fn join_extension_names(tokens: &[Spanned]) -> Vec<Spanned> {
    let mut out: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        out.push(tokens[i].clone());
        if is_word(tokens[i].token(), &["extension"])
            && let Some(Token::Ident(first)) = tokens.get(i + 1).map(Spanned::token)
        {
            let mut name = first.clone();
            let mut at = i + 2;
            while tokens.get(at).is_some_and(|t| is_punct(t.token(), "."))
                && let Some(Token::Ident(next)) = tokens.get(at + 1).map(Spanned::token)
            {
                name = format!("{name}${next}");
                at += 2;
            }
            out.push(Spanned::new(Token::Ident(name), tokens[i + 1].line()));
            i = at;
            continue;
        }
        i += 1;
    }
    out
}

fn hoist_nested_types(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
    let mut kept: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut hoisted: Vec<Spanned> = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut pending: Option<(FrameKind, String, Vec<Spanned>)> = None;
    let mut extension_fixed: Vec<(String, Vec<Spanned>)> = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].token();
        match token {
            Token::Ident(k)
                if matches!(k.as_str(), "struct" | "class" | "enum")
                    && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(_))) =>
            {
                let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) else {
                    unreachable!("checked above");
                };
                let owner = frames.last().filter(|frame| {
                    frame.kind == FrameKind::Func
                        || (frame.kind == FrameKind::Type && frame.depth == depth)
                });
                if let Some(owner) = owner {
                    let qualified = format!("{}${name}", owner.name);
                    let open = tokens[i..]
                        .iter()
                        .position(|t| is_punct(t.token(), "{"))
                        .map(|offset| i + offset)
                        .ok_or_else(|| SplitError {
                            line: tokens[i].line(),
                            message: "expected a body for this type".to_string(),
                        })?;
                    let close = closing_brace(tokens, open)?;
                    let mut block: Vec<Spanned> = tokens[i..=close].to_vec();
                    block[1] = Spanned::new(Token::Ident(qualified), block[1].line());
                    if let Some(frame) = frames.last() {
                        substitute_parameters(&mut block, &frame.fixed);
                        if frame.kind == FrameKind::Type {
                            with_owner_parameters(&mut block, &frame.generics);
                        }
                    }
                    if kept
                        .last()
                        .is_some_and(|t| is_word(t.token(), &["indirect"]))
                    {
                        let modifier = kept.pop();
                        hoisted.extend(modifier);
                    }
                    hoisted.extend(hoist_nested_types(&block)?);
                    i = close + 1;
                    continue;
                }
                pending = Some((
                    FrameKind::Type,
                    name.clone(),
                    generic_parameters(tokens, i + 2),
                ));
            }
            Token::Ident(k)
                if k == "typealias"
                    && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(_)))
                    && frames.last().is_some_and(|f| f.kind == FrameKind::Func) =>
            {
                let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) else {
                    unreachable!("checked above");
                };
                let owner = frames.last().map(|f| f.name.clone()).unwrap_or_default();
                let end = static_statement_end(tokens, i);
                let mut block: Vec<Spanned> = tokens[i..end].to_vec();
                block[1] = Spanned::new(Token::Ident(format!("{owner}${name}")), block[1].line());
                block.push(Spanned::new(
                    Token::Punct(";".to_string()),
                    tokens[end - 1].line(),
                ));
                hoisted.extend(block);
                i = end + usize::from(tokens.get(end).is_some_and(|t| is_punct(t.token(), ";")));
                continue;
            }
            Token::Ident(k) if k == "extension" => {
                if let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) {
                    let header_end = tokens[i..]
                        .iter()
                        .position(|t| is_punct(t.token(), "{"))
                        .map_or(tokens.len(), |offset| i + offset);
                    extension_fixed = fixed_parameters(&tokens[i..header_end]);
                    pending = Some((FrameKind::Type, name.clone(), Vec::new()));
                }
            }
            Token::Ident(k) if k == "protocol" => {
                if let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) {
                    pending = Some((FrameKind::Protocol, name.clone(), Vec::new()));
                }
            }
            Token::Ident(k)
                if matches!(k.as_str(), "func" | "init" | "deinit" | "subscript")
                    && frames.last().is_none_or(|f| f.kind != FrameKind::Protocol) =>
            {
                let member = match (k.as_str(), tokens.get(i + 1).map(Spanned::token)) {
                    ("func", Some(Token::Ident(name))) => name.clone(),
                    ("func", _) => String::from("$operator"),
                    (other, _) => other.to_string(),
                };
                let name = match frames.last() {
                    Some(frame) => format!("{}${member}", frame.name),
                    None => member,
                };
                pending = Some((FrameKind::Func, name, Vec::new()));
            }
            Token::Punct(p) if p == "{" => {
                depth += 1;
                if let Some((kind, name, generics)) = pending.take() {
                    let fixed = if kind == FrameKind::Type {
                        std::mem::take(&mut extension_fixed)
                    } else {
                        Vec::new()
                    };
                    frames.push(Frame {
                        kind,
                        name,
                        depth,
                        fixed,
                        generics,
                    });
                }
            }
            Token::Punct(p) if p == "}" => {
                if frames.last().is_some_and(|f| f.depth == depth) {
                    frames.pop();
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        kept.push(tokens[i].clone());
        i += 1;
    }
    kept.extend(hoisted);
    Ok(kept)
}

fn hoist_static_operators(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
    let mut kept: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut hoisted: Vec<Spanned> = Vec::new();
    let mut bodies: Vec<(String, usize)> = Vec::new();
    let mut pending: Option<String> = None;
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].token();
        match token {
            Token::Ident(k) if matches!(k.as_str(), "struct" | "class" | "enum" | "extension") => {
                if let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) {
                    let generic = k != "extension"
                        && tokens.get(i + 2).is_some_and(|t| is_punct(t.token(), "<"));
                    pending = Some(if generic {
                        format!("<{name}")
                    } else {
                        name.clone()
                    });
                }
            }
            Token::Punct(p) if p == "{" => {
                depth += 1;
                if let Some(name) = pending.take() {
                    bodies.push((name, depth));
                }
            }
            Token::Punct(p) if p == "}" => {
                if bodies.last().is_some_and(|(_, d)| *d == depth) {
                    bodies.pop();
                }
                depth = depth.saturating_sub(1);
            }
            Token::Ident(k) if k == "static" => {
                let direct = bodies.last().is_some_and(|(_, d)| *d == depth);
                let at = i
                    + 1
                    + usize::from(
                        tokens
                            .get(i + 1)
                            .is_some_and(|t| is_word(t.token(), &["prefix", "infix", "postfix"])),
                    );
                let is_operator = tokens
                    .get(at)
                    .is_some_and(|t| is_word(t.token(), &["func"]))
                    && matches!(
                        tokens.get(at + 1).map(Spanned::token),
                        Some(Token::Punct(_) | Token::Operator(_))
                    );
                if direct && is_operator {
                    let owner = bodies.last().map(|(n, _)| n.clone()).unwrap_or_default();
                    if owner.starts_with('<') {
                        return Err(SplitError {
                            line: tokens[i].line(),
                            message: "an operator function of a generic type is not supported yet"
                                .to_string(),
                        });
                    }
                    let open = tokens[at..]
                        .iter()
                        .position(|t| is_punct(t.token(), "{"))
                        .map(|offset| at + offset)
                        .ok_or_else(|| SplitError {
                            line: tokens[at].line(),
                            message: "expected a body for this operator function".to_string(),
                        })?;
                    let close = closing_brace(tokens, open)?;
                    hoisted.extend(tokens[i + 1..=close].iter().map(|t| match t.token() {
                        Token::Ident(w) if w == "Self" => {
                            Spanned::new(Token::Ident(owner.clone()), t.line())
                        }
                        _ => t.clone(),
                    }));
                    i = close + 1;
                    continue;
                }
            }
            _ => {}
        }
        kept.push(tokens[i].clone());
        i += 1;
    }
    hoisted.extend(kept);
    Ok(hoisted)
}

pub fn split_items(tokens: &[Spanned]) -> Result<Vec<Item>, SplitError> {
    let nested = hoist_nested_types(&join_extension_names(&without_modifiers(tokens)))?;
    let renamed = rename_operator_functions(&hoist_static_operators(&nested)?)?;
    let (tokens, hoisted) = hoist_static_properties(&renamed)?;
    let tokens = hoist_global_properties(&tokens)?;
    let tokens = &tokens[..];
    let mut items = Vec::new();
    let mut top_level: Vec<Spanned> = hoisted.clone();
    let mut extension_members: Vec<(String, Vec<Spanned>)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if is_word(tokens[i].token(), &["typealias"])
            && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(_)))
        {
            let end = static_statement_end(tokens, i);
            let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) else {
                unreachable!("checked above");
            };
            let slice = tokens[i..end].to_vec();
            let hash = hash_tokens(&slice);
            items.push(Item {
                kind: ItemKind::Alias,
                name: name.clone(),
                tokens: slice,
                hash,
                signature_hash: hash,
                generic: false,
                owner: None,
                top_level: false,
            });
            i = end + usize::from(tokens.get(end).is_some_and(|t| is_punct(t.token(), ";")));
            continue;
        }
        let kind = match tokens[i].token() {
            Token::Ident(k) if k == "func" => ItemKind::Func,
            Token::Ident(k) if k == "struct" || k == "class" => ItemKind::Struct,
            Token::Ident(k) if k == "enum" => ItemKind::Enum,
            Token::Ident(k) if k == "protocol" => ItemKind::Protocol,
            Token::Ident(k) if k == "extension" => ItemKind::Extension,
            _ => {
                i = take_statements(tokens, i, &mut top_level)?;
                continue;
            }
        };
        let start = i;
        let name = match tokens.get(i + 1).map(|t| t.token()) {
            Some(Token::Ident(n)) => n.clone(),
            _ => {
                return Err(SplitError {
                    line: tokens[i].line(),
                    message: "expected a name".to_string(),
                });
            }
        };
        let mut depth = 0usize;
        let mut opened = false;
        let mut end = None;
        for (j, t) in tokens.iter().enumerate().skip(i + 2) {
            match t.token() {
                Token::Punct(p) if p == "{" => {
                    depth += 1;
                    opened = true;
                }
                Token::Punct(p) if p == "}" => {
                    if depth == 0 {
                        return Err(SplitError {
                            line: t.line(),
                            message: "unbalanced '}'".to_string(),
                        });
                    }
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = match (end, opened) {
            (Some(e), _) => e,
            _ => {
                return Err(SplitError {
                    line: tokens[start].line(),
                    message: "unbalanced '{'".to_string(),
                });
            }
        };
        let mut slice = tokens[start..end].to_vec();
        let owner_generic =
            matches!(slice.get(2).map(|t| t.token()), Some(Token::Punct(p)) if p == "<");
        let members = match kind {
            ItemKind::Func | ItemKind::Method | ItemKind::Alias => Vec::new(),
            ItemKind::Struct | ItemKind::Enum | ItemKind::Extension => extract_members(&mut slice)?,
            ItemKind::Protocol => Vec::new(),
        };
        let condition = if kind == ItemKind::Extension {
            extension_condition(&slice)
        } else {
            Vec::new()
        };
        let hash = hash_tokens(&slice);
        let generic = kind == ItemKind::Func
            && matches!(slice.get(2).map(|t| t.token()), Some(Token::Punct(p)) if p == "<");
        let signature_hash = match kind {
            ItemKind::Struct
            | ItemKind::Enum
            | ItemKind::Protocol
            | ItemKind::Extension
            | ItemKind::Alias => hash,
            ItemKind::Func if generic => hash,
            ItemKind::Method => hash,
            ItemKind::Func => {
                let header_end = slice
                    .iter()
                    .position(|t| matches!(t.token(), Token::Punct(p) if p == "{"))
                    .unwrap_or(slice.len());
                hash_tokens(&slice[..header_end])
            }
        };
        items.push(Item {
            kind,
            name: if kind == ItemKind::Extension {
                format!("extension {name}")
            } else {
                name.clone()
            },
            tokens: slice,
            hash,
            signature_hash,
            generic,
            owner: None,
            top_level: false,
        });
        if kind == ItemKind::Extension {
            extension_members.extend(
                members
                    .into_iter()
                    .map(|member| (name.clone(), with_condition(member, &condition))),
            );
        } else {
            for member in members {
                items.push(member_item(&name, member, owner_generic)?);
            }
        }
        i = end;
    }
    let mut generic_types: Vec<String> = items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::Struct | ItemKind::Enum))
        .filter(|item| {
            matches!(item.tokens.get(2).map(Spanned::token), Some(Token::Punct(p)) if p == "<")
        })
        .map(|item| item.name.clone())
        .collect();
    generic_types.extend(
        items
            .iter()
            .filter(|item| item.kind == ItemKind::Protocol)
            .map(|item| item.name.clone()),
    );
    for (owner, member) in extension_members {
        let generic = generic_types.contains(&owner)
            || matches!(owner.as_str(), "Array" | "Dictionary" | "Set");
        items.push(member_item(&owner, member, generic)?);
    }
    let accessors = stored_accessor_items(&items)?;
    items.extend(accessors);
    if !top_level.is_empty() {
        let only_hoisted = top_level.len() == hoisted.len();
        let has_main = items
            .iter()
            .any(|item| item.kind == ItemKind::Func && item.name == "main" && !item.top_level);
        if only_hoisted && has_main {
            let line = top_level.last().map_or(1, Spanned::line);
            top_level.push(Spanned::new(Token::Punct(";".to_string()), line));
            top_level.push(Spanned::new(Token::Ident("main".to_string()), line));
            top_level.push(Spanned::new(Token::Punct("(".to_string()), line));
            top_level.push(Spanned::new(Token::Punct(")".to_string()), line));
        }
        items.push(top_level_item(top_level));
    }
    Ok(items)
}

fn is_declaration_start(token: &Token) -> bool {
    matches!(token, Token::Ident(k) if matches!(k.as_str(), "func" | "struct" | "class" | "enum" | "protocol" | "extension" | "typealias"))
}

fn take_statements(
    tokens: &[Spanned],
    start: usize,
    out: &mut Vec<Spanned>,
) -> Result<usize, SplitError> {
    let mut depth = 0usize;
    let mut i = start;
    while i < tokens.len() {
        let token = &tokens[i];
        let first_on_line = i == 0 || tokens[i - 1].line() != token.line();
        if depth == 0 && i > start && first_on_line && is_declaration_start(token.token()) {
            break;
        }
        if depth == 0
            && first_on_line
            && let Token::Ident(word) = token.token()
            && matches!(
                word.as_str(),
                "mutating" | "nonmutating" | "override" | "init" | "deinit"
            )
        {
            return Err(SplitError {
                line: token.line(),
                message: format!("'{word}' belongs inside a type, not at the top level"),
            });
        }
        if depth == 0
            && first_on_line
            && matches!(token.token(), Token::Ident(k) if k == "import")
            && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(_)))
        {
            i += 2;
            continue;
        }
        match token.token() {
            Token::Punct(p) if p == "{" || p == "(" || p == "[" => depth += 1,
            Token::Punct(p) if p == "}" || p == ")" || p == "]" => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        out.push(token.clone());
        i += 1;
    }
    Ok(i)
}

fn top_level_item(statements: Vec<Spanned>) -> Item {
    let line = statements.first().map_or(1, Spanned::line);
    let last = statements.last().map_or(line, Spanned::line);
    let punct = |text: &str, line: u32| Spanned::new(Token::Punct(text.to_string()), line);
    let mut tokens = vec![
        Spanned::new(Token::Ident("func".to_string()), line),
        Spanned::new(Token::Ident(TOP_LEVEL.to_string()), line),
        punct("(", line),
        punct(")", line),
        punct("{", line),
    ];
    tokens.extend(statements);
    tokens.push(punct("}", last + 1));
    let hash = hash_tokens(&tokens);
    Item {
        kind: ItemKind::Func,
        name: TOP_LEVEL.to_string(),
        tokens,
        hash,
        signature_hash: hash,
        generic: false,
        owner: None,
        top_level: true,
    }
}

fn is_member_start(token: &Token) -> bool {
    matches!(token, Token::Ident(k) if k == "func" || k == "init" || k == "deinit" || k == "mutating" || k == "nonmutating" || k == "override")
}

fn extract_members(slice: &mut Vec<Spanned>) -> Result<Vec<Vec<Spanned>>, SplitError> {
    let mut kept = Vec::with_capacity(slice.len());
    let mut members = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < slice.len() {
        let token = slice[i].token();
        let overriding_property = depth == 1
            && matches!(token, Token::Ident(k) if k == "override")
            && matches!(slice.get(i + 1).map(Spanned::token), Some(Token::Ident(k)) if k == "var");
        if overriding_property {
            let Some(property) = computed_property(slice, i + 1, false, true)? else {
                return Err(SplitError {
                    line: slice[i].line(),
                    message: "'override var' needs accessors or observers".to_string(),
                });
            };
            members.extend(property.accessors);
            kept.extend(property.kept);
            i = property.next;
            continue;
        }
        let static_method = depth == 1
            && matches!(token, Token::Ident(k) if k == "static")
            && matches!(slice.get(i + 1).map(Spanned::token), Some(Token::Ident(k)) if k == "func")
            && matches!(slice.get(i + 2).map(Spanned::token), Some(Token::Ident(_)));
        if static_method {
            let Some(Token::Ident(name)) = slice.get(i + 2).map(Spanned::token) else {
                unreachable!("checked above");
            };
            let renamed = Spanned::new(Token::Ident(format!("$sfn_{name}")), slice[i + 2].line());
            slice[i + 2] = renamed;
            i += 1;
            continue;
        }
        if depth == 1 && is_member_start(token) {
            let open = slice[i..]
                .iter()
                .position(|t| matches!(t.token(), Token::Punct(p) if p == "{"))
                .map(|offset| i + offset);
            let Some(open) = open else {
                return Err(SplitError {
                    line: slice[i].line(),
                    message: "expected a body for this member".to_string(),
                });
            };
            let mut inner = 0usize;
            let mut close = None;
            for (j, t) in slice.iter().enumerate().skip(open) {
                match t.token() {
                    Token::Punct(p) if p == "{" => inner += 1,
                    Token::Punct(p) if p == "}" => {
                        inner -= 1;
                        if inner == 0 {
                            close = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close else {
                return Err(SplitError {
                    line: slice[i].line(),
                    message: "unbalanced '{'".to_string(),
                });
            };
            members.push(slice[i..=close].to_vec());
            i = close + 1;
            continue;
        }
        let static_subscript = depth == 1
            && matches!(token, Token::Ident(k) if k == "static")
            && matches!(slice.get(i + 1).map(Spanned::token), Some(Token::Ident(k)) if k == "subscript");
        let subscript_at = if static_subscript { i + 1 } else { i };
        if depth == 1
            && (static_subscript || matches!(token, Token::Ident(k) if k == "subscript"))
            && let Some(property) = subscript_members(slice, subscript_at, static_subscript)?
        {
            members.extend(property.accessors);
            i = property.next;
            continue;
        }
        let is_static = depth == 1
            && matches!(token, Token::Ident(k) if k == "static")
            && matches!(slice.get(i + 1).map(Spanned::token), Some(Token::Ident(k)) if k == "var");
        if (depth == 1 && matches!(token, Token::Ident(k) if k == "var")) || is_static {
            let at = if is_static { i + 1 } else { i };
            if let Some(property) = computed_property(slice, at, is_static, false)? {
                members.extend(property.accessors);
                kept.extend(property.kept);
                i = property.next;
                continue;
            }
        }
        match token {
            Token::Punct(p) if p == "{" => depth += 1,
            Token::Punct(p) if p == "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        kept.push(slice[i].clone());
        i += 1;
    }
    *slice = kept;
    Ok(members)
}

fn static_statement_end(tokens: &[Spanned], start: usize) -> usize {
    let mut nesting = 0usize;
    let mut previous_line = tokens[start].line();
    let mut at = start;
    while at < tokens.len() {
        let token = tokens[at].token();
        if nesting == 0 && at > start {
            if is_punct(token, ";") || is_punct(token, "}") {
                return at;
            }
            let continues = matches!(token, Token::Punct(p) if p == "?" || p == ":" || p == ".");
            if tokens[at].line() > previous_line && !continues {
                return at;
            }
        }
        match token {
            Token::Punct(p) if p == "(" || p == "[" || p == "{" => nesting += 1,
            Token::Punct(p) if p == ")" || p == "]" || p == "}" => {
                nesting = nesting.saturating_sub(1);
            }
            _ => {}
        }
        previous_line = tokens[at].line();
        at += 1;
    }
    at
}

fn hoist_static_properties(tokens: &[Spanned]) -> Result<(Vec<Spanned>, Vec<Spanned>), SplitError> {
    let mut kept: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut hoisted: Vec<Spanned> = Vec::new();
    let mut statics: Vec<(String, String)> = Vec::new();
    let mut bodies: Vec<(String, usize)> = Vec::new();
    let mut pending: Option<String> = None;
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].token();
        match token {
            Token::Ident(k) if matches!(k.as_str(), "struct" | "class" | "enum" | "extension") => {
                if let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) {
                    if tokens.get(i + 2).is_some_and(|t| is_punct(t.token(), "<"))
                        && k != "extension"
                    {
                        pending = Some(format!("<{name}"));
                    } else {
                        pending = Some(name.clone());
                    }
                }
            }
            Token::Punct(p) if p == "{" => {
                depth += 1;
                if let Some(name) = pending.take() {
                    bodies.push((name, depth));
                }
            }
            Token::Punct(p) if p == "}" => {
                if bodies.last().is_some_and(|(_, d)| *d == depth) {
                    bodies.pop();
                }
                depth = depth.saturating_sub(1);
            }
            Token::Ident(k) if k == "static" => {
                let direct = bodies.last().is_some_and(|(_, d)| *d == depth);
                let declares =
                    matches!(
                        tokens.get(i + 1).map(Spanned::token),
                        Some(Token::Ident(w)) if w == "var" || w == "let"
                    ) && matches!(tokens.get(i + 2).map(Spanned::token), Some(Token::Ident(_)));
                if direct && declares && computed_property(tokens, i + 1, true, false)?.is_none() {
                    let owner = bodies.last().map(|(n, _)| n.clone()).unwrap_or_default();
                    if owner.starts_with('<') {
                        return Err(SplitError {
                            line: tokens[i].line(),
                            message:
                                "a static stored property of a generic type is not supported yet"
                                    .to_string(),
                        });
                    }
                    let Some(Token::Ident(name)) = tokens.get(i + 2).map(Spanned::token) else {
                        return Err(SplitError {
                            line: tokens[i].line(),
                            message: "expected a name".to_string(),
                        });
                    };
                    let end = static_statement_end(tokens, i + 1);
                    let global = format!("{owner}${name}");
                    hoisted.push(tokens[i + 1].clone());
                    hoisted.push(Spanned::new(Token::Ident(global), tokens[i + 2].line()));
                    hoisted.extend(tokens[i + 3..end].iter().cloned());
                    hoisted.push(Spanned::new(
                        Token::Punct(";".to_string()),
                        tokens[end - 1].line(),
                    ));
                    statics.push((owner, name.clone()));
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        kept.push(tokens[i].clone());
        i += 1;
    }
    if statics.is_empty() {
        return Ok((kept, hoisted));
    }
    let mut rewritten: Vec<Spanned> = Vec::with_capacity(kept.len());
    let mut k = 0;
    while k < kept.len() {
        if k + 2 < kept.len()
            && let (Token::Ident(owner), Token::Punct(dot), Token::Ident(member)) =
                (kept[k].token(), kept[k + 1].token(), kept[k + 2].token())
            && dot == "."
            && statics.iter().any(|(o, m)| o == owner && m == member)
            && !rewritten.last().is_some_and(|t| is_punct(t.token(), "."))
        {
            rewritten.push(Spanned::new(
                Token::Ident(format!("{owner}${member}")),
                kept[k].line(),
            ));
            k += 3;
            continue;
        }
        rewritten.push(kept[k].clone());
        k += 1;
    }
    Ok((rewritten, hoisted))
}

fn hoist_global_properties(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
    let mut kept: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].token();
        match token {
            Token::Punct(p) if p == "{" || p == "(" || p == "[" => depth += 1,
            Token::Punct(p) if p == "}" || p == ")" || p == "]" => {
                depth = depth.saturating_sub(1);
            }
            Token::Ident(k) if k == "var" && depth == 0 && starts_declaration(tokens, i) => {
                if let Some(property) = computed_property(tokens, i, false, false)?
                    && property.kept.is_empty()
                {
                    for mut accessor in property.accessors {
                        for token in &mut accessor {
                            if let Token::Ident(name) = token.token()
                                && let Some(renamed) = global_accessor_name(name)
                            {
                                *token = Spanned::new(Token::Ident(renamed), token.line());
                                break;
                            }
                        }
                        kept.extend(accessor);
                    }
                    i = property.next;
                    continue;
                }
            }
            _ => {}
        }
        kept.push(tokens[i].clone());
        i += 1;
    }
    Ok(kept)
}

fn global_accessor_name(name: &str) -> Option<String> {
    ["get", "set", "modify"].iter().find_map(|kind| {
        name.strip_prefix(&format!("${kind}_"))
            .map(|rest| format!("$g{kind}_{rest}"))
    })
}

fn is_punct(token: &Token, text: &str) -> bool {
    matches!(token, Token::Punct(p) if p == text)
}

fn closing_brace(tokens: &[Spanned], open: usize) -> Result<usize, SplitError> {
    let mut inner = 0usize;
    for (j, t) in tokens.iter().enumerate().skip(open) {
        if is_punct(t.token(), "{") {
            inner += 1;
        } else if is_punct(t.token(), "}") {
            inner -= 1;
            if inner == 0 {
                return Ok(j);
            }
        }
    }
    Err(SplitError {
        line: tokens[open].line(),
        message: "unbalanced '{'".to_string(),
    })
}

struct Property {
    accessors: Vec<Vec<Spanned>>,
    kept: Vec<Spanned>,
    next: usize,
}

fn matching_close(tokens: &[Spanned], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (j, t) in tokens.iter().enumerate().skip(open) {
        match t.token() {
            Token::Punct(p) if p == "(" || p == "[" || p == "{" => depth += 1,
            Token::Punct(p) if p == ")" || p == "]" || p == "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(j);
                }
            }
            _ => {}
        }
    }
    None
}

fn subscript_parameters(parameters: &[Spanned]) -> Vec<Spanned> {
    let mut groups: Vec<&[Spanned]> = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (j, t) in parameters.iter().enumerate() {
        match t.token() {
            Token::Punct(p) if p == "(" || p == "[" || p == "{" => depth += 1,
            Token::Punct(p) if p == ")" || p == "]" || p == "}" => {
                depth = depth.saturating_sub(1);
            }
            Token::Punct(p) if p == "," && depth == 0 => {
                groups.push(&parameters[start..j]);
                start = j + 1;
            }
            _ => {}
        }
    }
    if start < parameters.len() {
        groups.push(&parameters[start..]);
    }
    let mut tokens = Vec::new();
    for (n, group) in groups.iter().enumerate() {
        if n > 0 {
            let line = group.first().map_or(1, Spanned::line);
            tokens.push(Spanned::new(Token::Punct(",".to_string()), line));
        }
        let unlabeled = matches!(
            (group.first().map(Spanned::token), group.get(1).map(Spanned::token)),
            (Some(Token::Ident(first)), Some(Token::Punct(colon))) if first != "_" && colon == ":"
        );
        if unlabeled {
            tokens.push(Spanned::new(Token::Ident("_".to_string()), group[0].line()));
        }
        tokens.extend(group.iter().cloned());
    }
    tokens
}

struct SubscriptHead {
    generics: Vec<Spanned>,
    parameters: Vec<Spanned>,
    result: Vec<Spanned>,
    constraint: Vec<Spanned>,
}

fn subscript_function(
    prefix: &str,
    head: &SubscriptHead,
    value: Option<&str>,
    body: &[Spanned],
    line: u32,
) -> Vec<Spanned> {
    let ident = |text: &str| Spanned::new(Token::Ident(text.to_string()), line);
    let punct = |text: &str| Spanned::new(Token::Punct(text.to_string()), line);
    let mut tokens = vec![ident("func"), ident(&format!("${prefix}_subscript"))];
    tokens.extend(head.generics.iter().cloned());
    tokens.push(punct("("));
    tokens.extend(head.parameters.iter().cloned());
    if let Some(name) = value {
        if !head.parameters.is_empty() {
            tokens.push(punct(","));
        }
        tokens.push(ident("_"));
        tokens.push(ident(name));
        tokens.push(punct(":"));
        tokens.extend(head.result.iter().cloned());
    }
    tokens.push(punct(")"));
    if value.is_none() {
        tokens.push(punct("->"));
        tokens.extend(head.result.iter().cloned());
    }
    tokens.extend(head.constraint.iter().cloned());
    tokens.push(punct("{"));
    tokens.extend(body.iter().cloned());
    tokens.push(punct("}"));
    tokens
}

fn subscript_members(
    slice: &[Spanned],
    at: usize,
    is_static: bool,
) -> Result<Option<Property>, SplitError> {
    let (getter, setter) = if is_static {
        ("sget", "sset")
    } else {
        ("get", "set")
    };
    let line = slice[at].line();
    let fail = |message: &str| SplitError {
        line,
        message: message.to_string(),
    };
    let mut generics = Vec::new();
    let mut open_parameters = at + 1;
    if slice
        .get(open_parameters)
        .is_some_and(|t| is_punct(t.token(), "<"))
    {
        let mut depth = 0usize;
        let end = slice[open_parameters..]
            .iter()
            .position(|t| {
                if is_punct(t.token(), "<") {
                    depth += 1;
                } else if is_punct(t.token(), ">") {
                    depth -= 1;
                }
                depth == 0
            })
            .map(|offset| open_parameters + offset)
            .ok_or_else(|| fail("unbalanced '<'"))?;
        generics = slice[open_parameters..=end].to_vec();
        open_parameters = end + 1;
    }
    if !slice
        .get(open_parameters)
        .is_some_and(|t| is_punct(t.token(), "("))
    {
        return Err(fail("expected '(' after 'subscript'"));
    }
    let close = matching_close(slice, open_parameters).ok_or_else(|| fail("unbalanced '('"))?;
    let parameters = subscript_parameters(&slice[open_parameters + 1..close]);
    if !slice
        .get(close + 1)
        .is_some_and(|t| is_punct(t.token(), "->"))
    {
        return Err(fail("a subscript needs a result type"));
    }
    let open = slice[close + 2..]
        .iter()
        .position(|t| is_punct(t.token(), "{"))
        .map(|offset| close + 2 + offset)
        .ok_or_else(|| fail("expected a body for this subscript"))?;
    let declared = &slice[close + 2..open];
    let split = declared
        .iter()
        .position(|t| matches!(t.token(), Token::Ident(w) if w == "where"))
        .unwrap_or(declared.len());
    let head = SubscriptHead {
        generics,
        parameters,
        result: declared[..split].to_vec(),
        constraint: declared[split..].to_vec(),
    };
    let end = closing_brace(slice, open)?;
    let content = &slice[open + 1..end];
    let first = content
        .iter()
        .map(Spanned::token)
        .find(|t| !matches!(t, Token::Ident(w) if w == "mutating" || w == "nonmutating"));
    let shorthand =
        !matches!(first, Some(Token::Ident(w)) if w == "get" || w == "set" || w == "_read");
    let mut functions = Vec::new();
    if shorthand {
        functions.push(subscript_function(getter, &head, None, content, line));
    } else {
        for (kind, name, body, block_line, modifier) in accessor_blocks(content)? {
            match kind.as_str() {
                "get" => functions.push(marked(
                    subscript_function(getter, &head, None, &body, block_line),
                    modifier.as_deref(),
                )),
                "_read" => functions.push(subscript_function(
                    getter,
                    &head,
                    None,
                    &read_getter(&body),
                    block_line,
                )),
                "set" => {
                    let name = name.unwrap_or_else(|| "newValue".to_string());
                    functions.push(marked(
                        subscript_function(setter, &head, Some(&name), &body, block_line),
                        modifier.as_deref().filter(|m| *m == "nonmutating"),
                    ));
                }
                _ => {
                    return Err(SplitError {
                        line: block_line,
                        message: format!("'{kind}' is not supported in a subscript"),
                    });
                }
            }
        }
    }
    Ok(Some(Property {
        accessors: functions,
        kept: Vec::new(),
        next: end + 1,
    }))
}

fn accessor_function(
    prefix: &str,
    name: &str,
    parameter: Option<(&str, &[Spanned])>,
    result: Option<&[Spanned]>,
    body: &[Spanned],
    line: u32,
    overriding: bool,
) -> Vec<Spanned> {
    let ident = |text: &str| Spanned::new(Token::Ident(text.to_string()), line);
    let punct = |text: &str| Spanned::new(Token::Punct(text.to_string()), line);
    let mut tokens = Vec::new();
    if overriding {
        tokens.push(ident("override"));
    }
    tokens.extend([
        ident("func"),
        ident(&format!("${prefix}_{name}")),
        punct("("),
    ]);
    if let Some((parameter, ty)) = parameter {
        tokens.push(ident("_"));
        tokens.push(ident(parameter));
        tokens.push(punct(":"));
        tokens.extend(ty.iter().cloned());
    }
    tokens.push(punct(")"));
    if let Some(ty) = result {
        tokens.push(punct("->"));
        tokens.extend(ty.iter().cloned());
    }
    tokens.push(punct("{"));
    tokens.extend(body.iter().cloned());
    tokens.push(punct("}"));
    tokens
}

struct YieldSplit {
    line: u32,
    before: Vec<Spanned>,
    value: Vec<Spanned>,
    after: Vec<Spanned>,
}

fn split_at_yield(body: &[Spanned]) -> Option<YieldSplit> {
    let mut depth = 0usize;
    for (i, token) in body.iter().enumerate() {
        match token.token() {
            Token::Punct(p) if p == "{" || p == "(" || p == "[" => depth += 1,
            Token::Punct(p) if p == "}" || p == ")" || p == "]" => {
                depth = depth.saturating_sub(1);
            }
            Token::Ident(k) if depth == 0 && k == "yield" => {
                let end = static_statement_end(body, i);
                let mut after = body[end..].to_vec();
                if after.first().is_some_and(|t| is_punct(t.token(), ";")) {
                    after.remove(0);
                }
                return Some(YieldSplit {
                    line: token.line(),
                    before: body[..i].to_vec(),
                    value: body[i + 1..end].to_vec(),
                    after,
                });
            }
            _ => {}
        }
    }
    None
}

fn read_getter(body: &[Spanned]) -> Vec<Spanned> {
    let Some(split) = split_at_yield(body) else {
        return body
            .iter()
            .map(|t| match t.token() {
                Token::Ident(k) if k == "yield" => {
                    Spanned::new(Token::Ident("return".into()), t.line())
                }
                _ => t.clone(),
            })
            .collect();
    };
    let ident = |text: &str| Spanned::new(Token::Ident(text.to_string()), split.line);
    let punct = |text: &str| Spanned::new(Token::Punct(text.to_string()), split.line);
    let mut out = split.before;
    if split.after.is_empty() {
        out.push(ident("return"));
        out.extend(split.value);
        return out;
    }
    out.extend([ident("let"), ident("$yielded"), punct("=")]);
    out.extend(split.value);
    out.push(punct(";"));
    out.extend(split.after);
    out.extend([punct(";"), ident("return"), ident("$yielded")]);
    out
}

fn modify_body(body: &[Spanned], line: u32) -> Result<Vec<Spanned>, SplitError> {
    let Some(split) = split_at_yield(body) else {
        return Err(SplitError {
            line,
            message: "a '_modify' accessor needs a 'yield &value' statement of its own".to_string(),
        });
    };
    let ident = |text: &str| Spanned::new(Token::Ident(text.to_string()), split.line);
    let punct = |text: &str| Spanned::new(Token::Punct(text.to_string()), split.line);
    let target: Vec<Spanned> = match split.value.split_first() {
        Some((first, rest)) if is_punct(first.token(), "&") => rest.to_vec(),
        _ => {
            return Err(SplitError {
                line,
                message: "'_modify' yields an inout value: write 'yield &value'".to_string(),
            });
        }
    };
    let mut out = split.before;
    out.extend(target.iter().cloned());
    out.push(punct("="));
    out.extend([ident("$apply"), punct("(")]);
    out.extend(target);
    out.push(punct(")"));
    out.push(punct(";"));
    out.extend(split.after);
    Ok(out)
}

fn marked(mut tokens: Vec<Spanned>, modifier: Option<&str>) -> Vec<Spanned> {
    if let Some(word) = modifier {
        let line = tokens.first().map_or(1, Spanned::line);
        tokens.insert(0, Spanned::new(Token::Ident(word.to_string()), line));
    }
    tokens
}

fn literal_type(value: &Spanned) -> Option<Vec<Spanned>> {
    let name = match value.token() {
        Token::Int(_) => "Int",
        Token::Str(_) => "String",
        Token::Ident(k) if k == "true" || k == "false" => "Bool",
        _ => return None,
    };
    Some(vec![Spanned::new(
        Token::Ident(name.to_string()),
        value.line(),
    )])
}

type AccessorBlock = (String, Option<String>, Vec<Spanned>, u32, Option<String>);

fn accessor_blocks(content: &[Spanned]) -> Result<Vec<AccessorBlock>, SplitError> {
    let mut found = Vec::new();
    let mut pos = 0;
    while pos < content.len() {
        let line = content[pos].line();
        let mut modifier = None;
        while let Some(Token::Ident(word)) = content.get(pos).map(Spanned::token)
            && (word == "mutating" || word == "nonmutating")
        {
            modifier = Some(word.clone());
            pos += 1;
        }
        let Some(line) = content.get(pos).map(Spanned::line).or(Some(line)) else {
            break;
        };
        let Some(Token::Ident(kind)) = content.get(pos).map(|t| t.token().clone()) else {
            return Err(SplitError {
                line,
                message: "expected an accessor".to_string(),
            });
        };
        pos += 1;
        let mut parameter = None;
        if content.get(pos).is_some_and(|t| is_punct(t.token(), "(")) {
            let Some(Token::Ident(custom)) = content.get(pos + 1).map(Spanned::token) else {
                return Err(SplitError {
                    line,
                    message: "expected a name for the value".to_string(),
                });
            };
            parameter = Some(custom.clone());
            pos += 3;
        }
        if !content.get(pos).is_some_and(|t| is_punct(t.token(), "{")) {
            return Err(SplitError {
                line,
                message: "expected a body for this accessor".to_string(),
            });
        }
        let end = closing_brace(content, pos)?;
        found.push((
            kind,
            parameter,
            content[pos + 1..end].to_vec(),
            line,
            modifier,
        ));
        pos = end + 1;
    }
    Ok(found)
}

fn observing_setter(
    name: &str,
    header: &[Spanned],
    content: &[Spanned],
    line: u32,
    next: usize,
) -> Result<Property, SplitError> {
    let ty: Vec<Spanned> = match header.first().map(Spanned::token) {
        Some(Token::Punct(p)) if p == ":" => header[1..].to_vec(),
        _ => {
            return Err(SplitError {
                line,
                message: format!("give the property '{name}' a type"),
            });
        }
    };
    let ident = |text: &str| Spanned::new(Token::Ident(text.to_string()), line);
    let punct = |text: &str| Spanned::new(Token::Punct(text.to_string()), line);
    let super_property = || vec![ident("super"), punct("."), ident(name)];
    let old_value = format!("$old_{name}");
    let mut will: Option<(String, Vec<Spanned>)> = None;
    let mut did: Option<(String, Vec<Spanned>)> = None;
    for (kind, parameter, body, accessor_line, _) in accessor_blocks(content)? {
        match kind.as_str() {
            "willSet" => {
                will = Some((parameter.unwrap_or_else(|| "newValue".to_string()), body));
            }
            "didSet" => {
                did = Some((parameter.unwrap_or_else(|| "oldValue".to_string()), body));
            }
            _ => {
                return Err(SplitError {
                    line: accessor_line,
                    message: "expected 'willSet' or 'didSet'".to_string(),
                });
            }
        }
    }
    let mut body: Vec<Spanned> = Vec::new();
    if let Some((parameter, observer)) = &will {
        body.extend([ident("do"), punct("{")]);
        if parameter != "newValue" {
            body.extend([
                ident("let"),
                ident(parameter),
                punct("="),
                ident("newValue"),
                punct(";"),
            ]);
        }
        body.extend(observer.iter().cloned());
        body.push(punct("}"));
        body.push(punct(";"));
    }
    if did.is_some() {
        body.extend([ident("let"), ident(&old_value), punct("=")]);
        body.extend(super_property());
        body.push(punct(";"));
    }
    body.extend(super_property());
    body.extend([punct("="), ident("newValue"), punct(";")]);
    if let Some((parameter, observer)) = &did {
        body.extend([
            ident("do"),
            punct("{"),
            ident("let"),
            ident(parameter),
            punct("="),
            ident(&old_value),
            punct(";"),
        ]);
        body.extend(observer.iter().cloned());
        body.push(punct("}"));
    }
    Ok(Property {
        accessors: vec![accessor_function(
            "set",
            name,
            Some(("newValue", &ty)),
            None,
            &body,
            line,
            true,
        )],
        kept: Vec::new(),
        next,
    })
}

fn stored_type(tokens: &[Spanned], name: &str) -> Option<Vec<Spanned>> {
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        match token.token() {
            Token::Punct(p) if p == "{" => depth += 1,
            Token::Punct(p) if p == "}" => depth = depth.saturating_sub(1),
            Token::Ident(k)
                if depth == 1
                    && k == "var"
                    && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(n)) if n == name) =>
            {
                let line = tokens[i].line();
                return match tokens.get(i + 2).map(Spanned::token) {
                    Some(Token::Punct(p)) if p == ":" => Some(
                        tokens[i + 3..]
                            .iter()
                            .take_while(|t| {
                                t.line() == line
                                    && !is_punct(t.token(), "=")
                                    && !is_punct(t.token(), ";")
                                    && !is_punct(t.token(), "}")
                            })
                            .cloned()
                            .collect(),
                    ),
                    Some(Token::Punct(p)) if p == "=" => tokens.get(i + 3).and_then(literal_type),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    None
}

fn superclass_name(tokens: &[Spanned]) -> Option<String> {
    match (
        tokens.get(2).map(Spanned::token),
        tokens.get(3).map(Spanned::token),
    ) {
        (Some(Token::Punct(p)), Some(Token::Ident(parent))) if p == ":" => Some(parent.clone()),
        _ => None,
    }
}

fn stored_accessor_items(items: &[Item]) -> Result<Vec<Item>, SplitError> {
    let class = |name: &str| {
        items.iter().find(|item| {
            item.kind == ItemKind::Struct
                && item.name == name
                && matches!(item.tokens.first().map(Spanned::token), Some(Token::Ident(k)) if k == "class")
        })
    };
    let mut made: Vec<(String, String)> = Vec::new();
    let mut found = Vec::new();
    for item in items {
        let (Some(owner), ItemKind::Method) = (item.owner.as_deref(), item.kind) else {
            continue;
        };
        let overriding = matches!(item.tokens.first().map(Spanned::token), Some(Token::Ident(k)) if k == "override");
        let local = item
            .name
            .strip_prefix(owner)
            .and_then(|n| n.strip_prefix('.'));
        let Some(property) = local
            .filter(|_| overriding)
            .and_then(|n| n.strip_prefix("$get_").or_else(|| n.strip_prefix("$set_")))
        else {
            continue;
        };
        let mut current = class(owner).and_then(|c| superclass_name(&c.tokens));
        let mut steps = 0;
        while let Some(name) = current {
            steps += 1;
            if steps > items.len() {
                break;
            }
            let getter = format!("{name}.$get_{property}");
            if items.iter().any(|i| i.name == getter) {
                break;
            }
            let Some(parent) = class(&name) else { break };
            let Some(ty) = stored_type(&parent.tokens, property) else {
                current = superclass_name(&parent.tokens);
                continue;
            };
            if matches!(parent.tokens.get(2).map(Spanned::token), Some(Token::Punct(p)) if p == "<")
            {
                return Err(SplitError {
                    line: item.tokens[0].line(),
                    message: "a stored property of a generic class cannot be overridden yet"
                        .to_string(),
                });
            }
            if !made.iter().any(|(c, p)| c == &name && p == property) {
                let line = item.tokens[0].line();
                let ident = |text: &str| Spanned::new(Token::Ident(text.to_string()), line);
                let read = [ident("return"), ident(property)];
                found.push(member_item(
                    &name,
                    accessor_function("get", property, None, Some(&ty), &read, line, false),
                    false,
                )?);
                let write = [
                    ident(property),
                    Spanned::new(Token::Punct("=".to_string()), line),
                    ident("newValue"),
                ];
                found.push(member_item(
                    &name,
                    accessor_function(
                        "set",
                        property,
                        Some(("newValue", &ty)),
                        None,
                        &write,
                        line,
                        false,
                    ),
                    false,
                )?);
                made.push((name.clone(), property.to_string()));
            }
            break;
        }
    }
    Ok(found)
}

fn computed_property(
    slice: &[Spanned],
    at: usize,
    is_static: bool,
    overriding: bool,
) -> Result<Option<Property>, SplitError> {
    let line = slice[at].line();
    let Some(Token::Ident(name)) = slice.get(at + 1).map(Spanned::token) else {
        return Ok(None);
    };
    let mut open = at + 2;
    let mut initialized = false;
    while let Some(t) = slice.get(open) {
        if t.line() != line || is_punct(t.token(), ";") || is_punct(t.token(), "}") {
            return Ok(None);
        }
        if is_punct(t.token(), "=") {
            initialized = true;
        }
        if is_punct(t.token(), "{") {
            let close = closing_brace(slice, open)?;
            let observed = matches!(
                slice.get(open + 1).map(Spanned::token),
                Some(Token::Ident(k)) if k == "willSet" || k == "didSet"
            );
            if !initialized || observed {
                break;
            }
            open = close + 1;
            continue;
        }
        open += 1;
    }
    if !slice.get(open).is_some_and(|t| is_punct(t.token(), "{")) {
        return Ok(None);
    }
    let close = closing_brace(slice, open)?;
    let header = &slice[at + 2..open];
    let content = &slice[open + 1..close];
    let first = match content
        .iter()
        .map(Spanned::token)
        .find(|t| !matches!(t, Token::Ident(w) if w == "mutating" || w == "nonmutating"))
    {
        Some(Token::Ident(w)) => Some(w.as_str()),
        _ => None,
    };
    let observed = matches!(first, Some("willSet" | "didSet"));
    if observed && overriding {
        return observing_setter(name, header, content, line, close + 1).map(Some);
    }
    if observed && is_static {
        return Err(SplitError {
            line,
            message: "a static stored property is not supported yet".to_string(),
        });
    }
    if observed {
        let declared_type: Vec<Spanned> = match header.first().map(Spanned::token) {
            Some(Token::Punct(p)) if p == ":" => header[1..]
                .iter()
                .take_while(|t| !is_punct(t.token(), "="))
                .cloned()
                .collect(),
            _ => match header.get(1).and_then(literal_type) {
                Some(ty) => ty,
                None => {
                    return Err(SplitError {
                        line,
                        message: format!("give the property '{name}' a type"),
                    });
                }
            },
        };
        let mut accessors = Vec::new();
        for (kind, parameter, body, accessor_line, _) in accessor_blocks(content)? {
            let (prefix, default_name) = match kind.as_str() {
                "willSet" => ("willSet", "newValue"),
                "didSet" => ("didSet", "oldValue"),
                _ => {
                    return Err(SplitError {
                        line: accessor_line,
                        message: "expected 'willSet' or 'didSet'".to_string(),
                    });
                }
            };
            let parameter = parameter.unwrap_or_else(|| default_name.to_string());
            accessors.push(accessor_function(
                prefix,
                name,
                Some((&parameter, &declared_type)),
                None,
                &body,
                accessor_line,
                false,
            ));
        }
        let kept = slice[at..open].to_vec();
        return Ok(Some(Property {
            accessors,
            kept,
            next: close + 1,
        }));
    }
    if initialized || !header.first().is_some_and(|t| is_punct(t.token(), ":")) {
        return Ok(None);
    }
    let ty = &header[1..];
    let (getter, setter) = if is_static {
        ("sget", "sset")
    } else {
        ("get", "set")
    };
    if !matches!(first, Some("get" | "set" | "_read" | "_modify")) {
        return Ok(Some(Property {
            accessors: vec![accessor_function(
                getter,
                name,
                None,
                Some(ty),
                content,
                line,
                overriding,
            )],
            kept: Vec::new(),
            next: close + 1,
        }));
    }
    let mut accessors = Vec::new();
    for (kind, parameter, body, accessor_line, modifier) in accessor_blocks(content)? {
        match kind.as_str() {
            "get" => accessors.push(marked(
                accessor_function(
                    getter,
                    name,
                    None,
                    Some(ty),
                    &body,
                    accessor_line,
                    overriding,
                ),
                modifier.as_deref().filter(|_| !overriding),
            )),
            "set" => {
                let parameter = parameter.unwrap_or_else(|| "newValue".to_string());
                accessors.push(marked(
                    accessor_function(
                        setter,
                        name,
                        Some((&parameter, ty)),
                        None,
                        &body,
                        accessor_line,
                        false,
                    ),
                    modifier.as_deref().filter(|m| *m == "nonmutating"),
                ));
            }
            "_read" => accessors.push(accessor_function(
                getter,
                name,
                None,
                Some(ty),
                &read_getter(&body),
                accessor_line,
                overriding,
            )),
            "_modify" if !is_static => {
                let apply_ty: Vec<Spanned> = [Token::Punct("(".to_string())]
                    .into_iter()
                    .map(|t| Spanned::new(t, accessor_line))
                    .chain(ty.iter().cloned())
                    .chain([
                        Spanned::new(Token::Punct(")".to_string()), accessor_line),
                        Spanned::new(Token::Punct("->".to_string()), accessor_line),
                    ])
                    .chain(ty.iter().cloned())
                    .collect();
                accessors.push(accessor_function(
                    "modify",
                    name,
                    Some(("$apply", &apply_ty)),
                    None,
                    &modify_body(&body, accessor_line)?,
                    accessor_line,
                    false,
                ));
            }
            _ => {
                return Err(SplitError {
                    line: accessor_line,
                    message: "expected 'get', 'set', '_read' or '_modify'".to_string(),
                });
            }
        }
    }
    Ok(Some(Property {
        accessors,
        kept: Vec::new(),
        next: close + 1,
    }))
}

fn modifier_count(member: &[Spanned]) -> usize {
    member
        .iter()
        .take_while(|t| matches!(t.token(), Token::Ident(k) if k == "mutating" || k == "nonmutating" || k == "override"))
        .count()
}

fn has_type_parameters(member: &[Spanned]) -> bool {
    let at = modifier_count(member);
    if matches!(member.get(at).map(Spanned::token), Some(Token::Ident(k)) if k == "deinit") {
        return false;
    }
    let name_at = at + 1;
    matches!(member.get(name_at + 1).map(Spanned::token), Some(Token::Punct(p)) if p == "<")
}

fn member_name(tokens: &[Spanned]) -> Result<String, SplitError> {
    let at = modifier_count(tokens);
    match tokens.get(at).map(Spanned::token) {
        Some(Token::Ident(k)) if k == "init" => Ok("init".to_string()),
        Some(Token::Ident(k)) if k == "deinit" => Ok("deinit".to_string()),
        Some(Token::Ident(k)) if k == "func" => match tokens.get(at + 1).map(Spanned::token) {
            Some(Token::Ident(name)) => Ok(name.clone()),
            _ => Err(SplitError {
                line: tokens[at].line(),
                message: "expected a name".to_string(),
            }),
        },
        _ => Err(SplitError {
            line: tokens[at.min(tokens.len() - 1)].line(),
            message: "expected 'func' after a modifier".to_string(),
        }),
    }
}

fn extension_condition(header: &[Spanned]) -> Vec<Spanned> {
    let end = header
        .iter()
        .position(|t| matches!(t.token(), Token::Punct(p) if p == "{"))
        .unwrap_or(header.len());
    match header[..end]
        .iter()
        .position(|t| matches!(t.token(), Token::Ident(k) if k == "where"))
    {
        Some(start) => header[start + 1..end].to_vec(),
        None => Vec::new(),
    }
}

fn with_condition(mut member: Vec<Spanned>, condition: &[Spanned]) -> Vec<Spanned> {
    if condition.is_empty() {
        return member;
    }
    let open = member
        .iter()
        .position(|t| matches!(t.token(), Token::Punct(p) if p == "{"))
        .unwrap_or(member.len());
    let line = member[open.min(member.len() - 1)].line();
    let has_where = member[..open]
        .iter()
        .any(|t| matches!(t.token(), Token::Ident(k) if k == "where"));
    let joiner = if has_where { "," } else { "where" };
    let mut inserted = vec![if has_where {
        Spanned::new(Token::Punct(joiner.to_string()), line)
    } else {
        Spanned::new(Token::Ident(joiner.to_string()), line)
    }];
    inserted.extend(condition.iter().cloned());
    member.splice(open..open, inserted);
    member
}

fn member_item(owner: &str, tokens: Vec<Spanned>, generic: bool) -> Result<Item, SplitError> {
    let name = format!("{owner}.{}", member_name(&tokens)?);
    let mut hasher = Fnv1a::new();
    hasher.write(owner.as_bytes());
    hasher.write(&hash_tokens(&tokens).to_le_bytes());
    let header_end = tokens
        .iter()
        .position(|t| matches!(t.token(), Token::Punct(p) if p == "{"))
        .unwrap_or(tokens.len());
    let generic = generic || has_type_parameters(&tokens);
    let signed = if generic { tokens.len() } else { header_end };
    let mut signature = Fnv1a::new();
    signature.write(owner.as_bytes());
    signature.write(&hash_tokens(&tokens[..signed]).to_le_bytes());
    Ok(Item {
        kind: ItemKind::Method,
        name,
        hash: hasher.finish(),
        signature_hash: signature.finish(),
        generic,
        owner: Some(owner.to_string()),
        tokens,
        top_level: false,
    })
}

pub fn hash_tokens(tokens: &[Spanned]) -> u64 {
    let mut hasher = Fnv1a::new();
    for t in tokens {
        match t.token() {
            Token::Ident(s) => {
                hasher.write(&[1]);
                hasher.write(s.as_bytes());
            }
            Token::Int(v) => {
                hasher.write(&[2]);
                hasher.write(&v.to_le_bytes());
            }
            Token::Str(s) => {
                hasher.write(&[3]);
                hasher.write(s.as_bytes());
            }
            Token::Punct(s) => {
                hasher.write(&[4]);
                hasher.write(s.as_bytes());
            }
            Token::Operator(op) => {
                hasher.write(&[6]);
                hasher.write(op.text().as_bytes());
                hasher.write(&op.rank().to_le_bytes());
                hasher.write(&[op.assoc() as u8]);
                hasher.write(&[u8::from(op.is_infix())
                    | (u8::from(op.is_prefix()) << 1)
                    | (u8::from(op.is_postfix()) << 2)]);
            }
            Token::Interp(pieces) => {
                hasher.write(&[5]);
                for piece in pieces {
                    match piece {
                        Piece::Text(text) => {
                            hasher.write(&[1]);
                            hasher.write(text.as_bytes());
                        }
                        Piece::Code(code) => {
                            hasher.write(&[2]);
                            hasher.write(&hash_tokens(code).to_le_bytes());
                        }
                    }
                    hasher.write(&[0xfe]);
                }
            }
        }
        hasher.write(&[0xff]);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn items(src: &str) -> Vec<Item> {
        split_items(&lex(src).unwrap()).unwrap()
    }

    fn hash_of(src: &str, name: &str) -> u64 {
        items(src)
            .into_iter()
            .find(|i| i.name() == name)
            .unwrap()
            .hash
    }

    #[test]
    fn operator_functions_of_one_operator_with_different_operands_are_distinct_items() {
        let found = items(
            "func +(a: P, b: P) -> P { return a }\nfunc +(a: Q, b: Q) -> Q { return a }\nprefix func -(a: P) -> P { return a }",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names.len(), 3);
        assert!(names.iter().all(|n| operator_of_function(n).is_some()));
        assert_eq!(
            names.iter().collect::<std::collections::HashSet<_>>().len(),
            3
        );
        assert_eq!(operator_of_function(names[0]).as_deref(), Some("+"));
        assert_eq!(operator_of_function(names[2]).as_deref(), Some("-"));
    }

    #[test]
    fn a_static_operator_function_in_a_type_becomes_a_top_level_function() {
        let found = items(
            "struct V { var a: Int\n static func ==(l: Self, r: Self) -> Bool { return l.a == r.a } }\nfunc main() { }",
        );
        let functions: Vec<&Item> = found
            .iter()
            .filter(|i| i.kind() == ItemKind::Func && operator_of_function(i.name()).is_some())
            .collect();
        assert_eq!(functions.len(), 1);
        assert_eq!(
            operator_of_function(functions[0].name()).as_deref(),
            Some("==")
        );
        assert!(functions[0].name().contains('V'));
    }

    #[test]
    fn a_custom_operator_declaration_is_dropped_and_its_function_is_named_after_the_operator() {
        let found = items(
            "infix operator <+>: AdditionPrecedence\nprefix operator !!\nfunc <+>(a: P, b: P) -> P { return a }\nprefix func !!(a: P) -> P { return a }",
        );
        let ops: Vec<Option<String>> = found
            .iter()
            .map(|i| operator_of_function(i.name()))
            .collect();
        assert_eq!(ops, vec![Some("<+>".to_string()), Some("!!".to_string())]);
    }

    #[test]
    fn a_generic_operator_function_is_a_generic_item() {
        let found = items("func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }");
        assert_eq!(found.len(), 1);
        assert!(found[0].is_generic());
        assert_eq!(operator_of_function(found[0].name()).as_deref(), Some("+"));
    }

    #[test]
    fn the_type_parameters_of_a_custom_operator_function_follow_its_name() {
        let found =
            items("infix operator <+>\nfunc <+><T, U: Shape>(a: T, b: U) -> T { return a }");
        assert_eq!(found.len(), 1);
        assert!(found[0].is_generic());
        assert_eq!(
            operator_of_function(found[0].name()).as_deref(),
            Some("<+>")
        );
    }

    #[test]
    fn unbalanced_type_parameters_of_an_operator_function_are_rejected() {
        let err = split_items(&lex("func +<T(a: T, b: T) -> T { return a }").unwrap()).unwrap_err();
        assert!(err.message().contains("unbalanced"), "{}", err.message());
    }

    #[test]
    fn a_static_operator_function_of_a_generic_type_is_rejected_with_a_message() {
        let err = split_items(
            &lex("struct B<T> { var a: T\nstatic func ==(l: B<T>, r: B<T>) -> Bool { return true } }")
                .unwrap(),
        )
        .unwrap_err();
        assert!(err.message().contains("generic type"), "{}", err.message());
    }

    #[test]
    fn a_static_prefix_operator_function_in_an_extension_becomes_a_top_level_function() {
        let found = items(
            "struct V { var a: Int }\nextension V {\nstatic prefix func -(v: V) -> V { return v }\n}",
        );
        assert!(
            found
                .iter()
                .any(|i| operator_of_function(i.name()).as_deref() == Some("-"))
        );
    }

    #[test]
    fn a_precedence_group_declaration_is_dropped() {
        let found = items(
            "precedencegroup Pow {\n  associativity: right\n  higherThan: MultiplicationPrecedence\n}\ninfix operator **: Pow\nfunc **(a: P, b: P) -> P { return a }",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(operator_of_function(found[0].name()).as_deref(), Some("**"));
    }

    #[test]
    fn a_postfix_operator_function_is_named_apart_from_the_prefix_one() {
        let found = items(
            "prefix operator ~~\npostfix operator ~~\nprefix func ~~(a: P) -> P { return a }\npostfix func ~~(a: P) -> P { return a }",
        );
        let keys: Vec<String> = found
            .iter()
            .filter_map(|i| operator_of_function(i.name()))
            .collect();
        assert_eq!(keys, vec!["~~".to_string(), format!("{POSTFIX_KEY}~~")]);
        assert_ne!(found[0].name(), found[1].name());
    }

    #[test]
    fn a_static_postfix_operator_function_becomes_a_top_level_function() {
        let found = items(
            "postfix operator ++\nstruct V { var a: Int\n static postfix func ++(v: inout V) { v.a += 1 } }",
        );
        assert!(found.iter().any(|i| {
            operator_of_function(i.name()).is_some_and(|op| op == format!("{POSTFIX_KEY}++"))
        }));
    }

    #[test]
    fn changing_the_precedence_of_an_operator_changes_the_hash_of_the_items_that_use_it() {
        let a = hash_of(
            "infix operator <+>: AdditionPrecedence\nfunc f() { let x = a <+> b }",
            "f",
        );
        let b = hash_of(
            "infix operator <+>: MultiplicationPrecedence\nfunc f() { let x = a <+> b }",
            "f",
        );
        assert_ne!(a, b);
    }

    fn names(found: &[Item]) -> Vec<String> {
        found.iter().map(|i| i.name().to_string()).collect()
    }

    #[test]
    fn a_nested_type_becomes_an_item_named_after_its_owner() {
        let found = items(
            "struct Outer {\n  struct Inner { var x: Int }\n  var i: Inner\n  func f() -> Int { return i.x }\n}",
        );
        let all = names(&found);
        assert!(all.contains(&"Outer".to_string()), "{all:?}");
        assert!(all.contains(&"Outer$Inner".to_string()), "{all:?}");
        assert!(all.contains(&"Outer.f".to_string()), "{all:?}");
        let outer = found.iter().find(|i| i.name() == "Outer").unwrap();
        let declares_inner = outer
            .tokens()
            .windows(2)
            .any(|w| is_word(w[0].token(), &["struct"]) && is_word(w[1].token(), &["Inner"]));
        assert!(!declares_inner);
    }

    #[test]
    fn the_methods_of_a_nested_type_belong_to_the_nested_type() {
        let found = items(
            "struct Outer {\n  struct Inner {\n    var x: Int\n    func double() -> Int { return x * 2 }\n  }\n}",
        );
        let all = names(&found);
        assert!(all.contains(&"Outer$Inner.double".to_string()), "{all:?}");
        let method = found
            .iter()
            .find(|i| i.name() == "Outer$Inner.double")
            .unwrap();
        assert_eq!(method.owner(), Some("Outer$Inner"));
    }

    #[test]
    fn a_type_nested_two_deep_is_named_after_the_whole_path() {
        let found = items("struct A {\n  struct B {\n    enum C { case x }\n  }\n}");
        assert!(names(&found).contains(&"A$B$C".to_string()));
    }

    #[test]
    fn a_type_nested_in_an_extension_is_named_after_the_extended_type() {
        let found = items(
            "struct Outer { var a: Int }\nextension Outer {\n  struct Extra { var y: Int }\n}",
        );
        assert!(names(&found).contains(&"Outer$Extra".to_string()));
    }

    #[test]
    fn a_type_declared_in_a_function_is_named_after_the_function() {
        let found = items(
            "func work() -> Int {\n  struct Point { var x: Int }\n  return Point(x: 1).x\n}\nstruct S {\n  func go() {\n    enum Mode { case a }\n  }\n}",
        );
        let all = names(&found);
        assert!(all.contains(&"work$Point".to_string()), "{all:?}");
        assert!(all.contains(&"S$go$Mode".to_string()), "{all:?}");
    }

    #[test]
    fn a_protocol_declares_requirements_and_no_nested_type() {
        let found = items(
            "protocol P {\n  func f() -> Int\n}\nstruct S: P {\n  struct Q { }\n  func f() -> Int { return 1 }\n}",
        );
        assert!(names(&found).contains(&"S$Q".to_string()));
        assert!(names(&found).contains(&"S.f".to_string()));
    }

    #[test]
    fn a_type_alias_is_an_item_of_its_own_and_not_a_top_level_statement() {
        let found = items(
            "typealias Interval = (lo: Int, hi: Int)\ntypealias Pair<T> = (T, T); func main() { }",
        );
        let summary: Vec<(ItemKind, &str)> = found.iter().map(|i| (i.kind(), i.name())).collect();
        assert_eq!(
            summary,
            vec![
                (ItemKind::Alias, "Interval"),
                (ItemKind::Alias, "Pair"),
                (ItemKind::Func, "main"),
            ]
        );
    }

    #[test]
    fn a_type_alias_after_a_top_level_statement_is_still_an_item() {
        let found = items("let a = 1\ntypealias Count = Int\nprint(a)");
        let kinds: Vec<ItemKind> = found.iter().map(Item::kind).collect();
        assert!(kinds.contains(&ItemKind::Alias), "{kinds:?}");
        assert!(found.iter().any(Item::is_top_level));
    }

    #[test]
    fn editing_the_target_of_a_type_alias_changes_the_signature_digest() {
        let a = signature_digest(&items("typealias Count = Int\nfunc main() { }"));
        let b = signature_digest(&items("typealias Count = Bool\nfunc main() { }"));
        assert_ne!(a, b);
    }

    #[test]
    fn a_type_alias_in_a_function_is_named_after_the_function() {
        let found = items(
            "func work() -> Int {\n  typealias Pt = (Int, Int)\n  let p: Pt = (1, 2)\n  return p.0\n}\nstruct S {\n  func go() {\n    typealias Q = Int\n  }\n}",
        );
        let all = names(&found);
        assert!(all.contains(&"work$Pt".to_string()), "{all:?}");
        assert!(all.contains(&"S$go$Q".to_string()), "{all:?}");
        assert!(found.iter().filter(|i| i.kind() == ItemKind::Alias).count() == 2);
    }

    #[test]
    fn a_type_alias_inside_a_type_stays_a_binding_of_that_type() {
        let found = items("struct S: P {\n  typealias Item = Int\n  var x: Int\n}");
        assert!(found.iter().all(|i| i.kind() != ItemKind::Alias));
    }

    #[test]
    fn top_level_funcs_and_structs_become_items_in_source_order() {
        let found = items("struct P { var x: Int }\nfunc f() { }\nfunc g() -> Int { return 1 }");
        let summary: Vec<(ItemKind, &str)> = found.iter().map(|i| (i.kind(), i.name())).collect();
        assert_eq!(
            summary,
            vec![
                (ItemKind::Struct, "P"),
                (ItemKind::Func, "f"),
                (ItemKind::Func, "g"),
            ]
        );
    }

    #[test]
    fn a_class_is_an_item_named_after_the_class() {
        let found = items("class C { var x: Int }\nfunc f() { }");
        assert_eq!(found[0].kind(), ItemKind::Struct);
        assert_eq!(found[0].name(), "C");
    }

    #[test]
    fn an_enum_is_an_item_of_its_own_kind() {
        let found = items("enum Color { case red, green }\nfunc f() { }");
        assert_eq!(found[0].kind(), ItemKind::Enum);
        assert_eq!(found[0].name(), "Color");
    }

    #[test]
    fn a_protocol_is_an_item_whose_requirements_belong_to_the_signature_digest() {
        let found = items("protocol P {\n  func f() -> Int\n}\nfunc g() { }");
        assert_eq!(found[0].kind(), ItemKind::Protocol);
        assert_eq!(found[0].name(), "P");
        assert_eq!(found.len(), 2);
        assert_ne!(
            signature_digest(&items("protocol P {\n  func f() -> Int\n}")),
            signature_digest(&items("protocol P {\n  func f() -> Bool\n}"))
        );
    }

    #[test]
    fn a_protocol_requirement_is_not_split_into_a_method_item() {
        let found = items("protocol P {\n  func f()\n  mutating func g()\n}");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn changing_an_enum_case_changes_the_signature_digest() {
        assert_ne!(
            digest_of("enum Color { case red }"),
            digest_of("enum Color { case blue }")
        );
    }

    #[test]
    fn nested_braces_stay_inside_one_item() {
        let found = items("func f() { if true { while false { } } }\nfunc g() { }");
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn whitespace_comments_and_line_shifts_do_not_change_the_hash() {
        let before = hash_of("func f() { return 1 }", "f");
        let after = hash_of("\n\n// note\nfunc  f( ) {\n  return 1 /* c */\n}", "f");
        assert_eq!(before, after);
    }

    #[test]
    fn editing_a_body_changes_only_that_items_hash() {
        let before = "func f() { return 1 }\nfunc g() { return 2 }";
        let after = "func f() { return 1 }\nfunc g() { return 3 }";
        assert_eq!(hash_of(before, "f"), hash_of(after, "f"));
        assert_ne!(hash_of(before, "g"), hash_of(after, "g"));
    }

    #[test]
    fn items_with_different_kinds_and_same_text_hash_differently() {
        assert_ne!(hash_of("func a() { }", "a"), hash_of("struct a { }", "a"));
    }

    #[test]
    fn unbalanced_braces_are_an_error() {
        assert!(split_items(&lex("func f() { ").unwrap()).is_err());
    }

    #[test]
    fn a_top_level_statement_keeps_the_line_it_was_written_on() {
        let found = items("func f() { }\n\nx = 1");
        let main = found.iter().find(|i| i.is_top_level()).unwrap();
        let x = main
            .tokens()
            .iter()
            .find(|t| matches!(t.token(), Token::Ident(w) if w == "x"))
            .unwrap();
        assert_eq!(x.line(), 3);
    }

    #[test]
    fn a_func_without_a_name_is_an_error() {
        assert!(split_items(&lex("func { }").unwrap()).is_err());
    }

    fn digest_of(src: &str) -> u64 {
        signature_digest(&items(src))
    }

    #[test]
    fn editing_a_function_body_keeps_the_signature_digest() {
        assert_eq!(
            digest_of("func f() -> Int { return 1 }\nstruct P { var x: Int }"),
            digest_of("func f() -> Int { return 2 }\nstruct P { var x: Int }")
        );
    }

    #[test]
    fn changing_a_function_header_changes_the_signature_digest() {
        assert_ne!(
            digest_of("func f() -> Int { return 1 }"),
            digest_of("func f() -> Bool { return true }")
        );
    }

    #[test]
    fn changing_a_struct_body_changes_the_signature_digest() {
        assert_ne!(
            digest_of("struct P { var x: Int }"),
            digest_of("struct P { var y: Int }")
        );
    }

    #[test]
    fn adding_a_function_changes_the_signature_digest() {
        assert_ne!(
            digest_of("func f() { }"),
            digest_of("func f() { }\nfunc g() { }")
        );
    }

    #[test]
    fn a_function_with_type_parameters_is_generic() {
        let found = items("func id<T>(_ x: T) -> T { return x }\nfunc f() { }");
        assert!(found[0].is_generic());
        assert!(!found[1].is_generic());
    }

    #[test]
    fn editing_a_generic_function_body_changes_the_signature_digest() {
        assert_ne!(
            digest_of("func id<T>(_ x: T) -> T { return x }"),
            digest_of("func id<T>(_ x: T) -> T { let y = x\nreturn y }")
        );
    }

    const COUNTER: &str = "class Counter {\n  var n: Int\n  func bump() { self.n += 1 }\n  mutating func reset() { }\n  init(n: Int) { self.n = n }\n}\nfunc main() { }";

    #[test]
    fn the_members_of_a_type_become_items_of_their_own() {
        let found = items(COUNTER);
        let summary: Vec<(ItemKind, &str)> = found.iter().map(|i| (i.kind(), i.name())).collect();
        assert_eq!(
            summary,
            vec![
                (ItemKind::Struct, "Counter"),
                (ItemKind::Method, "Counter.bump"),
                (ItemKind::Method, "Counter.reset"),
                (ItemKind::Method, "Counter.init"),
                (ItemKind::Func, "main"),
            ]
        );
        assert_eq!(found[1].owner(), Some("Counter"));
        assert_eq!(found[4].owner(), None);
    }

    #[test]
    fn a_member_item_keeps_its_modifier_and_its_whole_body() {
        let found = items(COUNTER);
        let reset = &found[2];
        assert_eq!(
            reset.tokens().first().map(|t| t.token().clone()),
            Some(Token::Ident("mutating".to_string()))
        );
        assert_eq!(
            reset.tokens().last().map(|t| t.token().clone()),
            Some(Token::Punct("}".to_string()))
        );
    }

    #[test]
    fn editing_a_method_body_changes_neither_the_type_item_nor_the_digest() {
        let before = "struct P { var x: Int\n func f() -> Int { return 1 } }";
        let after = "struct P { var x: Int\n func f() -> Int { return 2 } }";
        assert_eq!(hash_of(before, "P"), hash_of(after, "P"));
        assert_eq!(digest_of(before), digest_of(after));
        assert_ne!(hash_of(before, "P.f"), hash_of(after, "P.f"));
    }

    #[test]
    fn changing_a_method_header_changes_the_digest() {
        assert_ne!(
            digest_of("struct P { var x: Int\n func f() -> Int { return 1 } }"),
            digest_of("struct P { var x: Int\n func f() -> Bool { return true } }")
        );
    }

    #[test]
    fn a_deinit_is_split_out_as_a_member_of_its_class() {
        let found = items("class A {\n  var x: Int\n  deinit { print(1) }\n}\nfunc main() { }");
        assert!(
            found.iter().any(|item| item.name() == "A.deinit"),
            "{found:?}"
        );
        assert!(!found.iter().any(|item| item.is_generic()));
    }

    #[test]
    fn an_overriding_method_is_split_out_with_its_name() {
        let found =
            items("class B: A {\n  var y: Int\n  override func f() { }\n}\nfunc main() { }");
        assert!(found.iter().any(|item| item.name() == "B.f"), "{found:?}");
    }

    #[test]
    fn marking_a_method_mutating_changes_the_digest() {
        assert_ne!(
            digest_of("struct P { var x: Int\n func f() { } }"),
            digest_of("struct P { var x: Int\n mutating func f() { } }")
        );
    }

    #[test]
    fn identical_method_text_in_different_types_hashes_differently() {
        let src = "struct A { var x: Int\n func f() { } }\nstruct B { var x: Int\n func f() { } }";
        assert_ne!(hash_of(src, "A.f"), hash_of(src, "B.f"));
    }

    #[test]
    fn an_enum_may_have_methods() {
        let found = items("enum E { case a, b\n func f() { } }");
        assert_eq!(found[0].kind(), ItemKind::Enum);
        assert_eq!(found[1].name(), "E.f");
    }

    #[test]
    fn a_method_without_a_name_is_an_error() {
        assert!(split_items(&lex("struct P { func { } }").unwrap()).is_err());
    }

    #[test]
    fn a_member_without_a_body_is_an_error() {
        assert!(split_items(&lex("struct P { func f() }").unwrap()).is_err());
    }

    #[test]
    fn mutating_without_func_is_an_error() {
        assert!(split_items(&lex("struct P { mutating x() { } }").unwrap()).is_err());
    }

    #[test]
    fn a_member_body_that_never_closes_is_an_error() {
        assert!(split_items(&lex("struct P { func f() { ").unwrap()).is_err());
    }

    #[test]
    fn the_members_of_a_generic_type_are_generic_items() {
        let found = items(
            "struct Box<T> { var v: T\n func get() -> T { return self.v } }\nstruct P { var x: Int\n func f() { } }",
        );
        assert!(found[1].is_generic());
        assert!(!found[3].is_generic());
    }

    #[test]
    fn editing_a_method_body_of_a_generic_type_changes_the_signature_digest() {
        assert_ne!(
            digest_of("struct Box<T> { var v: T\n func get() -> T { return self.v } }"),
            digest_of("struct Box<T> { var v: T\n func get() -> T { let x = self.v\n return x } }")
        );
    }

    #[test]
    fn an_overriding_computed_property_marks_its_getter_as_overriding() {
        let found = items(
            "class B: A {\n var y: Int\n override var x: Int {\n get { return 1 }\n set { y = newValue }\n }\n override var z: Int { return 2 }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["B", "B.$get_x", "B.$set_x", "B.$get_z"]);
        let starts_with_override = |item: &Item| matches!(item.tokens().first().map(Spanned::token), Some(Token::Ident(k)) if k == "override");
        assert!(starts_with_override(&found[1]));
        assert!(!starts_with_override(&found[2]));
        assert!(starts_with_override(&found[3]));
        assert!(
            !found[0]
                .tokens()
                .iter()
                .any(|t| matches!(t.token(), Token::Ident(k) if k == "override"))
        );
    }

    #[test]
    fn an_observer_on_an_inherited_property_becomes_an_overriding_setter() {
        let found = items(
            "class B: A {\n override var y: String {\n willSet { print(newValue) }\n didSet(old) { print(old) }\n }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["B", "B.$set_y"]);
        let words: Vec<String> = found[1]
            .tokens()
            .iter()
            .filter_map(|t| match t.token() {
                Token::Ident(k) => Some(k.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(&words[..3], ["override", "func", "$set_y"]);
        assert!(words.contains(&"super".to_string()));
    }

    #[test]
    fn a_stored_property_that_a_subclass_overrides_gets_accessor_items() {
        let found = items(
            "class A {\n var x = 1\n var other: Int = 2\n}\nclass B: A {\n override var x: Int {\n didSet { print(1) }\n }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["A", "B", "B.$set_x", "A.$get_x", "A.$set_x"]);
    }

    #[test]
    fn a_computed_property_in_between_needs_no_accessor_items() {
        let found = items(
            "class A {\n var x: Int { return 1 }\n}\nclass B: A {\n override var x: Int { return 2 }\n}\nclass C: B {\n override var x: Int { return 3 }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(
            names,
            vec!["A", "A.$get_x", "B", "B.$get_x", "C", "C.$get_x"]
        );
    }

    #[test]
    fn a_mutating_or_nonmutating_mark_on_an_accessor_is_kept_on_its_item() {
        let found = items(
            "struct P {\n var x: Int {\n mutating get { return 1 }\n nonmutating set { }\n }\n var y: Int {\n get { return 1 }\n mutating\n set { }\n }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(
            names,
            vec!["P", "P.$get_x", "P.$set_x", "P.$get_y", "P.$set_y"]
        );
        let first = |item: &Item| match item.tokens().first().map(Spanned::token) {
            Some(Token::Ident(k)) => k.clone(),
            _ => String::new(),
        };
        assert_eq!(first(&found[1]), "mutating");
        assert_eq!(first(&found[2]), "nonmutating");
        assert_eq!(first(&found[3]), "func");
        assert_eq!(first(&found[4]), "func");
    }

    #[test]
    fn a_read_accessor_becomes_a_getter_that_runs_the_code_after_the_yield_first() {
        let found =
            items("struct P {\n var x: Int {\n _read {\n print(1)\n yield 5\n print(2)\n }\n }\n}");
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["P", "P.$get_x"]);
        let words: Vec<String> = found[1]
            .tokens()
            .iter()
            .filter_map(|t| match t.token() {
                Token::Ident(k) => Some(k.clone()),
                _ => None,
            })
            .collect();
        assert!(!words.contains(&"yield".to_string()));
        assert!(words.contains(&"return".to_string()));
    }

    #[test]
    fn a_modify_accessor_becomes_a_function_that_applies_a_closure_where_it_yields() {
        let found = items(
            "struct P {\n var s = 0\n var x: Int {\n get { return s }\n _modify {\n var t = s\n yield &t\n s = t\n }\n }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["P", "P.$get_x", "P.$modify_x"]);
        let words: Vec<String> = found[2]
            .tokens()
            .iter()
            .filter_map(|t| match t.token() {
                Token::Ident(k) => Some(k.clone()),
                _ => None,
            })
            .collect();
        assert!(!words.contains(&"yield".to_string()));
        assert!(words.contains(&"$apply".to_string()));
    }

    #[test]
    fn a_modify_accessor_needs_a_yield_of_its_own() {
        assert!(
            split_items(
                &lex("struct P {\n var x: Int {\n get { return 1 }\n _modify { print(1) }\n }\n}")
                    .unwrap()
            )
            .is_err()
        );
    }

    #[test]
    fn a_computed_variable_at_the_top_level_becomes_functions_of_its_own() {
        let found = items(
            "var base = 1\nvar twice: Int {\n get { return base * 2 }\n set { base = newValue / 2 }\n}\nvar three: Int { return 3 }\nfunc main() { }",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert!(names.contains(&"$gget_twice"), "{names:?}");
        assert!(names.contains(&"$gset_twice"), "{names:?}");
        assert!(names.contains(&"$gget_three"), "{names:?}");
        let top = found.iter().find(|i| i.is_top_level()).unwrap();
        assert!(
            !top.tokens()
                .iter()
                .any(|t| matches!(t.token(), Token::Ident(k) if k == "twice" || k == "three"))
        );
    }

    #[test]
    fn a_variable_with_a_value_or_inside_a_function_stays_where_it_is() {
        let found = items(
            "var a: Int = 1\nvar f: (Int) -> Int = { $0 + 1 }\nfunc main() {\n var inner: Int { return 1 }\n}",
        );
        assert!(found.iter().all(|i| !i.name().starts_with("$g")));
    }

    #[test]
    fn a_computed_property_becomes_an_accessor_item_of_its_own_and_leaves_the_type() {
        let found = items(
            "struct P {\n var x: Int\n var d: Int { return x * 2 }\n var e: Int {\n get { return x }\n set(v) { x = v }\n }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["P", "P.$get_d", "P.$get_e", "P.$set_e"]);
        assert!(
            found[0]
                .tokens()
                .iter()
                .all(|t| !matches!(t.token(), Token::Ident(k) if k == "d"))
        );
    }

    #[test]
    fn editing_a_getter_body_changes_neither_the_type_item_nor_the_digest() {
        let one = items("struct P {\n var x: Int\n var d: Int { return x * 2 }\n}");
        let two = items("struct P {\n var x: Int\n var d: Int { return x * 3 }\n}");
        assert_eq!(one[0].hash(), two[0].hash());
        assert_eq!(one[1].signature_hash(), two[1].signature_hash());
        assert_ne!(one[1].hash(), two[1].hash());
    }

    #[test]
    fn property_observers_become_items_and_the_stored_property_stays_in_the_type() {
        let found = items(
            "struct P {\n var a: Int = 0 {\n willSet { print(newValue) }\n didSet { print(oldValue) }\n }\n var b = 1 { didSet { } }\n}",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(
            names,
            vec!["P", "P.$willSet_a", "P.$didSet_a", "P.$didSet_b"]
        );
        let kept = found[0]
            .tokens()
            .iter()
            .filter(|t| matches!(t.token(), Token::Ident(k) if k == "willSet" || k == "didSet"))
            .count();
        assert_eq!(kept, 0);
    }

    #[test]
    fn a_static_stored_property_moves_to_the_top_level_and_its_uses_name_the_variable() {
        let found = items(
            "struct S {\n static var n: Int = 1\n static var d: Int { return 2 }\n var x: Int\n func f() -> Int { return S.n + x }\n}\nfunc main() { print(S.n) }",
        );
        let names: Vec<&str> = found.iter().map(Item::name).collect();
        assert_eq!(names, vec!["S", "S.$sget_d", "S.f", "main", TOP_LEVEL]);
        let spelled = |item: &Item| {
            item.tokens()
                .iter()
                .filter_map(|t| match t.token() {
                    Token::Ident(k) => Some(k.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(spelled(&found[2]).contains(&"S$n".to_string()));
        assert!(spelled(&found[4]).contains(&"S$n".to_string()));
        assert!(!spelled(&found[0]).contains(&"n".to_string()));
    }

    #[test]
    fn a_stored_property_with_a_closure_default_is_not_a_computed_property() {
        let found = items("struct P {\n var f: () -> Int = { return 1 }\n var x: Int\n}");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_method_with_type_parameters_is_a_generic_item_even_in_a_plain_type() {
        let found = items(
            "struct P { var x: Int\n func id<T>(_ v: T) -> T { return v }\n mutating func f() { }\n mutating func g<T>(_ v: T) { } }",
        );
        assert!(found[1].is_generic());
        assert!(!found[2].is_generic());
        assert!(found[3].is_generic());
    }

    #[test]
    fn editing_a_generic_method_body_of_a_plain_type_changes_the_signature_digest() {
        assert_ne!(
            digest_of("struct P { var x: Int\n func id<T>(_ v: T) -> T { return v } }"),
            digest_of("struct P { var x: Int\n func id<T>(_ v: T) -> T { let w = v\n return w } }")
        );
    }

    #[test]
    fn top_level_statements_become_one_main_item_after_the_declarations() {
        let found = items("print(1)\nfunc f() { }\nlet a = 2\nstruct P { var x: Int }\nprint(a)");
        let summary: Vec<(ItemKind, &str, bool)> = found
            .iter()
            .map(|i| (i.kind(), i.name(), i.is_top_level()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (ItemKind::Func, "f", false),
                (ItemKind::Struct, "P", false),
                (ItemKind::Func, TOP_LEVEL, true),
            ]
        );
    }

    #[test]
    fn the_statements_keep_their_order_and_blocks_stay_together() {
        let found = items("let a = 1\nif a > 0 {\n  func inner() { }\n}\nprint(a)");
        let main = found.iter().find(|i| i.is_top_level()).unwrap();
        let words: Vec<String> = main
            .tokens()
            .iter()
            .filter_map(|t| match t.token() {
                Token::Ident(w) => Some(w.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            words,
            [
                "func", TOP_LEVEL, "let", "a", "if", "a", "func", "inner", "print", "a"
            ]
        );
    }

    #[test]
    fn an_import_line_is_dropped() {
        let found = items("import Swift\nprint(1)");
        let main = found.iter().find(|i| i.is_top_level()).unwrap();
        assert!(
            !main
                .tokens()
                .iter()
                .any(|t| matches!(t.token(), Token::Ident(w) if w == "import" || w == "Swift"))
        );
    }

    #[test]
    fn a_program_without_statements_has_no_top_level_item() {
        assert!(items("func main() { }").iter().all(|i| !i.is_top_level()));
    }

    #[test]
    fn a_main_function_may_be_declared_next_to_top_level_statements() {
        let found = items("func main() { }\nprint(1)");
        let names: Vec<&str> = found.iter().map(|i| i.name()).collect();
        assert_eq!(names, ["main", TOP_LEVEL]);
    }

    #[test]
    fn editing_a_top_level_statement_changes_the_main_item_and_the_digest() {
        let one = items("func f() { }\nprint(1)");
        let two = items("func f() { }\nprint(2)");
        assert_ne!(signature_digest(&one), signature_digest(&two));
        assert_eq!(one[0].hash(), two[0].hash());
    }

    #[test]
    fn access_modifiers_and_ignorable_attributes_before_a_declaration_are_dropped() {
        let plain = items("struct S { var x: Int\n func f() { } }\nfunc g() { }");
        let noisy = items(
            "@inline(never)\npublic struct S {\n  private(set) var x: Int\n  public final func f() { }\n}\n@_eagerMove internal func g() { }",
        );
        let hashes = |found: &[Item]| found.iter().map(Item::hash).collect::<Vec<_>>();
        assert_eq!(hashes(&plain), hashes(&noisy));
    }

    #[test]
    fn a_modifier_word_used_as_a_name_is_kept() {
        let found = items("var open = 1\nopen = 2");
        let main = found.iter().find(|i| i.is_top_level()).unwrap();
        let words = main
            .tokens()
            .iter()
            .filter(|t| matches!(t.token(), Token::Ident(w) if w == "open"))
            .count();
        assert_eq!(words, 2);
    }

    #[test]
    fn an_attribute_with_a_meaning_is_not_dropped() {
        let found = items("func f(_ g: @autoclosure () -> Int) { }");
        assert!(
            found[0]
                .tokens()
                .iter()
                .any(|t| matches!(t.token(), Token::Ident(w) if w == "@autoclosure"))
        );
    }

    #[test]
    fn an_extension_is_an_item_and_its_methods_are_items_of_the_extended_type() {
        let found = items(
            "struct S { var x: Int }\nextension S: P {\n  func f() { }\n  mutating func g() { }\n}",
        );
        let summary: Vec<(ItemKind, &str, Option<&str>)> = found
            .iter()
            .map(|i| (i.kind(), i.name(), i.owner()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (ItemKind::Struct, "S", None),
                (ItemKind::Extension, "extension S", None),
                (ItemKind::Method, "S.f", Some("S")),
                (ItemKind::Method, "S.g", Some("S")),
            ]
        );
    }

    #[test]
    fn the_methods_of_an_extension_of_a_generic_type_are_generic_items() {
        let found = items(
            "extension Box {\n  func f() { }\n}\nstruct Box<T> { var v: T }\nstruct Plain { var v: Int }\nextension Plain {\n  func g() { }\n}",
        );
        let generic = |name: &str| {
            found
                .iter()
                .find(|i| i.name() == name)
                .unwrap()
                .is_generic()
        };
        assert!(generic("Box.f"));
        assert!(!generic("Plain.g"));
    }

    #[test]
    fn editing_an_extension_method_body_changes_neither_the_extension_item_nor_the_digest() {
        let one = items("struct S { }\nextension S {\n  func f() -> Int { return 1 }\n}");
        let two = items("struct S { }\nextension S {\n  func f() -> Int { return 2 }\n}");
        assert_eq!(signature_digest(&one), signature_digest(&two));
        let extension = |found: &[Item]| {
            found
                .iter()
                .find(|i| i.kind() == ItemKind::Extension)
                .unwrap()
                .hash()
        };
        assert_eq!(extension(&one), extension(&two));
    }
}
