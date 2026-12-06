use super::*;
use crate::ast::Decl;
use crate::items::split_items;
use crate::lexer::lex;
use crate::parser::parse_item;

fn boxes(rest: &str) -> String {
    format!("{BOXES}{rest}")
}

mod enums;
mod errors;
mod functions;
mod operators;
mod types;

fn check_all(src: &str) -> Result<Vec<TFunc>, CheckError> {
    let tokens = lex(src).unwrap();
    let decls: Vec<Decl> = crate::ast::disambiguate_overloads(
        split_items(&tokens)
            .unwrap()
            .iter()
            .map(|item| parse_item(item.tokens()).unwrap())
            .collect(),
    );
    let sigs = Signatures::collect(&decls)?;
    decls
        .iter()
        .filter_map(|d| match d {
            Decl::Func(f) => Some(f),
            _ => None,
        })
        .map(|f| check_func(f, &sigs))
        .collect()
}

fn check_members(src: &str) -> Result<Vec<TFunc>, CheckError> {
    let tokens = lex(src).unwrap();
    let decls: Vec<Decl> = crate::ast::disambiguate_overloads(
        split_items(&tokens)
            .unwrap()
            .iter()
            .map(
                |item| match (parse_item(item.tokens()).unwrap(), item.owner()) {
                    (Decl::Func(func), Some(owner)) => Decl::Func(func.with_owner(owner)),
                    (decl, _) => decl,
                },
            )
            .collect(),
    );
    let sigs = Signatures::collect(&decls)?;
    decls
        .iter()
        .filter_map(|d| match d {
            Decl::Func(f) => Some(f),
            _ => None,
        })
        .map(|f| check_func(f, &sigs))
        .collect()
}

fn check_main(body: &str) -> Result<TFunc, CheckError> {
    check_all(&format!("func main() {{\n{body}\n}}")).map(|mut funcs| funcs.remove(0))
}

fn members_rejected_at(src: &str) -> (u32, String) {
    let err = check_members(src).unwrap_err();
    (err.line(), err.message().to_string())
}

fn rejected_at(src: &str) -> (u32, String) {
    let err = check_all(src).unwrap_err();
    (err.line(), err.message().to_string())
}

fn main_rejected_at(body: &str) -> (u32, String) {
    rejected_at(&format!("func main() {{\n{body}\n}}"))
}

const FAILING: &str = "enum Oops: Error { case bad\ncase worse(Int) }\n";

const RISKY: &str =
    "func f(_ n: Int) throws -> Int {\nif n < 0 { throw Oops.worse(n) }\nreturn n\n}\n";

const BAGS: &str = "protocol Holder { associatedtype Item }\nstruct IntBag: Holder { typealias Item = Int }\nstruct TextBag: Holder { typealias Item = String }\nstruct NestBag: Holder { typealias Item = IntBag }\n";

const BOXES: &str = "struct Box<T> { var v: T }\nprotocol Marker { }\nstruct M: Marker { var n: Int }\nstruct Plain { var n: Int }\n";

const ZOO: &str = "class Animal { var legs: Int }\nclass Dog: Animal { var name: Int }\nclass Cat: Animal { var lives: Int }\n";

const POINT: &str = "struct P { var x: Int; let tag: Int }\n";

const COLOR: &str = "enum Color { case red, green, blue }\n";

const SHAPE: &str = "enum Shape { case circle(Int), rect(Int, Int), label(String, Bool), empty }\n";

const BOX: &str = "struct Box<T> { var value: T }\n";

const MAYBE: &str = "enum Maybe<T> { case some(T), none }\n";
