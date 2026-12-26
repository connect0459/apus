use super::*;

#[test]
fn a_generic_function_calls_a_requirement_of_its_constraint() {
    let source = format!(
        "{SHAPE_PROTOCOL}func total<T: Shape>(_ a: T, _ b: T) -> Int {{\n  return a.area() + b.area()\n}}\nfunc main() {{\n  print(total(Square(side: 2), Square(side: 3)))\n  print(total(Rect(w: 2, h: 5), Rect(w: 1, h: 1)))\n}}"
    );
    assert_eq!(run(&source), "13\n11\n");
}

#[test]
fn a_class_and_an_enum_can_conform_to_a_protocol() {
    let source = "protocol Named {\n  func code() -> Int\n}\nclass Dog: Named {\n  var n: Int\n  func code() -> Int { return n }\n}\nenum Color: Named {\n  case red, green\n  func code() -> Int {\n    switch self {\n    case .red: return 1\n    case .green: return 2\n    }\n  }\n}\nfunc show<T: Named>(_ x: T) {\n  print(x.code())\n}\nfunc main() {\n  show(Dog(n: 7))\n  show(Color.green)\n}";
    assert_eq!(run(source), "7\n2\n");
}

#[test]
fn a_subclass_conforms_through_its_superclass_and_dispatches_dynamically() {
    let source = "protocol Named {\n  func code() -> Int\n}\nclass Animal: Named {\n  func code() -> Int { return 1 }\n}\nclass Cat: Animal {\n  override func code() -> Int { return 2 }\n}\nfunc show<T: Named>(_ x: T) {\n  print(x.code())\n}\nfunc main() {\n  let a: Animal = Cat()\n  show(a)\n  show(Animal())\n  show(Cat())\n}";
    assert_eq!(run(source), "2\n1\n2\n");
}

#[test]
fn a_requirement_may_take_arguments_and_the_self_type() {
    let source = "protocol Joinable {\n  func join(_ other: Self, by: Int) -> Self\n}\nstruct Num: Joinable {\n  var v: Int\n  func join(_ other: Num, by: Int) -> Num { return Num(v: v + other.v + by) }\n}\nfunc combine<T: Joinable>(_ a: T, _ b: T) -> T {\n  return a.join(b, by: 100)\n}\nfunc main() {\n  print(combine(Num(v: 1), Num(v: 2)).v)\n}";
    assert_eq!(run(source), "103\n");
}

#[test]
fn a_mutating_requirement_changes_the_caller_variable() {
    let source = "protocol Counter {\n  mutating func bump()\n  func value() -> Int\n}\nstruct Tally: Counter {\n  var n: Int\n  mutating func bump() { n += 1 }\n  func value() -> Int { return n }\n}\nfunc twice<T: Counter>(_ c: T) -> Int {\n  var x = c\n  x.bump()\n  x.bump()\n  return x.value()\n}\nfunc main() {\n  print(twice(Tally(n: 5)))\n}";
    assert_eq!(run(source), "7\n");
}

#[test]
fn a_constraint_may_list_several_protocols() {
    let source = "protocol A {\n  func a() -> Int\n}\nprotocol B {\n  func b() -> Int\n}\nstruct Both: A, B {\n  var x: Int\n  func a() -> Int { return x }\n  func b() -> Int { return x * 2 }\n}\nfunc sum<T: A & B>(_ v: T) -> Int {\n  return v.a() + v.b()\n}\nfunc main() {\n  print(sum(Both(x: 4)))\n}";
    assert_eq!(run(source), "12\n");
}

#[test]
fn a_constrained_value_can_be_passed_to_another_constrained_function() {
    let source = format!(
        "{SHAPE_PROTOCOL}func area_of<T: Shape>(_ s: T) -> Int {{ return s.area() }}\nfunc twice<T: Shape>(_ s: T) -> Int {{\n  return area_of(s) * 2\n}}\nfunc main() {{\n  print(twice(Square(side: 3)))\n}}"
    );
    assert_eq!(run(&source), "18\n");
}

#[test]
fn a_generic_type_may_constrain_its_parameter() {
    let source = format!(
        "{SHAPE_PROTOCOL}struct Holder<T: Shape> {{\n  var item: T\n  func double() -> Int {{ return item.area() * 2 }}\n}}\nfunc main() {{\n  let h = Holder(item: Square(side: 3))\n  print(h.double())\n  let r = Holder(item: Rect(w: 2, h: 3))\n  print(r.double())\n}}"
    );
    assert_eq!(run(&source), "18\n12\n");
}

#[test]
fn a_generic_method_may_have_a_constrained_parameter() {
    let source = format!(
        "{SHAPE_PROTOCOL}struct Scale {{\n  var k: Int\n  func apply<T: Shape>(_ s: T) -> Int {{ return s.area() * k }}\n}}\nfunc main() {{\n  print(Scale(k: 3).apply(Square(side: 2)))\n}}"
    );
    assert_eq!(run(&source), "12\n");
}

#[test]
fn equatable_gives_a_type_parameter_equality() {
    let source = "enum Color { case red, green }\nfunc same<T: Equatable>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc differ<T: Equatable>(_ a: T, _ b: T) -> Bool { return a != b }\nfunc main() {\n  print(same(1, 1))\n  print(same(1, 2))\n  print(same(\"a\", \"a\"))\n  print(differ(\"a\", \"b\"))\n  print(same(true, false))\n  print(same(Color.red, Color.red))\n  print(differ(Color.red, Color.green))\n}";
    assert_eq!(run(source), "true\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\n");
}

#[test]
fn a_struct_that_declares_equatable_is_compared_member_by_member() {
    let source = "struct P: Equatable {\n  var x: Int\n  var name: String\n}\nfunc same<T: Equatable>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc main() {\n  print(same(P(x: 1, name: \"a\"), P(x: 1, name: \"a\")))\n  print(same(P(x: 1, name: \"a\"), P(x: 1, name: \"b\")))\n}";
    assert_eq!(run(source), "true\nfalse\n");
}

#[test]
fn comparable_gives_a_type_parameter_ordering_and_equality() {
    let source = "func largest<T: Comparable>(_ a: T, _ b: T) -> T {\n  if a > b { return a }\n  return b\n}\nfunc inside<T: Comparable>(_ x: T, _ lo: T, _ hi: T) -> Bool {\n  return x >= lo && x <= hi && x != hi\n}\nfunc smaller<T: Comparable>(_ a: T, _ b: T) -> Bool { return a < b }\nfunc main() {\n  print(largest(3, 9))\n  print(largest(9, 3))\n  print(inside(5, 1, 9))\n  print(inside(9, 1, 9))\n  print(smaller(1, 2))\n}";
    assert_eq!(run(source), "9\n9\ntrue\nfalse\ntrue\n");
}

#[test]
fn protocol_calls_in_a_generic_function_are_instantiated_per_type() {
    let source = format!(
        "{SHAPE_PROTOCOL}func area_of<T: Shape>(_ s: T) -> Int {{ return s.area() }}\nfunc main() {{\n  print(area_of(Square(side: 2)))\n  print(area_of(Rect(w: 3, h: 4)))\n  print(area_of(Square(side: 5)))\n}}"
    );
    assert_eq!(run(&source), "4\n12\n25\n");
}

#[test]
fn a_type_that_does_not_conform_is_rejected_at_the_call() {
    let source = format!(
        "{SHAPE_PROTOCOL}struct Other {{\n  var x: Int\n}}\nfunc area_of<T: Shape>(_ s: T) -> Int {{ return s.area() }}\nfunc main() {{\n  print(area_of(Other(x: 1)))\n}}"
    );
    let message = build_error(&source);
    assert!(
        message.contains("Other") && message.contains("Shape"),
        "{message}"
    );
}

#[test]
fn a_conforming_type_must_implement_every_requirement() {
    let source = "protocol P {\n  func a() -> Int\n  func b() -> Int\n}\nstruct S: P {\n  var x: Int\n  func a() -> Int { return x }\n}\nfunc main() { }";
    assert!(build_error(source).contains("'b'"));
}

#[test]
fn an_implementation_must_match_the_requirement_signature() {
    let wrong_result = "protocol P {\n  func a() -> Int\n}\nstruct S: P {\n  var x: Int\n  func a() -> Bool { return true }\n}\nfunc main() { }";
    assert!(build_error(wrong_result).contains("'a'"));
    let wrong_label = "protocol P {\n  func a(x: Int) -> Int\n}\nstruct S: P {\n  var x: Int\n  func a(_ x: Int) -> Int { return x }\n}\nfunc main() { }";
    assert!(build_error(wrong_label).contains("'a'"));
    let not_mutating = "protocol P {\n  mutating func a()\n}\nstruct S: P {\n  var x: Int\n  func a() { }\n}\nfunc main() { }";
    assert!(build_error(not_mutating).contains("mutating"));
}

#[test]
fn a_conformance_must_name_a_protocol() {
    let unknown = "struct S: Nothing {\n  var x: Int\n}\nfunc main() { }";
    assert!(build_error(unknown).contains("Nothing"));
    let class_name = "class A {\n  var x: Int\n}\nstruct S: A {\n  var x: Int\n}\nfunc main() { }";
    assert!(build_error(class_name).contains("not a protocol"));
}

#[test]
fn a_constraint_must_name_a_protocol() {
    let source = "struct A {\n  var x: Int\n}\nfunc f<T: A>(_ x: T) { }\nfunc main() { }";
    assert!(build_error(source).contains("not a protocol"));
}

#[test]
fn a_method_outside_the_constraint_cannot_be_called() {
    let source = "protocol P {\n  func a() -> Int\n}\nfunc f<T: P>(_ x: T) -> Int { return x.b() }\nfunc main() { }";
    assert!(build_error(source).contains("'b'"));
    let none = "func f<T>(_ x: T) -> Int { return x.a() }\nfunc main() { }";
    assert!(!build_error(none).is_empty());
}

#[test]
fn an_operator_needs_the_matching_standard_protocol() {
    let none = "func f<T>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc main() { }";
    assert!(!build_error(none).is_empty());
    let equatable_only =
        "func f<T: Equatable>(_ a: T, _ b: T) -> Bool { return a < b }\nfunc main() { }";
    assert!(!build_error(equatable_only).is_empty());
}

#[test]
fn a_constrained_value_cannot_flow_into_a_stronger_constraint() {
    let source = "protocol P {\n  func a() -> Int\n}\nprotocol Q {\n  func b() -> Int\n}\nfunc needs_q<T: Q>(_ x: T) -> Int { return x.b() }\nfunc f<T: P>(_ x: T) -> Int { return needs_q(x) }\nfunc main() { }";
    assert!(build_error(source).contains("Q"));
}

#[test]
fn a_bool_is_not_comparable() {
    let source = "func f<T: Comparable>(_ a: T, _ b: T) -> Bool { return a < b }\nfunc main() {\n  print(f(true, false))\n}";
    assert!(build_error(source).contains("Comparable"));
}

#[test]
fn equatable_cannot_be_declared_by_a_type_with_a_class_member() {
    let source =
        "class Box {\n  var v: Int\n}\nstruct S: Equatable {\n  var b: Box\n}\nfunc main() { }";
    assert!(build_error(source).contains("equality is not supported"));
}

#[test]
fn a_protocol_name_cannot_be_reused() {
    let twice = "protocol P {\n  func a()\n}\nprotocol P {\n  func b()\n}\nfunc main() { }";
    assert!(build_error(twice).contains("duplicate"));
    let builtin = "protocol Equatable {\n  func a()\n}\nfunc main() { }";
    assert!(build_error(builtin).contains("Equatable"));
}

#[test]
fn a_protocol_without_self_requirements_can_be_used_as_a_type() {
    let source = "protocol P {\n  func a() -> Int\n}\nfunc f(_ x: P) { }\nfunc main() { }";
    assert_eq!(run(source), "");
}

pub(super) const CONTAINER: &str = "protocol Container {\n  associatedtype Item\n  func first() -> Item\n  func count() -> Int\n}\nstruct IntBox: Container {\n  typealias Item = Int\n  var v: Int\n  func first() -> Int { return v }\n  func count() -> Int { return 1 }\n}\nstruct Label: Container {\n  typealias Item = String\n  var text: String\n  func first() -> String { return text }\n  func count() -> Int { return 2 }\n}\n";

#[test]
fn a_function_may_return_the_associated_type_of_its_parameter() {
    let source = format!(
        "{CONTAINER}func head<C: Container>(_ c: C) -> C.Item {{ return c.first() }}\nfunc main() {{\n  print(head(IntBox(v: 5)))\n  print(head(Label(text: \"hi\")))\n}}"
    );
    assert_eq!(run(&source), "5\nhi\n");
}

#[test]
fn an_associated_type_may_be_a_parameter_type() {
    let source = "protocol Sink {\n  associatedtype Item\n  func put(_ x: Item) -> Int\n}\nstruct Adder: Sink {\n  typealias Item = Int\n  var base: Int\n  func put(_ x: Int) -> Int { return base + x }\n}\nfunc feed<S: Sink>(_ s: S, _ x: S.Item) -> Int { return s.put(x) }\nfunc main() {\n  print(feed(Adder(base: 10), 5))\n}";
    assert_eq!(run(source), "15\n");
}

#[test]
fn a_local_may_have_the_associated_type_as_its_annotation() {
    let source = format!(
        "{CONTAINER}func twice<C: Container>(_ c: C) -> Int {{\n  let x: C.Item = c.first()\n  let y: C.Item = c.first()\n  return c.count() * 2\n}}\nfunc main() {{\n  print(twice(IntBox(v: 1)))\n}}"
    );
    assert_eq!(run(&source), "2\n");
}

#[test]
fn a_generic_type_may_bind_the_associated_type_to_its_parameter() {
    let source = "protocol Holder {\n  associatedtype Item\n  func get() -> Item\n}\nstruct Box<T>: Holder {\n  typealias Item = T\n  var value: T\n  func get() -> T { return value }\n}\nfunc open<H: Holder>(_ h: H) -> H.Item { return h.get() }\nfunc main() {\n  print(open(Box(value: 7)))\n  print(open(Box(value: true)))\n}";
    assert_eq!(run(source), "7\ntrue\n");
}

#[test]
fn a_class_and_an_enum_can_bind_associated_types() {
    let source = "protocol Source {\n  associatedtype Out\n  func make() -> Out\n}\nclass Counter: Source {\n  typealias Out = Int\n  var n: Int\n  func make() -> Int { return n }\n}\nenum Flag: Source {\n  typealias Out = Bool\n  case on\n  func make() -> Bool { return true }\n}\nfunc run<S: Source>(_ s: S) -> S.Out { return s.make() }\nfunc main() {\n  print(run(Counter(n: 3)))\n  print(run(Flag.on))\n}";
    assert_eq!(run(source), "3\ntrue\n");
}

#[test]
fn the_associated_type_flows_through_another_constrained_function() {
    let source = format!(
        "{CONTAINER}func head<C: Container>(_ c: C) -> C.Item {{ return c.first() }}\nfunc again<D: Container>(_ d: D) -> D.Item {{ return head(d) }}\nfunc main() {{\n  print(again(IntBox(v: 9)))\n}}"
    );
    assert_eq!(run(&source), "9\n");
}

#[test]
fn a_struct_member_may_have_the_associated_type() {
    let source = format!(
        "{CONTAINER}struct Wrapper<C: Container> {{\n  var item: C.Item\n  var tag: Int\n}}\nfunc main() {{\n  let w = Wrapper<IntBox>(item: 4, tag: 1)\n  print(w.item + w.tag)\n}}"
    );
    assert_eq!(run(&source), "5\n");
}

#[test]
fn a_type_may_use_its_own_typealias_in_a_member_signature() {
    let source = "protocol Container {\n  associatedtype Item\n  func first() -> Item\n}\nstruct IntBox: Container {\n  typealias Item = Int\n  var v: Int\n  func first() -> Item { return v }\n}\nfunc main() {\n  print(IntBox(v: 6).first())\n}";
    assert_eq!(run(source), "6\n");
}

#[test]
fn a_conforming_type_must_bind_every_associated_type() {
    let source = "protocol Container {\n  associatedtype Item\n  func count() -> Int\n}\nstruct S: Container {\n  var v: Int\n  func count() -> Int { return 1 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("'Item'"));
}

#[test]
fn a_method_must_agree_with_the_bound_associated_type() {
    let source = "protocol Container {\n  associatedtype Item\n  func first() -> Item\n}\nstruct S: Container {\n  typealias Item = Int\n  func first() -> Bool { return true }\n}\nfunc main() { }";
    assert!(build_error(source).contains("'first'"));
}

#[test]
fn an_unknown_associated_type_is_rejected() {
    let source = format!(
        "{CONTAINER}func f<C: Container>(_ c: C) -> C.Nope {{ return c.first() }}\nfunc main() {{ }}"
    );
    assert!(build_error(&source).contains("Nope"));
    let unconstrained = "func f<C>(_ c: C) -> C.Item { return c }\nfunc main() { }";
    assert!(build_error(unconstrained).contains("Item"));
}

#[test]
fn the_associated_type_is_opaque_inside_a_generic_body() {
    let source = format!(
        "{CONTAINER}func bad<C: Container>(_ c: C) -> Int {{ return c.first() }}\nfunc main() {{ }}"
    );
    assert!(build_error(&source).contains("expected"));
}

#[test]
fn an_associated_type_name_cannot_be_declared_twice() {
    let source = "protocol P {\n  associatedtype Item\n  associatedtype Item\n}\nfunc main() { }";
    assert!(build_error(source).contains("Item"));
}

pub(super) const PROTOCOL_SHAPES: &str = "protocol Shape {\n  func area() -> Int\n}\nstruct Square: Shape {\n  var side: Int\n  func area() -> Int { return side * side }\n}\nstruct Rect: Shape {\n  var w: Int\n  var h: Int\n  func area() -> Int { return w * h }\n}\nclass Circle: Shape {\n  var r: Int\n  func area() -> Int { return 3 * r * r }\n}\nenum Unit: Shape {\n  case one\n  func area() -> Int { return 1 }\n}\n";

#[test]
fn a_protocol_value_holds_a_struct_a_class_or_an_enum() {
    let source = format!(
        "{PROTOCOL_SHAPES}func main() {{\n  let a: Shape = Square(side: 3)\n  let b: Shape = Rect(w: 2, h: 5)\n  let c: Shape = Circle(r: 2)\n  let d: Shape = Unit.one\n  print(a.area())\n  print(b.area())\n  print(c.area())\n  print(d.area())\n}}"
    );
    assert_eq!(run(&source), "9\n10\n12\n1\n");
}

#[test]
fn a_function_may_take_and_return_a_protocol_value() {
    let source = format!(
        "{PROTOCOL_SHAPES}func show(_ s: Shape) {{ print(s.area()) }}\nfunc make(_ n: Int) -> Shape {{\n  if n == 0 {{ return Square(side: 4) }}\n  return Circle(r: n)\n}}\nfunc main() {{\n  show(Rect(w: 1, h: 7))\n  show(make(0))\n  show(make(3))\n}}"
    );
    assert_eq!(run(&source), "7\n16\n27\n");
}

#[test]
fn a_protocol_variable_may_hold_a_different_type_after_an_assignment() {
    let source = format!(
        "{PROTOCOL_SHAPES}func main() {{\n  var s: Shape = Square(side: 2)\n  print(s.area())\n  s = Circle(r: 1)\n  print(s.area())\n  s = Rect(w: 3, h: 3)\n  print(s.area())\n}}"
    );
    assert_eq!(run(&source), "4\n3\n9\n");
}

#[test]
fn a_member_and_an_optional_may_have_a_protocol_type() {
    let source = format!(
        "{PROTOCOL_SHAPES}struct Frame {{\n  var shape: Shape\n  var id: Int\n}}\nfunc main() {{\n  let f = Frame(shape: Rect(w: 2, h: 2), id: 1)\n  print(f.shape.area() + f.id)\n  var o: Shape? = Square(side: 5)\n  if let s = o {{ print(s.area()) }}\n  o = nil\n  if o == nil {{ print(0) }}\n}}"
    );
    assert_eq!(run(&source), "5\n25\n0\n");
}

#[test]
fn a_requirement_with_arguments_and_no_result_works_through_a_protocol_value() {
    let source = "protocol Logger {\n  func log(_ code: Int, times: Int)\n}\nstruct Plain: Logger {\n  var base: Int\n  func log(_ code: Int, times: Int) {\n    var i = 0\n    while i < times {\n      print(base + code)\n      i += 1\n    }\n  }\n}\nfunc main() {\n  let l: Logger = Plain(base: 100)\n  l.log(5, times: 2)\n}";
    assert_eq!(run(source), "105\n105\n");
}

#[test]
fn an_overriding_method_of_a_subclass_is_called_through_a_protocol_value() {
    let source = "protocol Named {\n  func code() -> Int\n}\nclass Animal: Named {\n  func code() -> Int { return 1 }\n}\nclass Cat: Animal {\n  override func code() -> Int { return 2 }\n}\nfunc main() {\n  let a: Named = Animal()\n  let c: Named = Cat()\n  print(a.code())\n  print(c.code())\n}";
    assert_eq!(run(source), "1\n2\n");
}

#[test]
fn a_class_held_as_a_protocol_value_is_released_with_its_last_reference() {
    let source = format!(
        "{TRACKED}protocol Idea {{\n  func code() -> Int\n}}\nclass Thought: Tracked, Idea {{\n  func code() -> Int {{ return 7 }}\n}}\nfunc main() {{\n  var i: Idea = Thought(id: 1)\n  print(i.code())\n  i = Thought(id: 2)\n  print(i.code())\n}}"
    );
    assert_eq!(run(&source), "7\n-1\n7\n-2\n");
}

#[test]
fn a_boxed_struct_releases_the_class_it_holds() {
    let source = format!(
        "{TRACKED}protocol Idea {{\n  func code() -> Int\n}}\nstruct Holder: Idea {{\n  var t: Tracked\n  func code() -> Int {{ return t.id }}\n}}\nfunc main() {{\n  let i: Idea = Holder(t: Tracked(id: 5))\n  print(i.code())\n}}"
    );
    assert_eq!(run(&source), "5\n-5\n");
}

#[test]
fn a_protocol_value_can_be_tested_and_cast_to_a_class() {
    let source = format!(
        "{PROTOCOL_SHAPES}func main() {{\n  let a: Shape = Circle(r: 2)\n  let b: Shape = Square(side: 2)\n  print(a is Circle)\n  print(b is Circle)\n  if let c = a as? Circle {{ print(c.r) }}\n}}"
    );
    assert_eq!(run(&source), "true\nfalse\n2\n");
}

#[test]
fn a_type_that_does_not_conform_cannot_become_a_protocol_value() {
    let source = format!(
        "{PROTOCOL_SHAPES}struct Other {{\n  var x: Int\n}}\nfunc main() {{\n  let s: Shape = Other(x: 1)\n}}"
    );
    assert!(build_error(&source).contains("Shape"));
}

#[test]
fn a_protocol_with_an_associated_type_cannot_be_used_as_a_type() {
    let source = format!("{CONTAINER}func f(_ c: Container) {{ }}\nfunc main() {{ }}");
    assert!(build_error(&source).contains("constraint"));
}

#[test]
fn a_protocol_that_mentions_self_cannot_be_used_as_a_type() {
    let source = "protocol Joinable {\n  func join(_ other: Self) -> Int\n}\nfunc f(_ j: Joinable) { }\nfunc main() { }";
    assert!(build_error(source).contains("constraint"));
    let standard = "func f(_ e: Equatable) { }\nfunc main() { }";
    assert!(build_error(standard).contains("constraint"));
}

#[test]
fn a_mutating_requirement_cannot_be_called_through_a_protocol_value() {
    let source = "protocol Counter {\n  mutating func bump()\n}\nstruct Tally: Counter {\n  var n: Int\n  mutating func bump() { n += 1 }\n}\nfunc main() {\n  var c: Counter = Tally(n: 0)\n  c.bump()\n}";
    assert!(build_error(source).contains("mutating"));
}

#[test]
fn a_generic_type_becomes_a_protocol_value_and_is_called_through_it() {
    let source = "protocol Holder {\n  func get() -> Int\n}\nstruct Box<T>: Holder {\n  var v: T\n  func get() -> Int { return 1 }\n}\nlet h: Holder = Box(v: 1)\nprint(h.get())";
    assert_eq!(run(source), "1\n");
}

#[test]
fn a_method_that_is_not_a_requirement_cannot_be_called_on_a_protocol_value() {
    let source = format!(
        "{PROTOCOL_SHAPES}func main() {{\n  let s: Shape = Square(side: 1)\n  print(s.side)\n}}"
    );
    assert!(!build_error(&source).is_empty());
    let method = format!(
        "{PROTOCOL_SHAPES}func main() {{\n  let s: Shape = Square(side: 1)\n  print(s.perimeter())\n}}"
    );
    assert!(build_error(&method).contains("perimeter"));
}

#[test]
fn a_protocol_value_does_not_satisfy_a_constraint_yet() {
    let source = format!(
        "{PROTOCOL_SHAPES}func area_of<T: Shape>(_ s: T) -> Int {{ return s.area() }}\nfunc main() {{\n  let s: Shape = Square(side: 1)\n  print(area_of(s))\n}}"
    );
    assert!(build_error(&source).contains("conform"));
}

#[test]
fn calling_a_requirement_of_a_protocol_nobody_conforms_to_builds_because_no_value_can_reach_it() {
    assert_eq!(
        run(
            "protocol P {\n  func a() -> Int\n}\nfunc f(_ x: P) -> Int { return x.a() }\nfunc main() {\n  print(\"built\")\n}"
        ),
        "built\n"
    );
}

#[test]
fn a_cast_to_a_protocol_tests_a_class_reference_and_rejects_a_plain_value() {
    let ok = format!(
        "{PROTOCOL_SHAPES}func main() {{\n  let c: Any = Circle(r: 1)\n  print(c is Shape)\n}}"
    );
    assert_eq!(run(&ok), "true\n");
    let rejected = build_error(&format!(
        "{PROTOCOL_SHAPES}func main() {{\n  let n = 5\n  print(n is Shape)\n}}"
    ));
    assert!(rejected.contains("class references"), "{rejected}");
}

#[test]
fn a_generic_function_accepts_explicit_type_arguments() {
    let source = "func id<T>(_ x: T) -> T { return x }\nfunc none<T>() -> T? { return nil }\nfunc main() {\n  print(id<Int>(5))\n  print(id<String>(\"a\"))\n  let x = none<Int>()\n  print(x == nil)\n  let y: Bool? = none<Bool>()\n  print(y == nil)\n}";
    assert_eq!(run(source), "5\na\ntrue\ntrue\n");
}

#[test]
fn explicit_type_arguments_are_checked_against_the_arguments() {
    let source = "func id<T>(_ x: T) -> T { return x }\nfunc main() {\n  print(id<Int>(\"a\"))\n}";
    assert!(build_error(source).contains("expected Int"));
}

#[test]
fn the_number_of_explicit_type_arguments_must_match() {
    let two = "func id<T>(_ x: T) -> T { return x }\nfunc main() {\n  print(id<Int, Bool>(1))\n}";
    assert!(build_error(two).contains("expects 1 type argument"));
    let none = "func plain() -> Int { return 1 }\nfunc main() {\n  print(plain<Int>())\n}";
    assert!(build_error(none).contains("expects 0 type argument"));
}

#[test]
fn explicit_type_arguments_must_satisfy_the_constraints() {
    let source = "protocol Shape {\n  func area() -> Int\n}\nstruct Other {\n  var x: Int\n}\nfunc area_of<T: Shape>(_ s: T) -> Int { return s.area() }\nfunc main() {\n  print(area_of<Other>(Other(x: 1)))\n}";
    let message = build_error(source);
    assert!(
        message.contains("Other") && message.contains("Shape"),
        "{message}"
    );
}

#[test]
fn a_generic_method_accepts_explicit_type_arguments() {
    let source = "struct Box<T> {\n  var v: T\n  func pick<U>(_ x: U) -> U { return x }\n  func none<U>() -> U? { return nil }\n  func note<U>(_ x: U) { print(1) }\n}\nfunc main() {\n  let b = Box(v: 7)\n  print(b.pick<Bool>(true))\n  let n = b.none<Int>()\n  print(n == nil)\n  b.note<String>(\"s\")\n}";
    assert_eq!(run(source), "true\ntrue\n1\n");
}

#[test]
fn explicit_type_arguments_work_on_a_method_of_a_plain_type_and_on_self() {
    let source = "struct Tool {\n  var k: Int\n  func twice<U>(_ x: U) -> U { return x }\n  func call() -> Int {\n    let a = self.twice<Int>(k)\n    let b = twice<Int>(a)\n    return b + 1\n  }\n}\nfunc main() {\n  let t = Tool(k: 4)\n  print(t.twice<Int>(2))\n  print(t.call())\n}";
    assert_eq!(run(source), "2\n5\n");
}

#[test]
fn explicit_method_type_arguments_are_counted_without_those_of_the_type() {
    let wrong = "struct Box<T> {\n  var v: T\n  func pick<U>(_ x: U) -> U { return x }\n}\nfunc main() {\n  let b = Box(v: 1)\n  print(b.pick<Int, Bool>(1))\n}";
    assert!(build_error(wrong).contains("expects 1 type argument"));
    let none = "struct Tool {\n  var k: Int\n  func get() -> Int { return k }\n}\nfunc main() {\n  let t = Tool(k: 1)\n  print(t.get<Int>())\n}";
    assert!(build_error(none).contains("expects 0 type argument"));
}

#[test]
fn explicit_type_arguments_cannot_be_given_to_a_requirement() {
    let source = "protocol P {\n  func a() -> Int\n}\nfunc f<T: P>(_ x: T) -> Int { return x.a<Int>() }\nfunc main() { }";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_protocol_may_inherit_from_other_protocols() {
    assert_eq!(
        run(
            "protocol Named {\n  func name() -> String\n}\nprotocol Aged {\n  func age() -> Int\n}\nprotocol Person: Named, Aged {\n  func greet() -> String\n}\nstruct Ann: Person {\n  func name() -> String {\n    return \"ann\"\n  }\n  func age() -> Int {\n    return 30\n  }\n  func greet() -> String {\n    return \"hi \" + name()\n  }\n}\nfunc describe<T: Person>(_ p: T) -> String {\n  return p.name() + String(p.age()) + p.greet()\n}\nfunc onlyName<T: Named>(_ p: T) -> String {\n  return p.name()\n}\nfunc viaPerson<T: Person>(_ p: T) -> String {\n  return onlyName(p)\n}\nprint(describe(Ann()))\nprint(viaPerson(Ann()))\nprint(onlyName(Ann()))"
        ),
        "ann30hi ann\nann\nann\n"
    );
}

#[test]
fn a_type_that_conforms_to_a_protocol_must_implement_what_it_inherits() {
    let source = "protocol A {\n  func a() -> Int\n}\nprotocol B: A {\n  func b() -> Int\n}\nstruct S: B {\n  func b() -> Int {\n    return 1\n  }\n}\nfunc main() {\n}";
    assert!(build_error(source).contains("'a'"));
}

#[test]
fn inheritance_through_several_levels_and_a_diamond_is_followed() {
    assert_eq!(
        run(
            "protocol Base {\n  func base() -> Int\n}\nprotocol Left: Base {\n  func left() -> Int\n}\nprotocol Right: Base {\n  func right() -> Int\n}\nprotocol Both: Left, Right {\n}\nstruct S: Both {\n  func base() -> Int {\n    return 1\n  }\n  func left() -> Int {\n    return 10\n  }\n  func right() -> Int {\n    return 100\n  }\n}\nfunc total<T: Base>(_ t: T) -> Int {\n  return t.base()\n}\nfunc all<T: Both>(_ t: T) -> Int {\n  return t.base() + t.left() + t.right() + total(t)\n}\nprint(all(S()))"
        ),
        "112\n"
    );
}

#[test]
fn a_class_only_protocol_is_accepted_for_classes_only() {
    assert_eq!(
        run(
            "protocol Counter: class {\n  func bump() -> Int\n}\nprotocol Anyobj: AnyObject {\n  func tag() -> Int\n}\nclass C: Counter, Anyobj {\n  var n: Int\n  func bump() -> Int {\n    n += 1\n    return n\n  }\n  func tag() -> Int {\n    return 7\n  }\n}\nfunc use<T: Counter>(_ c: T) -> Int {\n  return c.bump() + c.bump()\n}\nprint(use(C(n: 0)) + C(n: 0).tag())"
        ),
        "10\n"
    );
    let source = "protocol Counter: class {\n  func bump() -> Int\n}\nstruct S: Counter {\n  func bump() -> Int {\n    return 1\n  }\n}\nfunc main() {\n}";
    assert!(build_error(source).contains("class"));
}

#[test]
fn protocol_inheritance_is_checked_for_unknown_names_and_cycles() {
    for (source, message) in [
        ("protocol A: Missing {\n}\nfunc main() {\n}", "Missing"),
        (
            "protocol A: B {\n}\nprotocol B: A {\n}\nfunc main() {\n}",
            "cycle",
        ),
        ("protocol A: A {\n}\nfunc main() {\n}", "cycle"),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_where_clause_adds_conformance_requirements_to_type_parameters() {
    assert_eq!(
        run(
            "protocol Named {\n  func name() -> String\n}\nprotocol Aged {\n  func age() -> Int\n}\nstruct Ann: Named, Aged {\n  func name() -> String {\n    return \"ann\"\n  }\n  func age() -> Int {\n    return 3\n  }\n}\nfunc show<T, U>(_ a: T, _ b: U) -> String where T: Named, U: Named & Aged {\n  return a.name() + b.name() + String(b.age())\n}\nstruct Pair<A, B> where A: Named, B: Aged {\n  var a: A\n  var b: B\n  func both() -> String {\n    return a.name() + String(b.age())\n  }\n}\nprint(show(Ann(), Ann()))\nprint(Pair(a: Ann(), b: Ann()).both())"
        ),
        "annann3\nann3\n"
    );
}

#[test]
fn where_clauses_are_checked() {
    for (source, message) in [
        (
            "protocol P {\n}\nfunc f<T>(_ t: T) where T: P {\n}\nstruct S {\n}\nfunc main() {\n  f(S())\n}",
            "does not conform",
        ),
        (
            "func f<T>(_ t: T) where U: Equatable {\n}\nfunc main() {\n}",
            "'U'",
        ),
        (
            "func f<T, U>(_ t: T, _ u: U) where T == U {\n}\nfunc main() {\n}",
            "same-type",
        ),
        (
            "protocol Holder {\n  associatedtype Item\n}\nstruct S<T: Holder> where T.Item: Equatable {\n  var x: Int\n}\nfunc main() {\n}",
            "not a type parameter",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_value_of_an_inheriting_protocol_calls_the_requirements_it_inherits() {
    assert_eq!(
        run(
            "protocol Named {\n  func name() -> String\n}\nprotocol Person: Named {\n  func age() -> Int\n}\nprotocol Source {\n  associatedtype Item\n  func first() -> Item\n}\nprotocol Eq2: Equatable {\n  func tag() -> Int\n}\nstruct Ann: Person, Source, Eq2 {\n  typealias Item = Int\n  var x: Int\n  func name() -> String {\n    return \"ann\"\n  }\n  func age() -> Int {\n    return 3\n  }\n  func first() -> Int {\n    return 9\n  }\n  func tag() -> Int {\n    return x\n  }\n}\nstruct Bob: Named {\n  func name() -> String {\n    return \"bob\"\n  }\n}\nfunc same<T: Eq2>(_ a: T, _ b: T) -> Bool {\n  return a == b\n}\nfunc item<T: Source>(_ t: T) -> T.Item {\n  return t.first()\n}\nlet p: Person = Ann(x: 1)\nlet n: Named = Bob()\nprint(p.name() + String(p.age()) + n.name())\nprint(same(Ann(x: 1), Ann(x: 1)))\nprint(item(Ann(x: 1)))"
        ),
        "ann3bob\ntrue\n9\n"
    );
}

pub(super) const COMPOSED: &str = "protocol P {\n  func p() -> Int\n}\nprotocol Q {\n  func q() -> Int\n}\nprotocol R {\n  func r() -> Int\n}\nstruct Both: P, Q {\n  func p() -> Int { return 1 }\n  func q() -> Int { return 2 }\n}\nstruct Lone: R {\n  func r() -> Int { return 3 }\n}\nclass Boxed: P, Q {\n  func p() -> Int { return 10 }\n  func q() -> Int { return 20 }\n}\n";

pub(super) fn composed(rest: &str) -> String {
    format!("{COMPOSED}{rest}")
}

#[test]
fn a_protocol_composition_offers_the_requirements_of_every_member() {
    let source = composed(
        "func both(_ x: P & Q) -> Int { return x.p() + x.q() }\nfunc main() {\n  print(both(Both()))\n  print(both(Boxed()))\n}",
    );
    assert_eq!(run(&source), "3\n30\n");
}

#[test]
fn a_protocol_composition_is_the_same_type_in_any_order_of_its_members() {
    let source = composed(
        "func take(_ x: Q & P) -> Int { return x.p() }\nfunc main() {\n  let v: P & Q = Both()\n  print(take(v))\n}",
    );
    assert_eq!(run(&source), "1\n");
}

#[test]
fn a_protocol_composition_converts_to_each_of_its_members() {
    let source = composed(
        "func main() {\n  let v: P & Q = Both()\n  let a: P = v\n  let b: Q = v\n  print(a.p() + b.q())\n}",
    );
    assert_eq!(run(&source), "3\n");
}

#[test]
fn a_value_that_conforms_to_only_part_of_a_composition_is_rejected() {
    let source = composed(
        "func both(_ x: P & R) -> Int { return x.p() }\nfunc main() {\n  print(both(Both()))\n}",
    );
    let message = build_error(&source);
    assert!(message.contains("does not conform"), "{message}");
}

#[test]
fn a_protocol_cannot_become_a_composition_without_the_other_members() {
    let source =
        composed("func main() {\n  let a: P = Both()\n  let v: P & Q = a\n  print(v.p())\n}");
    assert!(!build_error(&source).is_empty());
}

#[test]
fn a_composition_of_an_unknown_protocol_is_rejected() {
    let source = composed("func f(_ x: P & Nope) { }\nfunc main() { }");
    let message = build_error(&source);
    assert!(message.contains("Nope"), "{message}");
}

#[test]
fn a_type_parameter_may_require_a_composition() {
    let source = composed(
        "func both<T: P & Q>(_ x: T) -> Int { return x.p() + x.q() }\nfunc main() {\n  print(both(Both()))\n}",
    );
    assert_eq!(run(&source), "3\n");
}

#[test]
fn any_holds_a_value_of_any_type() {
    let source = composed(
        "func main() {\n  let a: Any = 42\n  let b: Any = \"s\"\n  let c: Any = Both()\n  let d: Any = Boxed()\n  let e: [Any] = [1, true, Lone()]\n  print(e.count)\n}",
    );
    assert_eq!(run(&source), "3\n");
}

#[test]
fn any_casts_back_to_the_type_it_holds() {
    let source = composed(
        "func main() {\n  let a: Any = 42\n  if let n = a as? Int { print(n) }\n  let s = a as? String\n  print(s == nil)\n  print(a as! Int)\n  print(a is Int)\n  print(a is String)\n  let b: Any = Both()\n  print((b as! Both).p())\n}",
    );
    assert_eq!(run(&source), "42\ntrue\n42\ntrue\nfalse\n1\n");
}

#[test]
fn a_value_that_is_not_any_cannot_be_cast_to_a_value_type() {
    let message = build_error("func main() {\n  let a = 42\n  print(a as? String)\n}");
    assert!(!message.is_empty());
}

pub(super) const HOLDERS: &str = "protocol Shape {\n  func area() -> Int\n}\nstruct Sq: Shape, Equatable {\n  var n: Int\n  func area() -> Int { return n }\n}\nstruct Other {\n  var n: Int\n}\nprotocol Holder {\n  associatedtype Item: Shape & Equatable\n}\nprotocol Free {\n  associatedtype Item\n}\nprotocol Outer {\n  associatedtype Inner: Holder\n}\nstruct Bag: Holder {\n  typealias Item = Sq\n}\nstruct Nest: Outer {\n  typealias Inner = Bag\n}\nstruct Loose: Free {\n  typealias Item = Sq\n}\n";

pub(super) fn holders(rest: &str) -> String {
    format!("{HOLDERS}{rest}")
}

#[test]
fn a_value_of_an_associated_type_offers_the_requirements_of_its_constraints() {
    let source = holders(
        "func f<H: Holder>(_ h: H, _ x: H.Item, _ y: H.Item) -> Int {\n  if x == y { return x.area() }\n  return y.area() + 100\n}\nfunc main() {\n  print(f(Bag(), Sq(n: 1), Sq(n: 1)))\n  print(f(Bag(), Sq(n: 1), Sq(n: 2)))\n}",
    );
    assert_eq!(run(&source), "1\n102\n");
}

#[test]
fn a_value_of_an_unconstrained_associated_type_has_no_requirements() {
    let source = holders(
        "func f<H: Free>(_ h: H, _ x: H.Item) -> Int {\n  return x.area()\n}\nfunc main() { }",
    );
    let message = build_error(&source);
    assert!(message.contains("area"), "{message}");
}

#[test]
fn an_associated_type_of_an_associated_type_may_be_named() {
    let source = holders(
        "func g<O: Outer>(_ o: O, _ x: O.Inner.Item) -> Int {\n  return x.area()\n}\nfunc main() {\n  print(g(Nest(), Sq(n: 4)))\n}",
    );
    assert_eq!(run(&source), "4\n");
}

#[test]
fn a_binding_must_satisfy_the_constraints_of_its_associated_type() {
    let source = holders("struct Bad: Holder {\n  typealias Item = Other\n}\nfunc main() { }");
    let message = build_error(&source);
    assert!(message.contains("does not conform"), "{message}");
}

#[test]
fn a_conformance_requirement_on_an_associated_type_offers_its_requirements() {
    let source = holders(
        "func total<H: Free>(_ h: H, _ x: H.Item, _ y: H.Item) -> Int where H.Item: Shape {\n  return x.area() + y.area()\n}\nfunc main() {\n  print(total(Loose(), Sq(n: 3), Sq(n: 4)))\n}",
    );
    assert_eq!(run(&source), "7\n");
}

#[test]
fn a_conformance_requirement_on_an_associated_type_must_hold_where_the_function_is_called() {
    let source = holders(
        "struct Plain: Free {\n  typealias Item = Other\n}\nfunc total<H: Free>(_ h: H, _ x: H.Item) -> Int where H.Item: Shape {\n  return x.area()\n}\nfunc main() {\n  print(total(Plain(), Other(n: 1)))\n}",
    );
    let message = build_error(&source);
    assert!(message.contains("Shape"), "{message}");
}

#[test]
fn a_same_type_requirement_fixes_an_associated_type_in_a_generic_function() {
    let source = holders(
        "func doubled<H: Free>(_ h: H, _ x: H.Item) -> Int where H.Item == Sq {\n  return x.area() * 2\n}\nfunc main() {\n  print(doubled(Loose(), Sq(n: 5)))\n}",
    );
    assert_eq!(run(&source), "10\n");
}

#[test]
fn a_generic_type_named_without_arguments_inside_its_own_body_takes_its_own_parameters() {
    assert_eq!(
        run(
            "struct Box<T> {\n  var v: T\n  func same(_ other: Box) -> Bool { return true }\n  func first() -> Box { return self }\n}\nenum Opt<T> {\n  case some(T)\n  case none\n  func me() -> Opt { return self }\n}\nlet b = Box<Int>(v: 7)\nprint(b.first().v)\nprint(b.same(Box<Int>(v: 1)))\nswitch Opt<Int>.some(3).me() {\ncase .some(let n): print(n)\ncase .none: print(0)\n}"
        ),
        "7\ntrue\n3\n"
    );
}

#[test]
fn an_associated_type_is_inferred_from_a_method_result() {
    assert_eq!(
        run(
            "protocol Source {\n  associatedtype Item\n  func next() -> Item\n}\nstruct Counter: Source {\n  func next() -> Int { return 4 }\n}\nfunc pull<S: Source>(_ s: S) -> S.Item {\n  return s.next()\n}\nprint(pull(Counter()))"
        ),
        "4\n"
    );
}

#[test]
fn an_associated_type_without_a_binding_takes_its_default() {
    assert_eq!(
        run(
            "protocol Source {\n  associatedtype Item = Int\n  func make() -> Item\n}\nstruct Plain: Source {\n  func make() -> Int { return 5 }\n}\nfunc pull<S: Source>(_ s: S) -> S.Item {\n  return s.make()\n}\nprint(pull(Plain()))"
        ),
        "5\n"
    );
}

#[test]
fn a_default_of_self_names_the_conforming_type() {
    assert_eq!(
        run(
            "protocol Node {\n  associatedtype Link = Self\n  func link() -> Link\n}\nstruct Leaf: Node {\n  var v: Int\n  func link() -> Leaf { return self }\n}\nfunc follow<N: Node>(_ n: N) -> N.Link {\n  return n.link()\n}\nprint(follow(Leaf(v: 3)).v)"
        ),
        "3\n"
    );
}

#[test]
fn an_associated_type_is_inferred_from_a_parameter_and_a_nested_type() {
    assert_eq!(
        run(
            "protocol Sink {\n  associatedtype Item\n  func put(_ xs: [Item])\n}\nstruct Printer: Sink {\n  func put(_ xs: [String]) {\n    for x in xs { print(x) }\n  }\n}\nfunc fill<S: Sink>(_ s: S, _ xs: [S.Item]) {\n  s.put(xs)\n}\nfill(Printer(), [\"a\", \"b\"])"
        ),
        "a\nb\n"
    );
}

#[test]
fn an_associated_type_inferred_from_a_generic_type_follows_its_arguments() {
    assert_eq!(
        run(
            "protocol A {\n  associatedtype B\n  func b(_: B)\n}\nstruct X<Y>: A {\n  func b(_ b: X.Type) {\n    print(b)\n  }\n}\nfunc foo<T: A>(_ x: T, _ y: T.B) {\n  x.b(y)\n}\nfoo(X<Int>(), X<Int>.self)\nfoo(X<String>(), X<String>.self)"
        ),
        "X<Int>\nX<String>\n"
    );
}

#[test]
fn an_explicit_typealias_wins_over_inference() {
    let message = build_error(
        "protocol Source {\n  associatedtype Item\n  func next() -> Item\n}\nstruct Counter: Source {\n  typealias Item = String\n  func next() -> Int { return 4 }\n}\nfunc main() { }",
    );
    assert!(message.contains("next"), "{message}");
}

#[test]
fn an_associated_type_that_no_requirement_mentions_still_needs_a_typealias() {
    let message = build_error(
        "protocol P {\n  associatedtype Item\n  func go()\n}\nstruct S: P {\n  func go() { }\n}\nfunc main() { }",
    );
    assert!(message.contains("associated type"), "{message}");
}

#[test]
fn a_value_of_a_generic_type_is_stored_in_any() {
    assert_eq!(
        run(
            "struct Box<T> {\n  var v: T\n}\nlet a: Any = Box<Int>(v: 3)\nlet b: Any = Box<Box<Int>>(v: Box<Int>(v: 1))\nlet c: Any = Box<Int>.self\nlet d: [Any] = [Box<String>(v: \"s\"), 5]\nprint(d.count)\nprint(Box<Int>.self)"
        ),
        "2\nBox<Int>\n"
    );
}

pub(super) const WITNESS_PROGRAM: &str = "protocol P {\n  func foo() -> Int\n}\nstruct X: P {\n  func foo() -> Int { return 1 }\n}\nstruct Y<T> {\n  var wrapped: T\n}\nextension Y: P where T: P {\n  func foo() -> Int { return wrapped.foo() + 10 }\n}\n";

#[test]
fn a_generic_value_that_conforms_is_stored_in_a_protocol_value_and_called_through_it() {
    let source = format!(
        "{WITNESS_PROGRAM}let a: P = Y(wrapped: X())\nlet b: P = X()\nlet c: P = Y(wrapped: Y(wrapped: X()))\nprint(a.foo())\nprint(b.foo())\nprint(c.foo())"
    );
    assert_eq!(run(&source), "11\n1\n21\n");
}

#[test]
fn a_value_in_any_is_cast_to_a_protocol_that_a_generic_type_conforms_to() {
    let source = format!(
        "{WITNESS_PROGRAM}func probe(_ value: Any) -> Int {{\n  if let p = value as? P {{\n    return p.foo()\n  }}\n  return 0\n}}\nprint(probe(Y(wrapped: X())))\nprint(probe(X()))\nprint(probe(Y(wrapped: 5)))\nprint(probe(3))\nlet v: Any = Y(wrapped: X())\nprint(v is P)\nlet w: Any = Y(wrapped: 5)\nprint(w is P)\nprint((v as! P).foo())"
    );
    assert_eq!(run(&source), "11\n1\n0\n0\ntrue\nfalse\n11\n");
}

#[test]
fn a_class_that_conforms_is_found_through_the_witness_table() {
    let source = "protocol P {\n  func foo() -> Int\n}\nclass C: P {\n  func foo() -> Int { return 7 }\n}\nclass Box<T>: P {\n  var v: T\n  init(v: T) { self.v = v }\n  func foo() -> Int { return 9 }\n}\nfunc probe(_ value: Any) -> Int {\n  if let p = value as? P { return p.foo() }\n  return 0\n}\nlet items: [P] = [C(), Box(v: 1), Box(v: \"s\")]\nfor p in items { print(p.foo()) }\nprint(probe(C()))\nprint(probe(Box(v: 2)))";
    assert_eq!(run(source), "7\n9\n9\n7\n9\n");
}

#[test]
fn a_generic_value_that_does_not_conform_is_rejected_as_a_protocol_value() {
    let message = build_error(&format!(
        "{WITNESS_PROGRAM}func main() {{\n  let p: P = Y(wrapped: 5)\n}}"
    ));
    assert!(message.contains("conform"), "{message}");
}

#[test]
fn a_witness_call_passes_arguments_and_reads_inherited_requirements() {
    let source = "protocol Named {\n  func name() -> String\n}\nprotocol Scaled: Named {\n  func scale(_ k: Int) -> Int\n}\nstruct Pair<T>: Scaled {\n  var a: T\n  func name() -> String { return \"pair\" }\n  func scale(_ k: Int) -> Int { return k * 3 }\n}\nstruct Solo: Scaled {\n  func name() -> String { return \"solo\" }\n  func scale(_ k: Int) -> Int { return k + 1 }\n}\nlet all: [Scaled] = [Pair(a: 1), Solo()]\nfor s in all {\n  print(s.name())\n  print(s.scale(4))\n}";
    assert_eq!(run(source), "pair\n12\nsolo\n5\n");
}

#[test]
fn a_same_type_requirement_may_name_a_type_built_from_another_parameter() {
    let source = "protocol P {\n  func foo() -> Int\n}\nstruct Pair<A, B> {\n  var a: A\n  var b: B\n}\nextension Pair: P where B == (A) -> Int {\n  func foo() -> Int { return self.b(a) }\n}\nextension Dictionary: P where Value == (Key) -> Bool {\n  func foo() -> Int { return 2 }\n}\nfunc probe(_ value: Any) -> Int {\n  if let p = value as? P { return p.foo() }\n  return 0\n}\nlet pair = Pair(a: 4, b: { (x: Int) -> Int in x * 5 })\nlet dict: [Int: (Int) -> Bool] = [:]\nlet plain: [Int: Int] = [:]\nprint(pair.foo())\nprint(probe(pair))\nprint(probe(dict))\nprint(probe(plain))\nprint(dict.foo())";
    assert_eq!(run(source), "20\n20\n2\n0\n2\n");
}

#[test]
fn a_same_type_requirement_cannot_mention_the_constrained_parameter() {
    let message = build_error(
        "protocol P {\n  func foo() -> Int\n}\nstruct Pair<A, B> {\n  var a: A\n  var b: B\n}\nextension Pair: P where B == [B] {\n  func foo() -> Int { return 1 }\n}\nfunc main() { }",
    );
    assert!(message.contains("same-type"), "{message}");
}

#[test]
fn a_type_nested_in_an_extension_with_a_same_type_requirement_uses_the_fixed_parameter() {
    let source = "struct Outer<T> {\n}\nextension Outer where T == Int {\n  struct Inner<U> {\n    var a: T?\n    var b: U?\n  }\n}\nlet i = Outer.Inner<String>()\nprint(i.a == nil)\nprint(i.b == nil)";
    assert_eq!(run(source), "true\ntrue\n");
}

#[test]
fn an_extension_may_name_a_nested_type_by_its_path_and_constrain_its_parameter() {
    let source = "protocol P {\n  func foo() -> Int\n}\nstruct Outer<T> {\n}\nextension Outer where T == Int {\n  struct Inner<U> {\n    var b: U?\n  }\n}\nextension Outer.Inner: P where U == String {\n  func foo() -> Int { return 1 }\n}\nfunc probe(_ value: Any) -> Bool {\n  return value is P\n}\nlet yes: Any = Outer.Inner<String>()\nlet no: Any = Outer.Inner<Int>()\nprint(probe(yes))\nprint(probe(no))\nprint(Outer.Inner<String>().foo())";
    assert_eq!(run(source), "true\nfalse\n1\n");
}

pub(super) const PRIMARY_PROGRAM: &str = "protocol P1<T1> {\n  associatedtype T1\n  func show()\n}\nprotocol P2<T2> {\n  associatedtype T2\n}\nstruct Small: P1, P2 {\n  typealias T1 = Int\n  typealias T2 = Int\n  var s = \"small\"\n  func show() { print(s) }\n}\nclass Heavy: P1, P2 {\n  typealias T1 = Int\n  typealias T2 = Int\n  func show() { print(\"heavy\") }\n}\n";

#[test]
fn a_protocol_with_primary_associated_types_is_a_type_when_no_requirement_mentions_them() {
    let source = format!(
        "{PRIMARY_PROGRAM}let a: any P1<Int> = Small()\nlet b: any P1<Int> & P2<Int> = Heavy()\nlet c: any AnyObject & P1<Int> = Heavy()\na.show()\nb.show()\nc.show()"
    );
    assert_eq!(run(&source), "small\nheavy\nheavy\n");
}

#[test]
fn a_value_of_a_type_parameter_is_cast_to_a_protocol_when_it_is_a_class_reference() {
    let source = format!(
        "{PRIMARY_PROGRAM}func test<T>(_ value: T) {{\n  var items: [T] = []\n  items.append(value)\n  for v in items {{\n    (v as? P1)?.show()\n  }}\n}}\ntest(Small() as any P1<Int>)\ntest(Heavy() as any P1<Int> & P2<Int>)\ntest(Heavy())\ntest(Heavy() as any AnyObject & P1<Int>)"
    );
    assert_eq!(run(&source), "small\nheavy\nheavy\nheavy\n");
}

#[test]
fn a_cast_to_a_protocol_tells_the_conforming_from_the_other_class_references() {
    let source = "protocol P {\n  func foo() -> Int\n}\nclass A: P {\n  func foo() -> Int { return 1 }\n}\nclass B {\n}\nstruct S: P {\n  func foo() -> Int { return 2 }\n}\nlet items: [Any] = [A(), B(), S()]\nfor item in items {\n  print(item is P)\n}\nfunc total(_ item: Any) -> Int {\n  if let p = item as? P { return p.foo() }\n  return 0\n}\nprint(total(A()) + total(B()) + total(S()))";
    assert_eq!(run(source), "true\nfalse\ntrue\n3\n");
}

#[test]
fn a_value_that_does_not_conform_fails_the_cast_to_a_protocol_through_a_parameter() {
    let source = format!(
        "{PRIMARY_PROGRAM}func test<T>(_ value: T) {{\n  (value as? P1)?.show()\n}}\nfunc main() {{\n  test(5)\n  print(1)\n}}"
    );
    assert_eq!(run(&source), "1\n");
}

#[test]
fn a_primary_associated_type_must_be_declared() {
    let message = build_error("protocol P<T> {\n  func f()\n}\nfunc main() { }");
    assert!(message.contains("primary"), "{message}");
}

#[test]
fn a_primitive_type_that_conforms_is_held_in_a_protocol_value() {
    assert_eq!(
        run(
            "protocol Flag { var on: Bool { get } }\nextension Bool: Flag { var on: Bool { return self } }\nextension Int: Flag { var on: Bool { return self != 0 } }\nfunc show(_ f: Flag) { print(f.on) }\nshow(true)\nshow(0)\nlet all: [Flag] = [false, 3]\nfor f in all { print(f.on) }"
        ),
        "true\nfalse\nfalse\ntrue\n"
    );
}

#[test]
fn an_operator_function_taking_protocol_values_accepts_conforming_operands() {
    assert_eq!(
        run(
            "protocol Flag { var on: Bool { get } }\nextension Bool: Flag { var on: Bool { return self } }\ninfix operator &&&\nfunc &&&(x: Flag, y: @autoclosure () -> Flag) -> Bool {\n  return x.on ? y().on : false\n}\nprint(true &&& true)\nprint(true &&& false)\nprint(false &&& true)"
        ),
        "true\nfalse\nfalse\n"
    );
}

#[test]
fn hashable_is_a_bound_that_gives_equality_and_use_as_a_key() {
    let source = "enum Color: Hashable { case red, green }\nstruct P: Hashable { var x: Int; var name: String }\nfunc same<T: Hashable>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc unique<T: Hashable>(_ xs: [T]) -> Int {\n  var seen = Set<T>()\n  for x in xs { seen.insert(x) }\n  return seen.count\n}\nfunc count<K: Hashable>(_ keys: [K]) -> Int {\n  var d = [K: Int]()\n  for k in keys { d[k, default: 0] += 1 }\n  return d.count\n}\nfunc main() {\n  print(same(Color.red, Color.red), same(P(x: 1, name: \"a\"), P(x: 1, name: \"b\")))\n  print(unique([1, 1, 2]), unique([\"a\", \"b\"]), unique([P(x: 1, name: \"a\"), P(x: 1, name: \"a\")]))\n  print(count([Color.red, Color.green, Color.red]))\n}";
    assert_eq!(run(source), "true false\n2 2 1\n2\n");
}

#[test]
fn a_type_with_a_member_that_cannot_be_hashed_cannot_conform_to_hashable() {
    let source = "class K { var n = 0 }\nstruct Bad: Hashable { var k: K }\nfunc main() { }";
    assert!(build_error(source).contains("Hashable"));
}

#[test]
fn hashable_cannot_be_declared_again() {
    let source = "protocol Hashable {\n}\nfunc main() { }";
    assert!(build_error(source).contains("standard protocol"));
}

#[test]
fn hashable_is_not_used_as_a_protocol_value() {
    let source = "func main() {\n  let x: Hashable = 1\n}";
    assert!(!build_error(source).is_empty());
}

const REFINED: &str = "protocol RefinedProtocol {\n  associatedtype Assoc = Self\n  associatedtype Bssoc: RefinedProtocol\n  func overload()\n}\nextension RefinedProtocol {\n  func callOverload() {\n    overload()\n  }\n  func overload() where Assoc == Bssoc {\n    print(\"one\")\n  }\n  func overload() where Assoc == Self {\n    print(\"two\")\n  }\n  func overload() where Assoc: Sequence, Bssoc == Assoc.Element {\n    print(\"three\")\n  }\n}\nstruct A1: RefinedProtocol {\n  typealias Assoc = A2\n  typealias Bssoc = A2\n}\nstruct A2: RefinedProtocol {\n  typealias Bssoc = A1\n}\nstruct A3: RefinedProtocol {\n  typealias Assoc = Array<Bssoc>\n  typealias Bssoc = A3\n}\nfunc through<T: RefinedProtocol>(arg: T) { arg.callOverload() }\n";

#[test]
fn a_default_of_a_protocol_extension_is_chosen_by_the_associated_types_of_the_conformer() {
    let source = format!("{REFINED}through(arg: A1())\nthrough(arg: A2())\nthrough(arg: A3())");
    assert_eq!(run(&source), "one\ntwo\nthree\n");
}

#[test]
fn a_conformer_that_meets_none_of_the_conditional_defaults_does_not_conform() {
    let source = format!(
        "{REFINED}struct A4: RefinedProtocol {{\n  typealias Assoc = Int\n  typealias Bssoc = A3\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&source).contains("A4"));
}

#[test]
fn an_alias_may_name_another_alias_of_the_same_type() {
    let source = "protocol P {\n  associatedtype Assoc\n  associatedtype Other\n}\nstruct S: P {\n  typealias Assoc = Array<Other>\n  typealias Other = Int\n}\nfunc show<T: P>(_ t: T) { print(T.Assoc.self) }\nfunc main() {\n  show(S())\n}";
    assert_eq!(run(source), "Array<Int>\n");
}

#[test]
fn a_typealias_in_a_protocol_names_a_type_for_its_requirements() {
    let source = "protocol HasPair {\n  associatedtype Input\n  typealias Pair = (Input, Input)\n  typealias Maker = (Input) -> Pair\n  var make: Maker { get }\n  func twice(_ x: Input) -> Pair\n}\nstruct S: HasPair {\n  typealias Input = Int\n  var make: (Int) -> (Int, Int) { return { ($0, $0 + 1) } }\n  func twice(_ x: Int) -> (Int, Int) { return (x, x) }\n}\nfunc use<T: HasPair>(_ t: T, _ x: T.Input) -> (T.Input, T.Input) { return t.twice(x) }\nfunc main() {\n  print(use(S(), 4), S().make(1))\n}";
    assert_eq!(run(source), "(4, 4) (1, 2)\n");
}

#[test]
fn a_typealias_of_a_protocol_does_not_leak_into_the_next_declaration() {
    let source = "protocol P {\n  typealias Number = Int\n  func f() -> Number\n}\nstruct Number { var n: Int }\nfunc g() -> Number { return Number(n: 1) }\nfunc main() {\n  print(g().n)\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn a_static_requirement_is_called_on_a_type_parameter_and_on_its_metatype_value() {
    let source = "protocol M {\n  static func make() -> Self\n  static func twice(_ x: Int) -> Int\n  var n: Int { get }\n}\nstruct A: M {\n  var n: Int\n  static func make() -> A { return A(n: 4) }\n  static func twice(_ x: Int) -> Int { return x * 2 }\n}\nstruct B: M {\n  var n: Int\n  static func make() -> B { return B(n: 9) }\n  static func twice(_ x: Int) -> Int { return x + x + 1 }\n}\nfunc build<T: M>(_ t: T.Type) -> Int { return T.make().n + T.twice(10) }\nfunc viaValue<T: M>(_ t: T.Type) -> Int { return t.twice(1) }\nfunc main() {\n  print(build(A.self), build(B.self), viaValue(B.self))\n}";
    assert_eq!(run(source), "24 30 3\n");
}

#[test]
fn a_static_subscript_requirement_is_read_and_assigned_through_a_type_parameter() {
    let source = "protocol PS {\n  static subscript(_ i: Int) -> Int { get set }\n}\nstruct QS: PS {\n  static var store = 5\n  static subscript(_ i: Int) -> Int {\n    get { return QS.store + i }\n    set { QS.store = newValue }\n  }\n}\nfunc use<T: PS>(_ t: T.Type) -> Int {\n  t[1] += 10\n  return t[0] + T[2]\n}\nfunc main() {\n  print(use(QS.self))\n}";
    assert_eq!(run(source), "34\n");
}

#[test]
fn a_type_without_the_static_member_of_a_requirement_does_not_conform() {
    let source = "protocol M {\n  static func make() -> Int\n}\nstruct A: M {\n  func make() -> Int { return 1 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("static member is missing"));
}

#[test]
fn a_static_requirement_with_another_result_type_does_not_conform() {
    let source = "protocol M {\n  static func make() -> Int\n}\nstruct A: M {\n  static func make() -> String { return \"\" }\n}\nfunc main() { }";
    assert!(build_error(source).contains("result type"));
}

#[test]
fn a_get_only_static_subscript_requirement_cannot_be_assigned() {
    let source = "protocol PS {\n  static subscript(_ i: Int) -> Int { get }\n}\nstruct QS: PS {\n  static subscript(_ i: Int) -> Int { return i }\n}\nfunc use<T: PS>(_ t: T.Type) { t[0] = 1 }\nfunc main() { }";
    assert!(build_error(source).contains("get-only"));
}

const MAPPER: &str = "protocol Show { func show() -> String }\nstruct Id: Show {\n  var n: Int\n  func show() -> String { return \"id\\(n)\" }\n}\nprotocol Mapper {\n  func apply<U: Show>(_ u: U) -> String\n  func pair<A, B>(_ a: A, _ b: B) -> A\n  static func make<U: Show>(_ u: U) -> Int\n}\nstruct M: Mapper {\n  func apply<U: Show>(_ u: U) -> String { return \"M:\" + u.show() }\n  func pair<A, B>(_ a: A, _ b: B) -> A { return a }\n  static func make<U: Show>(_ u: U) -> Int { return u.show().count }\n}\nstruct N: Mapper {\n  func apply<V: Show>(_ u: V) -> String { return \"N:\" + u.show() }\n  func pair<X, Y>(_ a: X, _ b: Y) -> X { return a }\n  static func make<U: Show>(_ u: U) -> Int { return 100 }\n}\n";

#[test]
fn a_requirement_with_type_parameters_is_called_through_a_type_parameter() {
    let source = format!(
        "{MAPPER}func run<T: Mapper>(_ t: T, _ ty: T.Type) -> String {{\n  return t.apply(Id(n: 3)) + String(t.pair(7, \"x\")) + String(T.make(Id(n: 55)))\n}}\nfunc main() {{\n  print(run(M(), M.self), run(N(), N.self))\n}}"
    );
    assert_eq!(run(&source), "M:id374 N:id37100\n");
}

#[test]
fn a_generic_subscript_requirement_is_read_and_assigned_through_a_type_parameter() {
    let source = "protocol Show { func show() -> String }\nstruct Idx: Show { func show() -> String { return \"idx\" } }\nprotocol P {\n  subscript<T: Show>(_: T) -> Int { get set }\n}\nstruct Q: P {\n  var n = 0\n  subscript<T: Show>(_ i: T) -> Int {\n    get { print(i.show()); return n }\n    set { n = newValue }\n  }\n}\nfunc bump<T: P>(_ t: inout T) {\n  t[Idx()] += 5\n}\nfunc main() {\n  var q = Q()\n  bump(&q)\n  print(q.n)\n}";
    assert_eq!(run(source), "idx\n5\n");
}

#[test]
fn a_conformer_may_need_less_of_a_type_parameter_than_the_requirement_gives() {
    let source = "protocol Show { func show() -> String }\nprotocol Named: Show { }\nstruct Id: Named { func show() -> String { return \"id\" } }\nprotocol P {\n  func f<U: Named>(_ u: U) -> String\n}\nstruct S: P {\n  func f<U: Show>(_ u: U) -> String { return u.show() }\n}\nfunc use<T: P>(_ t: T) -> String { return t.f(Id()) }\nfunc main() {\n  print(use(S()))\n}";
    assert_eq!(run(source), "id\n");
}

#[test]
fn a_conformer_that_needs_more_of_a_type_parameter_than_the_requirement_gives_does_not_conform() {
    let source = "protocol Show { func show() -> String }\nprotocol P {\n  func f<U>(_ u: U) -> Int\n}\nstruct S: P {\n  func f<U: Show>(_ u: U) -> Int { return 1 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("needs more"));
}

#[test]
fn a_requirement_with_type_parameters_rejects_an_argument_that_breaks_its_bound() {
    let source = "protocol Show { func show() -> String }\nprotocol P {\n  func f<U: Show>(_ u: U) -> Int\n}\nstruct S: P {\n  func f<U: Show>(_ u: U) -> Int { return 1 }\n}\nfunc use<T: P>(_ t: T) -> Int { return t.f(5) }\nfunc main() { }";
    assert!(build_error(source).contains("does not conform"));
}

#[test]
fn a_protocol_with_a_generic_requirement_cannot_be_used_as_a_value() {
    let source = "protocol P {\n  func f<U>(_ u: U) -> Int\n}\nstruct S: P {\n  func f<U>(_ u: U) -> Int { return 1 }\n}\nfunc main() {\n  let p: P = S()\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_protocol_with_no_conformer_can_be_declared_used_through_an_optional_and_left_unread() {
    assert_eq!(
        run(
            "protocol Holder {\n  var items: [Int] { get set }\n  func size() -> Int\n}\nvar slot: Holder? = nil\nfunc probe() -> Int? {\n  let first = slot?.items[0]\n  return first\n}\nfunc measure() -> Int {\n  return slot?.size() ?? -1\n}\nprint(probe() == nil)\nprint(measure())"
        ),
        "true\n-1\n"
    );
}

#[test]
fn an_overload_taking_a_specific_type_is_preferred_to_one_taking_any() {
    assert_eq!(
        run(
            "struct Store {\n  var note: String\n  init(of t: Any.Type) {\n    note = \"type \" + String(describing: t)\n  }\n  init(of v: Any) {\n    note = \"value\"\n  }\n}\nfunc pick(_ v: Any) -> String { return \"any\" }\nfunc pick(_ v: Int) -> String { return \"int\" }\nprint(Store(of: Int.self).note)\nprint(Store(of: 3).note)\nprint(pick(3))\nprint(pick(\"s\"))"
        ),
        "type Int\nvalue\nint\nany\n"
    );
}

#[test]
fn numeric_is_a_constraint_that_gives_addition_subtraction_and_multiplication() {
    assert_eq!(
        run(
            "func mix<T: Numeric>(_ a: T, _ b: T) -> T {\n  return a + b * a - b\n}\nfunc total<T: Numeric>(_ xs: [T], _ zero: T) -> T {\n  var t = zero\n  for x in xs {\n    t += x\n  }\n  return t\n}\nprint(mix(3, 4))\nprint(total([1, 2, 3], 0))"
        ),
        "11\n6\n"
    );
}

#[test]
fn numeric_rejects_operators_without_the_constraint_and_types_other_than_int() {
    for (source, message) in [
        (
            "func f<T>(_ a: T, _ b: T) -> T {\n  return a + b\n}\nprint(f(1, 2))",
            "Numeric",
        ),
        (
            "func f<T: Numeric>(_ a: T) -> T {\n  return a\n}\nprint(f(\"s\"))",
            "Numeric",
        ),
        ("struct V: Numeric {\n  var n: Int\n}\nprint(1)", "only Int"),
        ("protocol Numeric {\n}\nprint(1)", "standard protocol"),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_numeric_value_holds_an_int_and_prints_its_type() {
    assert_eq!(
        run(
            "let a: (any Numeric)? = 42\nprint(type(of: a))\nlet b: (any Numeric.Type)? = type(of: 42)\nprint(type(of: b))\nprint(a!)\nlet kind: Any.Type = b!\nprint(kind)"
        ),
        "Optional<Numeric>\nOptional<Numeric.Type>\n42\nInt\n"
    );
}

#[test]
fn an_any_value_is_printed_and_interpolated_by_the_type_it_holds() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nstruct Box<T> {\n  var v: T\n}\nenum Color {\n  case red\n  case green\n}\nclass K {\n}\nlet items: [Any] = [1, \"s\", true, P(x: 2), Box(v: 3), Color.green]\nfor item in items {\n  print(\"item: \\(item)\")\n}\nlet one: Any = 42\nprint(one)\nlet k: Any = K()\nprint(k is K)"
        ),
        "item: 1\nitem: s\nitem: true\nitem: P(x: 2)\nitem: Box<Int>(v: 3)\nitem: green\n42\ntrue\n"
    );
}

#[test]
fn the_error_existential_conforms_to_error_as_a_type_argument() {
    let source = "struct BoxedError<T: Error> {\n  var contents: T\n}\nenum MyError: Error { case a }\nfunc main() {\n  let e: Error = MyError.a\n  let b = BoxedError<Error>(contents: e)\n  print(b.contents)\n}";
    assert_eq!(run(source), "a\n");
}

#[test]
fn another_protocol_existential_does_not_conform_to_itself() {
    let source = "protocol P { func f() }\nstruct B<T: P> { var c: T }\nfunc main() {\n  var x: B<P>? = nil\n  print(x == nil)\n}";
    assert!(build_error(source).contains("does not conform"));
}

#[test]
fn a_composition_may_name_a_class_with_a_protocol() {
    let source = "protocol P { func f() -> Int }\nclass C: P { func f() -> Int { 5 } }\nfunc main() {\n  let x: C & P = C()\n  print(x.f())\n}";
    assert_eq!(run(source), "5\n");
}

const SHAPES: &str = "protocol P { func f() -> Int }\nstruct S: P { func f() -> Int { 4 } }\nclass C: P { func f() -> Int { 5 } }\n";

#[test]
fn a_value_of_a_bounded_type_parameter_becomes_a_protocol_value() {
    let source = format!(
        "{SHAPES}func g<T: P>(_ x: T) -> Int {{\n  let e: P = x\n  return e.f()\n}}\nfunc main() {{\n  print(g(S()))\n  print(g(C()))\n}}"
    );
    assert_eq!(run(&source), "4\n5\n");
}

#[test]
fn a_type_parameter_value_without_the_bound_is_not_a_protocol_value() {
    let source = format!(
        "{SHAPES}func g<T>(_ x: T) -> Int {{\n  let e: P = x\n  return e.f()\n}}\nfunc main() {{\n  print(g(S()))\n}}"
    );
    assert!(build_error(&source).contains("does not conform"));
}

#[test]
fn a_value_of_a_type_parameter_is_cast_to_a_protocol_for_every_kind_of_argument() {
    let source = format!(
        "{SHAPES}func h<T>(_ x: T) -> Int {{\n  if let p = x as? P {{ return p.f() }}\n  return 0 - 1\n}}\nfunc main() {{\n  print(h(S()))\n  print(h(C()))\n  print(h(3))\n}}"
    );
    assert_eq!(run(&source), "4\n5\n-1\n");
}

#[test]
fn a_forced_cast_of_a_type_parameter_value_to_a_protocol_traps_when_it_does_not_conform() {
    let source = format!(
        "{SHAPES}func h<T>(_ x: T) -> Int {{\n  return (x as! P).f()\n}}\nfunc main() {{\n  print(h(S()))\n  print(h(3))\n}}"
    );
    run_expecting_a_crash(&source);
}

#[test]
fn is_on_a_type_parameter_value_tests_the_conformance_of_the_argument() {
    let source = format!(
        "{SHAPES}func h<T>(_ x: T) -> Bool {{\n  return x is P\n}}\nfunc main() {{\n  print(h(S()))\n  print(h(C()))\n  print(h(3))\n}}"
    );
    assert_eq!(run(&source), "true\ntrue\nfalse\n");
}

#[test]
fn a_conditional_conformance_decides_the_cast_of_a_type_parameter_value() {
    let source = "protocol Q {}\nstruct Car<T> { var n: Int }\nextension Car: Q where T: Error {}\nenum E: Error { case a }\nfunc cq<T>(_ v: T) -> Q? {\n  return v as? Q\n}\nfunc main() {\n  print(cq(Car<Int>(n: 1)) == nil)\n  print(cq(Car<E>(n: 1)) == nil)\n  let e: Error = E.a\n  print(cq(Car<Error>(n: 1)) == nil)\n}";
    assert_eq!(run(source), "true\nfalse\nfalse\n");
}

#[test]
fn codable_is_a_standard_protocol_without_requirements() {
    let source = "struct ID: Hashable, Codable {\n  let n: Int\n}\nenum Kind: Codable { case a, b(Int) }\nfunc keep<T: Codable>(_ x: T) -> T { return x }\nfunc main() {\n  print(keep(ID(n: 3)).n)\n  print(keep(Kind.b(2)))\n}";
    assert_eq!(run(source), "3\nb(2)\n");
}

#[test]
fn an_enum_may_name_a_raw_type_and_case_iterable() {
    let source = "enum Level: String, CaseIterable, Codable {\n  case low, high\n}\nfunc main() {\n  let l = Level.high\n  print(l == Level.high)\n  print(l)\n}";
    assert_eq!(run(source), "true\nhigh\n");
}

#[test]
fn a_raw_value_is_not_provided_yet() {
    let source = "enum Level: Int {\n  case low\n}\nfunc main() {\n  print(Level.low.rawValue)\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_standard_protocol_cannot_be_declared_again() {
    assert!(build_error("protocol Codable {}\nfunc main() {}").contains("standard protocol"));
}

#[test]
fn an_instance_of_a_generic_class_is_an_any_object() {
    let source = "class Buf<T> {\n  var n = 3\n}\nclass Plain {}\nstruct Holder {\n  var storage: Buf<Int>\n}\nfunc take(_ x: AnyObject) -> Int { return 1 }\nfunc main() {\n  print(take(Holder(storage: Buf<Int>()).storage))\n  print(take(Buf<String>()))\n  print(take(Plain()))\n}";
    assert_eq!(run(source), "1\n1\n1\n");
}

#[test]
fn a_struct_is_not_an_any_object() {
    let source = "struct S {}\nfunc take(_ x: AnyObject) -> Int { return 1 }\nfunc main() {\n  print(take(S()))\n}";
    assert!(!build_error(source).is_empty());
}

const EXTENDED_INIT: &str = "import StdlibUnittest\nenum E: Error { case x }\nprotocol Made {\n  init(v: LifetimeTracked)\n  init?(w: LifetimeTracked)\n}\nextension Made {\n  init(v: LifetimeTracked, plus: Int) {\n    self.init(v: v)\n  }\n  init(v: LifetimeTracked, fail: Bool) throws {\n    if fail { throw E.x }\n    self.init(v: v)\n  }\n  init(v: LifetimeTracked, failAfter: Bool) throws {\n    self.init(v: v)\n    if failAfter { throw E.x }\n  }\n  init?(w: LifetimeTracked, bad: Bool) {\n    if bad { return nil }\n    self.init(w: w)\n  }\n}\nstruct S: Made {\n  var v: LifetimeTracked\n  init(v: LifetimeTracked) { self.v = v }\n  init?(w: LifetimeTracked) { self.v = w }\n}\nclass C: Made {\n  var v: LifetimeTracked\n  required init(v: LifetimeTracked) { self.v = v }\n  required init?(w: LifetimeTracked) { self.v = w }\n}\n";

#[test]
fn an_initializer_in_a_protocol_extension_delegates_to_a_requirement_of_a_struct_or_class() {
    let source = format!(
        "{EXTENDED_INIT}var Tests = TestSuite(\"P\")\nTests.test(\"ok\") {{\n  do {{ _ = S(v: LifetimeTracked(1), plus: 2) }}\n  do {{ _ = C(v: LifetimeTracked(1), plus: 2) }}\n  do {{ _ = try! S(v: LifetimeTracked(1), fail: false) }}\n  do {{ _ = try! C(v: LifetimeTracked(1), failAfter: false) }}\n  do {{ expectNotNil(S(w: LifetimeTracked(1), bad: false)) }}\n  do {{ expectNotNil(C(w: LifetimeTracked(1), bad: false)) }}\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(run(&source), "[ RUN      ] P.ok\n[       OK ] P.ok\n");
}

#[test]
fn a_protocol_extension_initializer_may_throw_or_fail_before_or_after_it_delegates() {
    let source = format!(
        "{EXTENDED_INIT}func mustThrow<T>(_ f: () throws -> T) {{\n  do {{\n    _ = try f()\n    preconditionFailure(\"Didn't throw\")\n  }} catch {{}}\n}}\nvar Tests = TestSuite(\"P\")\nTests.test(\"fail\") {{\n  mustThrow {{ try C(v: LifetimeTracked(0), fail: true) }}\n  mustThrow {{ try C(v: LifetimeTracked(0), fail: true) }}\n  mustThrow {{ try C(v: LifetimeTracked(0), failAfter: true) }}\n  mustThrow {{ try S(v: LifetimeTracked(0), failAfter: true) }}\n  expectNil(C(w: LifetimeTracked(0), bad: true))\n  expectNil(S(w: LifetimeTracked(0), bad: true))\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(run(&source), "[ RUN      ] P.fail\n[       OK ] P.fail\n");
}

#[test]
fn a_closure_that_throws_a_class_from_a_generic_helper_is_typed_before_it_is_lowered() {
    let source = "enum E: Error { case x }\nclass K { var n = 1 }\nfunc mk() throws -> K { throw E.x }\nfunc mustThrow<T>(_ f: () throws -> T) {\n  do {\n    _ = try f()\n    preconditionFailure(\"Didn't throw\")\n  } catch {}\n}\nfunc main() {\n  mustThrow { try mk() }\n  mustThrow { try mk() }\n  print(\"done\")\n}";
    assert_eq!(run(source), "done\n");
}

#[test]
fn the_hashable_checker_of_the_test_library_reports_a_wrong_expectation() {
    let output = run(
        "import StdlibUnittest\nstruct V: Hashable { let n: Int }\nvar suite = TestSuite(\"H\")\nsuite.test(\"ok\") {\n  checkHashable([V(n: 1), V(n: 2)], equalityOracle: { $0 == $1 })\n  checkHashable(expectedEqual: false, V(n: 1), V(n: 2))\n}\nrunAllTests()",
    );
    assert_eq!(output, "[ RUN      ] H.ok\n[       OK ] H.ok\n");
}

const MADE_GENERICALLY: &str = "protocol P { func p() -> Int }\nprotocol Q {}\ntypealias PQ = P & Q\nstruct E<T>: Error, P, Q {\n  let v: T\n  func p() -> Int { return 1 }\n}\nfunc wrap<T>(_ v: T) -> Any { return E(v: v) }\n";

#[test]
fn a_generic_type_made_inside_a_generic_function_passes_casts_to_error_and_compositions() {
    assert_eq!(
        run(&format!(
            "{MADE_GENERICALLY}func use(_ x: Any) {{\n  print(x is Error, x is PQ)\n  if let e = x as? Error {{ print(e) }}\n  if let y = x as? PQ {{ print(y.p()) }}\n}}\nuse(wrap(7))\nuse(1)"
        )),
        "true true\nE<Int>(v: 7)\n1\nfalse false\n"
    );
}

#[test]
fn a_composition_cast_needs_every_member_of_the_composition() {
    assert_eq!(
        run(
            "protocol P {}\nprotocol Q {}\ntypealias PQ = P & Q\nstruct OnlyP<T>: P { let v: T }\nstruct Both<T>: P, Q { let v: T }\nfunc use(_ x: Any) { print(x is PQ) }\nuse(OnlyP(v: 1))\nuse(Both(v: 1))"
        ),
        "false\ntrue\n"
    );
}

#[test]
fn a_generic_subclass_inherits_the_conformances_a_cast_tests() {
    assert_eq!(
        run(
            "protocol P {}\nclass Base: P {}\nclass K<T>: Base {}\nfunc wrap<T>(_ v: T) -> Any { return K<T>() }\nfunc use(_ x: Any) { print(x is P) }\nuse(wrap(1))"
        ),
        "true\n"
    );
}

#[test]
fn a_composition_with_any_object_or_a_class_finds_a_generic_class() {
    assert_eq!(
        run(
            "protocol P {}\nclass Base {}\ntypealias AP = AnyObject & P\ntypealias BP = Base & P\nclass K<T>: Base, P {}\nstruct S<T>: P {}\nfunc wrap<T>(_ v: T) -> Any { return K<T>() }\nfunc value<T>(_ v: T) -> Any { return S<T>() }\nfunc use(_ x: Any) { print(x is AnyObject, x is AP, x is BP) }\nuse(wrap(1))\nuse(value(1))"
        ),
        "true true true\nfalse false false\n"
    );
}
