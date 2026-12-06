use super::*;

pub(super) fn stored_accessor_items(items: &[Item]) -> Result<Vec<Item>, SplitError> {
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

pub(super) fn computed_property(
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
