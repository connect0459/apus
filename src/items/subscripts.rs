use super::*;

pub(super) fn subscript_parameters(parameters: &[Spanned]) -> Vec<Spanned> {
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

pub(super) fn subscript_function(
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

pub(super) fn subscript_members(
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

pub(super) fn accessor_function(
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
