use apus::driver::build;
use std::process::Command;

fn run(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prog");
    build(source, &exe).unwrap();
    let output = Command::new(&exe).output().unwrap();
    assert!(
        output.status.success(),
        "program exited with {:?}",
        output.status
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn printing_an_integer_writes_it_followed_by_a_newline() {
    assert_eq!(run("func main() { print(42) }"), "42\n");
}

#[test]
fn an_empty_main_builds_a_program_that_prints_nothing() {
    assert_eq!(run("func main() { }"), "");
}

#[test]
fn a_program_without_main_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let err = build("func other() { }", &dir.path().join("prog")).unwrap_err();
    assert!(err.message().contains("main"), "{}", err.message());
}

fn run_expecting_a_crash(source: &str) {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prog");
    build(source, &exe).unwrap();
    let output = Command::new(&exe).output().unwrap();
    assert!(!output.status.success(), "program should have trapped");
}

fn main_printing(body: &str) -> String {
    run(&format!("func main() {{\n{body}\n}}"))
}

const COUNTER: &str = "class Counter { var count: Int; let label: String }\n";

fn with_counter(body: &str) -> String {
    format!("{COUNTER}{body}")
}

fn build_error(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    build(source, &dir.path().join("prog"))
        .unwrap_err()
        .message()
        .to_string()
}

const LIGHT: &str = "enum Light {\n  case red, green, blue\n  mutating func next() {\n    switch self {\n    case .red: self = Light.green\n    case .green: self = Light.blue\n    case .blue: self = Light.red\n    }\n  }\n}\n";
const SHAPES: &str =
    "class Shape {\n  var sides: Int\n}\nclass Square: Shape {\n  var length: Int\n}\n";

const SHAPE_PROTOCOL: &str = "protocol Shape {\n  func area() -> Int\n}\nstruct Square: Shape {\n  var side: Int\n  func area() -> Int { return side * side }\n}\nstruct Rect: Shape {\n  var w: Int\n  var h: Int\n  func area() -> Int { return w * h }\n}\n";
const LABELED: &str = "enum Shape {\n  case circle(radius: Int)\n  case rect(width: Int, height: Int)\n  case tag(Int, name: String)\n  case empty\n}\n";
const TRACKED: &str = "class Tracked {\n  var id: Int\n  deinit { print(0 - self.id) }\n}\n";

fn tracked(body: &str) -> String {
    format!("{TRACKED}{body}")
}

const NESTED: &str = "struct Inner {\n  var n: Int\n  var m: Int\n}\nstruct Outer {\n  var head: Int\n  var inner: Inner\n  var tail: Int\n}\n";
const GENERIC_BASE: &str = "class Base<T> {\n  var value: T\n  func get() -> T { return value }\n  func set(_ v: T) { value = v }\n}\n";

mod arrays;
mod basics;
mod classes;
mod closures;
mod collections;
mod control_flow;
mod doubles;
mod errors;
mod extensions;
mod functions;
mod generics;
mod inheritance;
mod initializers;
mod language;
mod metatypes;
mod operators;
mod optionals;
mod ownership;
mod packs;
mod patterns;
mod printing;
mod properties;
mod protocols;
mod sequences;
mod strings;
mod subscripts;
mod traps;
mod tuples;
mod types;
mod unittest;
