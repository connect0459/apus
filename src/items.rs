use crate::hash::Fnv1a;
use crate::lexer::{Piece, Spanned, Token};

mod accessors;
use accessors::*;
mod lazy;
use lazy::*;
mod members;
use members::*;
mod nesting;
use nesting::*;
mod operators;
use operators::*;
pub use operators::{
    operator_call_name, operator_function_name, operator_of_call, operator_of_function,
};
mod properties;
use properties::*;
mod statics;
use statics::*;
mod subscripts;
use subscripts::*;
mod tokens;
use tokens::*;

pub const TOP_LEVEL: &str = "$top-level";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Func,
    Struct,
    Enum,
    Protocol,
    Method,
    Extension,
    Alias,
}

#[derive(Debug, Clone)]
pub struct Item {
    kind: ItemKind,
    name: String,
    tokens: Vec<Spanned>,
    hash: u64,
    signature_hash: u64,
    generic: bool,
    owner: Option<String>,
    top_level: bool,
    in_extension: bool,
}

impl Item {
    pub fn is_in_extension(&self) -> bool {
        self.in_extension
    }

    fn marked_in_extension(mut self) -> Self {
        let mut hasher = Fnv1a::new();
        hasher.write(&self.signature_hash.to_le_bytes());
        hasher.write(b"in extension");
        self.signature_hash = hasher.finish();
        self.in_extension = true;
        self
    }

    pub fn is_top_level(&self) -> bool {
        self.top_level
    }

    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    pub fn is_generic(&self) -> bool {
        self.generic
    }

    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn tokens(&self) -> &[Spanned] {
        &self.tokens
    }

    pub fn hash(&self) -> u64 {
        self.hash
    }

    pub fn signature_hash(&self) -> u64 {
        self.signature_hash
    }
}

pub fn signature_digest(items: &[Item]) -> u64 {
    let mut hasher = Fnv1a::new();
    for item in items {
        hasher.write(&item.signature_hash().to_le_bytes());
    }
    hasher.finish()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitError {
    line: u32,
    message: String,
}

impl SplitError {
    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

const ACCESS_MODIFIERS: [&str; 11] = [
    "public",
    "private",
    "internal",
    "fileprivate",
    "open",
    "package",
    "final",
    "convenience",
    "required",
    "__consuming",
    "__owned",
];

const IGNORED_ATTRIBUTES: [&str; 15] = [
    "inline",
    "inlinable",
    "usableFromInline",
    "discardableResult",
    "escaping",
    "frozen",
    "_eagerMove",
    "_optimize",
    "_transparent",
    "_alwaysEmitIntoClient",
    "_semantics",
    "_effects",
    "_noAllocation",
    "_silgen_name",
    "_marker",
];

const ATTRIBUTES_WITH_ARGUMENTS: [&str; 5] = [
    "inline",
    "_optimize",
    "_semantics",
    "_effects",
    "_silgen_name",
];
const DECLARATION_WORDS: [&str; 21] = [
    "func",
    "var",
    "let",
    "struct",
    "class",
    "enum",
    "protocol",
    "init",
    "deinit",
    "typealias",
    "extension",
    "mutating",
    "nonmutating",
    "override",
    "static",
    "subscript",
    "lazy",
    "weak",
    "unowned",
    "indirect",
    "associatedtype",
];

pub const OPERATOR_PREFIX: &str = "$op";
pub const POSTFIX_KEY: &str = "postfix ";
pub const OPERATOR_CALL_PREFIX: &str = "$opcall";

#[derive(Clone, Copy, PartialEq)]
enum FrameKind {
    Type,
    Func,
    Protocol,
}

struct Frame {
    kind: FrameKind,
    name: String,
    depth: usize,
    fixed: Vec<(String, Vec<Spanned>)>,
    generics: Vec<Spanned>,
}

pub fn split_items(tokens: &[Spanned]) -> Result<Vec<Item>, SplitError> {
    let nested = hoist_nested_types(&join_extension_names(&without_modifiers(tokens)))?;
    let renamed = rename_operator_functions(&hoist_static_operators(&nested)?)?;
    let (tokens, hoisted) = hoist_static_properties(&renamed)?;
    let tokens = hoist_global_properties(&tokens)?;
    let tokens = desugar_lazy_properties(&tokens)?;
    let tokens = &tokens[..];
    let mut items = Vec::new();
    let mut top_level: Vec<Spanned> = hoisted.clone();
    let mut extension_members: Vec<(String, Vec<Spanned>)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if is_word(tokens[i].token(), &["typealias"])
            && matches!(tokens.get(i + 1).map(Spanned::token), Some(Token::Ident(_)))
        {
            let end = static_statement_end(tokens, i);
            let Some(Token::Ident(name)) = tokens.get(i + 1).map(Spanned::token) else {
                unreachable!("checked above");
            };
            let slice = tokens[i..end].to_vec();
            let hash = hash_tokens(&slice);
            items.push(Item {
                kind: ItemKind::Alias,
                name: name.clone(),
                tokens: slice,
                hash,
                signature_hash: hash,
                generic: false,
                owner: None,
                top_level: false,
                in_extension: false,
            });
            i = end + usize::from(tokens.get(end).is_some_and(|t| is_punct(t.token(), ";")));
            continue;
        }
        let kind = match tokens[i].token() {
            Token::Ident(k) if k == "func" => ItemKind::Func,
            Token::Ident(k) if k == "struct" || k == "class" => ItemKind::Struct,
            Token::Ident(k) if k == "enum" => ItemKind::Enum,
            Token::Ident(k) if k == "protocol" => ItemKind::Protocol,
            Token::Ident(k) if k == "extension" => ItemKind::Extension,
            _ => {
                i = take_statements(tokens, i, &mut top_level)?;
                continue;
            }
        };
        let start = i;
        let name = match tokens.get(i + 1).map(|t| t.token()) {
            Some(Token::Ident(n)) => n.clone(),
            _ => {
                return Err(SplitError {
                    line: tokens[i].line(),
                    message: "expected a name".to_string(),
                });
            }
        };
        let mut depth = 0usize;
        let mut opened = false;
        let mut end = None;
        for (j, t) in tokens.iter().enumerate().skip(i + 2) {
            match t.token() {
                Token::Punct(p) if p == "{" => {
                    depth += 1;
                    opened = true;
                }
                Token::Punct(p) if p == "}" => {
                    if depth == 0 {
                        return Err(SplitError {
                            line: t.line(),
                            message: "unbalanced '}'".to_string(),
                        });
                    }
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = match (end, opened) {
            (Some(e), _) => e,
            _ => {
                return Err(SplitError {
                    line: tokens[start].line(),
                    message: "unbalanced '{'".to_string(),
                });
            }
        };
        let mut slice = tokens[start..end].to_vec();
        let owner_generic =
            matches!(slice.get(2).map(|t| t.token()), Some(Token::Punct(p)) if p == "<");
        let members = match kind {
            ItemKind::Func | ItemKind::Method | ItemKind::Alias => Vec::new(),
            ItemKind::Struct | ItemKind::Enum | ItemKind::Extension => extract_members(&mut slice)?,
            ItemKind::Protocol => Vec::new(),
        };
        let condition = if kind == ItemKind::Extension {
            extension_condition(&slice)
        } else {
            Vec::new()
        };
        let hash = hash_tokens(&slice);
        let generic = kind == ItemKind::Func
            && matches!(slice.get(2).map(|t| t.token()), Some(Token::Punct(p)) if p == "<");
        let signature_hash = match kind {
            ItemKind::Struct
            | ItemKind::Enum
            | ItemKind::Protocol
            | ItemKind::Extension
            | ItemKind::Alias => hash,
            ItemKind::Func if generic => hash,
            ItemKind::Method => hash,
            ItemKind::Func => {
                let header_end = slice
                    .iter()
                    .position(|t| matches!(t.token(), Token::Punct(p) if p == "{"))
                    .unwrap_or(slice.len());
                hash_tokens(&slice[..header_end])
            }
        };
        items.push(Item {
            kind,
            name: if kind == ItemKind::Extension {
                format!("extension {name}")
            } else {
                name.clone()
            },
            tokens: slice,
            hash,
            signature_hash,
            generic,
            owner: None,
            top_level: false,
            in_extension: false,
        });
        if kind == ItemKind::Extension {
            extension_members.extend(
                members
                    .into_iter()
                    .map(|member| (name.clone(), with_condition(member, &condition))),
            );
        } else {
            for member in members {
                items.push(member_item(&name, member, owner_generic)?);
            }
        }
        i = end;
    }
    let mut generic_types: Vec<String> = items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::Struct | ItemKind::Enum))
        .filter(|item| {
            matches!(item.tokens.get(2).map(Spanned::token), Some(Token::Punct(p)) if p == "<")
        })
        .map(|item| item.name.clone())
        .collect();
    generic_types.extend(
        items
            .iter()
            .filter(|item| item.kind == ItemKind::Protocol)
            .map(|item| item.name.clone()),
    );
    for (owner, member) in extension_members {
        let generic = generic_types.contains(&owner)
            || matches!(owner.as_str(), "Array" | "Dictionary" | "Set");
        items.push(member_item(&owner, member, generic)?.marked_in_extension());
    }
    let accessors = stored_accessor_items(&items)?;
    items.extend(accessors);
    if !top_level.is_empty() {
        let only_hoisted = top_level.len() == hoisted.len();
        let has_main = items
            .iter()
            .any(|item| item.kind == ItemKind::Func && item.name == "main" && !item.top_level);
        if only_hoisted && has_main {
            let line = top_level.last().map_or(1, Spanned::line);
            top_level.push(Spanned::new(Token::Punct(";".to_string()), line));
            top_level.push(Spanned::new(Token::Ident("main".to_string()), line));
            top_level.push(Spanned::new(Token::Punct("(".to_string()), line));
            top_level.push(Spanned::new(Token::Punct(")".to_string()), line));
        }
        items.push(top_level_item(top_level));
    }
    Ok(items)
}

struct Property {
    accessors: Vec<Vec<Spanned>>,
    kept: Vec<Spanned>,
    next: usize,
}

struct SubscriptHead {
    generics: Vec<Spanned>,
    parameters: Vec<Spanned>,
    result: Vec<Spanned>,
    constraint: Vec<Spanned>,
}

struct YieldSplit {
    line: u32,
    before: Vec<Spanned>,
    value: Vec<Spanned>,
    after: Vec<Spanned>,
}

type AccessorBlock = (String, Option<String>, Vec<Spanned>, u32, Option<String>);

pub fn hash_tokens(tokens: &[Spanned]) -> u64 {
    let mut hasher = Fnv1a::new();
    for t in tokens {
        match t.token() {
            Token::Ident(s) => {
                hasher.write(&[1]);
                hasher.write(s.as_bytes());
            }
            Token::Int(v) => {
                hasher.write(&[2]);
                hasher.write(&v.to_le_bytes());
            }
            Token::Double(v) => {
                hasher.write(&[8]);
                hasher.write(&v.to_bits().to_le_bytes());
            }
            Token::Str(s) => {
                hasher.write(&[3]);
                hasher.write(s.as_bytes());
            }
            Token::Punct(s) => {
                hasher.write(&[4]);
                hasher.write(s.as_bytes());
            }
            Token::Operator(op) => {
                hasher.write(&[6]);
                hasher.write(op.text().as_bytes());
                hasher.write(&op.rank().to_le_bytes());
                hasher.write(&[op.assoc() as u8]);
                hasher.write(&[u8::from(op.is_infix())
                    | (u8::from(op.is_prefix()) << 1)
                    | (u8::from(op.is_postfix()) << 2)]);
            }
            Token::Interp(pieces) => {
                hasher.write(&[5]);
                for piece in pieces {
                    match piece {
                        Piece::Text(text) => {
                            hasher.write(&[1]);
                            hasher.write(text.as_bytes());
                        }
                        Piece::Code(code) => {
                            hasher.write(&[2]);
                            hasher.write(&hash_tokens(code).to_le_bytes());
                        }
                    }
                    hasher.write(&[0xfe]);
                }
            }
        }
        hasher.write(&[0xff]);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests;
