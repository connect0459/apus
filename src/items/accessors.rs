use super::*;

pub(super) fn split_at_yield(body: &[Spanned]) -> Option<YieldSplit> {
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

pub(super) fn read_getter(body: &[Spanned]) -> Vec<Spanned> {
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

pub(super) fn modify_body(body: &[Spanned], line: u32) -> Result<Vec<Spanned>, SplitError> {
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

pub(super) fn marked(mut tokens: Vec<Spanned>, modifier: Option<&str>) -> Vec<Spanned> {
    if let Some(word) = modifier {
        let line = tokens.first().map_or(1, Spanned::line);
        tokens.insert(0, Spanned::new(Token::Ident(word.to_string()), line));
    }
    tokens
}

pub(super) fn literal_type(value: &Spanned) -> Option<Vec<Spanned>> {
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

pub(super) fn accessor_blocks(content: &[Spanned]) -> Result<Vec<AccessorBlock>, SplitError> {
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

pub(super) fn observing_setter(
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

pub(super) fn stored_type(tokens: &[Spanned], name: &str) -> Option<Vec<Spanned>> {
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

pub(super) fn superclass_name(tokens: &[Spanned]) -> Option<String> {
    let mut at = 2;
    if tokens.get(at).is_some_and(|t| is_punct(t.token(), "<")) {
        let mut depth = 0usize;
        while let Some(token) = tokens.get(at) {
            match token.token() {
                Token::Punct(p) if p == "<" => depth += 1,
                Token::Punct(p) if p == ">" => depth = depth.saturating_sub(1),
                _ => {}
            }
            at += 1;
            if depth == 0 {
                break;
            }
        }
    }
    match (
        tokens.get(at).map(Spanned::token),
        tokens.get(at + 1).map(Spanned::token),
    ) {
        (Some(Token::Punct(p)), Some(Token::Ident(parent))) if p == ":" => Some(parent.clone()),
        _ => None,
    }
}
