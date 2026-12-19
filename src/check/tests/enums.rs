use super::*;

fn zoo(rest: &str) -> String {
    format!("{ZOO}{rest}")
}

#[test]
fn a_switch_may_test_the_class_of_an_instance_with_is() {
    let funcs = check_all(&zoo(
            "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\ncase is Cat, is Animal: print(2)\ndefault: print(3)\n}\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_switch_may_bind_the_instance_cast_to_a_class() {
    let funcs = check_all(&zoo(
            "func main() {\nlet a: Animal = Cat(legs: 4, lives: 9)\nswitch a {\ncase let d as Dog: print(d.name)\ncase var c as Cat where c.lives > 3:\nc = Cat(legs: 1, lives: 1)\nprint(c.lives)\ndefault: print(0)\n}\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_switch_over_any_tests_value_types() {
    let funcs = check_all(
            "func main() {\nlet a: Any = 42\nswitch a {\ncase let n as Int: print(n + 1)\ncase is String: print(2)\ndefault: print(3)\n}\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_switch_over_types_needs_a_default_and_cannot_mix_other_cases() {
    let (_, message) = rejected_at(&zoo(
        "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\n}\n}",
    ));
    assert!(message.contains("default"), "{message}");
    let funcs = check_all(&zoo(
            "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\ncase is Animal: print(2)\n}\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
    let (_, message) = rejected_at(&zoo(
        "func main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nswitch a {\ncase is Dog: print(1)\ncase 1: print(2)\ndefault: print(3)\n}\n}",
    ));
    assert!(!message.is_empty());
}

#[test]
fn if_case_and_guard_case_may_test_a_type() {
    let funcs = check_all(&zoo(
            "func kind(_ a: Animal) -> Int {\nguard case let d as Dog = a else { return 0 }\nreturn d.name\n}\nfunc main() {\nlet a: Animal = Dog(legs: 4, name: 1)\nif case is Dog = a { print(1) } else { print(2) }\nif case let c as Cat = a { print(c.lives) }\nprint(kind(a))\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "kind"));
}

#[test]
fn a_pattern_may_bind_a_payload_to_a_variable() {
    let funcs = check_all(
            "enum Shape { case circle(Int)\ncase rect(Int, Int) }\nfunc main() {\nlet s = Shape.circle(2)\nswitch s {\ncase .circle(var r):\nr += 1\nprint(r)\ncase var .rect(w, h):\nw += h\nprint(w)\n}\nif case .circle(var r) = s { r = 5\nprint(r) }\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_payload_bound_with_let_cannot_be_changed() {
    let (_, message) = rejected_at(
        "enum Shape { case circle(Int) }\nfunc main() {\nlet s = Shape.circle(2)\nswitch s {\ncase .circle(let r):\nr += 1\n}\n}",
    );
    assert!(
        message.contains("constant") || message.contains("let"),
        "{message}"
    );
}

fn with_color(body: &str) -> String {
    format!("{COLOR}func main() {{\n{body}\n}}")
}

#[test]
fn an_enum_case_has_the_type_of_its_enum() {
    let funcs = check_all(&with_color("let c = Color.green\nlet d: Color = c")).unwrap();
    let [Ty::Enum(first), Ty::Enum(second)] = funcs[0].locals() else {
        panic!("expected two enum locals");
    };
    assert_eq!(first, second);
}

#[test]
fn an_unknown_enum_case_is_rejected_with_its_line() {
    let (line, message) = rejected_at(&with_color("let c = Color.pink"));
    assert_eq!(line, 3);
    assert!(message.contains("no case 'pink'"), "{message}");
}

#[test]
fn enum_values_of_one_enum_can_be_compared() {
    assert!(check_all(&with_color("print(Color.red == Color.blue)")).is_ok());
}

#[test]
fn enum_values_of_different_enums_cannot_be_compared() {
    let source = format!(
        "enum Size {{ case big }}\n{}",
        with_color("print(Color.red == Size.big)")
    );
    assert!(check_all(&source).is_err());
}

#[test]
fn an_enum_without_payloads_can_be_printed() {
    assert!(check_all(&with_color("print(Color.red)")).is_ok());
}

#[test]
fn a_local_variable_shadows_an_enum_of_the_same_name() {
    let source = "struct P { var red: Int }\nenum P2 { case a }\nfunc main() { let P2 = P(red: 1)\nprint(P2.red) }";
    assert!(check_all(source).is_ok());
}

#[test]
fn a_switch_covering_every_case_needs_no_default() {
    let body =
        "let c = Color.red\nswitch c {\ncase .red: print(1)\ncase .green, .blue: print(2)\n}";
    assert!(check_all(&with_color(body)).is_ok());
}

#[test]
fn a_switch_missing_a_case_is_rejected_and_names_it() {
    let body = "let c = Color.red\nswitch c {\ncase .red: print(1)\ncase .green: print(2)\n}";
    let (line, message) = rejected_at(&with_color(body));
    assert_eq!(line, 4);
    assert!(message.contains("missing case 'blue'"), "{message}");
}

#[test]
fn a_default_makes_a_partial_switch_exhaustive() {
    let body = "let c = Color.red\nswitch c {\ncase .red: print(1)\ndefault: print(2)\n}";
    assert!(check_all(&with_color(body)).is_ok());
}

#[test]
fn a_default_before_the_last_case_is_rejected() {
    let body = "let c = Color.red\nswitch c {\ndefault: print(2)\ncase .red: print(1)\n}";
    assert!(check_all(&with_color(body)).is_err());
}

#[test]
fn a_pattern_of_another_enum_or_an_unknown_case_is_rejected() {
    let other = "let c = Color.red\nswitch c {\ncase Size.big: print(1)\ndefault: print(2)\n}";
    assert!(check_all(&format!("enum Size {{ case big }}\n{}", with_color(other))).is_err());
    let unknown = "let c = Color.red\nswitch c {\ncase .pink: print(1)\ndefault: print(2)\n}";
    assert!(check_all(&with_color(unknown)).is_err());
}

#[test]
fn switching_on_a_struct_is_rejected() {
    let src = "struct P { var x: Int }\nfunc main() {\nlet p = P(x: 1)\nswitch p {\ndefault: print(2)\n}\n}";
    assert!(check_all(src).is_err());
}

#[test]
fn a_switch_without_cases_is_rejected() {
    assert!(check_all(&with_color("switch Color.red {\n}")).is_err());
}

#[test]
fn a_function_returning_from_every_case_of_a_switch_needs_no_final_return() {
    let source = format!(
        "{COLOR}func number(_ c: Color) -> Int {{\nswitch c {{\ncase .red: return 1\ncase .green: return 2\ncase .blue: return 3\n}}\n}}"
    );
    assert!(check_all(&source).is_ok());
}

#[test]
fn a_function_whose_switch_leaves_a_case_without_return_is_rejected() {
    let source = format!(
        "{COLOR}func number(_ c: Color) -> Int {{\nswitch c {{\ncase .red: return 1\ndefault: print(0)\n}}\n}}"
    );
    assert!(check_all(&source).is_err());
}

#[test]
fn a_struct_may_have_an_enum_field() {
    let source = format!(
        "{COLOR}struct Pixel {{ var color: Color }}\nfunc main() {{ let p = Pixel(color: Color.blue)\nprint(p.color == Color.blue) }}"
    );
    assert!(check_all(&source).is_ok());
}

#[test]
fn an_enum_cannot_share_a_name_with_another_type_or_a_function() {
    assert!(check_all("enum A { case x }\nstruct A { var y: Int }").is_err());
    assert!(check_all("enum A { case x }\nfunc A() { }").is_err());
    assert!(check_all("enum A { case x }\nenum A { case y }").is_err());
}

#[test]
fn an_enum_cannot_repeat_a_case() {
    assert!(check_all("enum A { case x, x }").is_err());
}

fn with_shape(body: &str) -> String {
    format!("{SHAPE}func main() {{\n{body}\n}}")
}

#[test]
fn a_payload_case_is_built_by_calling_it_with_its_values() {
    let funcs = check_all(&with_shape(
            "let a = Shape.circle(1)\nlet b = Shape.rect(2, 3)\nlet c = Shape.label(\"x\", true)\nlet d = Shape.empty",
        ))
        .unwrap();
    let types = funcs[0].locals();
    assert!(types.iter().all(|t| *t == types[0]));
    assert!(types[0].is_struct());
}

#[test]
fn a_payload_case_with_the_wrong_values_is_rejected() {
    assert!(check_all(&with_shape("let a = Shape.circle(true)")).is_err());
    assert!(check_all(&with_shape("let a = Shape.rect(1)")).is_err());
    assert!(check_all(&with_shape("let a = Shape.circle(x: 1)")).is_err());
}

#[test]
fn a_case_that_carries_values_cannot_be_used_without_them() {
    let (_, message) = rejected_at(&with_shape("let a = Shape.circle"));
    assert!(message.contains("must be called"), "{message}");
}

#[test]
fn calling_a_case_that_carries_nothing_is_rejected() {
    assert!(check_all(&with_shape("let a = Shape.empty(1)")).is_err());
}

#[test]
fn a_member_call_on_something_other_than_an_enum_is_rejected() {
    assert!(check_all(&with_shape("let a = 1\nlet b = a.foo(2)")).is_err());
}

#[test]
fn a_payload_enum_value_has_no_members_and_cannot_be_compared() {
    assert!(check_all(&with_shape("let a = Shape.circle(1)\nprint(a.tag)")).is_err());
    assert!(check_all(&with_shape("let a = Shape.circle(1)\nprint(a == a)")).is_err());
}

#[test]
fn a_pattern_binds_the_payload_values_with_their_types() {
    let body = "switch Shape.rect(1, 2) {\ncase .circle(let r): print(r)\ncase .rect(let w, _): print(w)\ncase .label(let t, let b): print(t)\nprint(b)\ncase .empty: print(0)\n}";
    assert!(check_all(&with_shape(body)).is_ok());
}

#[test]
fn a_bound_value_is_not_visible_outside_its_case() {
    let body = "switch Shape.circle(1) {\ncase .circle(let r): print(r)\ndefault: print(r)\n}";
    assert!(check_all(&with_shape(body)).is_err());
}

#[test]
fn a_pattern_must_bind_every_value_or_none() {
    let few = "switch Shape.rect(1, 2) {\ncase .rect(let w): print(w)\ndefault: print(0)\n}";
    assert!(check_all(&with_shape(few)).is_err());
    let none = "switch Shape.rect(1, 2) {\ncase .rect: print(1)\ndefault: print(0)\n}";
    assert!(check_all(&with_shape(none)).is_ok());
}

#[test]
fn a_case_with_bindings_must_have_a_single_pattern() {
    let body =
        "switch Shape.rect(1, 2) {\ncase .circle(let r), .empty: print(r)\ndefault: print(0)\n}";
    assert!(check_all(&with_shape(body)).is_err());
}

#[test]
fn a_payload_switch_must_still_be_exhaustive() {
    let body = "switch Shape.empty {\ncase .circle: print(1)\ncase .rect: print(2)\ncase .empty: print(3)\n}";
    let (_, message) = rejected_at(&with_shape(body));
    assert!(message.contains("missing case 'label'"), "{message}");
}

#[test]
fn a_payload_can_be_a_struct_or_an_enum_that_carries_values() {
    assert!(check_all("struct P { var x: Int }\nenum E { case a(P) }").is_ok());
    assert!(check_all("enum A { case x(Int) }\nenum B { case y(A) }").is_ok());
    assert!(check_all("enum E { case a(Missing) }").is_err());
}

#[test]
fn payloads_at_the_same_position_must_agree_when_they_are_structs_or_classes() {
    let source = "struct P { var x: Int }\nstruct Q { var y: Int }\nenum E { case a(P)\n case b(Q) }\nfunc f(_ e: E) { }";
    assert!(check_all(source).is_err());
    let same = "struct P { var x: Int }\nenum E { case a(P)\n case b(P) }\nfunc f(_ e: E) { }";
    assert!(check_all(same).is_ok());
}

#[test]
fn a_payload_may_be_an_enum_without_values() {
    assert!(check_all("enum Color { case red }\nenum E { case a(Color) }").is_ok());
}

#[test]
fn a_struct_field_can_be_an_enum_that_carries_values() {
    let source = format!("{SHAPE}struct P {{ var s: Shape }}");
    assert!(check_all(&source).is_ok());
}

#[test]
fn a_payload_enum_can_be_a_parameter_a_result_and_an_annotation() {
    let source = format!(
        "{SHAPE}func make() -> Shape {{ return Shape.circle(1) }}\nfunc use(_ s: Shape) {{ let t: Shape = s }}\nfunc main() {{ use(make()) }}"
    );
    assert!(check_all(&source).is_ok());
}

#[test]
fn a_cast_to_an_optional_type_needs_a_class_source_with_enough_layers() {
    let (_, message) = rejected_at(&zoo(
        "func main() {\nlet a: Animal? = nil\nlet b = a as? Dog??\nprint(1)\n}",
    ));
    assert!(message.contains("cannot cast"), "{message}");
    let (_, message) = rejected_at(&zoo(
        "func main() {\nlet a: Dog? = nil\nlet b = a as? Cat?\nprint(1)\n}",
    ));
    assert!(message.contains("unrelated"), "{message}");
}

#[test]
fn is_and_as_exclamation_accept_an_optional_target() {
    let funcs = check_all(&zoo(
        "func main() {\nlet a: Animal?? = nil\nprint(a is Dog?)\nlet d = a as! Dog?\nprint(1)\n}",
    ))
    .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_nested_pattern_needs_an_enum_payload_and_nil_needs_an_optional() {
    let prelude = "enum In { case x }\nenum Out { case a(In)\ncase b(Int) }\n";
    let (_, message) = rejected_at(&format!(
        "{prelude}func main() {{\nlet o: Out = .b(1)\nswitch o {{\ncase .b(.x): print(1)\ndefault: print(2)\n}}\n}}"
    ));
    assert!(message.contains("cannot match"), "{message}");
    let (_, message) = rejected_at(&format!(
        "{prelude}func main() {{\nlet o: Out = .b(1)\nswitch o {{\ncase .a(nil): print(1)\ndefault: print(2)\n}}\n}}"
    ));
    assert!(message.contains("'nil' cannot match"), "{message}");
    let funcs = check_all(&format!(
        "{prelude}func main() {{\nlet o: Out = .a(.x)\nswitch o {{\ncase .a(.x): print(1)\ndefault: print(2)\n}}\n}}"
    ))
    .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}
