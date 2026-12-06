use super::*;

#[test]
fn bitwise_operators_work_on_integers() {
    check_main(
            "var a = 12\nlet b = a & 10\nlet c = a | 3\nlet d = a ^ 5\nlet e = ~a\nlet f = a << 2\nlet g = a >> 1\na &= 6\na |= 1\na ^= 3\na <<= 1\na >>= 1\nprint(b + c + d + e + f + g + a)",
        )
        .unwrap();
}

#[test]
fn bitwise_operators_reject_operands_that_are_not_integers() {
    for body in [
        "let x = true & false",
        "let x = 1 | true",
        "let x = ~true",
        "let x = \"a\" << 1",
        "var x = 1\nx <<= true",
    ] {
        let (line, message) = main_rejected_at(body);
        assert!(line >= 2, "{body}");
        assert!(
            message.contains("Int") || message.contains("Bool"),
            "{message}"
        );
    }
}

#[test]
fn an_operator_function_may_define_a_bitwise_operator_for_a_struct() {
    check_all(
            "struct F { var bits: Int }\nfunc |(l: F, r: F) -> F { return F(bits: l.bits | r.bits) }\nprefix func ~(f: F) -> F { return F(bits: ~f.bits) }\nfunc main() {\nlet f = F(bits: 1) | F(bits: 2)\nprint((~f).bits)\n}",
        )
        .unwrap();
}

#[test]
fn a_bitwise_operator_is_a_function_where_a_closure_is_expected() {
    check_main("let xs = [1, 2, 3]\nprint(xs.reduce(0, |))\nprint(xs.reduce(7, &))\nprint(xs.reduce(0, ^))")
            .unwrap();
}

#[test]
fn an_operator_function_defines_a_binary_operator_for_a_struct() {
    let funcs = check_all(
            "struct V { var a: Int }\nfunc +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) + V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_prefix_operator_function_defines_a_unary_operator_for_a_struct() {
    let funcs = check_all(
            "struct V { var a: Int }\nprefix func -(v: V) -> V { return V(a: -v.a) }\nprefix func !(v: V) -> Bool { return v.a == 0 }\nfunc main() {\nlet v = -V(a: 1)\nprint(v.a)\nif !v { print(1) }\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_prefix_operator_function_does_not_define_the_binary_operator() {
    let (line, _) = rejected_at(
        "struct V { var a: Int }\nprefix func -(v: V) -> V { return V(a: -v.a) }\nfunc main() {\nlet v = V(a: 1) - V(a: 2)\nprint(v.a)\n}",
    );
    assert_eq!(line, 4);
}

#[test]
fn a_static_operator_function_in_a_struct_defines_the_operator_for_it() {
    let funcs = check_all(
            "struct V {\nvar a: Int\nstatic func +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nstatic func ==(l: Self, r: Self) -> Bool { return l.a == r.a }\n}\nfunc main() {\nlet v = V(a: 1) + V(a: 2)\nprint(v == V(a: 3))\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_static_operator_function_in_an_extension_defines_the_operator() {
    let funcs = check_all(
            "struct V { var a: Int }\nextension V {\nstatic func -(l: V, r: V) -> V { return V(a: l.a - r.a) }\n}\nfunc main() {\nlet v = V(a: 5) - V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn not_equal_follows_from_an_equal_operator_function() {
    let funcs = check_all(
            "struct V { var a: Int }\nfunc ==(l: V, r: V) -> Bool { return l.a % 10 == r.a % 10 }\nfunc main() {\nprint(V(a: 1) != V(a: 11))\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_custom_infix_operator_function_applies_to_operands_of_its_types() {
    let funcs = check_all(
            "struct V { var a: Int }\ninfix operator <+>\nfunc <+>(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) <+> V(a: 2) <+> V(a: 3)\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_custom_prefix_operator_function_applies_to_an_operand_of_its_type() {
    let funcs = check_all(
            "struct V { var a: Int }\nprefix operator !!\nprefix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(!!V(a: 4) + 1)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_custom_operator_without_a_function_for_the_operand_types_is_rejected() {
    let (line, message) = rejected_at(
        "struct V { var a: Int }\ninfix operator <+>\nfunc <+>(l: V, r: V) -> V { return l }\nfunc main() {\nlet v = V(a: 1) <+> 2\nprint(v.a)\n}",
    );
    assert_eq!(line, 5);
    assert!(message.contains("<+>"), "{message}");
}

#[test]
fn an_operator_function_may_take_its_left_operand_inout() {
    let funcs = check_all(
            "struct V { var a: Int }\ninfix operator <+>=\nfunc <+>=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nvar v = V(a: 1)\nv <+>= V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_compound_assignment_calls_the_inout_operator_function_of_that_name() {
    let funcs = check_all(
            "struct V { var a: Int }\nfunc +=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nvar v = V(a: 1)\nv += V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn an_inout_operand_must_be_a_variable() {
    let (line, _) = rejected_at(
        "struct V { var a: Int }\ninfix operator <+>=\nfunc <+>=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nV(a: 1) <+>= V(a: 2)\n}",
    );
    assert_eq!(line, 5);
}

#[test]
fn any_holds_values_and_casts_back_to_their_type() {
    let funcs = check_main(
            "let a: Any = 42\nlet b: [Any] = [1, true, \"s\"]\nif let n = a as? Int { print(n) }\nprint(a as! Int)\nprint(a is String)\nprint(b.count)",
        )
        .unwrap();
    assert_eq!(funcs.name(), "main");
}

#[test]
fn a_value_that_is_not_any_cannot_be_cast_to_a_value_type() {
    let (line, _) = main_rejected_at("let a = 42\nprint(a as? String)");
    assert_eq!(line, 3);
}

#[test]
fn a_composition_of_an_unknown_protocol_is_rejected() {
    let (_, message) = rejected_at("func f(_ x: Nope & Other) { }\nfunc main() { }");
    assert!(message.contains("Nope"), "{message}");
}

#[test]
fn a_generic_operator_function_applies_to_every_instance_it_matches() {
    let funcs = check_all(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc main() {\nlet x = Box(v: 1) + Box(v: 2)\nlet y = Box(v: true) + Box(v: false)\nprint(x.v)\nprint(y.v)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_generic_operator_function_infers_its_result_from_the_operands() {
    let funcs = check_all(&boxes(
            "func +<T>(a: T, b: Box<T>) -> T { return a }\nfunc main() {\nlet x: Int = 1 + Box(v: 2)\nprint(x)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_generic_operator_function_needs_operands_that_agree_on_its_type_parameter() {
    let (line, _) = rejected_at(&boxes(
        "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc main() {\nlet x = Box(v: 1) + Box(v: true)\nprint(x.v)\n}",
    ));
    assert_eq!(line, 7);
}

#[test]
fn a_generic_operator_function_may_constrain_its_type_parameter() {
    let funcs = check_all(&boxes(
            "infix operator &&&\nfunc &&&<T: Marker>(a: T, b: T) -> T { return a }\nfunc main() {\nlet m = M(n: 1) &&& M(n: 2)\nprint(m.n)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
    let (_, message) = rejected_at(&boxes(
        "infix operator &&&\nfunc &&&<T: Marker>(a: T, b: T) -> T { return a }\nfunc main() {\nlet m = Plain(n: 1) &&& Plain(n: 2)\nprint(m.n)\n}",
    ));
    assert!(message.contains("Marker"), "{message}");
}

#[test]
fn an_exact_operator_function_is_preferred_to_a_generic_one() {
    let funcs = check_all(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc +(a: Box<Int>, b: Box<Int>) -> Int { return 7 }\nfunc main() {\nlet n: Int = Box(v: 1) + Box(v: 2)\nlet b = Box(v: true) + Box(v: false)\nprint(n)\nprint(b.v)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_generic_prefix_operator_function_and_a_generic_compound_assignment_work() {
    let funcs = check_all(&boxes(
            "prefix func -<T>(a: Box<T>) -> T { return a.v }\nfunc +=<T>(a: inout Box<T>, b: Box<T>) { a = b }\nfunc main() {\nlet x = Box(v: 4)\nprint(-x)\nvar y = Box(v: 1)\ny += Box(v: 2)\nprint(y.v)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_generic_operator_function_may_be_used_inside_a_generic_function() {
    let funcs = check_all(&boxes(
            "func +<T>(a: Box<T>, b: Box<T>) -> Box<T> { return a }\nfunc twice<U>(_ a: Box<U>) -> Box<U> {\nreturn a + a\n}\nfunc main() {\nprint(twice(Box(v: 3)).v)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "twice"));
}

#[test]
fn a_postfix_operator_function_may_change_its_operand() {
    let funcs = check_all(
            "struct V { var a: Int }\npostfix operator ++\npostfix func ++(v: inout V) { v = V(a: v.a + 1) }\nfunc main() {\nvar v = V(a: 1)\nv++\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_postfix_operator_function_may_produce_a_value() {
    let funcs = check_all(
            "struct V { var a: Int }\npostfix operator !!\npostfix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(V(a: 3)!! + 1)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_prefix_and_a_postfix_operator_of_one_symbol_are_different_functions() {
    let funcs = check_all(
            "struct V { var a: Int }\nprefix operator ~~\npostfix operator ~~\nprefix func ~~(v: V) -> Int { return 1 }\npostfix func ~~(v: V) -> Bool { return true }\nfunc main() {\nlet n: Int = ~~V(a: 0)\nlet b: Bool = V(a: 0)~~\nprint(n)\nprint(b)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_postfix_operator_without_a_function_for_the_operand_is_rejected() {
    let (_, message) = rejected_at(
        "struct V { var a: Int }\npostfix operator !!\npostfix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(5!!)\n}",
    );
    assert!(message.contains("!!"), "{message}");
}

#[test]
fn an_operator_of_a_custom_group_calls_its_function() {
    let funcs = check_all(
            "struct V { var a: Int }\nprecedencegroup Pow {\n  associativity: right\n  higherThan: MultiplicationPrecedence\n}\ninfix operator **: Pow\nfunc **(l: V, r: V) -> V { return V(a: l.a * r.a) }\nfunc main() {\nlet v = V(a: 2) ** V(a: 3) ** V(a: 2)\nprint(v.a)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}
