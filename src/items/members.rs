use super::*;

pub(super) fn is_declaration_start(token: &Token) -> bool {
    matches!(token, Token::Ident(k) if matches!(k.as_str(), "func" | "struct" | "class" | "enum" | "protocol" | "extension" | "typealias"))
}

pub(super) fn take_statements(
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

pub(super) fn top_level_item(statements: Vec<Spanned>) -> Item {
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
        in_extension: false,
    }
}

pub(super) fn is_member_start(token: &Token) -> bool {
    matches!(token, Token::Ident(k) if k == "func" || k == "init" || k == "deinit" || k == "mutating" || k == "nonmutating" || k == "override")
}

pub(super) fn extract_members(slice: &mut Vec<Spanned>) -> Result<Vec<Vec<Spanned>>, SplitError> {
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

pub(super) fn modifier_count(member: &[Spanned]) -> usize {
    member
        .iter()
        .take_while(|t| matches!(t.token(), Token::Ident(k) if k == "mutating" || k == "nonmutating" || k == "override"))
        .count()
}

pub(super) fn has_type_parameters(member: &[Spanned]) -> bool {
    let at = modifier_count(member);
    if matches!(member.get(at).map(Spanned::token), Some(Token::Ident(k)) if k == "deinit") {
        return false;
    }
    let is_init =
        matches!(member.get(at).map(Spanned::token), Some(Token::Ident(k)) if k == "init");
    let angle_at = if is_init { at + 1 } else { at + 2 };
    matches!(member.get(angle_at).map(Spanned::token), Some(Token::Punct(p)) if p == "<")
}

pub(super) fn member_name(tokens: &[Spanned]) -> Result<String, SplitError> {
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

pub(super) fn extension_condition(header: &[Spanned]) -> Vec<Spanned> {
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

pub(super) fn with_condition(mut member: Vec<Spanned>, condition: &[Spanned]) -> Vec<Spanned> {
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

pub(super) fn member_item(
    owner: &str,
    tokens: Vec<Spanned>,
    generic: bool,
) -> Result<Item, SplitError> {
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
        in_extension: false,
    })
}
