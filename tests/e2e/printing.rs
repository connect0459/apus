use super::*;

#[test]
fn a_struct_prints_its_name_and_its_members() {
    assert_eq!(
        run("struct P { var x: Int\n  var y: Int }\nlet p = P(x: 1, y: -2)\nprint(p)"),
        "P(x: 1, y: -2)\n"
    );
}

#[test]
fn a_struct_member_prints_as_it_does_inside_an_array() {
    assert_eq!(
        run(
            "struct P { var s: String\n  var c: Character\n  var b: Bool\n  var a: [String] }\nprint(P(s: \"a\", c: \"x\", b: true, a: [\"q\"]))"
        ),
        "P(s: \"a\", c: \"x\", b: true, a: [\"q\"])\n"
    );
}

#[test]
fn a_struct_inside_a_struct_prints_nested() {
    assert_eq!(
        run(
            "struct I { var a: Int }\nstruct O { var i: I\n  var t: (Int, String) }\nprint(O(i: I(a: 1), t: (2, \"z\")))"
        ),
        "O(i: I(a: 1), t: (2, \"z\"))\n"
    );
}

#[test]
fn a_struct_without_members_prints_empty_parentheses() {
    assert_eq!(run("struct E {}\nprint(E())"), "E()\n");
}

#[test]
fn an_enum_member_prints_its_case_name() {
    assert_eq!(
        run("enum C { case red, blue }\nstruct S { var c: C }\nprint(S(c: .blue))"),
        "S(c: blue)\n"
    );
}

#[test]
fn a_generic_struct_prints_its_type_arguments() {
    assert_eq!(
        run("struct B<T> { var v: T }\nprint(B(v: 3))\nprint(B(v: \"s\"))"),
        "B<Int>(v: 3)\nB<String>(v: \"s\")\n"
    );
}

#[test]
fn structs_print_inside_arrays_and_interpolations() {
    assert_eq!(
        run(
            "struct P { var x: Int }\nlet a = [P(x: 1), P(x: 2)]\nprint(a)\nprint(\"p=\\(P(x: 3))\")\nprint(P(x: 4), P(x: 5))"
        ),
        "[P(x: 1), P(x: 2)]\np=P(x: 3)\nP(x: 4) P(x: 5)\n"
    );
}

#[test]
fn a_struct_that_declares_a_description_without_the_protocol_prints_its_members() {
    assert_eq!(
        run("struct P { var x: Int\n  var description: String { return \"p\" } }\nprint(P(x: 1))"),
        "P(x: 1)\n"
    );
}

#[test]
fn a_custom_description_still_wins_over_the_default() {
    assert_eq!(
        run(
            "struct P: CustomStringConvertible { var x: Int\n  var description: String { return \"p\" } }\nstruct Q { var p: P }\nprint(P(x: 1))\nprint(Q(p: P(x: 2)))"
        ),
        "p\nQ(p: p)\n"
    );
}

#[test]
fn an_optional_prints_its_wrapped_value_or_nil() {
    assert_eq!(
        run(
            "struct S { var a: Int?\n  var b: String? }\nprint(S(a: 5, b: nil))\nlet o: Int? = 7\nprint(o)\nlet n: Int? = nil\nprint(n)\nlet s: String? = \"q\"\nprint(s)"
        ),
        "S(a: Optional(5), b: nil)\nOptional(7)\nnil\nOptional(\"q\")\n"
    );
}

#[test]
fn a_class_instance_prints_its_qualified_name() {
    assert_eq!(
        run(
            "class C { var x: Int\n  init() { x = 1 } }\nclass D: C {}\nstruct S { var c: C }\nprint(C())\nprint(D())\nprint(S(c: D()))"
        ),
        "main.C\nmain.D\nS(c: main.D)\n"
    );
}

#[test]
fn printing_a_temporary_instance_releases_it_once() {
    assert_eq!(
        run("class T { deinit { print(\"gone\") } }\nprint(T())\nprint(\"after\")"),
        "main.T\ngone\nafter\n"
    );
}

#[test]
fn a_generic_class_prints_its_type_arguments() {
    assert_eq!(
        run("class G<T> { var v: T?\n  init() { v = nil } }\nprint(G<Int>())"),
        "main.G<Int>\n"
    );
}

#[test]
fn a_struct_holding_an_instance_prints_inside_an_array() {
    assert_eq!(
        run("class C {}\nstruct S { var c: C }\nlet c = C()\nlet s = S(c: c)\nprint([s])"),
        "[S(c: main.C)]\n"
    );
}

#[test]
fn string_describing_shows_a_value_the_way_print_does() {
    assert_eq!(
        run(
            "struct P { var x: Int }\nlet s = String(describing: P(x: 1))\nprint(s.count)\nprint(s)"
        ),
        "7\nP(x: 1)\n"
    );
}

#[test]
fn a_dictionary_prints_its_entries_in_insertion_order() {
    assert_eq!(
        run(
            "var d = [\"b\": 2, \"a\": 1]\nd[\"c\"] = 3\nprint(d)\nlet e: [Int: String] = [:]\nprint(e)\nprint([1: [\"x\"]])"
        ),
        "[\"b\": 2, \"a\": 1, \"c\": 3]\n[:]\n[1: [\"x\"]]\n"
    );
}

#[test]
fn a_set_prints_its_members_between_brackets() {
    assert_eq!(
        run(
            "let s: Set<Int> = [3, 1, 2]\nprint(s)\nlet e: Set<String> = []\nprint(e)\nlet t: Set<String> = [\"q\"]\nprint(t)"
        ),
        "[3, 1, 2]\n[]\n[\"q\"]\n"
    );
}

#[test]
fn a_removed_entry_is_not_printed() {
    assert_eq!(
        run("var d = [1: \"a\", 2: \"b\", 3: \"c\"]\nd[2] = nil\nprint(d)"),
        "[1: \"a\", 3: \"c\"]\n"
    );
}

#[test]
fn collections_nest_inside_structs_arrays_and_interpolations() {
    assert_eq!(
        run(
            "struct S { var m: [String: Int]\n  var s: Set<Int> }\nlet v = S(m: [\"k\": 1], s: [5])\nprint(v)\nprint([[\"a\": 1]])\nprint(\"d=\\([1: 2])\")\nprint(([1: 2], 3))"
        ),
        "S(m: [\"k\": 1], s: [5])\n[[\"a\": 1]]\nd=[1: 2]\n([1: 2], 3)\n"
    );
}

#[test]
fn printing_a_temporary_dictionary_of_instances_releases_them() {
    assert_eq!(
        run("class T { deinit { print(\"gone\") } }\nprint([1: T()].count)\nprint(\"after\")"),
        "1\ngone\nafter\n"
    );
}

const NUMBERS: &str = "protocol Number {}\nextension Int: Number {}\nstruct Pair: Number { var a: Int\n  var b: String }\nclass Box: Number { var v = 5 }\nenum Mode: Number { case on\n  case off }\nextension String: Number {}\n";

#[test]
fn a_protocol_value_prints_the_value_it_holds() {
    let source = format!(
        "{NUMBERS}let a: Number = 42\nlet b: Number = Pair(a: 1, b: \"x\")\nlet c: Number = Mode.off\nlet d: Number = \"text\"\nprint(a)\nprint(b)\nprint(c)\nprint(d)\nprint(\"v=\\(a)\")"
    );
    assert_eq!(run(&source), "42\nPair(a: 1, b: \"x\")\noff\ntext\nv=42\n");
}

#[test]
fn a_class_held_as_a_protocol_value_prints_like_the_class() {
    let source = format!("{NUMBERS}let a: Number = Box()\nprint(a)");
    assert_eq!(run(&source), "main.Box\n");
}

#[test]
fn a_tuple_prints_the_protocol_values_it_holds() {
    let source = format!(
        "{NUMBERS}func make() -> (String, Number, Number) {{\n  return (\"1\", 42, \"s\")\n}}\nprint(make())"
    );
    assert_eq!(run(&source), "(\"1\", 42, \"s\")\n");
}

#[test]
fn an_array_prints_the_protocol_values_it_holds() {
    let source = format!("{NUMBERS}let xs: [Number] = [1, \"a\", Mode.on]\nprint(xs)");
    assert_eq!(run(&source), "[1, \"a\", on]\n");
}

#[test]
fn an_any_object_value_prints_the_class_it_holds() {
    assert_eq!(
        run(
            "class A {}\nclass B {}\nlet o: AnyObject = B()\nlet p: AnyObject? = A()\nprint(o)\nprint(p)\nprint([o])"
        ),
        "main.B\nOptional(main.A)\n[main.B]\n"
    );
}

#[test]
fn a_protocol_value_prints_when_no_type_conforms_to_the_protocol() {
    assert_eq!(
        run("struct Context {\n  var x: AnyObject? = nil\n}\nprint(Context())"),
        "Context(x: nil)\n"
    );
}

const PAYLOADS: &str = "enum Shape {\n  case none\n  case circle(Int)\n  case named(String, Bool)\n  case labeled(width: Int, name: String)\n}\n";

#[test]
fn an_enum_case_with_a_payload_prints_its_name_and_values() {
    let source = format!(
        "{PAYLOADS}func main() {{\n  print(Shape.circle(3))\n  print(Shape.named(\"a\", true))\n}}"
    );
    assert_eq!(run(&source), "circle(3)\nnamed(\"a\", true)\n");
}

#[test]
fn an_enum_case_without_a_payload_prints_its_name_in_an_enum_with_payloads() {
    let source = format!("{PAYLOADS}func main() {{\n  print(Shape.none)\n}}");
    assert_eq!(run(&source), "none\n");
}

#[test]
fn an_enum_case_with_labeled_values_prints_the_labels() {
    let source =
        format!("{PAYLOADS}func main() {{\n  print(Shape.labeled(width: 2, name: \"w\"))\n}}");
    assert_eq!(run(&source), "labeled(width: 2, name: \"w\")\n");
}

#[test]
fn an_enum_with_payloads_prints_inside_an_array_and_an_optional_and_among_other_items() {
    let source = format!(
        "{PAYLOADS}func main() {{\n  let items = [Shape.circle(1), Shape.none]\n  print(items)\n  let o: Shape? = Shape.circle(2)\n  print(o)\n  print(\"x\", Shape.circle(5))\n  print(\"\\(Shape.circle(7))\")\n}}"
    );
    assert_eq!(
        run(&source),
        "[circle(1), none]\nOptional(circle(2))\nx circle(5)\ncircle(7)\n"
    );
}

#[test]
fn an_enum_with_payloads_evaluates_the_printed_value_once() {
    let source = format!(
        "{PAYLOADS}func make() -> Shape {{\n  print(0)\n  return Shape.circle(4)\n}}\nfunc main() {{\n  print(make())\n}}"
    );
    assert_eq!(run(&source), "0\ncircle(4)\n");
}

#[test]
fn an_optional_prints_as_a_protocol_value_and_inside_an_any_array() {
    let source = "func main() {\n  let x: Int? = nil\n  let y: Int? = 3\n  print(x as Any)\n  print(y as Any)\n  let items: [Any] = [x, y, 1]\n  print(items)\n}";
    assert_eq!(run(source), "nil\nOptional(3)\n[nil, Optional(3), 1]\n");
}

#[test]
fn an_enum_with_payloads_prints_as_an_any_value() {
    let source =
        format!("{PAYLOADS}func main() {{\n  let s: Any = Shape.circle(2)\n  print(s)\n}}");
    assert_eq!(run(&source), "circle(2)\n");
}
