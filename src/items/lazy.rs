use super::*;

fn word(text: &str, line: u32) -> Spanned {
    Spanned::new(Token::Ident(text.to_string()), line)
}

fn punct(text: &str, line: u32) -> Spanned {
    Spanned::new(Token::Punct(text.to_string()), line)
}

fn fail(line: u32, message: &str) -> SplitError {
    SplitError {
        line,
        message: message.to_string(),
    }
}

pub(super) fn desugar_lazy_properties(tokens: &[Spanned]) -> Result<Vec<Spanned>, SplitError> {
    let mut out: Vec<Spanned> = Vec::with_capacity(tokens.len());
    let mut bodies: Vec<(bool, usize)> = Vec::new();
    let mut pending: Option<bool> = None;
    let mut depth = 0usize;
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].token();
        match token {
            Token::Ident(k) if matches!(k.as_str(), "struct" | "class" | "enum" | "extension") => {
                pending = Some(k == "struct" || k == "enum");
            }
            Token::Punct(p) if p == "{" => {
                depth += 1;
                if let Some(value_type) = pending.take() {
                    bodies.push((value_type, depth));
                }
            }
            Token::Punct(p) if p == "}" => {
                if bodies.last().is_some_and(|(_, d)| *d == depth) {
                    bodies.pop();
                }
                depth = depth.saturating_sub(1);
            }
            Token::Ident(k) if k == "lazy" => {
                let direct = bodies.last().is_some_and(|(_, d)| *d == depth);
                let declares =
                    matches!(
                        tokens.get(i + 1).map(Spanned::token),
                        Some(Token::Ident(w)) if w == "var"
                    ) && matches!(tokens.get(i + 2).map(Spanned::token), Some(Token::Ident(_)));
                if direct && declares {
                    let value_type = bodies.last().is_some_and(|(v, _)| *v);
                    let end = static_statement_end(tokens, i + 1);
                    out.extend(lazy_members(&tokens[i..end], value_type)?);
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        out.push(tokens[i].clone());
        i += 1;
    }
    Ok(out)
}

fn lazy_members(declaration: &[Spanned], value_type: bool) -> Result<Vec<Spanned>, SplitError> {
    let line = declaration[0].line();
    let Some(Token::Ident(name)) = declaration.get(2).map(Spanned::token) else {
        return Err(fail(line, "expected a name"));
    };
    let needs = "a lazy property needs a type and an initial value, as in 'lazy var x: Int = 0'";
    if !declaration.get(3).is_some_and(|t| is_punct(t.token(), ":")) {
        return Err(fail(line, needs));
    }
    let mut nesting = 0usize;
    let mut equals = None;
    for (offset, t) in declaration.iter().enumerate().skip(4) {
        match t.token() {
            Token::Punct(p) if p == "(" || p == "[" || p == "{" || p == "<" => nesting += 1,
            Token::Punct(p) if p == ")" || p == "]" || p == "}" || p == ">" => {
                nesting = nesting.saturating_sub(1);
            }
            Token::Punct(p) if p == "=" && nesting == 0 => {
                equals = Some(offset);
                break;
            }
            _ => {}
        }
    }
    let Some(equals) = equals else {
        return Err(fail(line, needs));
    };
    let ty = &declaration[4..equals];
    let init = &declaration[equals + 1..];
    if ty.is_empty() || init.is_empty() {
        return Err(fail(line, needs));
    }
    let backing = format!("lazy_storage_{name}");
    let held = || {
        let mut tokens = vec![punct("(", line)];
        tokens.extend(ty.iter().cloned());
        tokens.push(punct(")", line));
        tokens.push(punct("?", line));
        tokens
    };
    let mut out = vec![word("var", line), word(&backing, line), punct(":", line)];
    out.extend(held());
    out.push(punct("=", line));
    out.push(word("nil", line));
    out.push(punct(";", line));
    out.push(word("var", line));
    out.push(word(name, line));
    out.push(punct(":", line));
    out.extend(ty.iter().cloned());
    out.push(punct("{", line));
    if value_type {
        out.push(word("mutating", line));
    }
    out.extend([word("get", line), punct("{", line)]);
    out.extend([
        word("if", line),
        word("let", line),
        word("$lazy", line),
        punct("=", line),
        word(&backing, line),
        punct("{", line),
        word("return", line),
        word("$lazy", line),
        punct("}", line),
        punct(";", line),
        word("let", line),
        word("$made", line),
        punct(":", line),
    ]);
    out.extend(ty.iter().cloned());
    out.push(punct("=", line));
    out.extend(init.iter().cloned());
    out.extend([
        punct(";", line),
        word(&backing, line),
        punct("=", line),
        word("$made", line),
        punct(";", line),
        word("return", line),
        word("$made", line),
        punct("}", line),
        word("set", line),
        punct("{", line),
        word(&backing, line),
        punct("=", line),
        word("newValue", line),
        punct("}", line),
        punct("}", line),
        punct(";", line),
    ]);
    Ok(out)
}
