use super::*;

#[test]
fn a_binary_operator_without_an_operator_function_for_the_operands_is_rejected() {
    let (line, _) = rejected_at(
        "struct V { var a: Int }\nstruct W { var a: Int }\nfunc +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) + W(a: 2)\nprint(v.a)\n}",
    );
    assert_eq!(line, 5);
}

#[test]
fn well_typed_arithmetic_and_variables_are_accepted() {
    let func = check_main("var a = 1\nlet b: Int = a * 2\na += b\nprint(a - -b)").unwrap();
    assert_eq!(func.name(), "main");
    assert_eq!(func.locals(), [Ty::Int, Ty::Int]);
}

#[test]
fn a_declared_type_must_match_the_initializer() {
    assert_eq!(main_rejected_at("let a: Int = true").0, 2);
}

#[test]
fn using_an_undefined_variable_names_it() {
    let (line, message) = main_rejected_at("print(1)\nprint(missing)");
    assert_eq!(line, 3);
    assert!(message.contains("missing"), "{message}");
}

#[test]
fn a_let_binding_cannot_be_assigned() {
    assert_eq!(main_rejected_at("let a = 1\na = 2").0, 3);
}

#[test]
fn a_loop_variable_cannot_be_assigned() {
    assert!(check_main("for k in 0..<3 { k = 1 }").is_err());
}

#[test]
fn a_variable_must_be_initialized_where_it_is_declared() {
    assert!(check_main("var c: Int").is_err());
}

#[test]
fn conditions_must_be_booleans() {
    assert!(check_main("if 1 { }").is_err());
    assert!(check_main("while 1 { }").is_err());
}

#[test]
fn arithmetic_requires_integer_operands() {
    assert!(check_main("print(1 + true)").is_err());
    assert!(check_main("print(-true)").is_err());
    assert!(check_main("print(!1)").is_err());
}

#[test]
fn equality_requires_operands_of_the_same_type() {
    assert!(check_main("print(1 == true)").is_err());
    assert!(check_main("print(true == false)").is_ok());
}

#[test]
fn logical_operators_require_boolean_operands() {
    assert!(check_main("print(1 && true)").is_err());
    assert!(check_main("print(true || 1)").is_err());
}

#[test]
fn a_function_with_a_result_must_return_on_every_path() {
    assert!(check_all("func f() -> Int { }").is_err());
    assert!(check_all("func f(_ a: Int) -> Int { if a > 0 { return 1 } }").is_err());
    assert!(
        check_all("func f(_ a: Int) -> Int { if a > 0 { return 1 } else { return 2 } }").is_ok()
    );
    assert!(check_all("func f() -> Int { return 1 }").is_ok());
}

#[test]
fn a_missing_return_is_reported_at_the_function() {
    assert_eq!(rejected_at("\nfunc f() -> Int {\n}").0, 2);
}

#[test]
fn returned_values_must_match_the_declared_result() {
    assert!(check_all("func f() -> Int { return true }").is_err());
    assert!(check_all("func f() { return 1 }").is_err());
    assert!(check_all("func f() -> Int { return }").is_err());
}

#[test]
fn call_arguments_must_match_labels_count_and_types() {
    let decl = "func add(_ a: Int, to b: Int) -> Int { return a + b }\n";
    let ok = format!("{decl}func main() {{ print(add(1, to: 2)) }}");
    assert!(check_all(&ok).is_ok());
    for bad in [
        "add(1, 2)",
        "add(1, by: 2)",
        "add(a: 1, to: 2)",
        "add(1)",
        "add(1, to: true)",
    ] {
        let src = format!("{decl}func main() {{ print({bad}) }}");
        assert!(check_all(&src).is_err(), "{bad} should be rejected");
    }
}

#[test]
fn functions_may_be_called_before_they_are_declared() {
    assert!(check_all("func main() { print(later()) }\nfunc later() -> Int { return 1 }").is_ok());
}

#[test]
fn two_functions_with_the_same_labels_and_types_are_a_duplicate() {
    assert!(check_all("func f() { }\nfunc f() { }").is_err());
    assert!(check_all("func f(_ a: Int) { }\nfunc f(_ b: Int) { }").is_err());
}

#[test]
fn a_function_may_be_overloaded_by_its_argument_labels() {
    check_all(
            "func f(_ a: Int) -> Int { return a }\nfunc f(by a: Int) -> Int { return a }\nfunc f(_ a: Int, _ b: Int) -> Int { return a + b }\nfunc main() {\n  print(f(1))\n  print(f(by: 2))\n  print(f(1, 2))\n}",
        )
        .unwrap();
}

#[test]
fn a_function_may_be_overloaded_by_its_parameter_types() {
    check_all(
            "func f(_ a: Int) -> Int { return a }\nfunc f(_ a: String) -> String { return a }\nfunc main() {\n  let n: Int = f(1)\n  let s: String = f(\"a\")\n}",
        )
        .unwrap();
}

#[test]
fn an_overloaded_call_picks_the_exact_type_over_a_conversion() {
    check_all(
            "class C { }\nfunc f(_ a: Any) -> Int { return 1 }\nfunc f(_ c: C) -> Bool { return true }\nfunc main() {\n  let b: Bool = f(C())\n  let n: Int = f(3)\n}",
        )
        .unwrap();
}

#[test]
fn an_overloaded_call_that_matches_no_candidate_is_rejected() {
    let (_, message) =
        rejected_at("func f(_ a: Int) { }\nfunc f(_ a: String) { }\nfunc main() {\n  f(true)\n}");
    assert!(message.contains("no overload of 'f'"), "{message}");
}

#[test]
fn an_overloaded_call_that_fits_several_candidates_equally_is_ambiguous() {
    let (_, message) = rejected_at(
        "func f(_ a: Int, _ b: Any) { }\nfunc f(_ a: Any, _ b: Int) { }\nfunc main() {\n  f(1, 2)\n}",
    );
    assert!(message.contains("ambiguous use of 'f'"), "{message}");
}

#[test]
fn an_overloaded_call_that_leaves_out_defaulted_arguments_picks_the_candidate_that_fits_the_types()
{
    check_all(
        "func f(_ a: Int, b: Int = 1) { }\nfunc f(_ a: String, b: Int = 1) { }\nfunc main() {\n  f(1)\n  f(\"s\")\n}",
    )
    .unwrap();
    let (_, message) = rejected_at(
        "func f(_ a: Int, b: Int = 1) { }\nfunc f(_ a: String, b: Int = 1) { }\nfunc main() {\n  f(true)\n}",
    );
    assert!(message.contains("no overload of 'f'"), "{message}");
}

#[test]
fn a_function_name_is_a_value_of_its_function_type() {
    check_all(
            "func double(_ x: Int) -> Int { return x * 2 }\nfunc show(_ x: Int) { print(x) }\nfunc apply(_ f: (Int) -> Int, _ x: Int) -> Int { return f(x) }\nfunc main() {\n  let f = double\n  let g: (Int) -> Int = double\n  let h: (Int) -> () = show\n  print(apply(double, 3))\n  print(f(1) + g(2))\n  h(4)\n}",
        )
        .unwrap();
}

#[test]
fn a_function_name_keeps_its_argument_labels_when_it_is_called_through_the_value() {
    check_all(
            "func sub(_ a: Int, by b: Int) -> Int { return a - b }\nfunc main() {\n  let f: (Int, Int) -> Int = sub\n  print(f(5, 2))\n}",
        )
        .unwrap();
}

#[test]
fn an_overloaded_function_name_is_chosen_by_the_expected_function_type() {
    check_all(
            "func f(_ a: Int) -> Int { return a }\nfunc f(_ a: String) -> String { return a }\nfunc main() {\n  let g: (String) -> String = f\n  let h: (Int) -> Int = f\n  print(g(\"a\"))\n  print(h(1))\n}",
        )
        .unwrap();
}

#[test]
fn a_function_name_without_a_matching_expected_type_is_rejected() {
    let (_, message) = main_rejected_at("let g: (String) -> String = id\n");
    assert!(message.contains("cannot find"), "{message}");
    let (_, message) = rejected_at(
        "func id(_ a: Int) -> Int { return a }\nfunc main() {\n  let g: (String) -> String = id\n}",
    );
    assert!(
        message.contains("has the type that is expected"),
        "{message}"
    );
    let (_, message) = rejected_at(
        "func f(_ a: Int) -> Int { return a }\nfunc f(_ a: String) -> String { return a }\nfunc main() {\n  let g = f\n}",
    );
    assert!(
        message.contains("ambiguous use of 'f' as a value"),
        "{message}"
    );
}

#[test]
fn a_generic_function_name_takes_its_type_from_the_expected_type() {
    check_all(
            "func id<T>(_ a: T) -> T { return a }\nfunc main() {\n  let g: (Int) -> Int = id\n  print(g(1))\n}",
        )
        .unwrap();
}

#[test]
fn a_method_may_be_overloaded_by_its_labels_and_parameter_types() {
    check_members(
            "struct S {\n  func f(_ a: Int) -> Int { return a }\n  func f(_ a: String) -> String { return a }\n  func f(by a: Int) -> Bool { return true }\n  func g() -> Int { return f(1) }\n}\nfunc main() {\n  let s = S()\n  let a: Int = s.f(1)\n  let b: String = s.f(\"x\")\n  let c: Bool = s.f(by: 2)\n}",
        )
        .unwrap();
}

#[test]
fn a_mutating_method_may_be_overloaded() {
    check_members(
            "struct S {\n  var n: Int\n  mutating func add(_ a: Int) { n += a }\n  mutating func add(_ a: String) { n += 1 }\n}\nfunc main() {\n  var s = S(n: 0)\n  s.add(2)\n  s.add(\"x\")\n}",
        )
        .unwrap();
}

#[test]
fn a_subclass_overrides_one_overload_of_a_method() {
    check_members(
            "class A {\n  func f(_ a: Int) -> Int { return 1 }\n  func f(_ a: String) -> Int { return 2 }\n}\nclass B: A {\n  override func f(_ a: Int) -> Int { return 3 }\n}\nfunc main() {\n  let a: A = B()\n  let n: Int = a.f(1)\n  let m: Int = a.f(\"s\")\n}",
        )
        .unwrap();
}

#[test]
fn a_protocol_may_require_overloads_that_a_type_and_a_bound_use() {
    check_members(
            "protocol P {\n  func put(_ a: Int) -> Int\n  func put(_ a: String) -> String\n}\nstruct S: P {\n  func put(_ a: Int) -> Int { return a }\n  func put(_ a: String) -> String { return a }\n}\nfunc use<T: P>(_ t: T) -> String { return t.put(\"a\") }\nfunc main() {\n  let n: Int = S().put(1)\n  let m: String = use(S())\n  let p: P = S()\n  let k: Int = p.put(2)\n}",
        )
        .unwrap();
}

#[test]
fn a_method_in_an_extension_may_be_overloaded() {
    check_members(
            "struct S { }\nextension S {\n  func f(_ a: Int) -> Int { return a }\n  func f(_ a: Bool) -> Bool { return a }\n}\nfunc main() {\n  let n: Int = S().f(1)\n  let b: Bool = S().f(true)\n}",
        )
        .unwrap();
}

#[test]
fn a_method_call_that_fits_no_overload_is_rejected() {
    let (_, message) = members_rejected_at(
        "struct S {\n  func f(_ a: Int) { }\n  func f(_ a: String) { }\n}\nfunc main() {\n  S().f(true)\n}",
    );
    assert!(message.contains("no overload of 'f'"), "{message}");
}

#[test]
fn overloaded_generic_functions_are_resolved_by_their_labels() {
    check_all(
            "func id<T>(_ a: T) -> T { return a }\nfunc id<T>(twice a: T) -> T { return a }\nfunc main() {\n  let n: Int = id(1)\n  let m: Int = id(twice: 2)\n}",
        )
        .unwrap();
}

#[test]
fn unknown_type_names_are_rejected() {
    assert!(check_all("func f(_ a: Foo) { }").is_err());
    assert!(check_all("func f() -> Foo { }").is_err());
    assert!(check_main("let a: Foo = 1").is_err());
}

#[test]
fn redeclaring_a_name_in_the_same_scope_is_rejected_but_shadowing_is_allowed() {
    assert!(check_main("let a = 1\nlet a = 2").is_err());
    assert!(check_main("let a = 1\nif true { let a = true\nprint(a) }\nprint(a)").is_ok());
}

#[test]
fn a_variable_goes_out_of_scope_at_the_end_of_its_block() {
    assert!(check_main("if true { let a = 1 }\nprint(a)").is_err());
}

#[test]
fn for_requires_a_range_of_integers() {
    assert!(check_main("for k in true { }").is_err());
    assert!(check_main("for k in 0..<true { }").is_err());
    assert!(check_main("for k in 0...3 { print(k) }").is_ok());
}

#[test]
fn string_literals_have_the_type_string() {
    assert!(check_main("let s: String = \"a\"\nprint(s)").is_ok());
    assert!(check_main("let s: String = 1").is_err());
    assert!(check_main("let n: Int = \"a\"").is_err());
}

#[test]
fn strings_can_be_compared_and_concatenated() {
    assert!(check_main("print(\"a\" == \"b\")").is_ok());
    assert!(check_main("print(\"a\" != \"b\")").is_ok());
    assert!(check_main("print(\"a\" < \"b\")").is_ok());
    assert!(check_main("print(\"a\" < 1)").is_err());
    assert!(check_main("print(\"a\" + \"b\")").is_ok());
    assert!(check_main("print(\"a\" * \"b\")").is_err());
}

#[test]
fn string_literals_cannot_contain_a_nul_character() {
    assert!(check_main("print(\"a\\0b\")").is_err());
}
