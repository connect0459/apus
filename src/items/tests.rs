use super::*;
use crate::lexer::lex;

fn items(src: &str) -> Vec<Item> {
    split_items(&lex(src).unwrap()).unwrap()
}

fn hash_of(src: &str, name: &str) -> u64 {
    items(src)
        .into_iter()
        .find(|i| i.name() == name)
        .unwrap()
        .hash
}

#[test]
fn operator_functions_of_one_operator_with_different_operands_are_distinct_items() {
    let found = items(
        "func +(a: P, b: P) -> P { return a }\nfunc +(a: Q, b: Q) -> Q { return a }\nprefix func -(a: P) -> P { return a }",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names.len(), 3);
    assert!(names.iter().all(|n| operator_of_function(n).is_some()));
    assert_eq!(
        names.iter().collect::<std::collections::HashSet<_>>().len(),
        3
    );
    assert_eq!(operator_of_function(names[0]).as_deref(), Some("+"));
    assert_eq!(operator_of_function(names[2]).as_deref(), Some("-"));
}

#[test]
fn a_static_operator_function_in_a_type_becomes_a_top_level_function() {
    let found = items(
        "struct V { var a: Int\n static func ==(l: Self, r: Self) -> Bool { return l.a == r.a } }\nfunc main() { }",
    );
    let functions: Vec<&Item> = found
        .iter()
        .filter(|i| i.kind() == ItemKind::Func && operator_of_function(i.name()).is_some())
        .collect();
    assert_eq!(functions.len(), 1);
    assert_eq!(
        operator_of_function(functions[0].name()).as_deref(),
        Some("==")
    );
    assert!(functions[0].name().contains('V'));
}

#[test]
fn a_custom_operator_declaration_is_dropped_and_its_function_is_named_after_the_operator() {
    let found = items(
        "infix operator <+>: AdditionPrecedence\nprefix operator !!\nfunc <+>(a: P, b: P) -> P { return a }\nprefix func !!(a: P) -> P { return a }",
    );
    let ops: Vec<Option<String>> = found
        .iter()
        .map(|i| operator_of_function(i.name()))
        .collect();
    assert_eq!(ops, vec![Some("<+>".to_string()), Some("!!".to_string())]);
}

#[test]
fn a_generic_operator_function_is_a_generic_item() {
    let found = items("func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }");
    assert_eq!(found.len(), 1);
    assert!(found[0].is_generic());
    assert_eq!(operator_of_function(found[0].name()).as_deref(), Some("+"));
}

#[test]
fn the_type_parameters_of_a_custom_operator_function_follow_its_name() {
    let found = items("infix operator <+>\nfunc <+><T, U: Shape>(a: T, b: U) -> T { return a }");
    assert_eq!(found.len(), 1);
    assert!(found[0].is_generic());
    assert_eq!(
        operator_of_function(found[0].name()).as_deref(),
        Some("<+>")
    );
}

#[test]
fn unbalanced_type_parameters_of_an_operator_function_are_rejected() {
    let err = split_items(&lex("func +<T(a: T, b: T) -> T { return a }").unwrap()).unwrap_err();
    assert!(err.message().contains("unbalanced"), "{}", err.message());
}

#[test]
fn a_static_operator_function_of_a_generic_type_is_rejected_with_a_message() {
    let err = split_items(
        &lex("struct B<T> { var a: T\nstatic func ==(l: B<T>, r: B<T>) -> Bool { return true } }")
            .unwrap(),
    )
    .unwrap_err();
    assert!(err.message().contains("generic type"), "{}", err.message());
}

#[test]
fn a_static_prefix_operator_function_in_an_extension_becomes_a_top_level_function() {
    let found = items(
        "struct V { var a: Int }\nextension V {\nstatic prefix func -(v: V) -> V { return v }\n}",
    );
    assert!(
        found
            .iter()
            .any(|i| operator_of_function(i.name()).as_deref() == Some("-"))
    );
}

#[test]
fn a_precedence_group_declaration_is_dropped() {
    let found = items(
        "precedencegroup Pow {\n  associativity: right\n  higherThan: MultiplicationPrecedence\n}\ninfix operator **: Pow\nfunc **(a: P, b: P) -> P { return a }",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(operator_of_function(found[0].name()).as_deref(), Some("**"));
}

#[test]
fn a_postfix_operator_function_is_named_apart_from_the_prefix_one() {
    let found = items(
        "prefix operator ~~\npostfix operator ~~\nprefix func ~~(a: P) -> P { return a }\npostfix func ~~(a: P) -> P { return a }",
    );
    let keys: Vec<String> = found
        .iter()
        .filter_map(|i| operator_of_function(i.name()))
        .collect();
    assert_eq!(keys, vec!["~~".to_string(), format!("{POSTFIX_KEY}~~")]);
    assert_ne!(found[0].name(), found[1].name());
}

#[test]
fn a_static_postfix_operator_function_becomes_a_top_level_function() {
    let found = items(
        "postfix operator ++\nstruct V { var a: Int\n static postfix func ++(v: inout V) { v.a += 1 } }",
    );
    assert!(found.iter().any(|i| {
        operator_of_function(i.name()).is_some_and(|op| op == format!("{POSTFIX_KEY}++"))
    }));
}

#[test]
fn changing_the_precedence_of_an_operator_changes_the_hash_of_the_items_that_use_it() {
    let a = hash_of(
        "infix operator <+>: AdditionPrecedence\nfunc f() { let x = a <+> b }",
        "f",
    );
    let b = hash_of(
        "infix operator <+>: MultiplicationPrecedence\nfunc f() { let x = a <+> b }",
        "f",
    );
    assert_ne!(a, b);
}

fn names(found: &[Item]) -> Vec<String> {
    found.iter().map(|i| i.name().to_string()).collect()
}

#[test]
fn a_nested_type_becomes_an_item_named_after_its_owner() {
    let found = items(
        "struct Outer {\n  struct Inner { var x: Int }\n  var i: Inner\n  func f() -> Int { return i.x }\n}",
    );
    let all = names(&found);
    assert!(all.contains(&"Outer".to_string()), "{all:?}");
    assert!(all.contains(&"Outer$Inner".to_string()), "{all:?}");
    assert!(all.contains(&"Outer.f".to_string()), "{all:?}");
    let outer = found.iter().find(|i| i.name() == "Outer").unwrap();
    let declares_inner = outer
        .tokens()
        .windows(2)
        .any(|w| is_word(w[0].token(), &["struct"]) && is_word(w[1].token(), &["Inner"]));
    assert!(!declares_inner);
}

#[test]
fn the_methods_of_a_nested_type_belong_to_the_nested_type() {
    let found = items(
        "struct Outer {\n  struct Inner {\n    var x: Int\n    func double() -> Int { return x * 2 }\n  }\n}",
    );
    let all = names(&found);
    assert!(all.contains(&"Outer$Inner.double".to_string()), "{all:?}");
    let method = found
        .iter()
        .find(|i| i.name() == "Outer$Inner.double")
        .unwrap();
    assert_eq!(method.owner(), Some("Outer$Inner"));
}

#[test]
fn a_type_nested_two_deep_is_named_after_the_whole_path() {
    let found = items("struct A {\n  struct B {\n    enum C { case x }\n  }\n}");
    assert!(names(&found).contains(&"A$B$C".to_string()));
}

#[test]
fn a_type_nested_in_an_extension_is_named_after_the_extended_type() {
    let found =
        items("struct Outer { var a: Int }\nextension Outer {\n  struct Extra { var y: Int }\n}");
    assert!(names(&found).contains(&"Outer$Extra".to_string()));
}

#[test]
fn a_type_declared_in_a_function_is_named_after_the_function() {
    let found = items(
        "func work() -> Int {\n  struct Point { var x: Int }\n  return Point(x: 1).x\n}\nstruct S {\n  func go() {\n    enum Mode { case a }\n  }\n}",
    );
    let all = names(&found);
    assert!(all.contains(&"work$Point".to_string()), "{all:?}");
    assert!(all.contains(&"S$go$Mode".to_string()), "{all:?}");
}

#[test]
fn a_protocol_declares_requirements_and_no_nested_type() {
    let found = items(
        "protocol P {\n  func f() -> Int\n}\nstruct S: P {\n  struct Q { }\n  func f() -> Int { return 1 }\n}",
    );
    assert!(names(&found).contains(&"S$Q".to_string()));
    assert!(names(&found).contains(&"S.f".to_string()));
}

#[test]
fn a_type_alias_is_an_item_of_its_own_and_not_a_top_level_statement() {
    let found = items(
        "typealias Interval = (lo: Int, hi: Int)\ntypealias Pair<T> = (T, T); func main() { }",
    );
    let summary: Vec<(ItemKind, &str)> = found.iter().map(|i| (i.kind(), i.name())).collect();
    assert_eq!(
        summary,
        vec![
            (ItemKind::Alias, "Interval"),
            (ItemKind::Alias, "Pair"),
            (ItemKind::Func, "main"),
        ]
    );
}

#[test]
fn a_type_alias_after_a_top_level_statement_is_still_an_item() {
    let found = items("let a = 1\ntypealias Count = Int\nprint(a)");
    let kinds: Vec<ItemKind> = found.iter().map(Item::kind).collect();
    assert!(kinds.contains(&ItemKind::Alias), "{kinds:?}");
    assert!(found.iter().any(Item::is_top_level));
}

#[test]
fn editing_the_target_of_a_type_alias_changes_the_signature_digest() {
    let a = signature_digest(&items("typealias Count = Int\nfunc main() { }"));
    let b = signature_digest(&items("typealias Count = Bool\nfunc main() { }"));
    assert_ne!(a, b);
}

#[test]
fn a_type_alias_in_a_function_is_named_after_the_function() {
    let found = items(
        "func work() -> Int {\n  typealias Pt = (Int, Int)\n  let p: Pt = (1, 2)\n  return p.0\n}\nstruct S {\n  func go() {\n    typealias Q = Int\n  }\n}",
    );
    let all = names(&found);
    assert!(all.contains(&"work$Pt".to_string()), "{all:?}");
    assert!(all.contains(&"S$go$Q".to_string()), "{all:?}");
    assert!(found.iter().filter(|i| i.kind() == ItemKind::Alias).count() == 2);
}

#[test]
fn a_type_alias_inside_a_type_stays_a_binding_of_that_type() {
    let found = items("struct S: P {\n  typealias Item = Int\n  var x: Int\n}");
    assert!(found.iter().all(|i| i.kind() != ItemKind::Alias));
}

#[test]
fn top_level_funcs_and_structs_become_items_in_source_order() {
    let found = items("struct P { var x: Int }\nfunc f() { }\nfunc g() -> Int { return 1 }");
    let summary: Vec<(ItemKind, &str)> = found.iter().map(|i| (i.kind(), i.name())).collect();
    assert_eq!(
        summary,
        vec![
            (ItemKind::Struct, "P"),
            (ItemKind::Func, "f"),
            (ItemKind::Func, "g"),
        ]
    );
}

#[test]
fn a_class_is_an_item_named_after_the_class() {
    let found = items("class C { var x: Int }\nfunc f() { }");
    assert_eq!(found[0].kind(), ItemKind::Struct);
    assert_eq!(found[0].name(), "C");
}

#[test]
fn an_enum_is_an_item_of_its_own_kind() {
    let found = items("enum Color { case red, green }\nfunc f() { }");
    assert_eq!(found[0].kind(), ItemKind::Enum);
    assert_eq!(found[0].name(), "Color");
}

#[test]
fn a_protocol_is_an_item_whose_requirements_belong_to_the_signature_digest() {
    let found = items("protocol P {\n  func f() -> Int\n}\nfunc g() { }");
    assert_eq!(found[0].kind(), ItemKind::Protocol);
    assert_eq!(found[0].name(), "P");
    assert_eq!(found.len(), 2);
    assert_ne!(
        signature_digest(&items("protocol P {\n  func f() -> Int\n}")),
        signature_digest(&items("protocol P {\n  func f() -> Bool\n}"))
    );
}

#[test]
fn a_protocol_requirement_is_not_split_into_a_method_item() {
    let found = items("protocol P {\n  func f()\n  mutating func g()\n}");
    assert_eq!(found.len(), 1);
}

#[test]
fn changing_an_enum_case_changes_the_signature_digest() {
    assert_ne!(
        digest_of("enum Color { case red }"),
        digest_of("enum Color { case blue }")
    );
}

#[test]
fn nested_braces_stay_inside_one_item() {
    let found = items("func f() { if true { while false { } } }\nfunc g() { }");
    assert_eq!(found.len(), 2);
}

#[test]
fn whitespace_comments_and_line_shifts_do_not_change_the_hash() {
    let before = hash_of("func f() { return 1 }", "f");
    let after = hash_of("\n\n// note\nfunc  f( ) {\n  return 1 /* c */\n}", "f");
    assert_eq!(before, after);
}

#[test]
fn editing_a_body_changes_only_that_items_hash() {
    let before = "func f() { return 1 }\nfunc g() { return 2 }";
    let after = "func f() { return 1 }\nfunc g() { return 3 }";
    assert_eq!(hash_of(before, "f"), hash_of(after, "f"));
    assert_ne!(hash_of(before, "g"), hash_of(after, "g"));
}

#[test]
fn items_with_different_kinds_and_same_text_hash_differently() {
    assert_ne!(hash_of("func a() { }", "a"), hash_of("struct a { }", "a"));
}

#[test]
fn unbalanced_braces_are_an_error() {
    assert!(split_items(&lex("func f() { ").unwrap()).is_err());
}

#[test]
fn a_top_level_statement_keeps_the_line_it_was_written_on() {
    let found = items("func f() { }\n\nx = 1");
    let main = found.iter().find(|i| i.is_top_level()).unwrap();
    let x = main
        .tokens()
        .iter()
        .find(|t| matches!(t.token(), Token::Ident(w) if w == "x"))
        .unwrap();
    assert_eq!(x.line(), 3);
}

#[test]
fn a_func_without_a_name_is_an_error() {
    assert!(split_items(&lex("func { }").unwrap()).is_err());
}

fn digest_of(src: &str) -> u64 {
    signature_digest(&items(src))
}

#[test]
fn editing_a_function_body_keeps_the_signature_digest() {
    assert_eq!(
        digest_of("func f() -> Int { return 1 }\nstruct P { var x: Int }"),
        digest_of("func f() -> Int { return 2 }\nstruct P { var x: Int }")
    );
}

#[test]
fn changing_a_function_header_changes_the_signature_digest() {
    assert_ne!(
        digest_of("func f() -> Int { return 1 }"),
        digest_of("func f() -> Bool { return true }")
    );
}

#[test]
fn changing_a_struct_body_changes_the_signature_digest() {
    assert_ne!(
        digest_of("struct P { var x: Int }"),
        digest_of("struct P { var y: Int }")
    );
}

#[test]
fn adding_a_function_changes_the_signature_digest() {
    assert_ne!(
        digest_of("func f() { }"),
        digest_of("func f() { }\nfunc g() { }")
    );
}

#[test]
fn a_function_with_type_parameters_is_generic() {
    let found = items("func id<T>(_ x: T) -> T { return x }\nfunc f() { }");
    assert!(found[0].is_generic());
    assert!(!found[1].is_generic());
}

#[test]
fn an_initializer_with_type_parameters_is_generic_even_in_a_plain_type() {
    let found = items("class A {\n  init() { }\n  init<T>(_ x: T) { }\n}");
    let inits: Vec<&Item> = found.iter().filter(|i| i.name().contains("init")).collect();
    assert_eq!(inits.len(), 2);
    assert!(!inits[0].is_generic());
    assert!(inits[1].is_generic());
}

#[test]
fn editing_a_generic_function_body_changes_the_signature_digest() {
    assert_ne!(
        digest_of("func id<T>(_ x: T) -> T { return x }"),
        digest_of("func id<T>(_ x: T) -> T { let y = x\nreturn y }")
    );
}

const COUNTER: &str = "class Counter {\n  var n: Int\n  func bump() { self.n += 1 }\n  mutating func reset() { }\n  init(n: Int) { self.n = n }\n}\nfunc main() { }";

#[test]
fn the_members_of_a_type_become_items_of_their_own() {
    let found = items(COUNTER);
    let summary: Vec<(ItemKind, &str)> = found.iter().map(|i| (i.kind(), i.name())).collect();
    assert_eq!(
        summary,
        vec![
            (ItemKind::Struct, "Counter"),
            (ItemKind::Method, "Counter.bump"),
            (ItemKind::Method, "Counter.reset"),
            (ItemKind::Method, "Counter.init"),
            (ItemKind::Func, "main"),
        ]
    );
    assert_eq!(found[1].owner(), Some("Counter"));
    assert_eq!(found[4].owner(), None);
}

#[test]
fn a_member_item_keeps_its_modifier_and_its_whole_body() {
    let found = items(COUNTER);
    let reset = &found[2];
    assert_eq!(
        reset.tokens().first().map(|t| t.token().clone()),
        Some(Token::Ident("mutating".to_string()))
    );
    assert_eq!(
        reset.tokens().last().map(|t| t.token().clone()),
        Some(Token::Punct("}".to_string()))
    );
}

#[test]
fn editing_a_method_body_changes_neither_the_type_item_nor_the_digest() {
    let before = "struct P { var x: Int\n func f() -> Int { return 1 } }";
    let after = "struct P { var x: Int\n func f() -> Int { return 2 } }";
    assert_eq!(hash_of(before, "P"), hash_of(after, "P"));
    assert_eq!(digest_of(before), digest_of(after));
    assert_ne!(hash_of(before, "P.f"), hash_of(after, "P.f"));
}

#[test]
fn changing_a_method_header_changes_the_digest() {
    assert_ne!(
        digest_of("struct P { var x: Int\n func f() -> Int { return 1 } }"),
        digest_of("struct P { var x: Int\n func f() -> Bool { return true } }")
    );
}

#[test]
fn a_deinit_is_split_out_as_a_member_of_its_class() {
    let found = items("class A {\n  var x: Int\n  deinit { print(1) }\n}\nfunc main() { }");
    assert!(
        found.iter().any(|item| item.name() == "A.deinit"),
        "{found:?}"
    );
    assert!(!found.iter().any(|item| item.is_generic()));
}

#[test]
fn an_overriding_method_is_split_out_with_its_name() {
    let found = items("class B: A {\n  var y: Int\n  override func f() { }\n}\nfunc main() { }");
    assert!(found.iter().any(|item| item.name() == "B.f"), "{found:?}");
}

#[test]
fn marking_a_method_mutating_changes_the_digest() {
    assert_ne!(
        digest_of("struct P { var x: Int\n func f() { } }"),
        digest_of("struct P { var x: Int\n mutating func f() { } }")
    );
}

#[test]
fn identical_method_text_in_different_types_hashes_differently() {
    let src = "struct A { var x: Int\n func f() { } }\nstruct B { var x: Int\n func f() { } }";
    assert_ne!(hash_of(src, "A.f"), hash_of(src, "B.f"));
}

#[test]
fn an_enum_may_have_methods() {
    let found = items("enum E { case a, b\n func f() { } }");
    assert_eq!(found[0].kind(), ItemKind::Enum);
    assert_eq!(found[1].name(), "E.f");
}

#[test]
fn a_method_without_a_name_is_an_error() {
    assert!(split_items(&lex("struct P { func { } }").unwrap()).is_err());
}

#[test]
fn a_member_without_a_body_is_an_error() {
    assert!(split_items(&lex("struct P { func f() }").unwrap()).is_err());
}

#[test]
fn mutating_without_func_is_an_error() {
    assert!(split_items(&lex("struct P { mutating x() { } }").unwrap()).is_err());
}

#[test]
fn a_member_body_that_never_closes_is_an_error() {
    assert!(split_items(&lex("struct P { func f() { ").unwrap()).is_err());
}

#[test]
fn the_members_of_a_generic_type_are_generic_items() {
    let found = items(
        "struct Box<T> { var v: T\n func get() -> T { return self.v } }\nstruct P { var x: Int\n func f() { } }",
    );
    assert!(found[1].is_generic());
    assert!(!found[3].is_generic());
}

#[test]
fn editing_a_method_body_of_a_generic_type_changes_the_signature_digest() {
    assert_ne!(
        digest_of("struct Box<T> { var v: T\n func get() -> T { return self.v } }"),
        digest_of("struct Box<T> { var v: T\n func get() -> T { let x = self.v\n return x } }")
    );
}

#[test]
fn an_overriding_computed_property_marks_its_getter_as_overriding() {
    let found = items(
        "class B: A {\n var y: Int\n override var x: Int {\n get { return 1 }\n set { y = newValue }\n }\n override var z: Int { return 2 }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["B", "B.$get_x", "B.$set_x", "B.$get_z"]);
    let starts_with_override = |item: &Item| matches!(item.tokens().first().map(Spanned::token), Some(Token::Ident(k)) if k == "override");
    assert!(starts_with_override(&found[1]));
    assert!(!starts_with_override(&found[2]));
    assert!(starts_with_override(&found[3]));
    assert!(
        !found[0]
            .tokens()
            .iter()
            .any(|t| matches!(t.token(), Token::Ident(k) if k == "override"))
    );
}

#[test]
fn an_observer_on_an_inherited_property_becomes_an_overriding_setter() {
    let found = items(
        "class B: A {\n override var y: String {\n willSet { print(newValue) }\n didSet(old) { print(old) }\n }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["B", "B.$set_y"]);
    let words: Vec<String> = found[1]
        .tokens()
        .iter()
        .filter_map(|t| match t.token() {
            Token::Ident(k) => Some(k.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(&words[..3], ["override", "func", "$set_y"]);
    assert!(words.contains(&"super".to_string()));
}

#[test]
fn a_stored_property_that_a_subclass_overrides_gets_accessor_items() {
    let found = items(
        "class A {\n var x = 1\n var other: Int = 2\n}\nclass B: A {\n override var x: Int {\n didSet { print(1) }\n }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["A", "B", "B.$set_x", "A.$get_x", "A.$set_x"]);
}

#[test]
fn a_computed_property_in_between_needs_no_accessor_items() {
    let found = items(
        "class A {\n var x: Int { return 1 }\n}\nclass B: A {\n override var x: Int { return 2 }\n}\nclass C: B {\n override var x: Int { return 3 }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(
        names,
        vec!["A", "A.$get_x", "B", "B.$get_x", "C", "C.$get_x"]
    );
}

#[test]
fn a_mutating_or_nonmutating_mark_on_an_accessor_is_kept_on_its_item() {
    let found = items(
        "struct P {\n var x: Int {\n mutating get { return 1 }\n nonmutating set { }\n }\n var y: Int {\n get { return 1 }\n mutating\n set { }\n }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(
        names,
        vec!["P", "P.$get_x", "P.$set_x", "P.$get_y", "P.$set_y"]
    );
    let first = |item: &Item| match item.tokens().first().map(Spanned::token) {
        Some(Token::Ident(k)) => k.clone(),
        _ => String::new(),
    };
    assert_eq!(first(&found[1]), "mutating");
    assert_eq!(first(&found[2]), "nonmutating");
    assert_eq!(first(&found[3]), "func");
    assert_eq!(first(&found[4]), "func");
}

#[test]
fn a_read_accessor_becomes_a_getter_that_runs_the_code_after_the_yield_first() {
    let found =
        items("struct P {\n var x: Int {\n _read {\n print(1)\n yield 5\n print(2)\n }\n }\n}");
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["P", "P.$get_x"]);
    let words: Vec<String> = found[1]
        .tokens()
        .iter()
        .filter_map(|t| match t.token() {
            Token::Ident(k) => Some(k.clone()),
            _ => None,
        })
        .collect();
    assert!(!words.contains(&"yield".to_string()));
    assert!(words.contains(&"return".to_string()));
}

#[test]
fn a_modify_accessor_becomes_a_function_that_applies_a_closure_where_it_yields() {
    let found = items(
        "struct P {\n var s = 0\n var x: Int {\n get { return s }\n _modify {\n var t = s\n yield &t\n s = t\n }\n }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["P", "P.$get_x", "P.$modify_x"]);
    let words: Vec<String> = found[2]
        .tokens()
        .iter()
        .filter_map(|t| match t.token() {
            Token::Ident(k) => Some(k.clone()),
            _ => None,
        })
        .collect();
    assert!(!words.contains(&"yield".to_string()));
    assert!(words.contains(&"$apply".to_string()));
}

#[test]
fn a_modify_accessor_needs_a_yield_of_its_own() {
    assert!(
        split_items(
            &lex("struct P {\n var x: Int {\n get { return 1 }\n _modify { print(1) }\n }\n}")
                .unwrap()
        )
        .is_err()
    );
}

#[test]
fn a_computed_variable_at_the_top_level_becomes_functions_of_its_own() {
    let found = items(
        "var base = 1\nvar twice: Int {\n get { return base * 2 }\n set { base = newValue / 2 }\n}\nvar three: Int { return 3 }\nfunc main() { }",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert!(names.contains(&"$gget_twice"), "{names:?}");
    assert!(names.contains(&"$gset_twice"), "{names:?}");
    assert!(names.contains(&"$gget_three"), "{names:?}");
    let top = found.iter().find(|i| i.is_top_level()).unwrap();
    assert!(
        !top.tokens()
            .iter()
            .any(|t| matches!(t.token(), Token::Ident(k) if k == "twice" || k == "three"))
    );
}

#[test]
fn a_variable_with_a_value_or_inside_a_function_stays_where_it_is() {
    let found = items(
        "var a: Int = 1\nvar f: (Int) -> Int = { $0 + 1 }\nfunc main() {\n var inner: Int { return 1 }\n}",
    );
    assert!(found.iter().all(|i| !i.name().starts_with("$g")));
}

#[test]
fn a_computed_property_becomes_an_accessor_item_of_its_own_and_leaves_the_type() {
    let found = items(
        "struct P {\n var x: Int\n var d: Int { return x * 2 }\n var e: Int {\n get { return x }\n set(v) { x = v }\n }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["P", "P.$get_d", "P.$get_e", "P.$set_e"]);
    assert!(
        found[0]
            .tokens()
            .iter()
            .all(|t| !matches!(t.token(), Token::Ident(k) if k == "d"))
    );
}

#[test]
fn editing_a_getter_body_changes_neither_the_type_item_nor_the_digest() {
    let one = items("struct P {\n var x: Int\n var d: Int { return x * 2 }\n}");
    let two = items("struct P {\n var x: Int\n var d: Int { return x * 3 }\n}");
    assert_eq!(one[0].hash(), two[0].hash());
    assert_eq!(one[1].signature_hash(), two[1].signature_hash());
    assert_ne!(one[1].hash(), two[1].hash());
}

#[test]
fn property_observers_become_items_and_the_stored_property_stays_in_the_type() {
    let found = items(
        "struct P {\n var a: Int = 0 {\n willSet { print(newValue) }\n didSet { print(oldValue) }\n }\n var b = 1 { didSet { } }\n}",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(
        names,
        vec!["P", "P.$willSet_a", "P.$didSet_a", "P.$didSet_b"]
    );
    let kept = found[0]
        .tokens()
        .iter()
        .filter(|t| matches!(t.token(), Token::Ident(k) if k == "willSet" || k == "didSet"))
        .count();
    assert_eq!(kept, 0);
}

#[test]
fn a_static_stored_property_moves_to_the_top_level_and_its_uses_name_the_variable() {
    let found = items(
        "struct S {\n static var n: Int = 1\n static var d: Int { return 2 }\n var x: Int\n func f() -> Int { return S.n + x }\n}\nfunc main() { print(S.n) }",
    );
    let names: Vec<&str> = found.iter().map(Item::name).collect();
    assert_eq!(names, vec!["S", "S.$sget_d", "S.f", "main", TOP_LEVEL]);
    let spelled = |item: &Item| {
        item.tokens()
            .iter()
            .filter_map(|t| match t.token() {
                Token::Ident(k) => Some(k.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(spelled(&found[2]).contains(&"S$n".to_string()));
    assert!(spelled(&found[4]).contains(&"S$n".to_string()));
    assert!(!spelled(&found[0]).contains(&"n".to_string()));
}

#[test]
fn a_stored_property_with_a_closure_default_is_not_a_computed_property() {
    let found = items("struct P {\n var f: () -> Int = { return 1 }\n var x: Int\n}");
    assert_eq!(found.len(), 1);
}

#[test]
fn a_method_with_type_parameters_is_a_generic_item_even_in_a_plain_type() {
    let found = items(
        "struct P { var x: Int\n func id<T>(_ v: T) -> T { return v }\n mutating func f() { }\n mutating func g<T>(_ v: T) { } }",
    );
    assert!(found[1].is_generic());
    assert!(!found[2].is_generic());
    assert!(found[3].is_generic());
}

#[test]
fn editing_a_generic_method_body_of_a_plain_type_changes_the_signature_digest() {
    assert_ne!(
        digest_of("struct P { var x: Int\n func id<T>(_ v: T) -> T { return v } }"),
        digest_of("struct P { var x: Int\n func id<T>(_ v: T) -> T { let w = v\n return w } }")
    );
}

#[test]
fn top_level_statements_become_one_main_item_after_the_declarations() {
    let found = items("print(1)\nfunc f() { }\nlet a = 2\nstruct P { var x: Int }\nprint(a)");
    let summary: Vec<(ItemKind, &str, bool)> = found
        .iter()
        .map(|i| (i.kind(), i.name(), i.is_top_level()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (ItemKind::Func, "f", false),
            (ItemKind::Struct, "P", false),
            (ItemKind::Func, TOP_LEVEL, true),
        ]
    );
}

#[test]
fn the_statements_keep_their_order_and_blocks_stay_together() {
    let found = items("let a = 1\nif a > 0 {\n  func inner() { }\n}\nprint(a)");
    let main = found.iter().find(|i| i.is_top_level()).unwrap();
    let words: Vec<String> = main
        .tokens()
        .iter()
        .filter_map(|t| match t.token() {
            Token::Ident(w) => Some(w.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        words,
        [
            "func", TOP_LEVEL, "let", "a", "if", "a", "func", "inner", "print", "a"
        ]
    );
}

#[test]
fn an_import_line_is_dropped() {
    let found = items("import Swift\nprint(1)");
    let main = found.iter().find(|i| i.is_top_level()).unwrap();
    assert!(
        !main
            .tokens()
            .iter()
            .any(|t| matches!(t.token(), Token::Ident(w) if w == "import" || w == "Swift"))
    );
}

#[test]
fn a_program_without_statements_has_no_top_level_item() {
    assert!(items("func main() { }").iter().all(|i| !i.is_top_level()));
}

#[test]
fn a_main_function_may_be_declared_next_to_top_level_statements() {
    let found = items("func main() { }\nprint(1)");
    let names: Vec<&str> = found.iter().map(|i| i.name()).collect();
    assert_eq!(names, ["main", TOP_LEVEL]);
}

#[test]
fn editing_a_top_level_statement_changes_the_main_item_and_the_digest() {
    let one = items("func f() { }\nprint(1)");
    let two = items("func f() { }\nprint(2)");
    assert_ne!(signature_digest(&one), signature_digest(&two));
    assert_eq!(one[0].hash(), two[0].hash());
}

#[test]
fn access_modifiers_and_ignorable_attributes_before_a_declaration_are_dropped() {
    let plain = items("struct S { var x: Int\n func f() { } }\nfunc g() { }");
    let noisy = items(
        "@inline(never)\npublic struct S {\n  private(set) var x: Int\n  public final func f() { }\n}\n@_eagerMove internal func g() { }",
    );
    let hashes = |found: &[Item]| found.iter().map(Item::hash).collect::<Vec<_>>();
    assert_eq!(hashes(&plain), hashes(&noisy));
}

#[test]
fn a_symbol_name_attribute_with_its_string_argument_is_dropped() {
    let plain = items("func start() { }\nfunc end() { }");
    let named =
        items("@_silgen_name(\"start\")\nfunc start() { }\n@_silgen_name(\"end\") func end() { }");
    let hashes = |found: &[Item]| found.iter().map(Item::hash).collect::<Vec<_>>();
    assert_eq!(hashes(&plain), hashes(&named));
}

#[test]
fn a_modifier_word_used_as_a_name_is_kept() {
    let found = items("var open = 1\nopen = 2");
    let main = found.iter().find(|i| i.is_top_level()).unwrap();
    let words = main
        .tokens()
        .iter()
        .filter(|t| matches!(t.token(), Token::Ident(w) if w == "open"))
        .count();
    assert_eq!(words, 2);
}

#[test]
fn an_attribute_with_a_meaning_is_not_dropped() {
    let found = items("func f(_ g: @autoclosure () -> Int) { }");
    assert!(
        found[0]
            .tokens()
            .iter()
            .any(|t| matches!(t.token(), Token::Ident(w) if w == "@autoclosure"))
    );
}

#[test]
fn an_extension_is_an_item_and_its_methods_are_items_of_the_extended_type() {
    let found = items(
        "struct S { var x: Int }\nextension S: P {\n  func f() { }\n  mutating func g() { }\n}",
    );
    let summary: Vec<(ItemKind, &str, Option<&str>)> = found
        .iter()
        .map(|i| (i.kind(), i.name(), i.owner()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (ItemKind::Struct, "S", None),
            (ItemKind::Extension, "extension S", None),
            (ItemKind::Method, "S.f", Some("S")),
            (ItemKind::Method, "S.g", Some("S")),
        ]
    );
}

#[test]
fn the_methods_of_an_extension_of_a_generic_type_are_generic_items() {
    let found = items(
        "extension Box {\n  func f() { }\n}\nstruct Box<T> { var v: T }\nstruct Plain { var v: Int }\nextension Plain {\n  func g() { }\n}",
    );
    let generic = |name: &str| {
        found
            .iter()
            .find(|i| i.name() == name)
            .unwrap()
            .is_generic()
    };
    assert!(generic("Box.f"));
    assert!(!generic("Plain.g"));
}

#[test]
fn editing_an_extension_method_body_changes_neither_the_extension_item_nor_the_digest() {
    let one = items("struct S { }\nextension S {\n  func f() -> Int { return 1 }\n}");
    let two = items("struct S { }\nextension S {\n  func f() -> Int { return 2 }\n}");
    assert_eq!(signature_digest(&one), signature_digest(&two));
    let extension = |found: &[Item]| {
        found
            .iter()
            .find(|i| i.kind() == ItemKind::Extension)
            .unwrap()
            .hash()
    };
    assert_eq!(extension(&one), extension(&two));
}
