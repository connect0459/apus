#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Ident(String),
    Int(i64),
    Double(f64),
    Str(String),
    Interp(Vec<Piece>),
    Punct(String),
    Operator(OperatorToken),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    Left,
    Right,
    None,
}

pub const INFIX: u8 = 1;
pub const PREFIX: u8 = 2;
pub const POSTFIX: u8 = 4;
pub const DEFAULT_RANK: i32 = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct OperatorToken {
    text: String,
    rank: i32,
    assoc: Assoc,
    fixity: u8,
}

impl OperatorToken {
    pub fn new(text: &str, rank: i32, assoc: Assoc, fixity: u8) -> Self {
        Self {
            text: text.to_string(),
            rank,
            assoc,
            fixity,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn rank(&self) -> i32 {
        self.rank
    }

    pub fn assoc(&self) -> Assoc {
        self.assoc
    }

    pub fn is_infix(&self) -> bool {
        self.fixity & INFIX != 0
    }

    pub fn is_prefix(&self) -> bool {
        self.fixity & PREFIX != 0
    }

    pub fn is_postfix(&self) -> bool {
        self.fixity & POSTFIX != 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    Code(Vec<Spanned>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spanned {
    token: Token,
    line: u32,
}

impl Spanned {
    pub fn new(token: Token, line: u32) -> Self {
        Self { token, line }
    }

    pub fn token(&self) -> &Token {
        &self.token
    }

    pub fn line(&self) -> u32 {
        self.line
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    line: u32,
    message: String,
}

impl LexError {
    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

pub const TERNARY: &str = "? ";

const THREE_CHAR_PUNCTS: [&str; 5] = ["..<", "...", "===", "!==", "<<="];
const TWO_CHAR_PUNCTS: [&str; 17] = [
    "->", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "??", "&=", "|=", "^=",
    "<<",
];
const SPACED_SHIFT_PUNCTS: [&str; 2] = [">>=", ">>"];

fn unicode_escape(chars: &[char], at: usize, line: u32) -> Result<(char, usize), LexError> {
    let bad = |message: &str| LexError {
        line,
        message: message.to_string(),
    };
    if chars.get(at) != Some(&'{') {
        return Err(bad("a unicode escape is written \\u{...}"));
    }
    let close = chars[at..]
        .iter()
        .position(|c| *c == '}')
        .map(|offset| at + offset)
        .ok_or_else(|| bad("unterminated unicode escape"))?;
    let digits: String = chars[at + 1..close].iter().collect();
    u32::from_str_radix(&digits, 16)
        .ok()
        .filter(|_| !digits.is_empty() && digits.len() <= 8)
        .and_then(char::from_u32)
        .map(|scalar| (scalar, close + 1))
        .ok_or_else(|| bad("invalid unicode escape"))
}

fn skip_code(chars: &[char], mut at: usize) -> Option<usize> {
    let mut depth = 1usize;
    while let Some(&c) = chars.get(at) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            '"' => {
                at = skip_string(chars, at + 1)?;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    None
}

fn float_end(chars: &[char], at: usize) -> Option<usize> {
    let digits = |from: usize| {
        let mut end = from;
        while chars
            .get(end)
            .is_some_and(|c| c.is_ascii_digit() || *c == '_')
        {
            end += 1;
        }
        end
    };
    let mut end = at;
    let mut fractional = false;
    if chars.get(end) == Some(&'.') && chars.get(end + 1).is_some_and(char::is_ascii_digit) {
        end = digits(end + 1);
        fractional = true;
    }
    if matches!(chars.get(end), Some('e' | 'E')) {
        let sign = usize::from(matches!(chars.get(end + 1), Some('+' | '-')));
        if chars.get(end + 1 + sign).is_some_and(char::is_ascii_digit) {
            return Some(digits(end + 1 + sign));
        }
    }
    fractional.then_some(end)
}

fn skip_string(chars: &[char], mut at: usize) -> Option<usize> {
    while let Some(&c) = chars.get(at) {
        match c {
            '"' => return Some(at + 1),
            '\\' if chars.get(at + 1) == Some(&'(') => {
                at = skip_code(chars, at + 2)? + 1;
            }
            '\\' => at += 2,
            _ => at += 1,
        }
    }
    None
}

const OPERATOR_CHARS: &str = "/=-+!*%<>&|^~?.";

const STANDARD_GROUPS: [(&str, i32, Assoc); 12] = [
    ("AssignmentPrecedence", 0, Assoc::Right),
    ("TernaryPrecedence", 100, Assoc::Right),
    ("DefaultPrecedence", DEFAULT_RANK, Assoc::Left),
    ("LogicalDisjunctionPrecedence", 1000, Assoc::Left),
    ("LogicalConjunctionPrecedence", 2000, Assoc::Left),
    ("ComparisonPrecedence", 3000, Assoc::None),
    ("NilCoalescingPrecedence", 4000, Assoc::Right),
    ("CastingPrecedence", 5000, Assoc::None),
    ("RangeFormationPrecedence", 6000, Assoc::None),
    ("AdditionPrecedence", 7000, Assoc::Left),
    ("MultiplicationPrecedence", 8000, Assoc::Left),
    ("BitwiseShiftPrecedence", 9000, Assoc::None),
];

struct Group {
    name: String,
    assoc: Assoc,
    higher: Vec<String>,
    lower: Vec<String>,
    line: u32,
}

fn error_at(line: usize, message: String) -> LexError {
    LexError {
        line: u32::try_from(line).unwrap_or(u32::MAX),
        message,
    }
}

fn precedence_groups(src: &str) -> Result<Vec<Group>, LexError> {
    let lines: Vec<&str> = src.lines().collect();
    let mut groups = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let trimmed = lines[at].trim_start();
        let Some(rest) = trimmed.strip_prefix("precedencegroup") else {
            at += 1;
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            at += 1;
            continue;
        }
        let start = at;
        let mut body = String::new();
        loop {
            body.push_str(lines[at]);
            body.push('\n');
            if lines[at].contains('}') || at + 1 >= lines.len() {
                break;
            }
            at += 1;
        }
        at += 1;
        let name = rest
            .split(|c: char| c.is_whitespace() || c == '{')
            .find(|w| !w.is_empty())
            .unwrap_or_default()
            .to_string();
        let open = body.find('{').ok_or_else(|| {
            error_at(
                start + 1,
                format!("the precedence group '{name}' needs a body"),
            )
        })?;
        let close = body.rfind('}').ok_or_else(|| {
            error_at(
                start + 1,
                format!("the precedence group '{name}' needs a closing '}}'"),
            )
        })?;
        let mut group = Group {
            name,
            assoc: Assoc::None,
            higher: Vec::new(),
            lower: Vec::new(),
            line: u32::try_from(start + 1).unwrap_or(u32::MAX),
        };
        for entry in body[open + 1..close].split(['\n', ';']) {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let Some((key, value)) = entry.split_once(':') else {
                return Err(error_at(
                    start + 1,
                    format!(
                        "cannot read '{entry}' in the precedence group '{}'",
                        group.name
                    ),
                ));
            };
            let names = || -> Vec<String> {
                value
                    .split(',')
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect()
            };
            match key.trim() {
                "associativity" => {
                    group.assoc = match value.trim() {
                        "left" => Assoc::Left,
                        "right" => Assoc::Right,
                        "none" => Assoc::None,
                        other => {
                            return Err(error_at(
                                start + 1,
                                format!(
                                    "'{other}' is not an associativity: write left, right or none"
                                ),
                            ));
                        }
                    };
                }
                "higherThan" => group.higher.extend(names()),
                "lowerThan" => group.lower.extend(names()),
                "assignment" => {}
                other => {
                    return Err(error_at(
                        start + 1,
                        format!("'{other}' is not a property of a precedence group"),
                    ));
                }
            }
        }
        groups.push(group);
    }
    Ok(groups)
}

fn group_rank(
    name: &str,
    groups: &[Group],
    visiting: &mut Vec<String>,
    line: u32,
) -> Result<(i32, Assoc), LexError> {
    if let Some((_, rank, assoc)) = STANDARD_GROUPS.iter().find(|(n, _, _)| *n == name) {
        return Ok((*rank, *assoc));
    }
    let Some(group) = groups.iter().find(|g| g.name == name) else {
        return Err(LexError {
            line,
            message: format!("unknown precedence group '{name}'"),
        });
    };
    if visiting.iter().any(|seen| seen == name) {
        return Err(LexError {
            line: group.line,
            message: format!("the precedence group '{name}' is defined in terms of itself"),
        });
    }
    visiting.push(name.to_string());
    let mut higher: Option<i32> = None;
    for other in &group.higher {
        let rank = group_rank(other, groups, visiting, group.line)?.0;
        higher = Some(higher.map_or(rank, |h| h.max(rank)));
    }
    let mut lower: Option<i32> = None;
    for other in &group.lower {
        let rank = group_rank(other, groups, visiting, group.line)?.0;
        lower = Some(lower.map_or(rank, |l| l.min(rank)));
    }
    visiting.pop();
    let rank = match (higher, lower) {
        (Some(h), Some(l)) if h + 1 < l => (h + l) / 2,
        (Some(_), Some(_)) => {
            return Err(LexError {
                line: group.line,
                message: format!("the precedence group '{name}' has no room between its neighbors"),
            });
        }
        (Some(h), None) => h + 1,
        (None, Some(l)) => l - 1,
        (None, None) => DEFAULT_RANK,
    };
    Ok((rank, group.assoc))
}

fn declared_operators(src: &str) -> Result<Vec<OperatorToken>, LexError> {
    let groups = precedence_groups(src)?;
    let mut found: Vec<OperatorToken> = Vec::new();
    for (index, text) in src.lines().enumerate() {
        let words: Vec<&str> = text.split_whitespace().collect();
        let [kind, "operator", rest @ ..] = words.as_slice() else {
            continue;
        };
        let fixity = match *kind {
            "infix" => INFIX,
            "prefix" => PREFIX,
            "postfix" => POSTFIX,
            _ => continue,
        };
        let line = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let joined = rest.join(" ");
        let (op, group) = match joined.split_once(':') {
            Some((op, group)) => (op.trim(), group.split_whitespace().next()),
            None => (joined.trim(), None),
        };
        if op.is_empty() || !op.chars().all(|c| OPERATOR_CHARS.contains(c)) {
            return Err(error_at(
                index + 1,
                format!("'{op}' is not a valid operator"),
            ));
        }
        let (rank, assoc) = match (fixity, group) {
            (INFIX, Some(name)) => group_rank(name, &groups, &mut Vec::new(), line)?,
            _ => (DEFAULT_RANK, Assoc::Left),
        };
        match found.iter_mut().find(|known| known.text == op) {
            Some(known) => {
                known.fixity |= fixity;
                if fixity == INFIX {
                    known.rank = rank;
                    known.assoc = assoc;
                }
            }
            None => found.push(OperatorToken::new(op, rank, assoc, fixity)),
        }
    }
    found.sort_by_key(|op| std::cmp::Reverse(op.text.chars().count()));
    Ok(found)
}

pub fn lex(src: &str) -> Result<Vec<Spanned>, LexError> {
    lex_from(src, 1, &declared_operators(src)?)
}

fn lex_from(
    src: &str,
    first_line: u32,
    custom: &[OperatorToken],
) -> Result<Vec<Spanned>, LexError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = first_line;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            let start_line = line;
            let mut depth = 0;
            loop {
                if i >= chars.len() {
                    return Err(LexError {
                        line: start_line,
                        message: "unterminated block comment".to_string(),
                    });
                }
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
        } else if c == '"' {
            let start_line = line;
            i += 1;
            let mut text = String::new();
            let mut pieces: Vec<Piece> = Vec::new();
            loop {
                match chars.get(i) {
                    None | Some('\n') => {
                        return Err(LexError {
                            line: start_line,
                            message: "unterminated string literal".to_string(),
                        });
                    }
                    Some('"') => {
                        i += 1;
                        break;
                    }
                    Some('\\') if chars.get(i + 1) == Some(&'(') => {
                        let Some(close) = skip_code(&chars, i + 2) else {
                            return Err(LexError {
                                line: start_line,
                                message: "unterminated string interpolation".to_string(),
                            });
                        };
                        let inner: String = chars[i + 2..close].iter().collect();
                        let code = lex_from(&inner, line, custom)?;
                        line += u32::try_from(inner.matches('\n').count()).unwrap_or(0);
                        if !text.is_empty() {
                            pieces.push(Piece::Text(std::mem::take(&mut text)));
                        }
                        pieces.push(Piece::Code(code));
                        i = close + 1;
                    }
                    Some('\\') => {
                        if chars.get(i + 1) == Some(&'u') {
                            let (scalar, next) = unicode_escape(&chars, i + 2, line)?;
                            text.push(scalar);
                            i = next;
                            continue;
                        }
                        let escaped = match chars.get(i + 1) {
                            Some('n') => '\n',
                            Some('t') => '\t',
                            Some('r') => '\r',
                            Some('\\') => '\\',
                            Some('"') => '"',
                            Some('\'') => '\'',
                            Some('0') => '\0',
                            _ => {
                                return Err(LexError {
                                    line,
                                    message: "invalid escape sequence".to_string(),
                                });
                            }
                        };
                        text.push(escaped);
                        i += 2;
                    }
                    Some(&ch) => {
                        text.push(ch);
                        i += 1;
                    }
                }
            }
            let token = if pieces.is_empty() {
                Token::Str(text)
            } else {
                if !text.is_empty() {
                    pieces.push(Piece::Text(text));
                }
                Token::Interp(pieces)
            };
            out.push(Spanned {
                token,
                line: start_line,
            });
        } else if c.is_ascii_digit() {
            let radix = match (c, chars.get(i + 1)) {
                ('0', Some('x')) => 16,
                ('0', Some('b')) => 2,
                ('0', Some('o')) => 8,
                _ => 10,
            };
            if radix != 10 {
                i += 2;
            }
            let number_start = i;
            let mut value: i64 = 0;
            let mut digits = 0;
            while i < chars.len() && (chars[i].is_digit(radix) || chars[i] == '_') {
                if let Some(d) = chars[i].to_digit(radix) {
                    digits += 1;
                    value = value
                        .checked_mul(i64::from(radix))
                        .and_then(|v| v.checked_add(i64::from(d)))
                        .ok_or(LexError {
                            line,
                            message: "integer literal overflows".to_string(),
                        })?;
                }
                i += 1;
            }
            if digits == 0 {
                return Err(LexError {
                    line,
                    message: "a number prefix needs digits".to_string(),
                });
            }
            if radix == 10
                && let Some(end) = float_end(&chars, i)
                && !matches!(out.last(), Some(Spanned { token: Token::Punct(p), .. }) if p == "." || p == "$")
            {
                let text: String = chars[number_start..end]
                    .iter()
                    .filter(|ch| **ch != '_')
                    .collect();
                let number = text.parse::<f64>().map_err(|_| LexError {
                    line,
                    message: "a malformed floating-point literal".to_string(),
                })?;
                i = end;
                out.push(Spanned {
                    token: Token::Double(number),
                    line,
                });
                continue;
            }
            out.push(Spanned {
                token: Token::Int(value),
                line,
            });
        } else if c == '`'
            && let Some(len) = chars[i + 1..].iter().position(|ch| *ch == '`')
            && len > 0
            && chars[i + 1..i + 1 + len]
                .iter()
                .all(|ch| ch.is_alphanumeric() || *ch == '_')
        {
            let text: String = chars[i + 1..i + 1 + len].iter().collect();
            i += len + 2;
            out.push(Spanned {
                token: Token::Ident(text),
                line,
            });
        } else if c.is_alphabetic() || c == '_' || c == '@' || c == '#' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let mut text: String = chars[start..i].iter().collect();
            if text == "ContiguousArray" {
                text = "Array".to_string();
            }
            out.push(Spanned {
                token: Token::Ident(text),
                line,
            });
        } else if let Some(op) = custom.iter().find(|op| {
            op.text
                .chars()
                .enumerate()
                .all(|(offset, c)| chars.get(i + offset) == Some(&c))
        }) {
            i += op.text.chars().count();
            out.push(Spanned {
                token: Token::Operator(op.clone()),
                line,
            });
        } else {
            let rest: String = chars[i..chars.len().min(i + 3)].iter().collect();
            let spaced_shift = SPACED_SHIFT_PUNCTS.iter().find(|p| {
                rest.starts_with(**p)
                    && i > 0
                    && chars[i - 1].is_whitespace()
                    && chars
                        .get(i + p.len())
                        .is_some_and(|after| after.is_whitespace())
            });
            let matched = spaced_shift.or_else(|| {
                THREE_CHAR_PUNCTS
                    .iter()
                    .chain(TWO_CHAR_PUNCTS.iter())
                    .find(|p| rest.starts_with(**p))
            });
            let mut text = match matched {
                Some(p) => p.to_string(),
                None => c.to_string(),
            };
            i += text.chars().count();
            let spaced = |at: usize| chars.get(at).is_some_and(|c| c.is_whitespace());
            if text == "?" && i >= 2 && spaced(i - 2) && spaced(i) {
                text = TERNARY.to_string();
            }
            if text == "??" && !(i >= 3 && spaced(i - 3)) {
                for _ in 0..2 {
                    out.push(Spanned {
                        token: Token::Punct("?".to_string()),
                        line,
                    });
                }
                continue;
            }
            out.push(Spanned {
                token: Token::Punct(text),
                line,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(src: &str) -> Vec<Token> {
        lex(src)
            .unwrap()
            .into_iter()
            .map(|s| s.token().clone())
            .collect()
    }

    fn ident(s: &str) -> Token {
        Token::Ident(s.to_string())
    }

    fn infix_token(text: &str) -> Token {
        Token::Operator(OperatorToken::new(text, DEFAULT_RANK, Assoc::Left, INFIX))
    }

    fn operator(src: &str, text: &str) -> OperatorToken {
        lex(src)
            .unwrap()
            .into_iter()
            .find_map(|s| match s.token() {
                Token::Operator(op) if op.text() == text => Some(op.clone()),
                _ => None,
            })
            .unwrap()
    }

    fn punct(s: &str) -> Token {
        Token::Punct(s.to_string())
    }

    #[test]
    fn a_decimal_point_followed_by_digits_makes_a_floating_point_literal() {
        assert_eq!(tokens("2.5"), vec![Token::Double(2.5)]);
        assert_eq!(tokens("1_0.5e2"), vec![Token::Double(1050.0)]);
        assert_eq!(tokens("1e3"), vec![Token::Double(1000.0)]);
        assert_eq!(tokens("2.5e-1"), vec![Token::Double(0.25)]);
    }

    #[test]
    fn a_range_or_a_member_after_an_integer_is_not_a_floating_point_literal() {
        assert_eq!(
            tokens("1...3"),
            vec![Token::Int(1), punct("..."), Token::Int(3)]
        );
        assert_eq!(
            tokens("1.foo"),
            vec![Token::Int(1), punct("."), ident("foo")]
        );
    }

    #[test]
    fn a_member_of_a_closure_parameter_keeps_its_integers() {
        assert_eq!(
            tokens("$0.1"),
            vec![punct("$"), Token::Int(0), punct("."), Token::Int(1)]
        );
    }

    #[test]
    fn a_tuple_index_chain_keeps_its_integers() {
        assert_eq!(
            tokens("t.0.1"),
            vec![
                ident("t"),
                punct("."),
                Token::Int(0),
                punct("."),
                Token::Int(1)
            ]
        );
    }

    #[test]
    fn contiguous_array_is_another_name_of_array() {
        assert_eq!(tokens("ContiguousArray<Int>"), tokens("Array<Int>"));
    }

    #[test]
    fn a_declared_operator_is_one_token() {
        assert_eq!(
            tokens("infix operator <+>\nlet z = a <+> b"),
            vec![
                ident("infix"),
                ident("operator"),
                infix_token("<+>"),
                ident("let"),
                ident("z"),
                punct("="),
                ident("a"),
                infix_token("<+>"),
                ident("b"),
            ]
        );
    }

    #[test]
    fn the_longest_declared_operator_wins_over_a_shorter_one() {
        assert_eq!(
            tokens("infix operator <+\ninfix operator <+>\na <+> b <+ c"),
            vec![
                ident("infix"),
                ident("operator"),
                infix_token("<+"),
                ident("infix"),
                ident("operator"),
                infix_token("<+>"),
                ident("a"),
                infix_token("<+>"),
                ident("b"),
                infix_token("<+"),
                ident("c"),
            ]
        );
    }

    #[test]
    fn an_operator_declared_without_a_group_has_the_default_precedence() {
        let op = operator("infix operator <+>\na <+> b", "<+>");
        assert_eq!(op.rank(), DEFAULT_RANK);
        assert!(op.is_infix() && !op.is_prefix() && !op.is_postfix());
    }

    #[test]
    fn an_operator_takes_the_rank_and_associativity_of_a_standard_group() {
        let op = operator("infix operator <+>: AdditionPrecedence\na <+> b", "<+>");
        assert_eq!(op.rank(), 7000);
        assert_eq!(op.assoc(), Assoc::Left);
    }

    #[test]
    fn a_precedence_group_may_sit_between_two_standard_groups() {
        let src = "precedencegroup Between {\n  associativity: right\n  higherThan: AdditionPrecedence\n  lowerThan: MultiplicationPrecedence\n}\ninfix operator ^^: Between\na ^^ b";
        let op = operator(src, "^^");
        assert!(op.rank() > 7000 && op.rank() < 8000);
        assert_eq!(op.assoc(), Assoc::Right);
    }

    #[test]
    fn a_precedence_group_may_be_defined_in_terms_of_another() {
        let src = "precedencegroup A { higherThan: AdditionPrecedence }\nprecedencegroup B { higherThan: A }\ninfix operator <+>: A\ninfix operator <->: B\na <+> b <-> c";
        let low = operator(src, "<+>");
        let high = operator(src, "<->");
        assert!(low.rank() > 7000);
        assert!(high.rank() > low.rank());
    }

    #[test]
    fn a_precedence_group_in_a_cycle_or_with_an_unknown_name_is_an_error() {
        assert!(
            lex("precedencegroup A { higherThan: B }\nprecedencegroup B { higherThan: A }\ninfix operator <+>: A")
                .is_err()
        );
        assert!(lex("infix operator <+>: Nowhere").is_err());
        assert!(lex("precedencegroup A { associativity: sideways }").is_err());
    }

    #[test]
    fn an_operator_may_be_declared_with_several_fixities() {
        let src = "prefix operator ++\npostfix operator ++\nlet a = ++b";
        let op = operator(src, "++");
        assert!(op.is_prefix() && op.is_postfix() && !op.is_infix());
    }

    #[test]
    fn the_longest_declared_operator_wins_over_a_shorter_one_with_other_fixity() {
        let src = "postfix operator +\nprefix operator +++\nx +++ y";
        assert_eq!(operator(src, "+++").text(), "+++");
    }

    #[test]
    fn symbols_that_are_not_declared_stay_separate_tokens() {
        assert_eq!(
            tokens("a <+> b"),
            vec![ident("a"), punct("<"), punct("+"), punct(">"), ident("b")]
        );
    }

    #[test]
    fn an_operator_declaration_with_a_character_that_is_not_a_symbol_is_an_error() {
        assert!(lex("infix operator a+b").is_err());
    }

    #[test]
    fn a_string_without_an_interpolation_is_one_string_token() {
        assert_eq!(tokens("\"a\\nb\""), vec![Token::Str("a\nb".to_string())]);
    }

    #[test]
    fn a_string_with_an_interpolation_is_split_into_text_and_code() {
        let found = tokens("\"a\\(x + 1)b\"");
        let [Token::Interp(pieces)] = found.as_slice() else {
            panic!("expected an interpolated string");
        };
        assert_eq!(pieces.len(), 3);
        assert_eq!(pieces[0], Piece::Text("a".to_string()));
        assert_eq!(pieces[2], Piece::Text("b".to_string()));
        let Piece::Code(code) = &pieces[1] else {
            panic!("expected code");
        };
        let inner: Vec<Token> = code.iter().map(|t| t.token().clone()).collect();
        assert_eq!(inner, vec![ident("x"), punct("+"), Token::Int(1)]);
    }

    #[test]
    fn an_interpolation_may_contain_strings_that_contain_interpolations() {
        let found = tokens("\"a\\(\"b\\(c)\")d\"");
        assert!(matches!(found.as_slice(), [Token::Interp(pieces)] if pieces.len() == 3));
    }

    #[test]
    fn an_unterminated_interpolation_is_an_error() {
        let error = lex("\"a\\(1").unwrap_err();
        assert!(error.message().contains("interpolation"));
    }

    #[test]
    fn identifiers_and_integers_are_separated_by_whitespace() {
        assert_eq!(
            tokens("let x1 = 42"),
            vec![ident("let"), ident("x1"), punct("="), Token::Int(42)]
        );
    }

    #[test]
    fn line_comments_and_block_comments_produce_no_tokens() {
        assert_eq!(
            tokens("a // c\n/* b /* nested */ */ c"),
            vec![ident("a"), ident("c")]
        );
    }

    #[test]
    fn identity_operators_are_single_tokens() {
        assert_eq!(
            tokens("a === b !== c"),
            vec![
                ident("a"),
                punct("==="),
                ident("b"),
                punct("!=="),
                ident("c")
            ]
        );
    }

    #[test]
    fn multi_character_operators_are_single_tokens() {
        assert_eq!(
            tokens("-> ..< ... == != <= >= && || += -= *= /= %="),
            vec![
                punct("->"),
                punct("..<"),
                punct("..."),
                punct("=="),
                punct("!="),
                punct("<="),
                punct(">="),
                punct("&&"),
                punct("||"),
                punct("+="),
                punct("-="),
                punct("*="),
                punct("/="),
                punct("%="),
            ]
        );
    }

    #[test]
    fn string_literals_keep_their_contents_and_escapes() {
        assert_eq!(tokens(r#""a\nb""#), vec![Token::Str("a\nb".to_string())]);
    }

    #[test]
    fn underscores_in_integer_literals_are_ignored() {
        assert_eq!(tokens("1_000"), vec![Token::Int(1000)]);
    }

    #[test]
    fn a_glued_double_question_mark_is_two_optional_suffixes() {
        assert_eq!(
            tokens("a as? B?? c"),
            vec![
                ident("a"),
                ident("as"),
                punct("?"),
                ident("B"),
                punct("?"),
                punct("?"),
                ident("c")
            ]
        );
    }

    #[test]
    fn tokens_remember_their_line() {
        let lines: Vec<u32> = lex("a\n\nb").unwrap().iter().map(|s| s.line()).collect();
        assert_eq!(lines, vec![1, 3]);
    }

    #[test]
    fn unterminated_string_is_an_error_with_its_line() {
        let err = lex("a\n\"abc").unwrap_err();
        assert_eq!(err.line(), 2);
    }

    #[test]
    fn unterminated_block_comment_is_an_error() {
        assert!(lex("/* abc").is_err());
    }

    #[test]
    fn bitwise_operators_and_their_assignment_forms_are_single_tokens() {
        assert_eq!(
            tokens("a & b | c ^ ~d"),
            vec![
                ident("a"),
                punct("&"),
                ident("b"),
                punct("|"),
                ident("c"),
                punct("^"),
                punct("~"),
                ident("d")
            ]
        );
        for text in ["&=", "|=", "^=", "<<=", "<<"] {
            assert_eq!(
                tokens(&format!("a {text} b")),
                vec![ident("a"), punct(text), ident("b")],
                "{text}"
            );
        }
    }

    #[test]
    fn a_right_shift_needs_a_space_on_both_sides_so_that_generics_still_close() {
        assert_eq!(tokens("a >> b"), vec![ident("a"), punct(">>"), ident("b")]);
        assert_eq!(
            tokens("a >>= b"),
            vec![ident("a"), punct(">>="), ident("b")]
        );
        assert_eq!(
            tokens("A<B<C>> x"),
            vec![
                ident("A"),
                punct("<"),
                ident("B"),
                punct("<"),
                ident("C"),
                punct(">"),
                punct(">"),
                ident("x")
            ]
        );
    }

    #[test]
    fn a_question_mark_with_spaces_on_both_sides_is_the_ternary_mark() {
        assert_eq!(
            tokens("a ? b : c"),
            vec![
                ident("a"),
                punct(TERNARY),
                ident("b"),
                punct(":"),
                ident("c")
            ]
        );
        assert_eq!(
            tokens("a?.b"),
            vec![ident("a"), punct("?"), punct("."), ident("b")]
        );
        assert_eq!(tokens("Int? x"), vec![ident("Int"), punct("?"), ident("x")]);
        assert_eq!(tokens("a ?? b"), vec![ident("a"), punct("??"), ident("b")]);
    }

    #[test]
    fn a_unicode_escape_names_a_scalar_by_its_hexadecimal_value() {
        assert_eq!(
            tokens("\"a\\u{41}\\u{1F600}\""),
            vec![Token::Str("aA\u{1F600}".to_string())]
        );
    }

    #[test]
    fn the_carriage_return_and_single_quote_escapes_are_read() {
        assert_eq!(tokens("\"\\r\\'\""), vec![Token::Str("\r'".to_string())]);
    }

    #[test]
    fn a_malformed_unicode_escape_is_an_error() {
        for bad in ["\"\\u41\"", "\"\\u{}\"", "\"\\u{110000}\"", "\"\\u{zz}\""] {
            assert!(lex(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn integer_literals_may_be_hexadecimal_binary_or_octal_and_use_underscores() {
        assert_eq!(
            tokens("0xFF 0b101 0o17 1_000 0x_f_f"),
            vec![
                Token::Int(255),
                Token::Int(5),
                Token::Int(15),
                Token::Int(1000),
                Token::Int(255)
            ]
        );
    }

    #[test]
    fn a_prefix_without_digits_or_a_value_too_large_is_an_error() {
        for bad in ["0x", "0b2", "0xFFFFFFFFFFFFFFFFF"] {
            assert!(lex(bad).is_err(), "{bad}");
        }
    }
}
