use super::*;

#[test]
fn a_function_named_print_takes_the_calls_it_accepts_and_leaves_the_rest_to_the_builtin() {
    let source = "struct S { var a: Int }\nclass C { var b = 2 }\nfunc print(_ s: S) {\n  print(\"S(a=\\(s.a))\")\n}\nfunc print(_ c: C) {\n  print(\"C(b=\\(c.b))\")\n}\nprint(S(a: 1))\nprint(C())\nprint(7)\nprint(\"x\", 8)";
    assert_eq!(run(source), "S(a=1)\nC(b=2)\n7\nx 8\n");
}

#[test]
fn an_assignment_to_an_underscore_evaluates_its_value_and_drops_it() {
    let source = "class C {\n  var n: Int\n  init(_ n: Int) { self.n = n }\n  deinit { print(\"gone \\(n)\") }\n}\nfunc next(_ x: Int) -> Int { print(\"called\"); return x + 1 }\nfunc main() {\n  _ = next(1)\n  _ = C(7)\n  _ = \"s\"\n  print(\"end\")\n}";
    assert_eq!(run(source), "called\ngone 7\nend\n");
}

#[test]
fn an_underscore_may_not_be_read_or_updated() {
    assert!(!build_error("func main() { var a = 1\n  _ += a }").is_empty());
}

pub(super) const NESTED_COMPUTED: &str = "struct Foo {\n  var _x: Int\n  var x: Int {\n    get { return _x }\n    mutating set { _x = newValue }\n  }\n}\nstruct Bar {\n  var _foo: Foo\n  var foo: Foo {\n    get { return _foo }\n    mutating set { _foo = newValue }\n  }\n}\nclass Holder { var bar: Bar\n  init(_ bar: Bar) { self.bar = bar } }\n";

#[test]
fn a_property_of_a_computed_property_is_assigned_through_a_variable() {
    let body = "var foo = Foo(_x: 1)\nvar bar = Bar(_foo: Foo(_x: 2))\nbar.foo.x = 5\n(foo.x, bar.foo.x) = (bar.foo.x, foo.x)\nlet h = Holder(bar)\nh.bar.foo.x = 9\nprint(foo.x)\nprint(bar.foo.x)\nprint(h.bar.foo.x)";
    assert_eq!(run(&format!("{NESTED_COMPUTED}{body}")), "5\n1\n9\n");
}

#[test]
fn a_property_of_a_computed_property_of_a_constant_is_not_assigned() {
    let body = "let bar = Bar(_foo: Foo(_x: 2))\nbar.foo.x = 5";
    assert!(build_error(&format!("{NESTED_COMPUTED}{body}")).contains("constant"));
}

#[test]
fn an_initializer_parameter_may_have_a_default_value() {
    let source = "struct S { var x: Int; var y: Int\n  init(_ x: Int = 1, y: Int = 5) { self.x = x; self.y = y }\n  init(text: String) { x = 0; y = 0 }\n}\nclass C { var n: Int\n  init(n: Int = 3) { self.n = n } }\nstruct G<T> { var v: T\n  init(_ v: T, extra: Int = 2) { self.v = v } }\nlet a = S()\nlet b = S(7)\nlet c = S(y: 9)\nlet d = S(2, y: 4)\nprint(a.x, a.y, b.x, b.y, c.x, c.y, d.x, d.y)\nprint(C().n, C(n: 8).n, S(text: \"t\").x, G(\"v\").v)";
    assert_eq!(run(source), "1 5 7 5 1 9 2 4\n3 8 0 v\n");
}

#[test]
fn a_leading_dot_init_builds_the_type_that_the_context_names() {
    let source = "struct S { var x: Int\n  init(_ x: Int = 1) { self.x = x } }\nclass C { var n: Int\n  init(n: Int) { self.n = n } }\nfunc make(_ s: S) -> Int { return s.x }\nfunc main() {\n  let a: S = .init(3)\n  let b = .init() as S\n  let c: C = .init(n: 4)\n  var d: S? = .init(6)\n  d = .init(8)\n  print(a.x, b.x, c.n, make(.init(5)), d!.x)\n}";
    assert_eq!(run(source), "3 1 4 5 8\n");
}

#[test]
fn a_value_with_a_call_as_function_method_is_called_like_a_function() {
    let source = "struct Adder { var base: Int\n  func callAsFunction(_ x: Int) -> Int { return base + x }\n  func callAsFunction(_ x: Int, scale: Int) -> Int { return (base + x) * scale }\n}\nclass Greeter { var word: String\n  init(_ word: String) { self.word = word }\n  func callAsFunction(to name: String) -> String { return word + \" \" + name }\n}\nstruct Maker {\n  func callAsFunction() -> Adder { return Adder(base: 10) }\n}\nfunc main() {\n  let add = Adder(base: 5)\n  print(add(3))\n  print(add(3, scale: 2))\n  let g = Greeter(\"hi\")\n  print(g(to: \"you\"))\n  print(Maker()()(1))\n  print(Adder(base: 1)(1))\n}";
    assert_eq!(run(source), "8\n16\nhi you\n11\n2\n");
}

#[test]
fn a_trailing_closure_after_an_initializer_call_goes_to_call_as_function() {
    let source = "struct S { var x: Int\n  init(_ x: Int = 1) { self.x = x }\n  func callAsFunction(_ y: Int = 2, _ fn: () -> Int) -> S { return S(x + y + fn()) }\n}\nfunc main() {\n  print(S() { 4 }.x)\n  print(S.init() { 8 }.x)\n  print((.init() { 16 } as S).x)\n  print(S(32) { 1 }.x)\n  print(S.init(64) { 1 }.x)\n  print((.init(128) { 1 } as S).x)\n}";
    assert_eq!(run(source), "7\n11\n19\n35\n67\n131\n");
}

#[test]
fn a_value_without_a_call_as_function_method_is_not_callable() {
    assert!(
        !build_error("struct S { var x: Int }\nfunc main() {\n  let s = S(x: 1)\n  print(s(2))\n}")
            .is_empty()
    );
}

#[test]
fn a_type_that_is_custom_string_convertible_prints_and_interpolates_its_description() {
    let source = "struct P: CustomStringConvertible {\n  var x: Int\n  var description: String { return \"P(\\(x))\" }\n}\nclass C: CustomStringConvertible {\n  var name = \"c\"\n  var description: String { return \"C:\" + name }\n}\nenum E: CustomStringConvertible {\n  case a\n  var description: String { return \"E.a!\" }\n}\nfunc show<T: CustomStringConvertible>(_ v: T) -> String { return v.description }\nfunc main() {\n  print(P(x: 1))\n  print(C())\n  print(E.a)\n  print(\"[\\(P(x: 2))]\")\n  print(P(x: 3), C())\n  print([P(x: 4)])\n  print(show(P(x: 5)))\n  print((P(x: 6), 7))\n}";
    assert_eq!(
        run(source),
        "P(1)\nC:c\nE.a!\n[P(2)]\nP(3) C:c\n[P(4)]\nP(5)\n(P(6), 7)\n"
    );
}

#[test]
fn a_function_whose_body_is_one_expression_returns_it() {
    let source = "struct S { var a: Int\n  func twice() -> Int { a * 2 }\n  func again() { print(a) }\n  func label() -> String { \"S\\(a)\" }\n}\nfunc inc(_ x: Int) -> Int { x + 1 }\nfunc stop() -> Int { fatalError(\"no\") }\nfunc main() {\n  let s = S(a: 3)\n  print(inc(1), s.twice(), s.label())\n  s.again()\n}";
    assert_eq!(run(source), "2 6 S3\n3\n");
}

#[test]
fn a_protocol_may_constrain_its_associated_types_and_itself_in_a_where_clause() {
    let source = "protocol Named { var name: String { get } }\nprotocol Base { func base() -> Int }\nprotocol Shelf where Item: Named, Self: Base {\n  associatedtype Item\n  func first() -> Item\n}\nstruct Cat: Named { var name: String }\nstruct Cats: Shelf {\n  typealias Item = Cat\n  func first() -> Cat { return Cat(name: \"tom\") }\n  func base() -> Int { return 4 }\n}\nfunc show<S: Shelf>(_ s: S) -> String { return s.first().name }\nfunc count<S: Shelf>(_ s: S) -> Int { return s.base() }\nfunc main() {\n  print(show(Cats()), count(Cats()))\n}";
    assert_eq!(run(source), "tom 4\n");
}

#[test]
fn a_where_clause_of_a_protocol_is_enforced_on_the_conforming_types() {
    let source = "protocol Named { var name: String { get } }\nprotocol Shelf where Item: Named {\n  associatedtype Item\n}\nstruct Plain { var x: Int }\nstruct Bad: Shelf {\n  typealias Item = Plain\n}\nfunc main() { }";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_where_clause_of_a_protocol_may_hold_requirements_that_are_not_checked() {
    let source = "protocol P { }\nprotocol Factory { associatedtype Built: P }\nprotocol Q: P where Maker.Built == Self {\n  associatedtype Maker: Factory\n}\nstruct M: Factory { typealias Built = T }\nstruct T: Q { typealias Maker = M }\nfunc f<X: Q>(_ x: X.Type) { }\nfunc main() { f(T.self)\n  print(1) }";
    assert_eq!(run(source), "1\n");
}

#[test]
fn a_type_parameter_named_like_an_associated_type_binds_it() {
    let source = "protocol Source { associatedtype Output\n  func make() -> Output }\nstruct Wrap<Output>: Source {\n  var value: Output\n  func make() -> Output { return value }\n}\nfunc run<S: Source>(_ s: S) -> S.Output { return s.make() }\nfunc main() {\n  print(run(Wrap(value: 5)))\n  print(run(Wrap(value: \"x\")))\n}";
    assert_eq!(run(source), "5\nx\n");
}

#[test]
fn a_name_qualified_with_swift_reaches_the_builtin_behind_a_member_of_the_same_name() {
    let source = "protocol Show { func print() }\nextension Int: Show {\n  func print() { Swift.print(self, terminator: \"\") }\n}\nfunc main() {\n  5.print()\n  Swift.print(\"!\")\n  print(9)\n}";
    assert_eq!(run(source), "5!\n9\n");
}

pub(super) const SHOWN: &str = "protocol Shown { func text() -> String }\nextension Int: Shown { func text() -> String { return \"\\(self)\" } }\nextension String: Shown { func text() -> String { return self } }\n";

#[test]
fn a_type_nested_in_a_generic_type_may_use_the_parameters_of_its_owner() {
    let body = "struct Outer<T: Shown> {\n  let t: T\n  struct Inner<U: Shown> {\n    let u: U\n    func both(t: T) -> String { return t.text() + \" \" + u.text() }\n    func three<V: Shown>(t: T, v: V) -> String { return both(t: t) + \" \" + v.text() }\n  }\n  func inner<U: Shown>(_ u: U) -> Inner<U> { return Inner<U>(u: u) }\n}\nprint(Outer<Int>.Inner<String>(u: \"two\").both(t: 1))\nprint(Outer<Int>.Inner<String>(u: \"two\").three(t: 1, v: 3))\nprint(Outer<Int>(t: 7).inner(\"x\").both(t: 2))";
    assert_eq!(run(&format!("{SHOWN}{body}")), "1 two\n1 two 3\n2 x\n");
}

#[test]
fn a_static_method_is_called_through_the_name_of_its_type() {
    let body = "struct S {\n  var a: Int\n  static func make(_ x: Int) -> S { return S(a: x) }\n}\nstruct G<T> {\n  var a: T\n  static func make(_ x: T) -> G<T> { return G<T>(a: x) }\n  static func count() -> Int { return 3 }\n}\nstruct Outer<T: Shown> {\n  struct Inner<U: Shown> {\n    static func pair(t: T, u: U) -> String { return t.text() + \"/\" + u.text() }\n  }\n}\nprint(S.make(4).a, G<Int>.make(5).a, G<String>.count())\nprint(Outer<Int>.Inner<String>.pair(t: 1, u: \"two\"))";
    assert_eq!(run(&format!("{SHOWN}{body}")), "4 5 3\n1/two\n");
}

#[test]
fn a_class_inherits_the_initializers_of_a_nested_generic_superclass() {
    let body = "struct Outer<T: Shown> {\n  class Inner<U: Shown> {\n    let u: U\n    init(u: U) { self.u = u }\n    func show(t: T) { print(\"base \" + t.text() + u.text()) }\n    func run(t: T) { show(t: t) }\n  }\n}\nclass Sub<X: Shown, Y: Shown>: Outer<Y>.Inner<X> {\n  override func show(t: Y) { print(\"sub\"); super.show(t: t) }\n}\nSub<String, Int>(u: \"a\").run(t: 1)";
    assert_eq!(run(&format!("{SHOWN}{body}")), "sub\nbase 1a\n");
}

#[test]
fn a_class_with_members_that_have_no_default_does_not_inherit_initializers() {
    let source = "class A {\n  var x: Int\n  init(x: Int) { self.x = x }\n}\nclass B: A {\n  var y: Int\n}\nfunc main() { _ = B(x: 1) }";
    assert!(build_error(source).contains("must declare an initializer"));
}

#[test]
fn a_class_with_defaulted_members_inherits_the_initializers_of_its_superclass() {
    let source = "class A {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init(double: Int) { self.x = double * 2 }\n}\nclass B: A {\n  var y = 5\n}\nfunc main() {\n  let b = B(x: 1)\n  let c = B(double: 4)\n  print(b.x, b.y, c.x, c.y)\n}";
    assert_eq!(run(source), "1 5 8 5\n");
}

#[test]
fn an_inherited_initializer_runs_the_deinit_of_the_superclass_once() {
    let source = "class A {\n  var x: Int\n  init(x: Int) { self.x = x }\n  deinit { print(\"gone \\(x)\") }\n}\nclass B: A {\n  var y = 5\n}\nfunc main() {\n  let b = B(x: 1)\n  print(\"made\", b.x, b.y)\n}\nmain()\nprint(\"end\")";
    assert_eq!(run(source), "made 1 5\ngone 1\nend\n");
}

#[test]
fn an_initializer_of_a_generic_type_may_declare_type_parameters() {
    let body = "class Foo<T: Shown> {\n  var d: String\n  init<U: Shown>(_ t: T, _ u: U) { d = t.text() + \" \" + u.text() }\n}\nlet f = Foo<Int>(1, \"two\")\nprint(f.d)";
    assert_eq!(run(&format!("{SHOWN}{body}")), "1 two\n");
}

#[test]
fn an_initializer_of_a_plain_type_may_declare_type_parameters() {
    let body = "struct P {\n  var s: String\n  init<U: Shown>(_ u: U) { s = u.text() }\n}\nclass A {\n  var n: Int\n  init() { n = 0 }\n  init<T>(_ x: Int, _ y: T) { n = x }\n}\nlet p = P(7)\nlet q = P(\"a\")\nprint(p.s, q.s, A(3, true).n, A().n)";
    assert_eq!(run(&format!("{SHOWN}{body}")), "7 a 3 0\n");
}

#[test]
fn a_ternary_picks_one_of_two_values_and_evaluates_only_that_one() {
    assert_eq!(
        main_printing(
            "var calls = 0\nfunc side(_ n: Int) -> Int {\n  calls += 1\n  return n\n}\nlet a = 5\nprint(a > 3 ? side(1) : side(2))\nprint(a > 9 ? side(1) : side(2))\nprint(calls)\nprint(a > 3 ? \"big\" : \"small\")\nlet nested = a < 3 ? 0 : a < 10 ? 1 : 2\nprint(nested)\nprint(1 + (a > 3 ? 10 : 20) * 2)\nprint(a > 3 && a < 9 ? 1 : 0)\nlet flag: Bool = a == 5 ? true : false\nprint(flag)"
        ),
        "1\n2\n2\nbig\n1\n21\n1\ntrue\n"
    );
}

#[test]
fn a_ternary_takes_optionals_enum_cases_and_values_of_any_kind() {
    assert_eq!(
        run(
            "enum Color {\n  case red\n  case green\n}\nclass Box {\n  var n: Int\n}\nstruct P {\n  var x: Int\n}\nfunc main() {\n  let t = true\n  let o: Int? = t ? 4 : nil\n  print(o ?? 0)\n  let p: Int? = t ? nil : 4\n  print(p ?? -1)\n  let c: Color = t ? .green : .red\n  print(c == .green)\n  let b = t ? Box(n: 1) : Box(n: 2)\n  print(b.n)\n  let s = t ? P(x: 3) : P(x: 4)\n  print(s.x)\n  let words = t ? [\"a\", \"b\"] : []\n  print(words.count)\n  let m = t ? \"x\" + \"y\" : \"z\"\n  print(m)\n  let q = t ? o : nil\n  print(q ?? 0)\n  let f = t ? { (x: Int) -> Int in x + 1 } : { (x: Int) -> Int in x }\n  print(f(1))\n}"
        ),
        "4\n-1\ntrue\n1\n3\n2\nxy\n4\n2\n"
    );
}

#[test]
fn a_ternary_may_span_lines_and_sit_in_arguments_and_returns() {
    assert_eq!(
        main_printing(
            "func pick(_ a: Int, _ b: Int) -> Int {\n  return a > b ? a\n    : b\n}\nprint(pick(3, 8))\nlet xs = [1, 2, 3]\nprint(xs.map { $0 % 2 == 0 ? $0 * 10 : $0 }.reduce(0, +))\nprint(pick(xs.count > 2 ? 1 : 2, 0))\nlet maybe: Int? = nil\nprint(maybe ?? 0)\nprint(maybe == nil ? \"empty\" : \"full\")"
        ),
        "8\n24\n1\n0\nempty\n"
    );
}

#[test]
fn a_ternary_is_checked_for_its_condition_and_branch_types() {
    for (body, message) in [
        ("let x = 1 ? 2 : 3", "expected Bool"),
        ("let x = true ? 1 : \"a\"", "expected"),
        ("let x = true ? nil : nil", "nil"),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        assert!(build_error(&source).contains(message), "{body}");
    }
}

#[test]
fn a_ternary_releases_what_it_creates_and_keeps_what_it_borrows() {
    assert_eq!(
        run(
            "class Tracked {\n  var n: Int\n  deinit { print(\"free \\(n)\") }\n}\nfunc make(_ c: Bool, _ k: Tracked) -> Tracked {\n  return c ? k : Tracked(n: 9)\n}\nfunc label(_ c: Bool) -> String {\n  let s = \"kept\"\n  return c ? s : \"x\" + \"y\"\n}\nfunc inner() {\n  let k = Tracked(n: 1)\n  let a = make(true, k)\n  let b = make(false, k)\n  print(a.n + b.n)\n  var total = 0\n  var i = 0\n  while i < 3 {\n    let t = i % 2 == 0 ? Tracked(n: 100 + i) : k\n    total += t.n\n    i += 1\n  }\n  print(total)\n  print(label(true) + label(false))\n}\nfunc main() {\n  inner()\n  print(\"done\")\n}"
        ),
        "10\nfree 100\nfree 102\n203\nkeptxy\nfree 9\nfree 1\ndone\n"
    );
}

#[test]
fn top_level_statements_run_as_the_program_without_a_main_function() {
    assert_eq!(
        run(
            "import Swift\nprint(1)\nlet a = 2\nprint(a + 1)\nfunc f() -> Int {\n  return 10\n}\nprint(f())\nstruct P {\n  var x: Int\n}\nprint(P(x: 4).x)"
        ),
        "1\n3\n10\n4\n"
    );
}

#[test]
fn a_function_reads_and_writes_a_top_level_variable() {
    assert_eq!(
        run(
            "var counter = 0\nfunc bump() {\n  counter += 1\n}\nbump()\nbump()\nprint(counter)\nlet label = \"n\"\nfunc show() {\n  print(label + String(counter))\n}\nshow()\ncounter = 10\nshow()"
        ),
        "2\nn2\nn10\n"
    );
}

#[test]
fn top_level_variables_of_every_kind_can_be_changed_from_a_function() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nclass Box {\n  var n: Int\n}\nvar p = P(x: 1)\nvar xs = [1, 2]\nvar d: [String: Int] = [:]\nvar b = Box(n: 5)\nvar o: Int? = nil\nvar s = \"a\"\nfunc touch() {\n  p.x += 1\n  xs.append(3)\n  xs[0] = 9\n  d[\"k\"] = 7\n  b.n += 1\n  o = 9\n  s += \"b\"\n}\ntouch()\nprint(p.x)\nprint(xs.count + xs[0])\nprint(d[\"k\"] ?? 0)\nprint(b.n)\nprint(o ?? 0)\nprint(s)"
        ),
        "2\n12\n7\n6\n9\nab\n"
    );
}

#[test]
fn closures_and_methods_share_top_level_variables() {
    assert_eq!(
        run(
            "var total = 0\nlet add = { (x: Int) -> Void in\n  total += x\n}\nadd(2)\nadd(3)\nprint(total)\nfunc viaFunc() {\n  [1, 2].forEach { total += $0 }\n}\nviaFunc()\nprint(total)\nstruct S {\n  var v: Int\n  func hit() {\n    total += v\n  }\n}\nS(v: 4).hit()\nprint(total)\nlet shadow = 1\nfunc keep(_ shadow: Int) -> Int {\n  return shadow + 100\n}\nprint(keep(5) + shadow)"
        ),
        "5\n8\n12\n106\n"
    );
}

#[test]
fn top_level_control_flow_and_objects_are_released() {
    assert_eq!(
        run(
            "class T {\n  var n: Int\n  deinit {\n    print(\"free \\(n)\")\n  }\n}\nvar sum = 0\nfor i in 0..<4 {\n  sum += i\n}\nif sum > 3 {\n  print(\"big\")\n} else {\n  print(\"small\")\n}\nwhile sum < 10 {\n  sum += 1\n}\nprint(sum)\nvar t = T(n: 1)\nt = T(n: 2)\nprint(\"end\")"
        ),
        "big\n10\nfree 1\nend\n"
    );
}

#[test]
fn a_program_with_top_level_statements_is_checked_for_main_and_declarations() {
    for (source, message) in [
        ("let a = 1\nlet a = 2", "already declared"),
        ("print(late)\nlet late = 1", "cannot find 'late'"),
        ("let c = 1\nc = 2", "constant"),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_program_without_top_level_statements_still_needs_main() {
    assert!(build_error("func other() {\n}").contains("main"));
}

#[test]
fn a_function_named_main_is_an_ordinary_function_next_to_top_level_statements() {
    assert_eq!(
        run("func main() {\n  print(\"helper\")\n}\nprint(\"top\")\nmain()\nprint(\"end\")"),
        "top\nhelper\nend\n"
    );
}

#[test]
fn void_may_be_written_as_the_result_type_of_any_function() {
    assert_eq!(
        run(
            "protocol Greeter {\n  func greet() -> Void\n}\nstruct S: Greeter {\n  func greet() -> Void {\n    print(3)\n  }\n}\nfunc f() -> Void {\n  print(1)\n}\nfunc g(_ h: () -> Void) -> Void {\n  h()\n}\nf()\ng({ print(2) })\nS().greet()"
        ),
        "1\n2\n3\n"
    );
}

#[test]
fn string_escapes_include_unicode_scalars_and_integer_literals_have_other_bases() {
    assert_eq!(
        main_printing(
            "print(\"a\\u{41}\\u{e9}b\")\nprint(\"x\\ty\\rz\".count)\nprint(0xFF + 0b101 + 0o17 + 1_000)\nprint(0x7fff_ffff_ffff_ffff == 9223372036854775807)"
        ),
        "aAéb\n5\n1275\ntrue\n"
    );
}

#[test]
fn a_parameter_may_have_no_name() {
    assert_eq!(
        run(
            "protocol Sink {\n  func take(_: Int) -> Int\n}\nstruct S: Sink {\n  func take(_: Int) -> Int {\n    return 7\n  }\n}\nfunc ignore(_: Int, _ b: Int, _: String) -> Int {\n  return b\n}\nprint(ignore(1, 2, \"x\") + S().take(9))"
        ),
        "9\n"
    );
}

#[test]
fn access_modifiers_and_inline_attributes_are_accepted_and_ignored() {
    assert_eq!(
        run(
            "public struct S {\n  private(set) var x: Int\n  public func f() -> Int {\n    return x\n  }\n}\n@inline(never)\nfunc g() -> Int {\n  return 2\n}\npublic final class C {\n  internal var n: Int\n  fileprivate func h() -> Int {\n    return n\n  }\n}\n@_eagerMove class D {\n  var m: Int\n}\nfunc take(_ f: @escaping () -> Int) -> Int {\n  return f()\n}\nprint(S(x: 1).f() + g() + C(n: 4).h() + D(m: 8).m + take({ 16 }))"
        ),
        "31\n"
    );
}

#[test]
fn several_names_may_be_declared_together() {
    assert_eq!(
        run(
            "struct P {\n  var x, y: Int\n  let tag: String\n}\nclass C {\n  var a, b, c: Int\n}\nlet one = 1, two = 2\nvar p = P(x: 3, y: 4, tag: \"t\")\nfunc f() -> Int {\n  var s = 0, t = 10\n  s += 5\n  return s + t\n}\nprint(one + two + p.x + p.y + C(a: 1, b: 2, c: 3).c + f())"
        ),
        "28\n"
    );
}

#[test]
fn a_stored_property_may_have_a_default_value() {
    assert_eq!(
        run(
            "struct S {\n  var a = 1\n  var b: Int\n  var tag = \"t\"\n  var on = true\n  var xs: [Int] = []\n}\nclass Node {\n  var value = 7\n  var next: Node? = nil\n}\nlet s = S(b: 2)\nlet t = S(a: 5, b: 6, tag: \"u\", on: false, xs: [1])\nlet n = Node()\nlet m = Node(value: 9, next: n)\nprint(s.a + s.b + t.a + t.b)\nprint(s.tag + t.tag)\nprint(s.on)\nprint(t.on)\nprint(s.xs.count + t.xs.count)\nprint(n.value + (m.next?.value ?? 0) + m.value)\nprint(n.next == nil)"
        ),
        "14\ntu\ntrue\nfalse\n1\n23\ntrue\n"
    );
}

#[test]
fn an_initializer_starts_from_the_default_values_of_its_type() {
    assert_eq!(
        run(
            "class C {\n  var a = 3\n  var b: Int\n  var c = \"x\"\n  init(b: Int) {\n    self.b = b\n  }\n  init(a: Int, b: Int) {\n    self.a = a\n    self.b = b\n    self.c = \"y\"\n  }\n  convenience init() {\n    self.init(b: 40)\n  }\n}\nstruct P {\n  var x = 1\n  var y: Int\n  init(y: Int) {\n    self.y = y\n  }\n}\nlet c = C(b: 4)\nlet d = C(a: 1, b: 2)\nprint(c.a + c.b)\nprint(c.c + d.c)\nprint(d.a + d.b)\nprint(C().b)\nprint(P(y: 5).x + P(y: 5).y)"
        ),
        "7\nxy\n3\n40\n6\n"
    );
}

#[test]
fn an_optional_var_member_starts_as_nil() {
    assert_eq!(
        run(
            "class Node {\n  var value: Int\n  var next: Node?\n  weak var back: Node?\n  init(value: Int) {\n    self.value = value\n  }\n}\nstruct P {\n  var x: Int?\n  var y: Int\n}\nstruct Pair<T> {\n  var a: T\n  var b: T?\n  init(a: T) {\n    self.a = a\n  }\n}\nclass Box<T> {\n  var value: T\n  var next: Box<T>?\n}\nlet n = Node(value: 1)\nprint(n.next == nil)\nprint(n.back == nil)\nlet p = P(y: 2)\nprint(p.x == nil)\nprint(P(x: 5, y: 2).x ?? 0)\nlet q = Pair(a: 3)\nprint(q.b == nil)\nlet a = Box(value: 1)\nlet b = Box(value: 2, next: a)\nprint(a.next == nil)\nprint(b.next == nil)"
        ),
        "true\ntrue\ntrue\n5\ntrue\ntrue\nfalse\n"
    );
}

#[test]
fn an_optional_var_member_is_not_given_a_value_twice_by_a_delegating_initializer() {
    assert_eq!(
        run(
            "class C {\n  var a: Int\n  var link: C?\n  init(a: Int) {\n    self.a = a\n  }\n  convenience init() {\n    self.init(a: 9)\n  }\n}\nlet c = C()\nprint(c.a)\nprint(c.link == nil)"
        ),
        "9\ntrue\n"
    );
}

#[test]
fn an_initializer_must_still_set_an_optional_let_member() {
    let message = build_error(
        "class Node {\n  var value: Int\n  let next: Node?\n  init(value: Int) {\n    self.value = value\n  }\n}\nfunc main() {\n}",
    );
    assert!(message.contains("next"), "{message}");
}

#[test]
fn a_marker_attribute_on_a_protocol_has_no_effect() {
    assert_eq!(
        run("@_marker protocol Tag {}\nstruct S: Tag {}\nlet s = S()\nprint(1)"),
        "1\n"
    );
}
