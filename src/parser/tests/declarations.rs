use super::*;

#[test]
fn a_class_may_name_a_superclass() {
    let Decl::Struct(class) = try_parse("class B: A { var y: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert_eq!(class.superclass(), Some(&TypeRef::from("A")));
    assert_eq!(class.fields().len(), 1);
}

#[test]
fn a_var_member_of_an_optional_type_defaults_to_nil() {
    let Decl::Struct(class) =
        try_parse("class A { var next: A?\n weak var back: A?\n var hops: Int??\n var n: Int }")
            .unwrap()
    else {
        panic!("expected a class");
    };
    let defaults: Vec<bool> = class
        .fields()
        .iter()
        .map(|f| f.default().is_some_and(|d| d.kind() == &ExprKind::Nil))
        .collect();
    assert_eq!(defaults, [true, true, true, false]);
}

#[test]
fn a_let_member_of_an_optional_type_has_no_default() {
    let Decl::Struct(s) = try_parse("struct S { let a: Int?\n var b: [Int?] }").unwrap() else {
        panic!("expected a struct");
    };
    assert!(s.fields().iter().all(|f| f.default().is_none()));
}

#[test]
fn a_written_default_replaces_the_nil_default_of_an_optional_member() {
    let Decl::Struct(s) = try_parse("struct S { var a: Int? = 3 }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(
        s.fields()[0].default().map(|d| d.kind()),
        Some(&ExprKind::Int(3))
    );
}

#[test]
fn a_class_has_no_superclass_by_default() {
    let Decl::Struct(class) = try_parse("class A { var x: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert_eq!(class.superclass(), None);
}

#[test]
fn the_name_after_a_struct_is_a_conformance_and_never_a_superclass() {
    let Decl::Struct(s) = try_parse("struct S: A { var x: Int }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(s.superclass(), None);
    assert_eq!(s.conformances(), ["A"]);
}

#[test]
fn override_marks_an_initializer_as_overriding() {
    let Decl::Func(f) = try_parse("override init(x: Int) { }").unwrap() else {
        panic!("expected a function");
    };
    assert!(f.is_init() && f.is_override());
    assert_eq!(f.params().len(), 1);
}

#[test]
fn nonmutating_marks_a_function_that_does_not_change_its_value() {
    assert!(!func("nonmutating func f() { }").is_mutating());
    assert!(func("mutating func f() { }").is_mutating());
    assert!(try_parse("nonmutating f() { }").is_err());
}

#[test]
fn override_marks_a_function_as_overriding() {
    let f = func("override func f() { }");
    assert!(f.is_override());
    assert!(!func("func f() { }").is_override());
}

#[test]
fn override_must_be_followed_by_func_or_init() {
    assert!(try_parse("override var x: Int").is_err());
    assert!(try_parse("override class C { }").is_err());
}

#[test]
fn unowned_marks_a_class_member() {
    let Decl::Struct(class) = try_parse("class C { unowned var p: P\n var n: Int }").unwrap()
    else {
        panic!("expected a class");
    };
    assert!(class.fields()[0].is_unowned());
    assert!(!class.fields()[1].is_unowned());
}

#[test]
fn weak_marks_a_class_member() {
    let Decl::Struct(class) = try_parse("class C { weak var p: P?\n var n: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert!(class.fields()[0].is_weak());
    assert!(!class.fields()[1].is_weak());
}

#[test]
fn weak_is_rejected_in_a_struct() {
    assert!(try_parse("struct S { weak var p: P? }").is_err());
}

#[test]
fn weak_and_unowned_cannot_be_combined() {
    assert!(try_parse("class C { weak unowned var p: P? }").is_err());
    assert!(try_parse("class C { unowned weak var p: P? }").is_err());
}

#[test]
fn unowned_is_accepted_in_a_struct_with_or_without_a_safety_marker() {
    assert!(try_parse("struct S { unowned var p: P }").is_ok());
    assert!(try_parse("struct S { unowned(unsafe) var p: P? }").is_ok());
    assert!(try_parse("struct S { unowned(maybe) var p: P }").is_err());
}

#[test]
fn unowned_must_be_followed_by_var_or_let() {
    assert!(try_parse("class C { unowned p: P }").is_err());
}

#[test]
fn deinit_declares_a_member_without_parameters() {
    let f = func("deinit { print(1) }");
    assert!(f.is_deinit());
    assert_eq!(f.name(), "deinit");
    assert!(f.params().is_empty());
    assert!(!func("func f() { }").is_deinit());
}

#[test]
fn deinit_cannot_take_parameters() {
    assert!(try_parse("deinit(x: Int) { }").is_err());
}

#[test]
fn deinit_cannot_be_used_as_a_name() {
    assert!(try_parse("func f() { let deinit = 1 }").is_err());
}

#[test]
fn super_init_parses_as_a_member_call_on_super() {
    let e = expr("super.init(x: 1)");
    let ExprKind::MemberCall { base, name, args } = e.kind() else {
        panic!("expected a member call");
    };
    assert_eq!(base.kind(), &ExprKind::Ident("super".to_string()));
    assert_eq!(name, "init");
    assert_eq!(args.len(), 1);
}

#[test]
fn init_after_a_dot_on_any_value_is_a_member_call_for_the_checker_to_judge() {
    let e = expr("a.init()");
    assert!(matches!(e.kind(), ExprKind::MemberCall { name, .. } if name == "init"));
}

#[test]
fn a_subscript_with_several_arguments_or_a_label_indexes_with_a_tuple() {
    let ExprKind::Index { index, .. } = expr("g[1, at: 2]").into_kind() else {
        panic!("expected an index");
    };
    let ExprKind::Tuple(items, labels) = index.kind() else {
        panic!("expected a tuple of arguments");
    };
    assert_eq!(items.len(), 2);
    assert_eq!(labels, &[None, Some("at".to_string())]);
    let ExprKind::Index { index, .. } = expr("g[at: 2]").into_kind() else {
        panic!("expected an index");
    };
    assert!(matches!(index.kind(), ExprKind::Tuple(items, _) if items.len() == 1));
}

#[test]
fn a_subscript_with_one_unlabeled_argument_keeps_it_as_the_index() {
    let ExprKind::Index { index, .. } = expr("g[1]").into_kind() else {
        panic!("expected an index");
    };
    assert_eq!(*index, ex(ExprKind::Int(1)));
}

#[test]
fn a_type_followed_by_dot_type_is_a_metatype() {
    let found = func("func f(_ a: T.Type, _ b: [Int].Type?, _ c: Outer.Inner.Type) { }");
    let shown: Vec<String> = found
        .params()
        .iter()
        .map(|p| format!("{:?}", p.ty()))
        .collect();
    assert!(
        shown[0].contains("$Meta") && shown[0].contains("\"T\""),
        "{shown:?}"
    );
    assert!(
        shown[1].contains("Optional") && shown[1].contains("$Meta"),
        "{shown:?}"
    );
    assert!(
        shown[2].contains("$Meta") && shown[2].contains("Outer.Inner"),
        "{shown:?}"
    );
}

#[test]
fn an_associated_type_may_have_requirements() {
    let p = protocol(
        "protocol Box {\n  associatedtype Item: Equatable & Shape\n  associatedtype Plain\n  associatedtype Other: Shape\n}",
    );
    assert_eq!(p.associated(), ["Item", "Plain", "Other"]);
    assert_eq!(
        p.associated_bounds(),
        [
            vec!["Equatable".to_string(), "Shape".to_string()],
            Vec::<String>::new(),
            vec!["Shape".to_string()],
        ]
    );
}

#[test]
fn the_empty_parentheses_are_the_void_type_and_the_unit_value() {
    assert_eq!(
        func("func f(_ d: ()) -> () { }").params()[0].ty(),
        &TypeRef::from("Void")
    );
    assert_eq!(
        func("func f() -> () { }").ret(),
        Some(&TypeRef::from("Void"))
    );
    assert_eq!(expr("()"), ex(ExprKind::Tuple(Vec::new(), Vec::new())));
}

#[test]
fn a_function_type_may_take_or_return_the_empty_tuple() {
    let found = func("func f(_ g: (Int) -> (), _ h: () -> ()) { }");
    let params = found.params();
    assert_eq!(
        params[0].ty(),
        &TypeRef::new(
            "->".to_string(),
            vec![TypeRef::from("Int"), TypeRef::from("Void")]
        )
    );
    assert_eq!(
        params[1].ty(),
        &TypeRef::new("->".to_string(), vec![TypeRef::from("Void")])
    );
}

#[test]
fn the_empty_tuple_may_be_a_type_argument() {
    let found = func("func f(_ h: Holder<()>) { }");
    assert_eq!(
        found.params()[0].ty(),
        &TypeRef::new("Holder".to_string(), vec![TypeRef::from("Void")])
    );
}

#[test]
fn a_type_alias_names_a_type() {
    let Decl::Alias(alias) = try_parse("typealias Interval = (lo: Int, hi: Int)").unwrap() else {
        panic!("expected an alias");
    };
    assert_eq!(alias.name(), "Interval");
    assert!(alias.generics().is_empty());
    assert_eq!(alias.target().args().len(), 2);
}

#[test]
fn a_type_alias_may_take_type_parameters_and_name_a_function_type() {
    let Decl::Alias(pair) = try_parse("typealias Pair<T> = (T, T)").unwrap() else {
        panic!("expected an alias");
    };
    assert_eq!(pair.generics(), ["T"]);
    let Decl::Alias(callback) = try_parse("typealias Callback<T> = (T) -> ()").unwrap() else {
        panic!("expected an alias");
    };
    assert_eq!(callback.target().name(), "->");
    let Decl::Alias(boxed) = try_parse("typealias IntBox = Box<Int>").unwrap() else {
        panic!("expected an alias");
    };
    assert_eq!(
        boxed.target(),
        &TypeRef::new("Box".to_string(), vec![TypeRef::from("Int")])
    );
}

#[test]
fn a_type_alias_cannot_constrain_its_type_parameters() {
    assert!(try_parse("typealias Pair<T: Shape> = (T, T)").is_err());
    assert!(try_parse("typealias Broken").is_err());
}

#[test]
fn parameters_without_a_label_are_marked_by_an_underscore() {
    assert_eq!(
        func("func f(_ a: Int) { }").params(),
        vec![param(None, "a", "Int")]
    );
}

#[test]
fn a_parameter_name_doubles_as_its_label_unless_renamed() {
    assert_eq!(
        func("func f(a: Int, outer inner: Bool) { }").params(),
        vec![
            param(Some("a"), "a", "Int"),
            param(Some("outer"), "inner", "Bool")
        ]
    );
}

#[test]
fn a_declaration_is_known_by_its_name() {
    assert_eq!(try_parse("func f() { }").unwrap().name(), "f");
    assert_eq!(try_parse("struct P { }").unwrap().name(), "P");
}

#[test]
fn a_class_declaration_is_a_struct_declaration_marked_as_a_class() {
    let Decl::Struct(class) = try_parse("class C { var x: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert!(class.is_class());
    assert_eq!(class.fields().len(), 1);
    let Decl::Struct(plain) = try_parse("struct C { var x: Int }").unwrap() else {
        panic!("expected a struct");
    };
    assert!(!plain.is_class());
}

#[test]
fn a_function_is_neither_mutating_nor_an_initializer_by_default() {
    let f = func("func f() { }");
    assert!(!f.is_mutating());
    assert!(!f.is_init());
    assert_eq!(f.owner(), None);
}

#[test]
fn mutating_marks_a_function_as_mutating() {
    let f = func("mutating func f() { }");
    assert!(f.is_mutating());
    assert_eq!(f.name(), "f");
}

#[test]
fn an_initializer_is_a_function_named_init_without_a_result() {
    let f = func("init(x: Int, y: Int) { self.x = x }");
    assert!(f.is_init());
    assert_eq!(f.name(), "init");
    assert_eq!(f.params().len(), 2);
    assert_eq!(f.ret(), None);
    assert_eq!(f.body().len(), 1);
}

#[test]
fn an_initializer_records_the_type_parameters_it_declares() {
    assert_eq!(func("init<T>(x: T) { }").generics(), ["T"]);
}

#[test]
fn mutating_must_be_followed_by_func() {
    assert!(try_parse("mutating init() { }").is_err());
}

#[test]
fn giving_a_function_an_owner_qualifies_its_name() {
    let f = func("func bump() { }").with_owner("Counter");
    assert_eq!(f.owner(), Some("Counter"));
    assert_eq!(f.name(), "Counter.bump");
}

#[test]
fn a_signature_parse_of_an_initializer_skips_its_body() {
    let Decl::Func(f) = parse_signature(&lex("init(x: Int) { self.x = x }").unwrap()).unwrap()
    else {
        panic!("expected a func");
    };
    assert!(f.is_init());
    assert!(f.body().is_empty());
}

#[test]
fn init_and_mutating_cannot_be_used_as_names() {
    assert!(try_parse("func f() { let init = 1 }").is_err());
    assert!(try_parse("func f() { let mutating = 1 }").is_err());
}

#[test]
fn a_function_remembers_the_line_it_starts_on() {
    assert_eq!(func("\n\nfunc f() { }").line(), 3);
}

#[test]
fn a_struct_remembers_the_line_it_starts_on() {
    let Decl::Struct(s) = try_parse("\nstruct P { }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(s.line(), 2);
}

#[test]
fn a_return_type_is_optional() {
    assert_eq!(func("func f() { }").ret(), None);
    assert_eq!(
        func("func f() -> Int { return 1 }").ret(),
        Some(&TypeRef::from("Int"))
    );
}

#[test]
fn struct_fields_remember_whether_they_are_mutable() {
    let Decl::Struct(s) = try_parse("struct P { var x: Int; let y: Bool }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(s.name(), "P");
    assert_eq!(
        s.fields(),
        vec![field("x", true, "Int"), field("y", false, "Bool")]
    );
}

#[test]
fn struct_fields_may_be_separated_by_newlines() {
    let Decl::Struct(s) = try_parse("struct P {\n var x: Int\n var y: Int\n}").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(s.fields().len(), 2);
}

#[test]
fn declarations_may_omit_the_type_or_the_initializer() {
    assert_eq!(
        body("var a = 1\nlet b: Int = 2\nvar c: Int"),
        vec![
            declare("a", true, None, Some(int(1))),
            declare("b", false, Some("Int"), Some(int(2))),
            declare("c", true, Some("Int"), None),
        ]
    );
}

fn protocol(src: &str) -> ProtocolDecl {
    match try_parse(src).unwrap() {
        Decl::Protocol(p) => p,
        other => panic!("expected a protocol, got {other:?}"),
    }
}

#[test]
fn a_protocol_lists_method_requirements_without_bodies() {
    let p = protocol(
        "protocol Shape {\n  func area() -> Int\n  mutating func grow(by: Int)\n  func same(_ other: Self) -> Bool\n}",
    );
    assert_eq!(p.name(), "Shape");
    let names: Vec<&str> = p.requirements().iter().map(|r| r.name()).collect();
    assert_eq!(names, ["area", "grow", "same"]);
    assert!(!p.requirements()[0].is_mutating());
    assert!(p.requirements()[1].is_mutating());
    assert_eq!(p.requirements()[0].ret(), Some(&TypeRef::from("Int")));
    assert_eq!(p.requirements()[2].params()[0].ty(), &TypeRef::from("Self"));
}

#[test]
fn an_empty_protocol_is_allowed() {
    assert!(protocol("protocol Marker { }").requirements().is_empty());
}

#[test]
fn a_protocol_requirement_cannot_have_a_body() {
    assert!(try_parse("protocol P {\n  func f() { }\n}").is_err());
}

#[test]
fn a_type_lists_the_protocols_it_conforms_to() {
    let Decl::Struct(s) = try_parse("struct S: P, Q { var x: Int }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(s.conformances(), ["P", "Q"]);
    assert_eq!(s.superclass(), None);
    let Decl::Enum(e) = try_parse("enum E: P { case a }").unwrap() else {
        panic!("expected an enum");
    };
    assert_eq!(e.conformances(), ["P"]);
}

#[test]
fn the_first_name_after_a_class_is_its_superclass_and_the_rest_are_protocols() {
    let Decl::Struct(c) = try_parse("class C: Base, P { var x: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert_eq!(c.superclass(), Some(&TypeRef::from("Base")));
    assert_eq!(c.conformances(), ["P"]);
}

#[test]
fn type_parameters_may_be_constrained_by_protocols() {
    let f = func("func f<T: P & Q, U>(_ x: T, _ y: U) { }");
    assert_eq!(f.generics(), ["T", "U"]);
    assert_eq!(f.bound(0), ["P", "Q"]);
    assert!(f.bound(1).is_empty());
    let Decl::Struct(s) = try_parse("struct Box<T: P> { var v: T }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(s.bound(0), ["P"]);
    let Decl::Enum(e) = try_parse("enum Opt<T: P> { case none }").unwrap() else {
        panic!("expected an enum");
    };
    assert_eq!(e.bound(0), ["P"]);
}

#[test]
fn a_protocol_may_require_initializers() {
    let p = protocol("protocol P {\n  init()\n  init(n: Int, _ s: String)\n  func f()\n}");
    let names: Vec<&str> = p.requirements().iter().map(FuncDecl::name).collect();
    assert_eq!(names, ["init()", "init(n:Int,_:String)", "f"]);
    assert!(p.requirements()[0].is_init());
    assert!(!p.requirements()[2].is_init());
}

#[test]
fn a_protocol_initializer_requirement_has_no_body() {
    assert!(try_parse("protocol P {\n  init() { }\n}").is_err());
}

#[test]
fn a_protocol_declares_associated_types() {
    let p = protocol(
        "protocol Container {\n  associatedtype Item\n  associatedtype Index\n  func first() -> Item\n}",
    );
    assert_eq!(p.associated(), ["Item", "Index"]);
    assert_eq!(p.requirements().len(), 1);
    assert_eq!(p.requirements()[0].ret(), Some(&TypeRef::from("Item")));
}

#[test]
fn a_type_binds_associated_types_with_typealias() {
    let Decl::Struct(s) =
        try_parse("struct S: Container {\n  typealias Item = Int\n  var v: Int\n}").unwrap()
    else {
        panic!("expected a struct");
    };
    assert_eq!(s.aliases(), [("Item".to_string(), TypeRef::from("Int"))]);
    assert_eq!(s.fields().len(), 1);
    let Decl::Enum(e) =
        try_parse("enum E: Container {\n  typealias Item = Bool\n  case a\n}").unwrap()
    else {
        panic!("expected an enum");
    };
    assert_eq!(e.aliases(), [("Item".to_string(), TypeRef::from("Bool"))]);
    assert_eq!(e.cases().len(), 1);
}

#[test]
fn a_type_may_name_the_associated_type_of_a_type_parameter() {
    let f = func("func head<C: Container>(_ c: C) -> C.Item { }");
    assert_eq!(f.ret(), Some(&TypeRef::from("C.Item")));
    let optional = func("func head<C: Container>(_ c: C) -> C.Item? { }");
    assert_eq!(
        optional.ret(),
        Some(&TypeRef::new(
            "Optional".to_string(),
            vec![TypeRef::from("C.Item")]
        ))
    );
}

#[test]
fn a_class_may_inherit_from_an_instance_of_a_generic_class() {
    let Decl::Struct(c) = try_parse("class D<T>: Base<T>, P { var x: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert_eq!(c.generics(), ["T"]);
    assert_eq!(
        c.superclass(),
        Some(&TypeRef::new("Base".to_string(), vec![TypeRef::from("T")]))
    );
    assert_eq!(c.conformances(), ["P"]);
    let Decl::Struct(e) = try_parse("class E: Base<Int> { var x: Int }").unwrap() else {
        panic!("expected a class");
    };
    assert_eq!(
        e.superclass(),
        Some(&TypeRef::new(
            "Base".to_string(),
            vec![TypeRef::from("Int")]
        ))
    );
}

#[test]
fn an_enum_case_may_label_its_payload_values() {
    let Decl::Enum(e) =
            try_parse("enum S { case rect(width: Int, height: Int)\ncase tag(Int, name: String)\ncase plain(Int) }")
                .unwrap()
        else {
            panic!("expected an enum");
        };
    assert_eq!(
        e.cases()[0].labels(),
        [Some("width".to_string()), Some("height".to_string())]
    );
    assert_eq!(e.cases()[1].labels(), [None, Some("name".to_string())]);
    assert_eq!(e.cases()[2].labels(), [None]);
    assert_eq!(
        e.cases()[1].payload(),
        [TypeRef::from("Int"), TypeRef::from("String")]
    );
}

#[test]
fn a_pattern_may_repeat_the_labels_of_the_payload() {
    let stmts = body(
        "switch s {\ncase .rect(width: let w, height: _):\nprint(1)\ncase .tag(let a, let b):\nprint(2)\ndefault:\nprint(3)\n}",
    );
    let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
        panic!("expected a switch");
    };
    let CaseLabel::Patterns(first) = cases[0].label() else {
        panic!("expected patterns");
    };
    assert_eq!(
        first[0].labels(),
        [Some("width".to_string()), Some("height".to_string())]
    );
    assert_eq!(
        first[0].bindings(),
        Some(&[Some("w".to_string()), None][..])
    );
    let CaseLabel::Patterns(second) = cases[1].label() else {
        panic!("expected patterns");
    };
    assert_eq!(second[0].labels(), [None, None]);
}

#[test]
fn keywords_cannot_be_used_as_names() {
    assert!(try_parse("func f() { let while = 1 }").is_err());
}

#[test]
fn boolean_literals_cannot_be_used_as_names() {
    assert!(try_parse("func f() { let false = 1 }").is_err());
    assert!(try_parse("func f() { let true = 1 }").is_err());
}

#[test]
fn a_signature_parse_ignores_the_body() {
    let decl =
        parse_signature(&lex("func f(a: Int) -> Bool { this is not code }").unwrap()).unwrap();
    match decl {
        Decl::Func(f) => {
            assert_eq!(f.name(), "f");
            assert_eq!(f.params().len(), 1);
            assert_eq!(f.ret(), Some(&TypeRef::from("Bool")));
            assert!(f.body().is_empty());
        }
        other => panic!("expected a func, got {other:?}"),
    }
}

#[test]
fn a_signature_parse_of_a_struct_keeps_its_fields() {
    let decl = parse_signature(&lex("struct P { var x: Int }").unwrap()).unwrap();
    assert_eq!(
        decl,
        parse_item(&lex("struct P { var x: Int }").unwrap()).unwrap()
    );
}

#[test]
fn an_enum_lists_its_cases_across_case_lines() {
    let decl = try_parse("enum Color {\n  case red, green\n  case blue\n}").unwrap();
    assert_eq!(
        decl,
        Decl::Enum(EnumDecl::new(
            1,
            "Color".to_string(),
            vec![
                EnumCaseDecl::new("red".into(), vec![]),
                EnumCaseDecl::new("green".into(), vec![]),
                EnumCaseDecl::new("blue".into(), vec![]),
            ]
        ))
    );
}

#[test]
fn an_enum_body_accepts_only_cases() {
    assert!(try_parse("enum Color { var x: Int }").is_err());
}

#[test]
fn enum_cases_may_carry_payload_types() {
    let decl = try_parse("enum Shape { case circle(Int), rect(Int, Int), none }").unwrap();
    let Decl::Enum(shape) = decl else {
        panic!("expected an enum");
    };
    assert!(shape.has_payload());
    assert_eq!(
        shape.cases()[1].payload(),
        [TypeRef::from("Int"), TypeRef::from("Int")]
    );
    assert!(shape.cases()[2].payload().is_empty());
}

#[test]
fn a_pattern_binds_payload_values_or_ignores_them() {
    let stmts = body("switch s {\ncase .rect(let w, _):\nprint(w)\ndefault:\nprint(0)\n}");
    let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
        panic!("expected a switch");
    };
    let CaseLabel::Patterns(patterns) = cases[0].label() else {
        panic!("expected patterns");
    };
    assert_eq!(
        patterns[0].bindings(),
        Some(&[Some("w".to_string()), None][..])
    );
}

#[test]
fn calling_a_member_parses_as_a_member_call() {
    let call = expr("Shape.circle(5)");
    let ExprKind::MemberCall { name, args, .. } = call.kind() else {
        panic!("expected a member call");
    };
    assert_eq!(name, "circle");
    assert_eq!(args.len(), 1);
}

#[test]
fn declarations_list_their_type_parameters() {
    assert_eq!(
        func("func id<T, U>(_ x: T) -> T { return x }").generics(),
        ["T", "U"]
    );
    let Decl::Struct(boxed) = try_parse("struct Box<T> { var value: T }").unwrap() else {
        panic!("expected a struct");
    };
    assert_eq!(boxed.generics(), ["T"]);
    let Decl::Enum(maybe) = try_parse("enum Maybe<T> { case some(T), none }").unwrap() else {
        panic!("expected an enum");
    };
    assert_eq!(maybe.generics(), ["T"]);
}

#[test]
fn a_duplicate_type_parameter_is_an_error() {
    assert!(try_parse("func f<T, T>() { }").is_err());
}

#[test]
fn a_keyword_may_label_an_argument_and_a_parameter() {
    assert_eq!(
        func("func f(while p: Int) { }").params(),
        vec![param(Some("while"), "p", "Int")]
    );
    let call = expr("xs.prefix(while: f)");
    let ExprKind::MemberCall { args, .. } = call.kind() else {
        panic!("expected a method call");
    };
    assert_eq!(args[0].label(), Some("while"));
}

#[test]
fn a_parameter_may_be_an_underscore_with_only_a_type() {
    let decl = func("func f(_: Int, _ x: Int, _: Bool) { }");
    let names: Vec<&str> = decl.params().iter().map(|p| p.name()).collect();
    assert_eq!(names, ["$unnamed0", "x", "$unnamed2"]);
    assert!(decl.params().iter().all(|p| p.label().is_none()));
}

#[test]
fn several_names_in_one_declaration_share_the_type_that_follows_them() {
    let stmts = body("var a, b: Int\nlet c = 1, d = 2");
    let shown: Vec<(String, Option<String>, bool)> = stmts
        .iter()
        .map(|s| match s.kind() {
            StmtKind::Let { name, ty, init, .. } => (
                name.clone(),
                ty.as_ref().map(|t| t.to_string()),
                init.is_some(),
            ),
            other => panic!("expected a declaration, found {other:?}"),
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            ("a".to_string(), Some("Int".to_string()), false),
            ("b".to_string(), Some("Int".to_string()), false),
            ("c".to_string(), None, true),
            ("d".to_string(), None, true),
        ]
    );
}

#[test]
fn a_struct_declares_several_members_with_one_type() {
    let Decl::Struct(decl) = try_parse("struct P { var x, y: Int\n let z: Bool }").unwrap() else {
        panic!("expected a struct");
    };
    let names: Vec<&str> = decl.fields().iter().map(|f| f.name()).collect();
    assert_eq!(names, ["x", "y", "z"]);
}

#[test]
fn an_inout_parameter_and_an_ampersand_argument_are_parsed() {
    let decl = func("func f(_ a: inout Int, b: Int) { }");
    let flags: Vec<bool> = decl.params().iter().map(|p| p.is_inout()).collect();
    assert_eq!(flags, [true, false]);
    assert_eq!(decl.params()[0].ty().to_string(), "Int");
    let call = expr("f(&x, y)");
    let ExprKind::Call { args, .. } = call.kind() else {
        panic!("expected a call");
    };
    assert!(matches!(args[0].value().kind(), ExprKind::InOut(_)));
    assert!(matches!(args[1].value().kind(), ExprKind::Ident(_)));
}

#[test]
fn a_function_type_may_throw() {
    let f = func("func run(_ f: () throws -> Int, _ g: (Int, Int) throws -> ()) { }");
    let names: Vec<&str> = f.params().iter().map(|p| p.ty().name()).collect();
    assert_eq!(names, ["->throws", "->throws"]);
    assert_eq!(f.params()[0].ty().args().len(), 1);
    assert_eq!(f.params()[1].ty().args().len(), 3);
}

#[test]
fn an_initializer_may_throw() {
    let throwing = func("init(v: Int) throws { }");
    let plain = func("init(v: Int) { }");
    assert!(throwing.is_init() && throwing.is_throwing());
    assert!(plain.is_init() && !plain.is_throwing());
}

#[test]
fn an_initializer_may_be_failable() {
    let failable = func("init?(v: Int) { }");
    let plain = func("init(v: Int) { }");
    assert!(failable.is_init() && failable.is_failable());
    assert!(!plain.is_failable());
}
