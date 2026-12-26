use super::*;

pub(super) fn is_word(token: &Token, words: &[&str]) -> bool {
    matches!(token, Token::Ident(w) if words.contains(&w.as_str()))
}

pub(super) fn starts_declaration(tokens: &[Spanned], at: usize) -> bool {
    at == 0
        || tokens[at - 1].line() != tokens[at].line()
        || matches!(tokens[at - 1].token(), Token::Punct(p) if p == "{" || p == "}" || p == ";")
}

pub(super) fn skip_access_modifiers(tokens: &[Spanned], mut at: usize) -> usize {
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

pub(super) fn skip_attribute(tokens: &[Spanned], at: usize) -> Option<usize> {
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

pub(super) fn without_modifiers(tokens: &[Spanned]) -> Vec<Spanned> {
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
        if let Some(end) = type_member_modifiers(tokens, at) {
            kept.push(Spanned::new(
                Token::Ident("static".to_string()),
                tokens[at].line(),
            ));
            at = end;
            continue;
        }
        kept.push(tokens[at].clone());
        at += 1;
    }
    kept
}

fn type_member_modifiers(tokens: &[Spanned], at: usize) -> Option<usize> {
    let word = |i: usize, words: &[&str]| tokens.get(i).is_some_and(|t| is_word(t.token(), words));
    let overridden = (word(at, &["override"]) && word(at + 1, &["class", "static"]))
        || (word(at, &["class"]) && word(at + 1, &["override"]));
    let end = if overridden {
        at + 2
    } else if word(at, &["class"]) {
        at + 1
    } else {
        return None;
    };
    word(end, &["var", "let", "func", "subscript"]).then_some(end)
}

pub(super) fn is_punct(token: &Token, text: &str) -> bool {
    matches!(token, Token::Punct(p) if p == text)
}

pub(super) fn closing_brace(tokens: &[Spanned], open: usize) -> Result<usize, SplitError> {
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

pub(super) fn matching_close(tokens: &[Spanned], open: usize) -> Option<usize> {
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
