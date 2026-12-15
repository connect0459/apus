use super::*;

#[test]
fn a_subscript_with_a_getter_and_a_setter_reads_and_assigns_an_element() {
    assert_eq!(
        run(
            "struct Row {\n  var cells: [Int] = [1, 2, 3]\n  subscript(i: Int) -> Int {\n    get { return cells[i] }\n    set { cells[i] = newValue }\n  }\n}\nvar r = Row()\nr[1] = 20\nr[2] += 5\nprint(r[0])\nprint(r[1])\nprint(r[2])"
        ),
        "1\n20\n8\n"
    );
}

#[test]
fn a_subscript_with_only_a_body_is_read_only() {
    assert_eq!(
        run(
            "struct Squares {\n  subscript(n: Int) -> Int {\n    return n * n\n  }\n}\nlet s = Squares()\nprint(s[7])"
        ),
        "49\n"
    );
}

#[test]
fn assigning_through_a_read_only_subscript_is_rejected() {
    let message = build_error(
        "struct Squares {\n  subscript(n: Int) -> Int {\n    return n * n\n  }\n}\nfunc main() {\n  var s = Squares()\n  s[1] = 2\n}",
    );
    assert!(message.contains("get-only"), "{message}");
}

#[test]
fn a_subscript_takes_several_parameters_and_its_labels_are_written_at_the_call() {
    assert_eq!(
        run(
            "struct Grid {\n  var cells: [Int] = [1, 2, 3, 4, 5, 6]\n  subscript(row: Int, column: Int) -> Int {\n    get { return cells[row * 3 + column] }\n    set { cells[row * 3 + column] = newValue }\n  }\n  subscript(at index: Int) -> Int {\n    return cells[index]\n  }\n}\nvar g = Grid()\nprint(g[1, 2])\ng[0, 1] = 40\nprint(g[at: 1])\nprint(g[at: 5])"
        ),
        "6\n40\n6\n"
    );
}

#[test]
fn subscripts_are_overloaded_by_their_parameter_types() {
    assert_eq!(
        run(
            "struct Table {\n  var names: [String] = [\"a\", \"b\"]\n  subscript(i: Int) -> String {\n    return names[i]\n  }\n  subscript(name: String) -> Int {\n    get {\n      for (i, n) in names.enumerated() {\n        if n == name { return i }\n      }\n      return -1\n    }\n  }\n}\nlet t = Table()\nprint(t[1])\nprint(t[\"b\"])\nprint(t[\"z\"])"
        ),
        "b\n1\n-1\n"
    );
}

#[test]
fn a_subscript_of_a_class_assigns_through_a_constant_reference() {
    assert_eq!(
        run(
            "class Bag {\n  var items: [Int] = [0, 0]\n  subscript(i: Int) -> Int {\n    get { return items[i] }\n    set { items[i] = newValue }\n  }\n}\nlet b = Bag()\nb[0] = 3\nb[1] += 4\nprint(b[0] + b[1])"
        ),
        "7\n"
    );
}

#[test]
fn a_subscript_of_a_generic_type_has_the_element_type_of_its_argument() {
    assert_eq!(
        run(
            "struct Stack<T> {\n  var items: [T] = []\n  subscript(i: Int) -> T {\n    get { return items[i] }\n    set { items[i] = newValue }\n  }\n}\nvar s = Stack<String>(items: [\"x\", \"y\"])\ns[0] = \"z\"\nprint(s[0] + s[1])"
        ),
        "zy\n"
    );
}

#[test]
fn a_subscript_in_an_extension_applies_to_the_extended_type() {
    assert_eq!(
        run(
            "struct Pair {\n  var a: Int\n  var b: Int\n}\nextension Pair {\n  subscript(i: Int) -> Int {\n    return i == 0 ? a : b\n  }\n}\nlet p = Pair(a: 3, b: 4)\nprint(p[0] * 10 + p[1])"
        ),
        "34\n"
    );
}

#[test]
fn a_part_of_a_subscript_value_is_changed_and_written_back() {
    assert_eq!(
        run(
            "struct Point {\n  var x = 0\n  var y = 0\n}\nstruct Path {\n  var points: [Point] = [Point(), Point()]\n  subscript(i: Int) -> Point {\n    get { return points[i] }\n    set { points[i] = newValue }\n  }\n}\nstruct Lists {\n  var rows: [[Int]] = [[], []]\n  subscript(i: Int) -> [Int] {\n    get { return rows[i] }\n    set { rows[i] = newValue }\n  }\n}\nvar p = Path()\np[1].x = 5\np[1].y += 2\nvar l = Lists()\nl[0].append(9)\nl[0].append(8)\nprint(p[1].x + p[1].y)\nprint(p[0].x)\nprint(l[0].count)\nprint(l.rows[0][1])"
        ),
        "7\n0\n2\n8\n"
    );
}

#[test]
fn a_mutating_subscript_setter_cannot_assign_through_a_constant() {
    let message = build_error(
        "struct Row {\n  var cells: [Int] = [1]\n  subscript(i: Int) -> Int {\n    get { return cells[i] }\n    set { cells[i] = newValue }\n  }\n}\nfunc main() {\n  let r = Row()\n  r[0] = 1\n}",
    );
    assert!(message.contains("constant"), "{message}");
}

#[test]
fn a_subscript_may_be_read_inside_its_own_type() {
    assert_eq!(
        run(
            "struct Row {\n  var cells: [Int] = [1, 2, 3]\n  subscript(i: Int) -> Int {\n    return cells[i]\n  }\n  func last() -> Int {\n    return self[2]\n  }\n}\nprint(Row().last())"
        ),
        "3\n"
    );
}

#[test]
fn a_subscript_without_a_result_type_is_rejected() {
    let message =
        build_error("struct S {\n  subscript(x: Int) {\n    return\n  }\n}\nfunc main() { }");
    assert!(message.contains("result type"), "{message}");
}

#[test]
fn a_subscript_accessor_other_than_get_and_set_is_rejected() {
    let message = build_error(
        "struct S {\n  subscript(x: Int) -> Int {\n    get { return x }\n    willSet { }\n  }\n}\nfunc main() { }",
    );
    assert!(
        message.contains("not supported in a subscript"),
        "{message}"
    );
}

#[test]
fn a_subscript_read_accessor_and_a_custom_setter_name_are_accepted() {
    assert_eq!(
        run(
            "struct S {\n  var v = 0\n  subscript(x: Int) -> Int {\n    _read { yield v + x }\n    set(n) { v = n }\n  }\n}\nvar s = S()\ns[0] = 5\nprint(s[2])"
        ),
        "7\n"
    );
}

#[test]
fn a_variadic_subscript_collects_its_arguments() {
    assert_eq!(
        run(
            "struct Sum {\n  subscript(xs: Int...) -> Int {\n    var t = 0\n    for x in xs { t += x }\n    return t\n  }\n}\nlet s = Sum()\nprint(s[1, 2, 3])\nprint(s[5])\nprint(s[])"
        ),
        "6\n5\n0\n"
    );
}

#[test]
fn a_subscript_without_parameters_is_indexed_with_empty_brackets() {
    assert_eq!(
        run(
            "struct Foo {\n  subscript() -> String {\n    return \"instance\"\n  }\n}\nprint(Foo()[])"
        ),
        "instance\n"
    );
}

#[test]
fn a_static_subscript_is_read_and_assigned_on_the_type() {
    assert_eq!(
        run(
            "struct Registry {\n  static var slots: [Int] = [0, 0, 0]\n  static subscript(i: Int) -> Int {\n    get { return Registry.slots[i] }\n    set { Registry.slots[i] = newValue }\n  }\n}\nstruct Name {\n  static subscript() -> String {\n    return \"static\"\n  }\n}\nRegistry[1] = 4\nRegistry[1] += 3\nRegistry[2] = Registry[1] * 2\nprint(Registry[1])\nprint(Registry[2])\nprint(Name[])"
        ),
        "7\n14\nstatic\n"
    );
}

#[test]
fn a_static_subscript_without_a_setter_is_read_only() {
    let message = build_error(
        "struct S {\n  static subscript(i: Int) -> Int {\n    return i\n  }\n}\nfunc main() {\n  S[1] = 2\n}",
    );
    assert!(message.contains("get-only"), "{message}");
}

#[test]
fn a_protocol_requires_a_subscript_that_a_conformer_provides() {
    assert_eq!(
        run(
            "protocol Indexed {\n  subscript(i: Int) -> Int { get set }\n}\nprotocol Reader {\n  subscript(i: Int) -> Int { get }\n}\nstruct Row: Indexed, Reader {\n  var cells: [Int] = [1, 2, 3]\n  subscript(i: Int) -> Int {\n    get { return cells[i] }\n    set { cells[i] = newValue }\n  }\n}\nfunc bump<T: Indexed>(_ t: inout T) {\n  t[1] += 10\n}\nfunc total(_ r: Reader) -> Int {\n  return r[0] + r[2]\n}\nvar r = Row()\nbump(&r)\nprint(r[1])\nprint(total(r))"
        ),
        "12\n4\n"
    );
}

#[test]
fn a_subscript_requirement_may_be_overloaded_and_labeled() {
    assert_eq!(
        run(
            "protocol Lookup {\n  subscript(i: Int) -> String { get }\n  subscript(name n: String) -> Int { get }\n}\nstruct Names: Lookup {\n  subscript(i: Int) -> String { return \"n\\(i)\" }\n  subscript(name n: String) -> Int { return n.count }\n}\nfunc use<T: Lookup>(_ t: T) {\n  print(t[2])\n  print(t[name: \"abc\"])\n}\nuse(Names())"
        ),
        "n2\n3\n"
    );
}

#[test]
fn a_type_that_lacks_a_required_subscript_does_not_conform() {
    let message = build_error(
        "protocol Indexed {\n  subscript(i: Int) -> Int { get }\n}\nstruct S: Indexed {\n}\nfunc main() { }",
    );
    assert!(message.contains("subscript"), "{message}");
}

#[test]
fn a_protocol_extension_may_supply_a_subscript() {
    assert_eq!(
        run(
            "protocol Sized {\n  var size: Int { get }\n}\nextension Sized {\n  subscript(i: Int) -> Int {\n    return size + i\n  }\n}\nstruct Box: Sized {\n  var size: Int\n}\nprint(Box(size: 4)[3])"
        ),
        "7\n"
    );
}

#[test]
fn a_generic_subscript_infers_its_type_parameter_from_the_argument() {
    assert_eq!(
        run(
            "struct Echo {\n  subscript<T>(x: T) -> T {\n    return x\n  }\n  subscript<A, B>(a: A, b: B) -> (B, A) {\n    return (b, a)\n  }\n}\nlet e = Echo()\nprint(e[41] + 1)\nprint(e[\"s\"])\nlet (x, y) = e[1, \"z\"]\nprint(x)\nprint(y)"
        ),
        "42\ns\nz\n1\n"
    );
}

#[test]
fn a_generic_subscript_may_have_a_bound_a_where_clause_and_a_setter() {
    assert_eq!(
        run(
            "protocol Named {\n  var name: String { get }\n}\nstruct Person: Named {\n  var name: String\n}\nstruct Book {\n  var titles: [String] = []\n  subscript<T: Named>(who: T) -> Int {\n    get { return who.name.count }\n    set { titles.append(who.name) }\n  }\n  subscript<T>(xs: [T]) -> Int where T: Equatable {\n    return xs.count\n  }\n}\nvar b = Book()\nlet p = Person(name: \"ann\")\nb[p] = 0\nprint(b[p])\nprint(b.titles.count)\nprint(b[[7, 8]])"
        ),
        "3\n1\n2\n"
    );
}

#[test]
fn a_generic_subscript_of_a_generic_type_may_be_overloaded() {
    assert_eq!(
        run(
            "struct Box<E> {\n  var item: E\n  subscript(i: Int) -> E {\n    return item\n  }\n  subscript<U>(u: U) -> (E, U) {\n    return (item, u)\n  }\n}\nlet b = Box(item: 5)\nprint(b[0])\nprint(b[\"s\"].1)"
        ),
        "5\ns\n"
    );
}

#[test]
fn an_overload_with_a_concrete_parameter_beats_a_generic_one() {
    assert_eq!(
        run(
            "func pick(_ x: Int) -> String { return \"int\" }\nfunc pick<T>(_ x: T) -> String { return \"generic\" }\nprint(pick(1))\nprint(pick(\"s\"))"
        ),
        "int\ngeneric\n"
    );
}

#[test]
fn a_function_named_subscript_in_backticks_lives_next_to_a_subscript() {
    let source = "struct S {\n  subscript() -> String { return \"instance subscript\" }\n  func `subscript`() -> String { return \"instance func\" }\n  static subscript() -> String { return \"static subscript\" }\n  static func `subscript`() -> String { return \"static func\" }\n}\nfunc main() {\n  print(S()[], S().subscript(), S[], S.subscript())\n}";
    assert_eq!(
        run(source),
        "instance subscript instance func static subscript static func\n"
    );
}

#[test]
fn a_name_in_backticks_is_the_same_name_without_them() {
    let source = "let `value` = 5\nfunc `twice`(_ x: Int) -> Int { return x * 2 }\nprint(value, twice(`value`))";
    assert_eq!(run(source), "5 10\n");
}

#[test]
fn a_generic_subscript_requirement_is_rejected_with_a_message_about_type_parameters() {
    let source = "protocol P {\n  subscript<T: Equatable>(_: T) -> Int { get }\n}\nfunc main() { }";
    assert!(build_error(source).contains("type parameters"));
}
