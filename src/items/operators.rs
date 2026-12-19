use super::*;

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

pub(super) fn token_text(token: &Token) -> String {
    match token {
        Token::Ident(s) | Token::Punct(s) => s.clone(),
        Token::Operator(op) => op.text().to_string(),
        Token::Int(n) => n.to_string(),
        Token::Double(x) => x.to_string(),
        Token::Str(s) => s.clone(),
        Token::Interp(_) => String::new(),
    }
}

pub(super) fn parameter_types(
    tokens: &[Spanned],
    open: usize,
) -> Result<(Vec<String>, usize), SplitError> {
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

pub(super) fn unlabeled_parameters(list: &[Spanned]) -> Vec<Spanned> {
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

pub(super) fn rename_operator_functions(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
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

pub(super) fn hoist_static_operators(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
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
