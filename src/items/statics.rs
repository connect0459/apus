use super::*;

pub(super) fn static_statement_end(tokens: &[Spanned], start: usize) -> usize {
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

pub(super) fn hoist_static_properties(
    tokens: &[Spanned],
) -> Result<(Vec<Spanned>, Vec<Spanned>), SplitError> {
    let mut kept: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut hoisted: Vec<Spanned> = Vec::new();
    let mut statics: Vec<(String, String)> = Vec::new();
    let mut parents: Vec<(String, String)> = Vec::new();
    let mut bodies: Vec<(String, usize)> = Vec::new();
    let mut pending: Option<String> = None;
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].token();
        match token {
            Token::Ident(k) if matches!(k.as_str(), "struct" | "class" | "enum" | "extension") => {
                if let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) {
                    if k == "class"
                        && let Some(parent) = superclass_name(&tokens[i..])
                    {
                        parents.push((name.clone(), parent));
                    }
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
    let declaring = |owner: &str, member: &str| -> Option<String> {
        let mut current = owner.to_string();
        for _ in 0..=parents.len() {
            if statics.iter().any(|(o, m)| *o == current && m == member) {
                return Some(current);
            }
            current = parents.iter().find(|(c, _)| *c == current)?.1.clone();
        }
        None
    };
    let rewritten = rewrite_static_uses(&kept, &declaring);
    Ok((rewritten, hoisted))
}

fn rewrite_static_uses(
    kept: &[Spanned],
    declaring: &dyn Fn(&str, &str) -> Option<String>,
) -> Vec<Spanned> {
    let mut rewritten: Vec<Spanned> = Vec::with_capacity(kept.len());
    let mut k = 0;
    while k < kept.len() {
        if let Token::Interp(pieces) = kept[k].token() {
            let pieces = pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Code(code) => Piece::Code(rewrite_static_uses(code, declaring)),
                    other => other.clone(),
                })
                .collect();
            rewritten.push(Spanned::new(Token::Interp(pieces), kept[k].line()));
            k += 1;
            continue;
        }
        if let Token::Ident(owner) = kept[k].token()
            && !rewritten.last().is_some_and(|t| is_punct(t.token(), "."))
        {
            let mut dot = k + 1;
            if kept.get(dot).is_some_and(|t| is_punct(t.token(), "<")) {
                let mut depth = 0usize;
                while let Some(token) = kept.get(dot) {
                    match token.token() {
                        Token::Punct(p) if p == "<" => depth += 1,
                        Token::Punct(p) if p == ">" => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    dot += 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            if kept.get(dot).is_some_and(|t| is_punct(t.token(), "."))
                && let Some(Token::Ident(member)) = kept.get(dot + 1).map(Spanned::token)
                && let Some(declared) = declaring(owner, member)
            {
                rewritten.push(Spanned::new(
                    Token::Ident(format!("{declared}${member}")),
                    kept[k].line(),
                ));
                k = dot + 2;
                continue;
            }
        }
        rewritten.push(kept[k].clone());
        k += 1;
    }
    rewritten
}

pub(super) fn hoist_global_properties(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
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
                if let Some(property) = computed_property(tokens, i, false, false)? {
                    if !property.kept.is_empty() {
                        let line = property.kept[0].line();
                        let declared = property.kept.iter().any(|t| is_punct(t.token(), "="));
                        let optional = property
                            .kept
                            .last()
                            .is_some_and(|t| is_punct(t.token(), "?"));
                        kept.extend(property.kept.iter().cloned());
                        if optional && !declared {
                            kept.push(Spanned::new(Token::Punct("=".to_string()), line));
                            kept.push(Spanned::new(Token::Ident("nil".to_string()), line));
                        }
                        kept.push(Spanned::new(Token::Punct(";".to_string()), line));
                    }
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

pub(super) fn global_accessor_name(name: &str) -> Option<String> {
    ["get", "set", "modify", "willSet", "didSet"]
        .iter()
        .find_map(|kind| {
            name.strip_prefix(&format!("${kind}_"))
                .map(|rest| format!("$g{kind}_{rest}"))
        })
}
