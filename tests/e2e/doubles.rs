use super::*;

#[test]
fn a_double_prints_the_shortest_text_that_reads_back_the_same_value() {
    let source = "func main() {\n  print(2.0)\n  print(0.1)\n  print(1.0 / 3.0)\n  print(-3.25)\n  print(100.0)\n}";
    assert_eq!(run(source), "2.0\n0.1\n0.3333333333333333\n-3.25\n100.0\n");
}

#[test]
fn a_double_switches_to_an_exponent_outside_the_range_swift_prints_in_full() {
    let source = "func main() {\n  print(123456789012345.0)\n  print(1e16)\n  print(0.0001)\n  print(0.00001)\n  print(1.5e20)\n}";
    assert_eq!(
        run(source),
        "123456789012345.0\n1e+16\n0.0001\n1e-05\n1.5e+20\n"
    );
}

#[test]
fn doubles_have_arithmetic_comparison_and_negation() {
    let source = "func main() {\n  let d = 2.5\n  let e: Double = d * 2 + 1.0\n  print(e)\n  print(-e)\n  print(e > d)\n  print(e == 6.0)\n  print(e / 4.0)\n}";
    assert_eq!(run(source), "6.0\n-6.0\ntrue\ntrue\n1.5\n");
}

#[test]
fn a_compound_assignment_works_on_a_double_variable() {
    let source =
        "func main() {\n  var x = 1.0\n  x += 0.5\n  x *= 3\n  x -= 1\n  x /= 2\n  print(x)\n}";
    assert_eq!(run(source), "1.75\n");
}

#[test]
fn an_integer_literal_is_a_double_where_a_double_is_wanted() {
    let source = "func half(_ x: Double) -> Double { return x / 2 }\nfunc main() {\n  let d: Double = 3\n  print(d)\n  print(half(5))\n}";
    assert_eq!(run(source), "3.0\n2.5\n");
}

#[test]
fn a_double_and_an_int_convert_only_by_name() {
    let source = "func main() {\n  let i = Int(7.9)\n  let d = Double(i) + 0.5\n  print(i)\n  print(d)\n  print(Int(-2.5))\n}";
    assert_eq!(run(source), "7\n7.5\n-2\n");
}

#[test]
fn mixing_a_double_and_an_int_variable_is_rejected() {
    let source = "func main() {\n  let i = 1\n  let d = 2.5\n  print(d + i)\n}";
    assert!(build_error(source).contains("expected Double"));
}

#[test]
fn a_double_that_does_not_fit_an_int_traps() {
    let source = "func main() {\n  let big = 1e30\n  print(Int(big))\n}";
    run_expecting_a_crash(source);
}

#[test]
fn a_double_is_interpolated_converted_and_printed_with_other_items() {
    let source = "func main() {\n  let x = 2.5\n  print(\"v=\\(x)\")\n  print(String(x), [1.5, 2.0], (1, 0.5))\n}";
    assert_eq!(run(source), "v=2.5\n2.5 [1.5, 2.0] (1, 0.5)\n");
}

#[test]
fn a_double_is_a_member_of_a_struct_and_an_element_of_an_array() {
    let source = "struct P { var v: Double }\nfunc main() {\n  print(P(v: 1.5))\n  let a: [Double] = [1, 2.5]\n  print(a, a.count, a == [1.0, 2.5])\n}";
    assert_eq!(run(source), "P(v: 1.5)\n[1.0, 2.5] 2 true\n");
}

#[test]
fn a_double_meets_numeric_comparable_and_equatable_bounds() {
    let source = "func total<T: Numeric>(_ a: T, _ b: T) -> T { return a + b * a }\nfunc bigger<T: Comparable>(_ a: T, _ b: T) -> T { return a < b ? b : a }\nfunc same<T: Equatable>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc main() {\n  print(total(1.5, 2.0))\n  print(total(2, 3))\n  print(bigger(1.5, 0.5))\n  print(same(2.0, 2.0))\n}";
    assert_eq!(run(source), "4.5\n8\n1.5\ntrue\n");
}

#[test]
fn a_double_held_in_any_prints_and_casts_back() {
    let source = "func main() {\n  let items: [Any] = [1, 2.0, \"Hello\"]\n  for v in items { print(v) }\n  let b: Any = 2.5\n  print(b is Double, b as! Double)\n}";
    assert_eq!(run(source), "1\n2.0\nHello\ntrue 2.5\n");
}

#[test]
fn the_bit_pattern_of_nan_and_infinity_prints_as_swift_does() {
    let source =
        "func main() {\n  let zero = 0.0\n  print(1.0 / zero, -1.0 / zero, zero / zero, -zero)\n}";
    assert_eq!(run(source), "inf -inf nan -0.0\n");
}

#[test]
fn optional_wraps_a_value_in_an_optional_of_its_type() {
    let source = "func main() {\n  let x = Optional(42)\n  print(x == nil, x!)\n}";
    assert_eq!(run(source), "false 42\n");
}

#[test]
fn any_collection_takes_a_literal_of_mixed_elements_and_is_iterated_in_order() {
    let source = "func show(_ c: any Collection) {\n  for v in c { print(v) }\n}\nfunc main() {\n  show([1, 2.0, \"Hello\"])\n  show([3, 4])\n  show(1...3)\n}";
    assert_eq!(run(source), "1\n2.0\nHello\n3\n4\n1\n2\n3\n");
}
