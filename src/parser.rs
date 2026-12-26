use crate::ast::*;

use crate::items::{POSTFIX_KEY, operator_call_name};

use crate::lexer::{Assoc, OperatorToken, Piece, Spanned, TERNARY, Token};

use crate::limits::{MAX_DEPTH, MAX_NESTING};

mod cursor;
mod declarations;
mod operators;
mod patterns;
mod postfix;
mod primary;
mod protocols;
mod statements;
mod types;

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    line: u32,
    message: String,
}

impl ParseError {
    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

type PResult<T> = Result<T, ParseError>;

const KEYWORDS: [&str; 39] = [
    "throws",
    "throw",
    "try",
    "do",
    "catch",
    "defer",
    "func",
    "struct",
    "class",
    "enum",
    "init",
    "mutating",
    "nonmutating",
    "override",
    "deinit",
    "unowned",
    "weak",
    "nil",
    "guard",
    "as",
    "is",
    "case",
    "switch",
    "default",
    "var",
    "let",
    "if",
    "else",
    "while",
    "for",
    "in",
    "return",
    "break",
    "continue",
    "protocol",
    "associatedtype",
    "typealias",
    "true",
    "false",
];

fn is_name(token: &Token) -> bool {
    matches!(token, Token::Ident(s) if !KEYWORDS.contains(&s.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum LevelKind {
    Ops(usize),
    Coalesce,
    Cast,
    Range,
    Custom,
}

#[derive(Debug, Clone, Copy)]
struct Level {
    rank: i32,
    kind: LevelKind,
}

const BUILTIN_LEVELS: [Level; 9] = [
    Level {
        rank: 1000,
        kind: LevelKind::Ops(0),
    },
    Level {
        rank: 2000,
        kind: LevelKind::Ops(1),
    },
    Level {
        rank: 3000,
        kind: LevelKind::Ops(2),
    },
    Level {
        rank: 4000,
        kind: LevelKind::Coalesce,
    },
    Level {
        rank: 5000,
        kind: LevelKind::Cast,
    },
    Level {
        rank: 6000,
        kind: LevelKind::Range,
    },
    Level {
        rank: 7000,
        kind: LevelKind::Ops(3),
    },
    Level {
        rank: 8000,
        kind: LevelKind::Ops(4),
    },
    Level {
        rank: 9000,
        kind: LevelKind::Ops(5),
    },
];

fn collect_ranks(tokens: &[Spanned], ranks: &mut Vec<i32>) {
    for spanned in tokens {
        match spanned.token() {
            Token::Operator(op) if op.is_infix() => {
                if !ranks.contains(&op.rank()) {
                    ranks.push(op.rank());
                }
            }
            Token::Interp(pieces) => {
                for piece in pieces {
                    if let Piece::Code(code) = piece {
                        collect_ranks(code, ranks);
                    }
                }
            }
            _ => {}
        }
    }
}

fn levels_for(tokens: &[Spanned]) -> Vec<Level> {
    let mut ranks = Vec::new();
    collect_ranks(tokens, &mut ranks);
    let mut levels = BUILTIN_LEVELS.to_vec();
    ranks.sort_unstable();
    for rank in ranks {
        let joins = levels
            .iter()
            .any(|l| l.rank == rank && matches!(l.kind, LevelKind::Ops(_)));
        if joins {
            continue;
        }
        let at = levels
            .iter()
            .position(|l| l.rank > rank)
            .unwrap_or(levels.len());
        levels.insert(
            at,
            Level {
                rank,
                kind: LevelKind::Custom,
            },
        );
    }
    levels
}

const BINARY_LEVELS: [&[(&str, BinOp)]; 6] = [
    &[("||", BinOp::Or)],
    &[("&&", BinOp::And)],
    &[
        ("==", BinOp::Eq),
        ("!=", BinOp::Ne),
        ("===", BinOp::Is),
        ("!==", BinOp::IsNot),
        ("<=", BinOp::Le),
        (">=", BinOp::Ge),
        ("<", BinOp::Lt),
        (">", BinOp::Gt),
    ],
    &[
        ("+", BinOp::Add),
        ("-", BinOp::Sub),
        ("|", BinOp::BitOr),
        ("^", BinOp::BitXor),
    ],
    &[
        ("*", BinOp::Mul),
        ("/", BinOp::Div),
        ("%", BinOp::Rem),
        ("&", BinOp::BitAnd),
    ],
    &[("<<", BinOp::Shl), (">>", BinOp::Shr)],
];

const ASSIGN_OPS: [(&str, Option<BinOp>); 11] = [
    ("=", None),
    ("+=", Some(BinOp::Add)),
    ("-=", Some(BinOp::Sub)),
    ("*=", Some(BinOp::Mul)),
    ("/=", Some(BinOp::Div)),
    ("%=", Some(BinOp::Rem)),
    ("&=", Some(BinOp::BitAnd)),
    ("|=", Some(BinOp::BitOr)),
    ("^=", Some(BinOp::BitXor)),
    ("<<=", Some(BinOp::Shl)),
    (">>=", Some(BinOp::Shr)),
];

fn operator_function(text: &str) -> Option<BinOp> {
    Some(match text {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "%" => BinOp::Rem,
        "<" => BinOp::Lt,
        ">" => BinOp::Gt,
        "<=" => BinOp::Le,
        ">=" => BinOp::Ge,
        "==" => BinOp::Eq,
        "!=" => BinOp::Ne,
        "&&" => BinOp::And,
        "||" => BinOp::Or,
        "&" => BinOp::BitAnd,
        "|" => BinOp::BitOr,
        "^" => BinOp::BitXor,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        _ => return None,
    })
}

pub fn expr_as_type(expr: &Expr) -> Option<TypeRef> {
    match expr.kind() {
        ExprKind::Ident(name) => Some(TypeRef::from(name.as_str())),
        ExprKind::GenericName { name, type_args } => {
            Some(TypeRef::new(name.clone(), type_args.clone()))
        }
        ExprKind::Tuple(items, labels) => {
            let parts: Option<Vec<TypeRef>> = items.iter().map(expr_as_type).collect();
            Some(TypeRef::new(tuple_type_name(items.len(), labels), parts?))
        }
        ExprKind::ArrayLiteral(items) => match items.as_slice() {
            [element] => Some(TypeRef::new(
                "Array".to_string(),
                vec![expr_as_type(element)?],
            )),
            _ => None,
        },
        ExprKind::DictLiteral(pairs) => match pairs.as_slice() {
            [(key, value)] => Some(TypeRef::new(
                "Dictionary".to_string(),
                vec![expr_as_type(key)?, expr_as_type(value)?],
            )),
            _ => None,
        },
        _ => None,
    }
}

pub fn parse_item(tokens: &[Spanned]) -> PResult<Decl> {
    parse_with(tokens, false)
}

pub fn parse_signature(tokens: &[Spanned]) -> PResult<Decl> {
    parse_with(tokens, true)
}

fn parse_with(tokens: &[Spanned], header_only: bool) -> PResult<Decl> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        header_only,
        nesting: 0,
        depth: 0,
        no_trailing: false,
        levels: levels_for(tokens),
        function_name: None,
        protocol_aliases: Vec::new(),
        packs: Vec::new(),
    };
    let decl = parser.decl()?;
    match parser.tokens.get(parser.pos) {
        Some(t) => Err(ParseError {
            line: t.line(),
            message: "unexpected token after the end of the item".to_string(),
        }),
        None => Ok(decl),
    }
}

struct Parser<'a> {
    tokens: &'a [Spanned],
    pos: usize,
    header_only: bool,
    nesting: usize,
    depth: usize,
    no_trailing: bool,
    levels: Vec<Level>,
    function_name: Option<String>,
    protocol_aliases: Vec<(String, TypeRef)>,
    packs: Vec<String>,
}

#[cfg(test)]
mod tests;
