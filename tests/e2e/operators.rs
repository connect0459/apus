use super::*;

#[test]
fn bitwise_operators_combine_the_bits_of_integers() {
    assert_eq!(
        main_printing(
            "let a = 12\nprint(a & 10)\nprint(a | 3)\nprint(a ^ 5)\nprint(~a)\nprint(~0)\nprint(-8 & 0xFF)\nprint(1 | 2 & 3)\nprint(1 + 2 << 3)\nprint(a & 1 == 0)"
        ),
        "8\n15\n9\n-13\n-1\n248\n3\n17\ntrue\n"
    );
}

#[test]
fn a_shift_by_too_many_bits_or_a_negative_amount_follows_swift() {
    assert_eq!(
        main_printing(
            "let a = 12\nprint(a << 2)\nprint(a >> 1)\nprint(-8 >> 1)\nprint(1 << 63)\nprint(1 << 64)\nprint(1 << 100)\nprint(-1 >> 100)\nprint(5 >> 100)\nprint(8 << -1)\nprint(8 >> -1)\nprint(-8 << -100)"
        ),
        "48\n6\n-4\n-9223372036854775808\n0\n0\n-1\n0\n4\n16\n-1\n"
    );
}

#[test]
fn compound_assignment_applies_a_bitwise_operator_to_a_variable_and_a_member() {
    assert_eq!(
        main_printing(
            "struct F {\n  var bits = 12\n}\nvar a = 12\na &= 6\nprint(a)\na |= 1\nprint(a)\na ^= 3\nprint(a)\na <<= 2\nprint(a)\na >>= 3\nprint(a)\nvar f = F()\nf.bits &= 4\nf.bits <<= 1\nprint(f.bits)"
        ),
        "4\n5\n6\n24\n3\n8\n"
    );
}

#[test]
fn a_bitwise_operator_is_a_function_value_and_a_generic_still_closes_with_two_angle_brackets() {
    assert_eq!(
        main_printing(
            "let xs = [1, 2, 4]\nprint(xs.reduce(0, |))\nprint(xs.reduce(7, &))\nprint(xs.reduce(0, ^))\nlet nested: Array<Array<Int>> = [[1], [2, 3]]\nlet table: Dictionary<String, Array<Int>> = [\"a\": [1]]\nprint(nested.count + table.count)"
        ),
        "7\n0\n7\n3\n"
    );
}

#[test]
fn a_bitwise_operator_rejects_operands_that_are_not_integers() {
    for body in [
        "let x = true & false",
        "let x = 1 | true",
        "let x = ~true",
        "let x = 1 << \"a\"",
    ] {
        let message = build_error(&format!("func main() {{\n{body}\n}}"));
        assert!(
            message.contains("Int") || message.contains("Bool"),
            "{body}: {message}"
        );
    }
}

#[test]
fn an_operator_function_adds_two_values_of_a_struct() {
    assert_eq!(
        run(
            "struct V { var a: Int }\nfunc +(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) + V(a: 2)\nprint(v.a)\n}"
        ),
        "3\n"
    );
}

#[test]
fn a_prefix_operator_function_negates_a_struct() {
    assert_eq!(
        run(
            "struct V { var a: Int }\nprefix func -(v: V) -> V { return V(a: -v.a) }\nfunc main() {\nlet v = -V(a: 4)\nprint(v.a)\n}"
        ),
        "-4\n"
    );
}

#[test]
fn a_static_operator_function_in_a_struct_compares_two_values() {
    assert_eq!(
        run(
            "struct V {\nvar a: Int\nstatic func ==(l: Self, r: Self) -> Bool { return l.a % 10 == r.a % 10 }\n}\nfunc main() {\nprint(V(a: 3) == V(a: 13))\nprint(V(a: 3) != V(a: 14))\n}"
        ),
        "true\ntrue\n"
    );
}

#[test]
fn a_custom_infix_operator_combines_two_structs() {
    assert_eq!(
        run(
            "struct V { var a: Int }\ninfix operator <+>\nfunc <+>(l: V, r: V) -> V { return V(a: l.a + r.a) }\nfunc main() {\nlet v = V(a: 1) <+> V(a: 2) <+> V(a: 3)\nprint(v.a)\n}"
        ),
        "6\n"
    );
}

#[test]
fn a_custom_prefix_operator_reads_a_struct() {
    assert_eq!(
        run(
            "struct V { var a: Int }\nprefix operator !!\nprefix func !!(v: V) -> Int { return v.a }\nfunc main() {\nprint(!!V(a: 4) + 1)\n}"
        ),
        "5\n"
    );
}

#[test]
fn a_custom_operator_may_change_its_left_operand() {
    assert_eq!(
        run(
            "struct V { var a: Int }\ninfix operator <+>=\nfunc <+>=(l: inout V, r: V) { l = V(a: l.a + r.a) }\nfunc main() {\nvar v = V(a: 1)\nv <+>= V(a: 2)\nprint(v.a)\n}"
        ),
        "3\n"
    );
}

#[test]
fn a_compound_assignment_uses_the_operator_function_of_that_name() {
    assert_eq!(
        run(
            "struct V { var a: Int }\nfunc +=(l: inout V, r: V) { l = V(a: l.a * 10 + r.a) }\nfunc main() {\nvar v = V(a: 1)\nv += V(a: 2)\nprint(v.a)\n}"
        ),
        "12\n"
    );
}

#[test]
fn a_generic_operator_function_is_instantiated_for_each_use() {
    let source = "struct Pair<T> {\n  var a: T\n  var b: T\n}\nfunc +<T>(l: Pair<T>, r: Pair<T>) -> Pair<T> { return Pair(a: l.a, b: r.b) }\nprefix func -<T>(p: Pair<T>) -> Pair<T> { return Pair(a: p.b, b: p.a) }\nfunc main() {\n  let x = Pair(a: 1, b: 2) + Pair(a: 3, b: 4)\n  let y = Pair(a: true, b: false) + Pair(a: false, b: true)\n  let z = -x\n  print(x.a)\n  print(x.b)\n  print(y.b)\n  print(z.a)\n}";
    assert_eq!(run(source), "1\n4\ntrue\n4\n");
}

#[test]
fn a_custom_generic_operator_may_require_a_protocol() {
    let source = "protocol Named {\n  func name() -> String\n}\nstruct Dog: Named {\n  func name() -> String { return \"dog\" }\n}\ninfix operator <+>\nfunc <+><T: Named, U: Named>(l: T, r: U) -> String { return l.name() + r.name() }\nfunc main() {\n  print(Dog() <+> Dog())\n}";
    assert_eq!(run(source), "dogdog\n");
}

#[test]
fn a_generic_operator_function_rejects_an_operand_that_does_not_conform() {
    let source = "protocol Named {\n  func name() -> String\n}\nstruct Rock { }\ninfix operator <+>\nfunc <+><T: Named>(l: T, r: T) -> T { return l }\nfunc main() {\n  let r = Rock() <+> Rock()\n}";
    let message = build_error(source);
    assert!(message.contains("Named"), "{message}");
}

#[test]
fn a_postfix_operator_changes_its_operand() {
    let source = "struct Counter {\n  var n: Int\n}\npostfix operator ++\npostfix func ++(c: inout Counter) {\n  c = Counter(n: c.n + 1)\n}\nfunc main() {\n  var c = Counter(n: 1)\n  c++\n  c++\n  print(c.n)\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn a_custom_precedence_group_orders_the_operators_that_use_it() {
    let source = "precedencegroup Power {\n  associativity: right\n  higherThan: MultiplicationPrecedence\n}\ninfix operator **: Power\nfunc **(base: Int, exponent: Int) -> Int {\n  var result = 1\n  var i = 0\n  while i < exponent {\n    result *= base\n    i += 1\n  }\n  return result\n}\nfunc main() {\n  print(2 * 3 ** 2)\n  print(2 ** 3 ** 2)\n}";
    assert_eq!(run(source), "18\n512\n");
}

#[test]
fn an_operator_in_the_addition_group_mixes_with_plus_and_minus() {
    let source = "infix operator <+>: AdditionPrecedence\nfunc <+>(a: Int, b: Int) -> Int { return a * 10 + b }\nfunc main() {\n  print(1 + 2 <+> 3)\n  print(1 <+> 2 + 3)\n}";
    assert_eq!(run(source), "33\n15\n");
}
