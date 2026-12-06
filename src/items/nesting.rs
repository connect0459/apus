use super::*;

pub(super) fn generic_parameters(tokens: &[Spanned], at: usize) -> Vec<Spanned> {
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

pub(super) fn with_owner_parameters(block: &mut Vec<Spanned>, owner: &[Spanned]) {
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

pub(super) fn fixed_parameters(header: &[Spanned]) -> Vec<(String, Vec<Spanned>)> {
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

pub(super) fn substitute_parameters(block: &mut Vec<Spanned>, fixed: &[(String, Vec<Spanned>)]) {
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

pub(super) fn join_extension_names(tokens: &[Spanned]) -> Vec<Spanned> {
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

pub(super) fn hoist_nested_types(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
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
