use super::*;

#[test]
fn an_optional_var_member_may_be_left_out_of_the_memberwise_initializer() {
    check_all(
            "class Node {\n  var value: Int\n  var next: Node?\n  weak var back: Node?\n}\nstruct P { var x: Int?\n var y: Int }\nfunc main() {\n  let n = Node(value: 1)\n  let m = Node(value: 2, next: n)\n  let p = P(y: 3)\n  let q = P(x: 1, y: 2)\n}",
        )
        .unwrap();
}

#[test]
fn an_optional_let_member_must_be_given_to_the_memberwise_initializer() {
    let (line, message) =
        rejected_at("struct P { let x: Int?\n var y: Int }\nfunc main() {\n  let p = P(y: 3)\n}");
    assert_eq!(line, 4);
    assert!(message.contains("takes 2 member(s)"), "{message}");
}

#[test]
fn an_optional_var_member_of_a_generic_type_is_inferred_without_its_value() {
    check_all(
            "class Box<T> {\n  var value: T\n  var next: Box<T>?\n}\nclass Cell<T> {\n  var next: Cell<T>?\n  var value: T\n}\nfunc main() {\n  let a = Box(value: 1)\n  let b = Box(value: 2, next: a)\n  let c = Cell(value: \"s\")\n}",
        )
        .unwrap();
}

#[test]
fn an_optional_var_member_of_a_generic_type_only_taking_its_own_type_cannot_be_inferred() {
    let (line, _) =
        rejected_at("class Box<T> {\n  var next: Box<T>?\n}\nfunc main() {\n  let a = Box()\n}");
    assert_eq!(line, 5);
}

fn bags(rest: &str) -> String {
    format!("{BAGS}{rest}")
}

#[test]
fn a_same_type_requirement_on_an_associated_type_makes_it_that_type() {
    let funcs = check_all(&bags(
            "func f<H: Holder>(_ h: H, _ x: H.Item) -> Int where H.Item == Int {\nreturn x + 1\n}\nfunc main() {\nprint(f(IntBag(), 3))\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "f"));
}

#[test]
fn a_same_type_requirement_must_hold_for_the_type_argument() {
    let (line, message) = rejected_at(&bags(
        "func f<H: Holder>(_ h: H, _ x: H.Item) -> Int where H.Item == Int {\nreturn x + 1\n}\nfunc main() {\nprint(f(TextBag(), 3))\n}",
    ));
    assert_eq!(line, 9);
    assert!(message.contains("associated type"), "{message}");
}

#[test]
fn a_conformance_requirement_on_an_associated_type_enables_its_operators() {
    let funcs = check_all(&bags(
            "func same<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Bool where H.Item: Equatable {\nreturn x == y\n}\nfunc main() {\nprint(same(IntBag(), 1, 1))\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "same"));
}

#[test]
fn a_conformance_requirement_on_an_associated_type_must_hold_for_the_type_argument() {
    let (_, message) = rejected_at(&bags(
        "struct Plain { var n: Int }\nstruct PlainBag: Holder { typealias Item = Plain }\nfunc same<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Bool where H.Item: Equatable {\nreturn x == y\n}\nfunc main() {\nprint(same(PlainBag(), Plain(n: 1), Plain(n: 1)))\n}",
    ));
    assert!(message.contains("Equatable"), "{message}");
}

#[test]
fn without_the_requirement_an_associated_type_has_no_operators() {
    let (_, message) = rejected_at(&bags(
        "func same<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Bool {\nreturn x == y\n}\nfunc main() { }",
    ));
    assert!(
        message.contains("Equatable") || message.contains("constraint"),
        "{message}"
    );
}

#[test]
fn two_associated_types_may_be_required_to_be_the_same() {
    let funcs = check_all(&bags(
            "func both<A: Holder, B: Holder>(_ a: A, _ b: B, _ x: A.Item, _ y: B.Item) -> Bool where A.Item == B.Item, A.Item: Equatable {\nreturn x == y\n}\nfunc main() {\nprint(both(IntBag(), IntBag(), 1, 1))\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "both"));
}

#[test]
fn an_associated_type_of_an_associated_type_may_be_constrained() {
    let funcs = check_all(&bags(
            "protocol Wrap { associatedtype Inner: Holder }\nstruct W: Wrap { typealias Inner = IntBag }\nfunc f<T: Wrap>(_ w: T, _ x: T.Inner.Item) -> Int where T.Inner.Item == Int {\nreturn x\n}\nfunc main() {\nprint(f(W(), 2))\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "f"));
}

#[test]
fn a_nested_type_is_named_through_its_owner_and_inside_it() {
    let funcs = check_all(
            "struct Outer {\nstruct Inner { var x: Int }\nvar i: Inner\n}\nfunc main() {\nlet o = Outer(i: Outer.Inner(x: 1))\nlet j: Outer.Inner = o.i\nprint(j.x)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_nested_type_is_not_visible_outside_its_owner_by_its_short_name() {
    let (_, message) = rejected_at(
        "struct Outer {\nstruct Inner { var x: Int }\nvar i: Inner\n}\nfunc main() {\nlet j = Inner(x: 1)\nprint(j.x)\n}",
    );
    assert!(message.contains("Inner"), "{message}");
}

#[test]
fn a_nested_enum_has_cases_that_are_named_through_the_owner() {
    let funcs = check_all(
            "struct Outer {\nenum Mode { case fast\ncase slow }\nvar m: Mode\n}\nfunc main() {\nlet o = Outer(m: .fast)\nlet p = Outer(m: Outer.Mode.slow)\nswitch o.m {\ncase .fast: print(1)\ncase .slow: print(2)\n}\nprint(p.m == Outer.Mode.slow)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn types_nested_in_each_other_and_in_an_extension_are_found() {
    let funcs = check_all(
            "struct A {\nstruct B {\nstruct C { var n: Int }\nvar c: C\n}\nvar b: B\n}\nextension A {\nstruct D { var d: B }\n}\nfunc main() {\nlet a = A(b: A.B(c: A.B.C(n: 5)))\nlet d = A.D(d: a.b)\nprint(d.d.c.n)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_nested_type_hides_a_top_level_type_of_the_same_name_inside_its_owner() {
    let funcs = check_all(
            "struct Item { var top: Int }\nstruct Bag {\nstruct Item { var inner: Int }\nvar item: Item\n}\nfunc main() {\nlet b = Bag(item: Bag.Item(inner: 1))\nlet t = Item(top: 2)\nprint(b.item.inner + t.top)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_type_declared_in_a_function_is_local_to_it() {
    let funcs = check_all(
            "func work() -> Int {\nstruct Point { var x: Int }\nenum Axis { case h\ncase v }\nlet p = Point(x: 4)\nlet a = Axis.h\nif a == .h { return p.x }\nreturn 0\n}\nfunc main() {\nprint(work())\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "work"));
    let (_, message) = rejected_at(
        "func work() {\nstruct Point { var x: Int }\nprint(Point(x: 1).x)\n}\nfunc main() {\nlet p = Point(x: 1)\nprint(p.x)\n}",
    );
    assert!(message.contains("Point"), "{message}");
}

#[test]
fn a_type_nested_in_a_generic_type_takes_the_type_parameters_of_its_owner() {
    let funcs = check_all(
            "struct Box<T> {\nstruct Tag { var n: T }\nvar v: T\nvar t: Tag\n}\nfunc main() {\nlet b = Box<Int>(v: 1, t: Box<Int>.Tag(n: 2))\nprint(b.t.n)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
    let (_, message) = rejected_at(
        "struct Box<T> {\nstruct Tag { var n: Int }\nvar v: T\n}\nfunc main() {\nlet t = Box.Tag(n: 2)\nprint(t.n)\n}",
    );
    assert!(
        message.contains("Tag") || message.contains("type argument"),
        "{message}"
    );
}

#[test]
fn the_empty_tuple_is_a_type_and_a_value_everywhere() {
    let funcs = check_all(
            "struct S { var d: ()\nvar n: Int }\nclass H<E> { }\nfunc take(_ d: ()) { }\nfunc give() -> () { return () }\nfunc pass() -> Void { return give() }\nfunc main() {\nvar x = ()\nx = ()\nlet u: Void = x\ntake(u)\ntake(())\nlet s = S(d: (), n: 1)\nlet h = H<()>()\nlet h2: H<Void> = h\nlet g: (Int) -> () = { (n: Int) in print(n) }\ng(1)\nprint(s.n)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_function_that_returns_the_empty_tuple_cannot_return_another_value() {
    let (line, _) = rejected_at("func f() -> () {\nreturn 1\n}\nfunc main() { }");
    assert_eq!(line, 2);
}

#[test]
fn the_empty_tuple_is_not_an_integer() {
    let (_, message) = rejected_at("func main() {\nlet x: Int = ()\n}");
    assert!(message.contains("expected Int"), "{message}");
}

#[test]
fn a_top_level_type_alias_names_a_type_in_every_position() {
    let funcs = check_all(
            "typealias Interval = (lo: Int, hi: Int)\ntypealias Count = Int\ntypealias Callback = (Int) -> ()\nstruct Wrap { var span: Interval\nvar n: Count }\nfunc width(_ i: Interval) -> Count { return i.hi - i.lo }\nfunc main() {\nlet i: Interval = (lo: 1, hi: 5)\nlet w = Wrap(span: i, n: width(i))\nlet f: Callback = { (n: Int) in print(n) }\nf(w.n)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_generic_type_alias_substitutes_its_arguments() {
    let funcs = check_all(
            "typealias Pair<T> = (T, T)\ntypealias Maker<T, U> = (T) -> U\nstruct Box<T> { var v: T }\ntypealias IntBox = Box<Int>\ntypealias Boxed<T> = Box<Pair<T>>\nfunc swap<T>(_ p: Pair<T>) -> Pair<T> { return (p.1, p.0) }\nfunc main() {\nlet p: Pair<Int> = (1, 2)\nlet q = swap(p)\nlet f: Maker<Int, Bool> = { (n: Int) in n > 0 }\nlet b = IntBox(v: 3)\nlet c: Boxed<String> = Boxed<String>(v: (\"a\", \"b\"))\nprint(q.0)\nprint(f(1))\nprint(b.v)\nprint(c.v.1)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_type_alias_to_a_struct_or_an_enum_builds_values_of_it() {
    let funcs = check_all(
            "struct Point { var x: Int }\nenum Mode { case on\ncase off }\ntypealias P = Point\ntypealias M = Mode\nfunc main() {\nlet p = P(x: 1)\nlet m: M = M.on\nlet n = M.off\nswitch m {\ncase .on: print(p.x)\ncase .off: print(0)\n}\nprint(n == M.off)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_generic_type_alias_used_as_a_constructor_needs_its_type_arguments() {
    let (_, message) = rejected_at(
        "struct Box<T> { var v: T }\ntypealias B<T> = Box<T>\nfunc main() {\nlet b = B(v: 1)\n}",
    );
    assert!(message.contains("type arguments"), "{message}");
}

#[test]
fn a_type_alias_needs_the_right_number_of_type_arguments() {
    let (_, message) =
        rejected_at("typealias Pair<T> = (T, T)\nfunc f(_ p: Pair) { }\nfunc main() { }");
    assert!(message.contains("Pair"), "{message}");
}

#[test]
fn a_type_alias_cannot_refer_to_itself_or_to_a_name_in_use() {
    let (_, cycle) = rejected_at("typealias A = B\ntypealias B = A\nfunc main() { }");
    assert!(cycle.contains("itself"), "{cycle}");
    let (_, clash) = rejected_at("struct S { var x: Int }\ntypealias S = Int\nfunc main() { }");
    assert!(clash.contains("already"), "{clash}");
    let (_, twice) = rejected_at("typealias A = Int\ntypealias A = Bool\nfunc main() { }");
    assert!(twice.contains("duplicate"), "{twice}");
}

#[test]
fn a_type_alias_declared_in_a_function_is_local_to_it() {
    let funcs = check_all(
            "func work() -> Int {\ntypealias Pt = (x: Int, y: Int)\nlet p: Pt = (x: 1, y: 2)\nreturn p.x + p.y\n}\nfunc main() {\nprint(work())\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "work"));
    let (_, message) = rejected_at(
        "func work() {\ntypealias Pt = (Int, Int)\n}\nfunc main() {\nlet p: Pt = (1, 2)\n}",
    );
    assert!(message.contains("Pt"), "{message}");
}

#[test]
fn a_local_type_alias_may_name_a_local_type() {
    let funcs = check_all(
            "func work() -> Int {\nstruct Point { var x: Int }\ntypealias P = Point\nlet p = P(x: 4)\nreturn p.x\n}\nfunc main() {\nprint(work())\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "work"));
}

fn check_with_point(body: &str) -> Result<TFunc, CheckError> {
    check_all(&format!("{POINT}func main() {{\n{body}\n}}")).map(|mut funcs| funcs.remove(0))
}

#[test]
fn a_struct_is_built_and_read_through_its_members() {
    assert!(check_with_point("let p = P(x: 1, tag: 2)\nprint(p.x + p.tag)").is_ok());
}

#[test]
fn the_memberwise_initializer_needs_every_label_in_declaration_order() {
    for bad in [
        "P(tag: 2, x: 1)",
        "P(x: 1)",
        "P(1, 2)",
        "P(x: 1, tag: true)",
        "P(x: 1, tag: 2, z: 3)",
    ] {
        assert!(
            check_with_point(&format!("let p = {bad}")).is_err(),
            "{bad} should be rejected"
        );
    }
}

#[test]
fn reading_an_unknown_member_names_it() {
    let err = check_with_point("let p = P(x: 1, tag: 2)\nprint(p.nope)").unwrap_err();
    assert!(err.message().contains("nope"), "{}", err.message());
}

#[test]
fn a_member_can_only_be_read_from_a_struct() {
    assert!(check_main("let a = 1\nprint(a.x)").is_err());
}

#[test]
fn members_can_be_assigned_only_on_var_structs_and_var_fields() {
    assert!(check_with_point("var p = P(x: 1, tag: 2)\np.x = 3\np.x += 1").is_ok());
    assert!(check_with_point("let p = P(x: 1, tag: 2)\np.x = 3").is_err());
    assert!(check_with_point("var p = P(x: 1, tag: 2)\np.tag = 3").is_err());
    assert!(check_with_point("var p = P(x: 1, tag: 2)\np.x = true").is_err());
}

#[test]
fn a_struct_parameter_cannot_be_mutated() {
    assert!(check_all(&format!("{POINT}func f(_ p: P) {{ p.x = 1 }}")).is_err());
}

#[test]
fn structs_are_valid_parameter_result_and_annotation_types() {
    let src = format!(
        "{POINT}func f(_ p: P) -> P {{ return p }}\nfunc main() {{ let q: P = f(P(x: 1, tag: 2))\nprint(q.x) }}"
    );
    assert!(check_all(&src).is_ok());
}

#[test]
fn structs_can_be_compared_and_printed_as_a_whole() {
    assert!(check_with_point("let a = P(x: 1, tag: 2)\nprint(a == a)").is_ok());
    assert!(check_with_point("print(P(x: 1, tag: 2))").is_ok());
}

#[test]
fn a_struct_name_cannot_be_reused() {
    assert!(check_all("struct P { var x: Int }\nstruct P { var y: Int }").is_err());
    assert!(check_all("struct P { var x: Int }\nfunc P() { }").is_err());
}

#[test]
fn struct_fields_must_have_a_supported_type() {
    assert!(check_all("struct Q { var a: Int }\nstruct P { var q: Q }").is_ok());
    assert!(check_all("struct P { var a: Foo }").is_err());
    assert!(check_all("struct P { var a: Int; var a: Int }").is_err());
}

#[test]
fn calling_an_unknown_function_is_rejected_at_its_line() {
    let (line, message) = main_rejected_at("nope(1)");
    assert_eq!(line, 2);
    assert!(message.contains("nope"), "{message}");
}

#[test]
fn print_takes_values_then_the_separator_and_terminator_labels() {
    assert!(check_main("print()").is_ok());
    assert!(check_main("print(1, 2)").is_ok());
    assert!(check_main("print(1, separator: \"-\", terminator: \"\")").is_ok());
    assert!(check_main("print(x: 1)").is_err());
    assert!(check_main("print(separator: \"-\", 1)").is_err());
    assert!(check_main("print(1, terminator: \"a\", terminator: \"b\")").is_err());
}

#[test]
fn a_call_that_returns_void_gives_a_value_of_the_empty_tuple_type() {
    assert!(
        check_all("func f() { }\nfunc main() { let a = f()\nlet b: Void = a\nlet c: () = b }")
            .is_ok()
    );
    assert!(check_all("func f() { }\nfunc main() { let a: Int = f() }").is_err());
    assert!(check_all("func f() { }\nfunc main() { let a = f() + 1 }").is_err());
    assert!(check_main("let a = print(1)").is_err());
}

#[test]
fn an_expression_whose_value_is_unused_is_rejected() {
    assert!(check_main("1 + 2").is_err());
}

#[test]
fn a_value_of_a_type_parameter_can_only_be_passed_around() {
    let source = "func keep<T>(_ a: T) -> T { let b = a\nreturn b }\nfunc main() { }";
    assert!(check_all(source).is_ok());
}

#[test]
fn a_type_parameter_supports_no_operators_or_literals_but_can_be_printed() {
    assert!(check_all("func f<T>(_ a: T) { print(a) }").is_ok());
    for body in ["return a == b", "return a < b"] {
        let source = format!("func f<T>(_ a: T, _ b: T) -> Bool {{ {body} }}");
        assert!(check_all(&source).is_err(), "{body}");
    }
    assert!(check_all("func f<T>(_ a: T) -> Int { return a }").is_err());
    assert!(check_all("func f<T>(_ a: T) -> T { return 1 }").is_err());
}

#[test]
fn an_uncalled_generic_function_is_still_checked() {
    let (line, _) = rejected_at("func f<T>(_ a: T) -> Int {\nreturn a\n}\nfunc main() { }");
    assert_eq!(line, 2);
}

#[test]
fn calling_a_generic_function_infers_its_type_arguments_from_the_arguments() {
    let source =
        "func id<T>(_ x: T) -> T { return x }\nfunc main() { let a = id(1)\nlet b = id(true) }";
    let funcs = check_all(source).unwrap();
    assert_eq!(funcs[1].locals(), [Ty::Int, Ty::Bool]);
}

#[test]
fn conflicting_arguments_for_one_type_parameter_are_rejected() {
    let source = "func same<T>(_ a: T, _ b: T) { }\nfunc main() { same(1, true) }";
    assert!(check_all(source).is_err());
}

#[test]
fn a_type_parameter_that_no_argument_determines_is_reported() {
    let source = "func make<T>(_ n: Int) -> Int { return n }\nfunc main() { let a = make(1) }";
    let (_, message) = rejected_at(source);
    assert!(
        message.contains("cannot infer the type parameter 'T'"),
        "{message}"
    );
}

#[test]
fn a_generic_function_takes_explicit_type_arguments() {
    let source = "func id<T>(_ x: T) -> T { return x }\nfunc main() { let a = id<Int>(1) }";
    assert!(check_all(source).is_ok());
    let mismatch = "func id<T>(_ x: T) -> T { return x }\nfunc main() { let a = id<Int>(true) }";
    assert!(check_all(mismatch).is_err());
}

#[test]
fn a_generic_struct_infers_its_arguments_from_the_member_values() {
    let source = format!("{BOX}func main() {{ let b = Box(value: 1)\nlet c: Box<Int> = b }}");
    assert!(check_all(&source).is_ok());
}

#[test]
fn type_argument_counts_and_targets_are_checked() {
    let too_many = format!("{BOX}func f(_ b: Box<Int, Int>) {{ }}");
    assert!(check_all(&too_many).is_err());
    let missing = format!("{BOX}func f(_ b: Box) {{ }}");
    assert!(check_all(&missing).is_err());
    assert!(check_all("func f(_ x: Int<Int>) { }").is_err());
    assert!(check_all("func f(_ x: Missing<Int>) { }").is_err());
}

#[test]
fn a_generic_struct_can_hold_a_struct_through_its_type_argument() {
    let source = format!("{BOX}struct P {{ var x: Int }}\nfunc f(_ b: Box<P>) {{ }}");
    assert!(check_all(&source).is_ok());
}

#[test]
fn a_generic_struct_cannot_contain_itself() {
    assert!(check_all("struct Node<T> { var next: Node<T> }\nfunc f(_ n: Node<Int>) { }").is_err());
}

#[test]
fn a_generic_enum_case_without_values_needs_a_type_from_its_context() {
    let bare = format!("{MAYBE}func main() {{ let m = Maybe.none }}");
    let (_, message) = rejected_at(&bare);
    assert!(message.contains("cannot infer"), "{message}");
    let annotated = format!("{MAYBE}func main() {{ let m: Maybe<Int> = Maybe.none }}");
    assert!(check_all(&annotated).is_ok());
    let returned = format!("{MAYBE}func f() -> Maybe<Int> {{ return Maybe.none }}");
    assert!(check_all(&returned).is_ok());
    let explicit = format!("{MAYBE}func main() {{ let m = Maybe<Int>.none }}");
    assert!(check_all(&explicit).is_ok());
}

#[test]
fn a_generic_enum_infers_its_argument_from_the_payload() {
    let source = format!("{MAYBE}func main() {{ let m = Maybe.some(1)\nlet n: Maybe<Int> = m }}");
    assert!(check_all(&source).is_ok());
    let wrong = format!("{MAYBE}func main() {{ let m: Maybe<Bool> = Maybe.some(1) }}");
    assert!(check_all(&wrong).is_err());
}

#[test]
fn instances_of_a_generic_type_with_different_arguments_are_different_types() {
    let source = format!("{BOX}func main() {{ let a: Box<Int> = Box(value: true) }}");
    assert!(check_all(&source).is_err());
}

#[test]
fn a_switch_inside_a_generic_function_binds_values_of_the_type_parameter() {
    let source = format!(
        "{MAYBE}func get<T>(_ m: Maybe<T>, _ d: T) -> T {{\nswitch m {{\ncase .some(let v): return v\ncase .none: return d\n}}\n}}"
    );
    assert!(check_all(&source).is_ok());
}
