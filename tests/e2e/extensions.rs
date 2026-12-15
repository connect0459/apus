use super::*;

#[test]
fn an_extension_adds_methods_and_initializers_to_a_type_declared_anywhere() {
    assert_eq!(
        run(
            "extension Point {\n  func sum() -> Int {\n    return x + y\n  }\n  mutating func shift(by n: Int) {\n    x += n\n  }\n  init(both n: Int) {\n    self.x = n\n    self.y = n\n  }\n}\nextension Counter {\n  func bump() -> Int {\n    n += 1\n    return n\n  }\n}\nextension Color {\n  func code() -> Int {\n    switch self {\n    case .red: return 1\n    case .green: return 2\n    }\n  }\n}\nstruct Point {\n  var x: Int\n  var y: Int\n}\nclass Counter {\n  var n: Int\n}\nenum Color {\n  case red\n  case green\n}\nvar p = Point(both: 3)\np.shift(by: 4)\nprint(p.sum())\nlet c = Counter(n: 0)\nprint(c.bump() + c.bump())\nprint(Color.green.code())"
        ),
        "10\n3\n2\n"
    );
}

#[test]
fn an_extension_declares_a_conformance_and_binds_an_associated_type() {
    assert_eq!(
        run(
            "protocol Source {\n  associatedtype Item\n  func first() -> Item\n}\nprotocol Named {\n  func name() -> String\n}\nstruct S {\n  var v: Int\n}\nextension S: Named {\n  func name() -> String {\n    return \"s\" + String(v)\n  }\n}\nextension S: Source {\n  typealias Item = Int\n  func first() -> Int {\n    return v\n  }\n}\nfunc show<T: Named>(_ t: T) -> String {\n  return t.name()\n}\nfunc item<T: Source>(_ t: T) -> T.Item {\n  return t.first()\n}\nlet boxed: Named = S(v: 2)\nprint(show(S(v: 1)) + boxed.name())\nprint(item(S(v: 8)))"
        ),
        "s1s2\n8\n"
    );
}

#[test]
fn an_extension_may_add_methods_and_conformances_to_the_basic_types() {
    assert_eq!(
        run(
            "protocol Describable {\n  func describe() -> String\n}\nextension Int: Describable {\n  func describe() -> String {\n    return \"int \" + String(self)\n  }\n  func doubled() -> Int {\n    return self * 2\n  }\n}\nextension String: Describable {\n  func describe() -> String {\n    return \"string \" + self\n  }\n}\nextension Bool {\n  func flipped() -> Bool {\n    return !self\n  }\n}\nfunc show<T: Describable>(_ t: T) -> String {\n  return t.describe()\n}\nprint(5.describe())\nprint(show(7))\nprint(show(\"x\"))\nprint(21.doubled())\nprint(true.flipped())\nlet n = 4\nprint(n.doubled().describe())"
        ),
        "int 5\nint 7\nstring x\n42\nfalse\nint 8\n"
    );
}

#[test]
fn an_extension_of_a_generic_type_sees_its_type_parameters() {
    assert_eq!(
        run(
            "extension Box {\n  func twice() -> [T] {\n    return [value, value]\n  }\n  func map<U>(_ f: (T) -> U) -> Box<U> {\n    return Box<U>(value: f(value))\n  }\n}\nstruct Box<T> {\n  var value: T\n}\nprint(Box(value: 3).twice().count)\nprint(Box(value: 4).map { $0 + 1 }.value)\nprint(Box(value: \"s\").twice()[1])"
        ),
        "2\n5\ns\n"
    );
}

#[test]
fn extensions_are_checked() {
    for (source, message) in [
        (
            "extension Missing {\n  func f() { }\n}\nfunc main() {\n}",
            "unknown type 'Missing'",
        ),
        (
            "struct S {\n}\nextension S where S: Equatable {\n}\nfunc main() {\n}",
            "'S' is not a type parameter of 'S'",
        ),
        (
            "struct S {\n  func f() { }\n}\nextension S {\n  func f() { }\n}\nfunc main() {\n}",
            "f",
        ),
        (
            "struct S {\n}\nextension S {\n  var x: Int\n}\nfunc main() {\n}",
            "stored propert",
        ),
        (
            "extension Optional {\n  func f() { }\n}\nfunc main() {\n}",
            "cannot be extended",
        ),
        (
            "protocol P {\n  func f()\n}\nextension Int: P {\n}\nfunc main() {\n}",
            "'f'",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_method_of_a_constrained_extension_is_available_where_the_requirement_holds() {
    assert_eq!(
        run(
            "protocol Describable {\n  func describe() -> String\n}\nextension Int: Describable {\n  func describe() -> String {\n    return \"int \" + String(self)\n  }\n}\nstruct Box<T> {\n  var value: T\n}\nextension Box where T: Describable {\n  func show() -> String {\n    return value.describe()\n  }\n}\nextension Box {\n  func plain() -> Int {\n    return 1\n  }\n}\nprint(Box(value: 5).show())\nprint(Box(value: true).plain())"
        ),
        "int 5\n1\n"
    );
}

#[test]
fn a_method_of_a_constrained_extension_is_rejected_where_the_requirement_fails() {
    assert!(
        build_error(
            "protocol Describable {\n  func describe() -> String\n}\nstruct Box<T> {\n  var value: T\n}\nextension Box where T: Describable {\n  func show() -> String {\n    return value.describe()\n  }\n}\nprint(Box(value: true).show())"
        )
        .contains("does not conform to the protocol 'Describable'")
    );
}

#[test]
fn a_same_type_requirement_lets_a_method_use_the_type_argument_as_that_type() {
    assert_eq!(
        run(
            "struct Box<T> {\n  var value: T\n}\nextension Box where T == Int {\n  func doubled() -> Int {\n    return value * 2\n  }\n}\nextension Box where T == String {\n  func shout() -> String {\n    return value + \"!\"\n  }\n}\nprint(Box(value: 4).doubled())\nprint(Box(value: \"hi\").shout())"
        ),
        "8\nhi!\n"
    );
}

#[test]
fn a_method_with_a_same_type_requirement_is_rejected_for_another_type_argument() {
    assert!(
        !build_error(
            "struct Box<T> {\n  var value: T\n}\nextension Box where T == Int {\n  func doubled() -> Int {\n    return value * 2\n  }\n}\nprint(Box(value: \"s\").doubled())"
        )
        .is_empty()
    );
}

#[test]
fn a_conditional_conformance_holds_for_the_type_arguments_that_satisfy_it() {
    assert_eq!(
        run(
            "protocol P {\n  func foo() -> Int\n}\nextension Int: P {\n  func foo() -> Int {\n    return 1\n  }\n}\nstruct Y<T> {\n  var wrapped: T\n}\nextension Y: P where T: P {\n  func foo() -> Int {\n    return wrapped.foo() + 10\n  }\n}\nfunc call<U: P>(_ u: U) -> Int {\n  return u.foo()\n}\nprint(call(Y(wrapped: 5)))\nprint(call(Y(wrapped: Y(wrapped: 5))))"
        ),
        "11\n21\n"
    );
}

#[test]
fn a_conditional_conformance_holds_in_a_generic_function_whose_bound_satisfies_it() {
    assert_eq!(
        run(
            "protocol P {\n  func foo() -> Int\n}\nextension Int: P {\n  func foo() -> Int {\n    return 1\n  }\n}\nstruct Y<T> {\n  var wrapped: T\n}\nextension Y: P where T: P {\n  func foo() -> Int {\n    return wrapped.foo() + 10\n  }\n}\nfunc call<U: P>(_ u: U) -> Int {\n  return u.foo()\n}\nfunc wrap<T: P>(_ t: T) -> Int {\n  return call(Y(wrapped: t))\n}\nprint(wrap(7))"
        ),
        "11\n"
    );
}

#[test]
fn a_conditional_conformance_is_rejected_for_a_type_argument_that_fails_it() {
    assert!(
        build_error(
            "protocol P {\n  func foo() -> Int\n}\nstruct Y<T> {\n  var wrapped: T\n}\nextension Y: P where T: P {\n  func foo() -> Int {\n    return wrapped.foo()\n  }\n}\nfunc call<U: P>(_ u: U) -> Int {\n  return u.foo()\n}\nprint(call(Y(wrapped: true)))"
        )
        .contains("does not conform to the protocol 'P'")
    );
}

#[test]
fn a_conditional_conformance_may_require_a_type_argument_to_be_one_type() {
    assert_eq!(
        run(
            "protocol P {\n  func foo() -> Int\n}\nstruct Y<T> {\n  var wrapped: T\n}\nextension Y: P where T == Int {\n  func foo() -> Int {\n    return wrapped + 1\n  }\n}\nfunc call<U: P>(_ u: U) -> Int {\n  return u.foo()\n}\nprint(call(Y(wrapped: 5)))"
        ),
        "6\n"
    );
    assert!(
        build_error(
            "protocol P {\n  func foo() -> Int\n}\nstruct Y<T> {\n  var wrapped: T\n}\nextension Y: P where T == Int {\n  func foo() -> Int {\n    return wrapped + 1\n  }\n}\nfunc call<U: P>(_ u: U) -> Int {\n  return u.foo()\n}\nprint(call(Y(wrapped: \"s\")))"
        )
        .contains("does not conform to the protocol 'P'")
    );
}

#[test]
fn a_conditional_conformance_names_a_known_protocol() {
    assert!(
        build_error(
            "struct Y<T> {\n  var wrapped: T\n}\nextension Y: Missing where T == Int {\n}\nfunc main() {\n}"
        )
        .contains("Missing")
    );
}

#[test]
fn an_extension_adds_methods_to_an_array_where_its_element_type_allows() {
    assert_eq!(
        run(
            "extension Array where Element == Int {\n  func total() -> Int {\n    var sum = 0\n    for x in self {\n      sum += x\n    }\n    return sum\n  }\n}\nextension Array {\n  func second() -> Element? {\n    if count < 2 {\n      return nil\n    }\n    return self[1]\n  }\n}\nlet xs = [1, 2, 3]\nprint(xs.total())\nprint(xs.second() ?? 0)\nprint([\"a\", \"b\"].second() ?? \"\")"
        ),
        "6\n2\nb\n"
    );
}

#[test]
fn an_extension_adds_methods_to_a_dictionary_and_a_set() {
    assert_eq!(
        run(
            "extension Dictionary where Value == Int {\n  func sumOfValues() -> Int {\n    var sum = 0\n    for (_, v) in self {\n      sum += v\n    }\n    return sum\n  }\n}\nextension Set {\n  func size() -> Int {\n    return count\n  }\n}\nlet d = [\"a\": 1, \"b\": 2]\nlet s: Set<String> = [\"x\", \"y\", \"z\"]\nprint(d.sumOfValues())\nprint(s.size())"
        ),
        "3\n3\n"
    );
}

#[test]
fn an_array_extension_is_rejected_for_an_element_type_that_fails_its_requirement() {
    assert!(
        !build_error(
            "extension Array where Element == Int {\n  func total() -> Int {\n    return 0\n  }\n}\nprint([\"a\"].total())"
        )
        .is_empty()
    );
}

#[test]
fn an_array_conforms_to_a_protocol_where_its_elements_do() {
    assert_eq!(
        run(
            "protocol Sized {\n  func size() -> Int\n}\nextension Int: Sized {\n  func size() -> Int {\n    return 1\n  }\n}\nextension Array: Sized where Element: Sized {\n  func size() -> Int {\n    var sum = 0\n    for x in self {\n      sum += x.size()\n    }\n    return sum\n  }\n}\nfunc total<T: Sized>(_ t: T) -> Int {\n  return t.size()\n}\nprint(total([1, 2, 3]))\nprint(total([[1], [2, 3]]))"
        ),
        "3\n3\n"
    );
}

#[test]
fn a_protocol_extension_adds_a_method_to_every_conforming_type() {
    assert_eq!(
        run(
            "protocol Named {\n  func name() -> String\n}\nextension Named {\n  func greet() -> String {\n    return \"hello \" + self.name()\n  }\n}\nstruct A: Named {\n  func name() -> String {\n    return \"a\"\n  }\n}\nclass B: Named {\n  func name() -> String {\n    return \"b\"\n  }\n}\nextension Int: Named {\n  func name() -> String {\n    return \"int\"\n  }\n}\nfunc greeting<T: Named>(_ t: T) -> String {\n  return t.greet()\n}\nprint(A().greet())\nprint(B().greet())\nprint(5.greet())\nprint(greeting(A()))"
        ),
        "hello a\nhello b\nhello int\nhello a\n"
    );
}

#[test]
fn a_protocol_extension_supplies_a_default_for_a_requirement() {
    assert_eq!(
        run(
            "protocol Shape {\n  func area() -> Int\n  func describe() -> String\n}\nextension Shape {\n  func describe() -> String {\n    return \"area \" + String(self.area())\n  }\n}\nstruct Sq: Shape {\n  var s: Int\n  func area() -> Int {\n    return s * s\n  }\n}\nstruct Odd: Shape {\n  func area() -> Int {\n    return 1\n  }\n  func describe() -> String {\n    return \"odd\"\n  }\n}\nfunc show<T: Shape>(_ t: T) -> String {\n  return t.describe()\n}\nprint(Sq(s: 2).describe())\nprint(show(Sq(s: 3)))\nprint(show(Odd()))"
        ),
        "area 4\narea 9\nodd\n"
    );
}

#[test]
fn a_default_from_a_protocol_extension_runs_through_a_protocol_value() {
    assert_eq!(
        run(
            "protocol Shape {\n  func area() -> Int\n  func describe() -> String\n}\nextension Shape {\n  func describe() -> String {\n    return \"area \" + String(self.area())\n  }\n}\nstruct Sq: Shape {\n  var s: Int\n  func area() -> Int {\n    return s * s\n  }\n}\nclass Circle: Shape {\n  func area() -> Int {\n    return 3\n  }\n}\nstruct Odd: Shape {\n  func area() -> Int {\n    return 1\n  }\n  func describe() -> String {\n    return \"odd\"\n  }\n}\nlet shapes: [Shape] = [Sq(s: 2), Circle(), Odd()]\nfor s in shapes {\n  print(s.describe())\n}"
        ),
        "area 4\narea 3\nodd\n"
    );
}

#[test]
fn a_protocol_extension_method_may_call_other_methods_without_self_and_extends_inherited_protocols()
{
    assert_eq!(
        run(
            "protocol Q {\n  func base() -> Int\n}\nprotocol P: Q {\n  func name() -> String\n}\nextension Q {\n  func twice() -> Int {\n    return base() * 2\n  }\n}\nextension P {\n  func label() -> String {\n    return name() + String(twice())\n  }\n}\nstruct S: P {\n  func name() -> String {\n    return \"s\"\n  }\n  func base() -> Int {\n    return 4\n  }\n  func both() -> Int {\n    return twice() + 1\n  }\n}\nprint(S().label())\nprint(S().both())"
        ),
        "s8\n9\n"
    );
}

#[test]
fn a_protocol_extension_cannot_be_mutating_or_declare_conformances() {
    for (source, message) in [
        (
            "protocol P {\n}\nextension P {\n  mutating func f() { }\n}\nfunc main() {\n}",
            "mutating",
        ),
        (
            "protocol P {\n}\nprotocol Q {\n}\nextension P: Q {\n}\nfunc main() {\n}",
            "conformances",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_protocol_without_a_default_still_requires_its_methods() {
    assert!(
        build_error(
            "protocol Shape {\n  func area() -> Int\n  func describe() -> String\n}\nextension Shape {\n  func other() -> Int {\n    return 1\n  }\n}\nstruct Sq: Shape {\n  func area() -> Int {\n    return 1\n  }\n}\nfunc main() {\n}"
        )
        .contains("describe")
    );
}

#[test]
fn a_protocol_extension_method_may_require_more_of_self() {
    assert_eq!(
        run(
            "protocol Named {\n  func name() -> String\n}\nprotocol Aged {\n  func age() -> Int\n}\nextension Named where Self: Aged {\n  func card() -> String {\n    return self.name() + String(self.age())\n  }\n}\nstruct A: Named, Aged {\n  func name() -> String {\n    return \"a\"\n  }\n  func age() -> Int {\n    return 3\n  }\n}\nprint(A().card())"
        ),
        "a3\n"
    );
    assert!(
        build_error(
            "protocol Named {\n  func name() -> String\n}\nprotocol Aged {\n  func age() -> Int\n}\nextension Named where Self: Aged {\n  func card() -> String {\n    return self.name()\n  }\n}\nstruct B: Named {\n  func name() -> String {\n    return \"b\"\n  }\n}\nprint(B().card())"
        )
        .contains("does not conform to the protocol 'Aged'")
    );
}

#[test]
fn an_initializer_in_an_extension_of_array_builds_the_whole_array() {
    assert_eq!(
        run(
            "extension Array {\n  init(twice x: Element) {\n    self = [x, x]\n  }\n  init(grown x: Element, by n: Int) {\n    self = []\n    for _ in 0..<n { self.append(x) }\n  }\n}\nfor i in 0..<3 {\n  print([String](grown: \"a\" + String(i), by: 2))\n}\nlet b = Array<String>(twice: \"s\")\nprint(b.count)\nlet c: [Int] = Array(twice: 9)\nprint(c)\nprint([Int](repeating: 1, count: 2))\nprint(Array([1, 2]))"
        ),
        "[\"a0\", \"a0\"]\n[\"a1\", \"a1\"]\n[\"a2\", \"a2\"]\n2\n[9, 9]\n[1, 1]\n[1, 2]\n"
    );
}

#[test]
fn an_initializer_in_an_extension_of_set_or_dictionary_builds_the_whole_collection() {
    assert_eq!(
        run(
            "extension Set {\n  init(single x: Element) {\n    self = [x]\n  }\n}\nextension Dictionary {\n  init(one k: Key, _ v: Value) {\n    self = [k: v]\n  }\n}\nprint(Set<Int>(single: 5).count)\nprint(Dictionary<String, Int>(one: \"k\", 7)[\"k\"]!)"
        ),
        "1\n7\n"
    );
}

#[test]
fn an_initializer_in_an_extension_of_array_must_assign_self_on_every_path() {
    let message = build_error(
        "extension Array {\n  init(maybe x: Element, _ on: Bool) {\n    if on { self = [x] }\n  }\n}\nprint([Int](maybe: 1, true))",
    );
    assert!(message.contains("'self'"), "{message}");
}

#[test]
fn an_initializer_in_a_constrained_extension_of_array_applies_to_that_element_type() {
    assert_eq!(
        run(
            "class Foo {}\nextension Array where Element == Foo {\n  init(withAThing: String) {\n    self = [Foo(), Foo(), Foo()]\n  }\n}\nlet foos = [Foo](withAThing: \"Hi\")\nprint(foos.count)"
        ),
        "3\n"
    );
}

#[test]
fn an_initializer_can_have_its_own_where_clause() {
    assert_eq!(
        run(
            "struct Box<T> {\n  var v: T\n  init(_ v: T) {\n    self.v = v\n  }\n  init(same v: T) where T == Int {\n    self.v = v + 1\n  }\n}\nprint(Box(same: 4).v)"
        ),
        "5\n"
    );
}

#[test]
fn an_initializer_of_an_array_extension_may_build_self_with_a_closure() {
    assert_eq!(
        run(
            "class Foo {}\nclass Bar {\n  var foo = Foo()\n}\nextension Array where Element == Foo {\n  init(withAThing: String) {\n    self = [Bar(), Bar(), Bar()].map { $0.foo }\n  }\n}\nprint([Foo](withAThing: \"Hi\").count)"
        ),
        "3\n"
    );
}

#[test]
fn an_initializer_in_an_extension_keeps_the_memberwise_initializer_of_a_struct() {
    assert_eq!(
        run(
            "struct S {\n  var a = 1\n  var b: Int\n}\nextension S {\n  init(q: String) {\n    self = S(a: 2, b: 3)\n  }\n}\nprint(S(q: \"x\").a)\nprint(S(a: 5, b: 6).b)\nprint(S(b: 7).a)"
        ),
        "2\n6\n1\n"
    );
}

#[test]
fn an_initializer_in_the_body_of_a_struct_still_replaces_the_memberwise_initializer() {
    let message = build_error(
        "struct S {\n  var a: Int\n  init(z: Int) {\n    a = z\n  }\n}\nprint(S(a: 3).a)",
    );
    assert!(message.contains("label"), "{message}");
}

#[test]
fn a_generic_struct_keeps_its_memberwise_initializer_next_to_an_extension_initializer() {
    assert_eq!(
        run(
            "struct Box<T> {\n  var v: T\n}\nextension Box where T == Int {\n  init(zero: Bool) {\n    self = Box(v: 0)\n  }\n}\nprint(Box(zero: true).v)\nprint(Box(v: \"s\").v)"
        ),
        "0\ns\n"
    );
}

#[test]
fn a_mutating_method_of_a_basic_type_changes_the_variable_it_is_called_on() {
    let source = "extension Int {\n  mutating func bump() { self += 1 }\n  mutating func twice(by n: Int) { self += n; self += n }\n}\nextension Bool {\n  mutating func flip() { self = !self }\n}\nextension String {\n  mutating func shout() { self = self + \"!\" }\n}\nstruct H { var count = 0 }\nfunc main() {\n  var n = 1\n  n.bump()\n  n.twice(by: 5)\n  var b = false\n  b.flip()\n  var s = \"hi\"\n  s.shout()\n  var h = H()\n  h.count.bump()\n  print(n, b, s, h.count)\n}";
    assert_eq!(run(source), "12 true hi! 1\n");
}

#[test]
fn a_mutating_method_of_a_basic_type_cannot_be_called_on_a_constant() {
    let source = "extension Int {\n  mutating func bump() { self += 1 }\n}\nfunc main() {\n  let n = 1\n  n.bump()\n}";
    assert!(build_error(source).contains("constant"));
}

#[test]
fn an_initializer_of_a_basic_type_assigns_self_and_satisfies_a_protocol() {
    let source = "protocol Initializable {\n  init()\n}\nextension Bool: Initializable {\n  init() { self = true }\n}\nextension Int {\n  init(twice n: Int) { self = n * 2 }\n}\nfunc make<T: Initializable>(_ t: T.Type) -> T { return T() }\nfunc main() {\n  print(Bool(), make(Bool.self), Int(twice: 4))\n}";
    assert_eq!(run(source), "true true 8\n");
}
