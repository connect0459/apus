use super::*;

#[test]
fn print_takes_several_items_a_separator_and_a_terminator() {
    assert_eq!(
        main_printing(
            "print(1, 2, 3)\nprint(\"a\", \"b\", separator: \"-\")\nprint(\"x\", terminator: \"\")\nprint(\"y\", terminator: \"!\\n\")\nprint(1, true, \"s\", separator: \", \", terminator: \";\\n\")\nprint()\nprint(\"\", terminator: \"\")\nprint(\"end\")\nlet c: Character = \"c\"\nprint(c, (1, 2), terminator: \"\\n\")\nprint(7, terminator: \"|\")\nprint(8)"
        ),
        "1 2 3\na-b\nxy!\n1, true, s;\n\nend\nc (1, 2)\n7|8\n"
    );
}

#[test]
fn print_arguments_are_checked() {
    for (body, message) in [
        ("print(1, terminator: 2)", "expected String"),
        ("print(1, sep: \"-\")", "print takes"),
        (
            "print(1, separator: \"a\", separator: \"b\")",
            "print takes",
        ),
        ("print(terminator: \"x\", 1)", "print takes"),
    ] {
        let source = format!("enum E {{ case a(Int) }}\nfunc main() {{\n  {body}\n}}");
        assert!(build_error(&source).contains(message), "{body}");
    }
}

#[test]
fn a_value_of_an_unconstrained_type_parameter_cannot_be_printed() {
    let source = "func show<T>(_ x: T) {\n  print(x)\n}\nfunc main() {\n  show(1)\n}";
    assert!(build_error(source).contains("cannot print"));
}

#[test]
fn an_inout_parameter_changes_the_variable_that_the_caller_passes() {
    assert_eq!(
        run(
            "func bump(_ x: inout Int) {\n  x += 1\n}\nfunc twice(_ x: inout Int) {\n  bump(&x)\n  bump(&x)\n}\nfunc swapTwo<T>(_ a: inout T, _ b: inout T) {\n  let t = a\n  a = b\n  b = t\n}\nfunc grow(_ xs: inout [Int], by n: Int) -> Int {\n  xs.append(n)\n  return xs.count\n}\nvar n = 1\nbump(&n)\ntwice(&n)\nprint(n)\nvar a = \"left\"\nvar b = \"right\"\nswapTwo(&a, &b)\nprint(a + b)\nvar x = 1\nvar y = 2\nswapTwo(&x, &y)\nprint(x * 10 + y)\nvar xs = [1]\nlet count = grow(&xs, by: 5)\nprint(count + xs[1])"
        ),
        "4\nrightleft\n21\n7\n"
    );
}

#[test]
fn an_inout_argument_may_be_a_member_an_element_or_a_global() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var names: [String]\n}\nclass Box {\n  var n: Int\n}\nvar total = 0\nfunc add(_ x: inout Int, _ by: Int) {\n  x += by\n}\nfunc rename(_ s: inout String) {\n  s += \"!\"\n}\nvar p = P(x: 1, names: [\"a\"])\nvar xs = [10, 20]\nlet b = Box(n: 5)\nadd(&p.x, 2)\nadd(&xs[1], 3)\nadd(&b.n, 4)\nadd(&total, 7)\nrename(&p.names[0])\nprint(p.x)\nprint(xs[1])\nprint(b.n)\nprint(total)\nprint(p.names[0])"
        ),
        "3\n23\n9\n7\na!\n"
    );
}

#[test]
fn an_inout_method_parameter_and_a_closure_that_uses_it_work() {
    assert_eq!(
        run(
            "struct Acc {\n  var base: Int\n  func fold(into total: inout Int) {\n    [1, 2, 3].forEach { total += $0 * base }\n  }\n}\nvar t = 100\nAcc(base: 2).fold(into: &t)\nprint(t)"
        ),
        "112\n"
    );
}

#[test]
fn an_inout_parameter_releases_and_keeps_objects_correctly() {
    assert_eq!(
        run(
            "class T {\n  var n: Int\n  deinit {\n    print(\"free \\(n)\")\n  }\n}\nfunc replace(_ t: inout T, with n: Int) {\n  t = T(n: n)\n}\nfunc inner() {\n  var t = T(n: 1)\n  replace(&t, with: 2)\n  print(\"after \\(t.n)\")\n  replace(&t, with: 3)\n}\ninner()\nprint(\"end\")"
        ),
        "free 1\nafter 2\nfree 2\nfree 3\nend\n"
    );
}

#[test]
fn inout_arguments_and_parameters_are_checked() {
    for (source, message) in [
        (
            "func f(_ x: inout Int) {\n}\nfunc main() {\n  var a = 1\n  f(a)\n}",
            "needs '&'",
        ),
        (
            "func f(_ x: Int) {\n}\nfunc main() {\n  var a = 1\n  f(&a)\n}",
            "not an inout parameter",
        ),
        (
            "func f(_ x: inout Int) {\n}\nfunc main() {\n  let a = 1\n  f(&a)\n}",
            "constant",
        ),
        (
            "func f(_ x: inout Int) {\n}\nfunc main() {\n  f(&1)\n}",
            "can be changed",
        ),
        (
            "func f(_ x: inout Int) {\n}\nfunc main() {\n  var s = \"a\"\n  f(&s)\n}",
            "expected Int",
        ),
        (
            "func main() {\n  var a = 1\n  let b = &a\n}",
            "inout parameter",
        ),
        (
            "func main() {\n  func g(_ x: inout Int) {\n  }\n  let h = g\n}",
            "can only be called",
        ),
        (
            "func main() {\n  func g(_ x: inout Int) {\n  }\n  var a = 1\n  g(a)\n}",
            "inout",
        ),
        (
            "func main() {\n  func g<T>(_ x: inout T) {\n  }\n  var a = 1\n  g(&a)\n}",
            "generic local function",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_where_clause_may_follow_the_header_of_a_member() {
    assert_eq!(
        run(
            "protocol Describable {\n  func describe() -> String\n}\nextension String: Describable {\n  func describe() -> String {\n    return \"s \" + self\n  }\n}\nstruct Box<T> {\n  var value: T\n  func show() -> String where T: Describable {\n    return value.describe()\n  }\n}\nprint(Box(value: \"x\").show())"
        ),
        "s x\n"
    );
}

#[test]
fn a_ternary_may_start_its_branches_on_new_lines() {
    assert_eq!(
        main_printing(
            "let n = 15\nlet word = n % 15 == 0\n  ? \"fizzbuzz\"\n  : n % 5 == 0\n    ? \"buzz\"\n    : \"other\"\nprint(word)\nlet pick = n > 3 ? 1\n  : 2\nprint(pick)"
        ),
        "fizzbuzz\n1\n"
    );
}

#[test]
fn a_function_type_may_name_its_parameters_with_underscores() {
    assert_eq!(
        run(
            "func adder(_ x: Int) -> (_ y: Int) -> Int {\n  return { y in x + y }\n}\nfunc apply(_ f: (_: Int, _ by: Int) -> Int, _ a: Int) -> Int {\n  return f(a, 3)\n}\nvar g: (_ left: Int, _ right: Int) -> Int = { a, b in a * b }\nprint(adder(1)(2))\nprint(apply({ a, b in a - b }, 10))\nprint(g(4, 5))"
        ),
        "3\n7\n20\n"
    );
}

#[test]
fn any_before_a_protocol_name_writes_the_protocol_type() {
    assert_eq!(
        run(
            "protocol Shape {\n  func area() -> Int\n}\nstruct Sq: Shape {\n  var s: Int\n  func area() -> Int {\n    return s * s\n  }\n}\nstruct Rect: Shape {\n  var w: Int\n  var h: Int\n  func area() -> Int {\n    return w * h\n  }\n}\nfunc total(_ shapes: [any Shape]) -> Int {\n  var sum = 0\n  for s in shapes {\n    sum += s.area()\n  }\n  return sum\n}\nlet first: any Shape = Sq(s: 3)\nlet maybe: (any Shape)? = Rect(w: 2, h: 5)\nprint(first.area() + (maybe?.area() ?? 0))\nprint(total([Sq(s: 2), Rect(w: 1, h: 6)]))"
        ),
        "19\n10\n"
    );
}

#[test]
fn a_parameter_may_have_a_default_value_that_a_call_can_leave_out() {
    assert_eq!(
        run(
            "func greet(_ name: String, punctuation: String = \"!\", times: Int = 1) -> String {\n  var out = \"\"\n  var i = 0\n  while i < times {\n    out += name + punctuation\n    i += 1\n  }\n  return out\n}\nfunc area(width: Int = 2, height: Int = 3) -> Int {\n  return width * height\n}\nfunc mid(_ a: Int, b: Int = 5, _ c: Int) -> Int {\n  return a + b + c\n}\nfunc generic<T>(_ x: T, flag: Bool = true) -> Bool {\n  return flag\n}\nstruct S {\n  var base: Int\n  func plus(_ n: Int = 10) -> Int {\n    return base + n\n  }\n}\nprint(greet(\"a\"))\nprint(greet(\"b\", times: 2))\nprint(greet(\"c\", punctuation: \"?\", times: 2))\nprint(area())\nprint(area(height: 10))\nprint(area(width: 1, height: 1))\nprint(mid(1, 3))\nprint(mid(1, b: 1, 3))\nprint(generic(1))\nprint(S(base: 1).plus() + S(base: 1).plus(2))"
        ),
        "a!\nb!b!\nc?c?\n6\n20\n1\n9\n5\ntrue\n14\n"
    );
}

#[test]
fn default_values_are_checked_where_they_are_used() {
    for (source, message) in [
        (
            "func f(_ a: Int = 1, _ b: Int) {\n}\nfunc main() {\n  f()\n}",
            "takes",
        ),
        (
            "func f(_ a: Int = \"x\") {\n}\nfunc main() {\n  f()\n}",
            "expected Int",
        ),
        (
            "func f(a: Int = 1, b: Int = 2) {\n}\nfunc main() {\n  f(b: 1, a: 2)\n}",
            "label",
        ),
        (
            "protocol P {\n  func f(_ a: Int = 1)\n}\nfunc main() {\n}",
            "default",
        ),
        (
            "func f(_ a: Int = 1) {\n}\nfunc main() {\n  f(1, 2)\n}",
            "takes",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_variadic_parameter_collects_the_extra_arguments_into_an_array() {
    assert_eq!(
        run(
            "func sum(_ xs: Int...) -> Int {\n  var total = 0\n  for x in xs {\n    total += x\n  }\n  return total\n}\nfunc join(prefix: String, _ parts: String..., suffix: String) -> String {\n  return prefix + parts.joined(separator: \",\") + suffix\n}\nfunc two(x: Int..., y: Int...) -> Int {\n  return x.count * 10 + y.count\n}\nfunc first<T>(_ xs: T...) -> T {\n  return xs[0]\n}\nstruct S {\n  var base: Int\n  func add(_ more: Int...) -> Int {\n    return base + more.count\n  }\n}\nprint(sum())\nprint(sum(1))\nprint(sum(1, 2, 3))\nprint(join(prefix: \"<\", \"a\", \"b\", suffix: \">\"))\nprint(join(prefix: \"<\", suffix: \">\"))\nprint(two(x: 1, 2, y: 3))\nprint(first(7, 8))\nprint(S(base: 10).add(1, 2, 3))"
        ),
        "0\n1\n6\n<a,b>\n<>\n21\n7\n13\n"
    );
}

#[test]
fn variadic_parameters_are_checked() {
    for (source, message) in [
        (
            "func f(_ xs: Int...) {\n}\nfunc main() {\n  f(1, \"a\")\n}",
            "expected Int",
        ),
        (
            "func f(_ xs: Int...) {\n}\nfunc main() {\n  f([1, 2])\n}",
            "expected Int",
        ),
        (
            "protocol P {\n  func f(_ xs: Int...)\n}\nfunc main() {\n}",
            "variadic",
        ),
        ("func f(_ xs: inout Int...) {\n}\nfunc main() {\n}", "inout"),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn overloaded_functions_run_the_one_that_matches_the_labels_and_types() {
    let source = "func show(_ n: Int) -> String { return \"int \" + String(n) }\nfunc show(_ s: String) -> String { return \"string \" + s }\nfunc show(by n: Int) -> String { return \"by \" + String(n) }\nfunc show(_ a: Int, _ b: Int) -> String { return \"sum \" + String(a + b) }\nfunc main() {\n  print(show(1))\n  print(show(\"x\"))\n  print(show(by: 2))\n  print(show(3, 4))\n}";
    assert_eq!(run(source), "int 1\nstring x\nby 2\nsum 7\n");
}

#[test]
fn a_function_name_may_be_stored_passed_and_called_as_a_value() {
    let source = "func double(_ x: Int) -> Int { return x * 2 }\nfunc sub(_ a: Int, by b: Int) -> Int { return a - b }\nfunc sub(_ a: String, by b: String) -> String { return a + b }\nfunc apply(_ f: (Int) -> Int, _ x: Int) -> Int { return f(x) }\nfunc main() {\n  let f = double\n  let g: (Int, Int) -> Int = sub\n  let h: (String, String) -> String = sub\n  print(apply(double, 4))\n  print(f(5))\n  print(g(9, 2))\n  print(h(\"a\", \"b\"))\n}";
    assert_eq!(run(source), "8\n10\n7\nab\n");
}

#[test]
fn overloaded_methods_dispatch_through_classes_bounds_and_existentials() {
    let source = "class A {\n  func f(_ a: Int) -> String { return \"A.int\" }\n  func f(_ a: String) -> String { return \"A.str\" }\n  func both() -> String { return f(1) + f(\"x\") }\n}\nclass B: A {\n  override func f(_ a: Int) -> String { return \"B.int\" }\n}\nprotocol P {\n  func put(_ a: Int) -> String\n  func put(_ a: String) -> String\n}\nstruct S: P {\n  func put(_ a: Int) -> String { return \"S.int\" }\n  func put(_ a: String) -> String { return \"S.str\" }\n}\nfunc viaBound<T: P>(_ t: T) -> String { return t.put(1) + t.put(\"a\") }\nfunc viaAny(_ p: any P) -> String { return p.put(\"a\") + p.put(2) }\nlet a: A = B()\nprint(a.f(1))\nprint(a.f(\"s\"))\nprint(a.both())\nprint(viaBound(S()))\nprint(viaAny(S()))\n";
    assert_eq!(
        run(source),
        "B.int\nA.str\nB.intA.str\nS.intS.str\nS.strS.int\n"
    );
}

#[test]
fn the_function_literal_names_the_enclosing_function_with_its_labels() {
    let source = "func foo() { print(#function) }\nfunc bar(_ a: Int, label b: Int, c: Int) { print(#function, \"in \\(#function)\") }\nfoo()\nbar(1, label: 2, c: 3)";
    assert_eq!(run(source), "foo()\nbar(_:label:c:) in bar(_:label:c:)\n");
}

#[test]
fn the_function_literal_names_an_initializer_a_method_and_a_static_method() {
    let source = "struct S {\n  var v: Int\n  init(x: Int) { v = x; print(#function) }\n  func m(lhs: Int) { print(#function) }\n  static func make() { print(#function) }\n}\nS(x: 1).m(lhs: 2)\nS.make()";
    assert_eq!(run(source), "init(x:)\nm(lhs:)\nmake()\n");
}

#[test]
fn the_function_literal_in_a_closure_or_a_property_names_the_enclosing_declaration() {
    let source = "struct S {\n  var computed: Int { print(#function); return 1 }\n}\nfunc outer() {\n  let g = { () -> String in return #function }\n  print(g())\n}\n_ = S().computed\nouter()";
    assert_eq!(run(source), "computed\nouter()\n");
}

#[test]
fn the_function_literal_at_the_top_level_is_main() {
    assert_eq!(run("print(#function)"), "main\n");
}

#[test]
fn a_local_function_may_change_a_variable_through_an_inout_parameter() {
    assert_eq!(
        run(
            "func main() {\n  var total = 1\n  var names = [\"a\"]\n  func bump(_ x: inout Int, by n: Int) {\n    x += n\n  }\n  func add(_ list: inout [String], _ s: String) {\n    list.append(s)\n  }\n  bump(&total, by: 4)\n  bump(&total, by: 5)\n  add(&names, \"b\")\n  print(total)\n  print(names.count)\n}"
        ),
        "10\n2\n"
    );
}

#[test]
fn a_local_function_with_an_inout_parameter_may_be_declared_after_its_caller_in_the_scope() {
    assert_eq!(
        run(
            "func main() {\n  var n = 0\n  func first() {\n    step(&n)\n  }\n  func step(_ x: inout Int) {\n    x += 3\n  }\n  first()\n  first()\n  print(n)\n}"
        ),
        "6\n"
    );
}

#[test]
fn a_local_function_may_take_variadic_parameters() {
    assert_eq!(
        run(
            "func main() {\n  func sum(_ xs: Int...) -> Int {\n    var t = 0\n    for x in xs {\n      t += x\n    }\n    return t\n  }\n  func tag(_ label: String, _ xs: Int...) -> String {\n    return label + String(xs.count)\n  }\n  print(sum())\n  print(sum(1, 2, 3))\n  print(tag(\"n\", 4, 5))\n}"
        ),
        "0\n6\nn2\n"
    );
}

#[test]
fn a_local_function_that_calls_itself_may_change_an_inout_parameter() {
    assert_eq!(
        run(
            "func main() {\n  var n = 0\n  func count(_ x: inout Int, _ limit: Int) {\n    if x < limit {\n      x += 1\n      count(&x, limit)\n    }\n  }\n  count(&n, 5)\n  print(n)\n}"
        ),
        "5\n"
    );
}

#[test]
fn functions_that_differ_only_by_their_bounds_are_chosen_by_the_most_refined_bound_that_holds() {
    assert_eq!(
        run(
            "protocol P1 {\n}\nprotocol P2: P1 {\n}\nprotocol P3: P2 {\n}\nstruct S1: P1 {\n}\nstruct S2: P2 {\n}\nstruct S3: P3 {\n}\nfunc pick<T: P1>(_ x: T) -> String { return \"P1\" }\nfunc pick<T: P2>(_ x: T) -> String { return \"P2\" }\nfunc pick<T: P3>(_ x: T) -> String { return \"P3\" }\nfunc skip<T: P1>(_ x: T) -> String { return \"P1\" }\nfunc skip<T: P3>(_ x: T) -> String { return \"P3\" }\nfunc both<T: P3, U: P1>(_ x: T, _ y: U) -> String { return \"P3 P1\" }\nfunc both<T: P3, U: P3>(_ x: T, _ y: U) -> String { return \"P3 P3\" }\nprint(pick(S1()), pick(S2()), pick(S3()))\nprint(skip(S1()), skip(S2()), skip(S3()))\nprint(both(S3(), S1()), both(S3(), S2()), both(S3(), S3()))"
        ),
        "P1 P2 P3\nP1 P1 P3\nP3 P1 P3 P1 P3 P3\n"
    );
}

#[test]
fn a_call_that_no_bound_of_an_overload_accepts_is_rejected() {
    let source = "protocol P1 {\n}\nprotocol P2: P1 {\n}\nstruct S1: P1 {\n}\nfunc pick<T: P2>(_ x: T) -> String { return \"P2\" }\nfunc pick<T: P1 & P2>(_ x: T) -> String { return \"both\" }\nfunc main() {\n  print(pick(S1()))\n}";
    assert!(build_error(source).contains("no overload"));
}

#[test]
fn overloads_that_take_variadic_or_array_parameters_are_chosen_by_how_the_arguments_are_written() {
    assert_eq!(
        run(
            "func foo(a: Int..., b: Int, c: Int..., d: Int) { print(\"one\") }\nfunc foo(a: [Int], b: Int, c: [Int], d: Int) { print(\"two\") }\nfunc foo(a: Int..., b: Int, c: [Int], d: Int) { print(\"three\") }\nfoo(a: 1, 2, 3, b: 4, c: 5, 6, 7, d: 8)\nfoo(a: [1, 2, 3], b: 4, c: [5, 6, 7], d: 8)\nfoo(a: 1, 2, 3, b: 4, c: [5, 6, 7], d: 8)"
        ),
        "one\ntwo\nthree\n"
    );
}

#[test]
fn a_function_with_a_symbol_name_attribute_is_called_by_its_swift_name() {
    let source = "@_silgen_name(\"c_start\")\nfunc start() {\n  print(\"start\")\n}\n@_eagerMove class C {\n  init() { start() }\n  deinit { print(\"end\") }\n}\nfunc main() {\n  C()\n  print(\"after\")\n}";
    assert_eq!(run(source), "start\nend\nafter\n");
}
