use super::*;

#[test]
fn a_member_of_a_struct_member_can_be_assigned() {
    let source = format!(
        "{NESTED}func main() {{\n  var o = Outer(head: 1, inner: Inner(n: 2, m: 3), tail: 4)\n  o.inner.n = 20\n  print(o.head)\n  print(o.inner.n)\n  print(o.inner.m)\n  print(o.tail)\n}}"
    );
    assert_eq!(run(&source), "1\n20\n3\n4\n");
}

#[test]
fn a_nested_member_supports_compound_assignment() {
    let source = format!(
        "{NESTED}func main() {{\n  var o = Outer(head: 1, inner: Inner(n: 2, m: 3), tail: 4)\n  o.inner.m += 10\n  o.inner.m *= 2\n  print(o.inner.m)\n  print(o.inner.n)\n}}"
    );
    assert_eq!(run(&source), "26\n2\n");
}

#[test]
fn a_member_can_be_assigned_three_levels_deep() {
    let source = "struct C { var v: Int }\nstruct B { var c: C\n var w: Int }\nstruct A { var b: B\n var x: Int }\nfunc main() {\n  var a = A(b: B(c: C(v: 1), w: 2), x: 3)\n  a.b.c.v = 7\n  print(a.b.c.v)\n  print(a.b.w)\n  print(a.x)\n}";
    assert_eq!(run(source), "7\n2\n3\n");
}

#[test]
fn a_nested_member_of_a_class_instance_can_be_assigned_through_a_constant() {
    let source = "struct Point {\n  var x: Int\n  var y: Int\n}\nclass Shape {\n  var origin: Point\n  var id: Int\n}\nfunc main() {\n  let s = Shape(origin: Point(x: 1, y: 2), id: 5)\n  s.origin.x = 10\n  s.origin.y += 1\n  print(s.origin.x)\n  print(s.origin.y)\n  print(s.id)\n}";
    assert_eq!(run(source), "10\n3\n5\n");
}

#[test]
fn a_member_of_an_object_reached_through_a_constant_struct_can_be_assigned() {
    let source = "class Node {\n  var v: Int\n}\nstruct Holder {\n  let node: Node\n}\nfunc main() {\n  let h = Holder(node: Node(v: 1))\n  h.node.v = 9\n  print(h.node.v)\n}";
    assert_eq!(run(source), "9\n");
}

#[test]
fn a_member_of_an_object_reached_through_another_object_can_be_assigned() {
    let source = "class Leaf {\n  var v: Int\n}\nclass Branch {\n  var leaf: Leaf\n}\nfunc main() {\n  let b = Branch(leaf: Leaf(v: 1))\n  b.leaf.v = 4\n  b.leaf.v += 1\n  print(b.leaf.v)\n}";
    assert_eq!(run(source), "5\n");
}

#[test]
fn nested_members_can_be_assigned_through_the_implicit_self() {
    let source = "struct Point {\n  var x: Int\n  var y: Int\n}\nclass Shape {\n  var origin: Point\n  func move() {\n    self.origin.x = 3\n    origin.y = 4\n  }\n}\nstruct Pair {\n  var p: Point\n  mutating func reset() {\n    p.x = 0\n    self.p.y = 0\n  }\n}\nfunc main() {\n  let s = Shape(origin: Point(x: 1, y: 2))\n  s.move()\n  print(s.origin.x + s.origin.y)\n  var pair = Pair(p: Point(x: 5, y: 6))\n  pair.reset()\n  print(pair.p.x + pair.p.y)\n}";
    assert_eq!(run(source), "7\n0\n");
}

#[test]
fn an_initializer_may_assign_a_nested_member_once_every_member_is_set() {
    let source = "struct Inner {\n  var n: Int\n}\nstruct Outer {\n  var inner: Inner\n  var k: Int\n  init(n: Int) {\n    self.inner = Inner(n: 0)\n    self.k = 1\n    self.inner.n = n\n  }\n}\nfunc main() {\n  print(Outer(n: 8).inner.n)\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn assigning_a_nested_class_member_releases_the_old_instance() {
    let source = tracked(
        "struct Holder {\n  var t: Tracked\n}\nclass Box {\n  var h: Holder\n}\nfunc main() {\n  let b = Box(h: Holder(t: Tracked(id: 1)))\n  b.h.t = Tracked(id: 2)\n  print(b.h.t.id)\n}",
    );
    assert_eq!(run(&source), "-1\n2\n-2\n");
}

#[test]
fn a_nested_weak_member_can_be_assigned() {
    let source = "class Parent {\n  var id: Int\n}\nclass Child {\n  weak var parent: Parent?\n  var id: Int\n}\nstruct Holder {\n  var child: Child\n}\nfunc main() {\n  let p = Parent(id: 3)\n  let h = Holder(child: Child(parent: nil, id: 1))\n  h.child.parent = p\n  if let q = h.child.parent { print(q.id) }\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn a_nested_member_cannot_be_assigned_through_a_constant_value() {
    let source = format!(
        "{NESTED}func main() {{\n  let o = Outer(head: 1, inner: Inner(n: 2, m: 3), tail: 4)\n  o.inner.n = 5\n}}"
    );
    assert!(build_error(&source).contains("constant"));
}

#[test]
fn a_nested_member_cannot_be_assigned_through_a_let_member() {
    let source = "struct Inner {\n  var n: Int\n}\nstruct Outer {\n  let inner: Inner\n}\nfunc main() {\n  var o = Outer(inner: Inner(n: 1))\n  o.inner.n = 2\n}";
    assert!(build_error(source).contains("constant"));
    let last = "struct Inner {\n  let n: Int\n}\nstruct Outer {\n  var inner: Inner\n}\nfunc main() {\n  var o = Outer(inner: Inner(n: 1))\n  o.inner.n = 2\n}";
    assert!(build_error(last).contains("constant"));
}

#[test]
fn only_a_member_path_rooted_in_a_variable_can_be_assigned() {
    let source = "struct Inner {\n  var n: Int\n}\nfunc make() -> Inner { return Inner(n: 1) }\nfunc main() {\n  make().n = 2\n}";
    assert!(build_error(source).contains("only a member of a variable"));
}

#[test]
fn a_nested_assignment_checks_the_type_of_the_member() {
    let source = format!(
        "{NESTED}func main() {{\n  var o = Outer(head: 1, inner: Inner(n: 2, m: 3), tail: 4)\n  o.inner.n = true\n}}"
    );
    assert!(build_error(&source).contains("expected Int"));
}

#[test]
fn a_member_path_through_an_unowned_member_cannot_be_assigned() {
    let source = "class Leaf {\n  var v: Int\n}\nclass Branch {\n  unowned var leaf: Leaf\n}\nfunc main() {\n  let l = Leaf(v: 1)\n  let b = Branch(leaf: l)\n  b.leaf.v = 2\n}";
    assert!(build_error(source).contains("unowned"));
}

#[test]
fn initializers_with_different_argument_labels_can_coexist() {
    let source = "struct P {\n  var x: Int\n  var y: Int\n  init(x: Int) {\n    self.x = x\n    self.y = 0\n  }\n  init(y: Int) {\n    self.x = 0\n    self.y = y\n  }\n  init() {\n    self.x = 7\n    self.y = 7\n  }\n}\nfunc main() {\n  let a = P(x: 1)\n  let b = P(y: 2)\n  let c = P()\n  print(a.x * 100 + a.y)\n  print(b.x * 100 + b.y)\n  print(c.x * 100 + c.y)\n}";
    assert_eq!(run(source), "100\n2\n707\n");
}

#[test]
fn initializers_are_chosen_by_the_type_of_the_argument() {
    let source = "struct V {\n  var tag: Int\n  init(_ n: Int) { self.tag = 1 }\n  init(_ s: String) { self.tag = 2 }\n  init(_ b: Bool) { self.tag = 3 }\n}\nfunc main() {\n  print(V(5).tag)\n  print(V(\"a\").tag)\n  print(V(true).tag)\n}";
    assert_eq!(run(source), "1\n2\n3\n");
}

#[test]
fn initializers_are_chosen_by_the_number_of_arguments() {
    let source = "struct R {\n  var area: Int\n  init(side: Int) { self.area = side * side }\n  init(w: Int, h: Int) { self.area = w * h }\n}\nfunc main() {\n  print(R(side: 3).area)\n  print(R(w: 2, h: 5).area)\n}";
    assert_eq!(run(source), "9\n10\n");
}

#[test]
fn the_most_specific_class_initializer_wins() {
    let source = "class Animal {\n  var id: Int\n}\nclass Cat: Animal {\n  var lives: Int\n}\nstruct Kennel {\n  var kind: Int\n  init(_ a: Animal) { self.kind = 1 }\n  init(_ c: Cat) { self.kind = 2 }\n}\nfunc main() {\n  let cat = Cat(id: 1, lives: 9)\n  let animal = Animal(id: 2)\n  print(Kennel(cat).kind)\n  print(Kennel(animal).kind)\n}";
    assert_eq!(run(source), "2\n1\n");
}

#[test]
fn an_exact_match_beats_a_conversion() {
    let source = "struct W {\n  var kind: Int\n  init(_ n: Int?) { self.kind = 1 }\n  init(_ n: Int) { self.kind = 2 }\n  init(_ s: String) { self.kind = 3 }\n}\nfunc main() {\n  print(W(4).kind)\n  let o: Int? = 4\n  print(W(o).kind)\n  print(W(\"x\").kind)\n}";
    assert_eq!(run(source), "2\n1\n3\n");
}

#[test]
fn a_class_and_an_enum_may_have_several_initializers() {
    let source = "class Counter {\n  var n: Int\n  init() { self.n = 0 }\n  init(start: Int) { self.n = start }\n}\nenum Level {\n  case low, high\n  init(code: Int) {\n    if code > 5 { self = Level.high } else { self = Level.low }\n  }\n  init(flag: Bool) {\n    if flag { self = Level.high } else { self = Level.low }\n  }\n}\nfunc main() {\n  print(Counter().n)\n  print(Counter(start: 4).n)\n  print(Level(code: 9) == Level.high)\n  print(Level(flag: false) == Level.low)\n}";
    assert_eq!(run(source), "0\n4\ntrue\ntrue\n");
}

#[test]
fn a_subclass_chooses_the_superclass_initializer_by_its_arguments() {
    let source = "class Base {\n  var code: Int\n  init(code: Int) { self.code = code }\n  init(name: String) { self.code = 99 }\n}\nclass Child: Base {\n  var extra: Int\n  init(extra: Int) {\n    self.extra = extra\n    super.init(code: extra + 1)\n  }\n  init(label: String) {\n    self.extra = 0\n    super.init(name: label)\n  }\n}\nfunc main() {\n  let a = Child(extra: 4)\n  let b = Child(label: \"x\")\n  print(a.code)\n  print(b.code)\n}";
    assert_eq!(run(source), "5\n99\n");
}

#[test]
fn a_generic_type_may_have_several_initializers() {
    let source = "struct Pair<T> {\n  var a: T\n  var b: T\n  init(value: T) {\n    self.a = value\n    self.b = value\n  }\n  init(first: T, second: T) {\n    self.a = first\n    self.b = second\n  }\n}\nfunc main() {\n  let p = Pair(value: 3)\n  let q = Pair(first: 1, second: 2)\n  let r = Pair<Int>(value: 9)\n  print(p.a + p.b)\n  print(q.a * 10 + q.b)\n  print(r.a)\n}";
    assert_eq!(run(source), "6\n12\n9\n");
}

#[test]
fn two_initializers_with_the_same_labels_and_types_are_rejected() {
    let source = "struct S {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init(x: Int) { self.x = 0 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

#[test]
fn a_call_that_matches_no_initializer_lists_the_choices() {
    let source = "struct S {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init(y: Int) { self.x = y }\n}\nfunc main() {\n  let s = S(z: 1)\n}";
    let message = build_error(source);
    assert!(message.contains("no initializer of 'S'"), "{message}");
    let by_type = "struct S {\n  var x: Int\n  init(_ x: Int) { self.x = x }\n  init(_ s: String) { self.x = 0 }\n}\nfunc main() {\n  let s = S(true)\n}";
    assert!(build_error(by_type).contains("no initializer of 'S'"));
}

#[test]
fn an_ambiguous_initializer_call_is_rejected() {
    let source = "struct S {\n  var x: Int\n  init(_ a: Int?) { self.x = 1 }\n  init(_ b: Bool?) { self.x = 2 }\n}\nfunc main() {\n  let s = S(nil)\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_type_with_one_initializer_keeps_its_original_diagnostics() {
    let source = "struct S {\n  var x: Int\n  init(x: Int) { self.x = x }\n}\nfunc main() {\n  let s = S(1, 2)\n}";
    assert!(build_error(source).contains("takes 1 argument"));
}

#[test]
fn an_initializer_may_delegate_to_another_one() {
    let source = "struct P {\n  var x: Int\n  var y: Int\n  init(x: Int, y: Int) {\n    self.x = x\n    self.y = y\n  }\n  init(side: Int) {\n    self.init(x: side, y: side)\n  }\n  init() {\n    self.init(side: 5)\n    self.y += 1\n  }\n}\nfunc main() {\n  let a = P(side: 3)\n  let b = P()\n  print(a.x + a.y)\n  print(b.x * 10 + b.y)\n}";
    assert_eq!(run(source), "6\n56\n");
}

#[test]
fn a_delegating_initializer_may_use_its_parameters_and_self_afterwards() {
    let source = "struct Range {\n  var lo: Int\n  var hi: Int\n  init(lo: Int, hi: Int) {\n    self.lo = lo\n    self.hi = hi\n  }\n  init(size: Int) {\n    let doubled = size * 2\n    self.init(lo: 0, hi: doubled)\n    if self.hi > 10 { self.hi = 10 }\n    print(self.hi)\n  }\n}\nfunc main() {\n  let r = Range(size: 8)\n  print(r.hi)\n  let s = Range(size: 2)\n  print(s.hi)\n}";
    assert_eq!(run(source), "10\n10\n4\n4\n");
}

#[test]
fn a_class_initializer_may_delegate_without_running_deinit_twice() {
    let source = "class Tracked {\n  var id: Int\n  var tag: Int\n  init(id: Int, tag: Int) {\n    self.id = id\n    self.tag = tag\n  }\n  init(id: Int) {\n    self.init(id: id, tag: 7)\n  }\n  deinit { print(0 - self.id) }\n}\nfunc main() {\n  let t = Tracked(id: 3)\n  print(t.tag)\n}";
    assert_eq!(run(source), "7\n-3\n");
}

#[test]
fn an_enum_initializer_may_delegate_on_every_path() {
    let source = "enum Level {\n  case low, high\n  init(code: Int) {\n    if code > 5 { self = Level.high } else { self = Level.low }\n  }\n  init(flag: Bool) {\n    if flag { self.init(code: 9) } else { self.init(code: 0) }\n  }\n  init() {\n    self.init(flag: true)\n  }\n}\nfunc main() {\n  print(Level(flag: true) == Level.high)\n  print(Level(flag: false) == Level.low)\n  print(Level() == Level.high)\n}";
    assert_eq!(run(source), "true\ntrue\ntrue\n");
}

#[test]
fn a_generic_initializer_may_delegate() {
    let source = "struct Box<T> {\n  var v: T\n  var w: T\n  init(v: T, w: T) {\n    self.v = v\n    self.w = w\n  }\n  init(both: T) {\n    self.init(v: both, w: both)\n  }\n}\nfunc main() {\n  let b = Box(both: 4)\n  print(b.v + b.w)\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn a_subclass_initializer_may_delegate_to_one_that_calls_super() {
    let source = "class Base {\n  var code: Int\n  init(code: Int) { self.code = code }\n}\nclass Child: Base {\n  var extra: Int\n  init(extra: Int, code: Int) {\n    self.extra = extra\n    super.init(code: code)\n  }\n  init(extra: Int) {\n    self.init(extra: extra, code: 100)\n  }\n}\nfunc main() {\n  let c = Child(extra: 4)\n  print(c.extra + c.code)\n}";
    assert_eq!(run(source), "104\n");
}

#[test]
fn a_delegating_initializer_cannot_use_self_before_it_delegates() {
    let before = "struct P {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init() {\n    self.x = 1\n    self.init(x: 2)\n  }\n}\nfunc main() { }";
    assert!(build_error(before).contains("before"));
    let args = "struct P {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init() {\n    self.init(x: self.x)\n  }\n}\nfunc main() { }";
    assert!(!build_error(args).is_empty());
}

#[test]
fn delegation_must_be_a_top_level_statement() {
    let nested = "struct P {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init(flag: Bool) {\n    if flag { self.init(x: 1) } else { self.x = 2 }\n  }\n}\nfunc main() { }";
    assert!(build_error(nested).contains("top-level"));
}

#[test]
fn an_initializer_cannot_delegate_to_itself() {
    let source =
        "struct P {\n  var x: Int\n  init(x: Int) {\n    self.init(x: x)\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("itself"));
}

#[test]
fn delegation_is_possible_only_inside_an_initializer() {
    let source = "struct P {\n  var x: Int\n  init(x: Int) { self.x = x }\n  func again() {\n    self.init(x: 1)\n  }\n}\nfunc main() { }";
    assert!(!build_error(source).is_empty());
}

#[test]
fn an_initializer_that_does_not_delegate_still_initializes_every_member() {
    let source = "struct P {\n  var x: Int\n  var y: Int\n  init(x: Int, y: Int) {\n    self.x = x\n    self.y = y\n  }\n  init(x: Int) {\n    self.x = x\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("'y'"));
}

#[test]
fn initializers_that_differ_only_by_their_where_clauses_coexist() {
    let source = "struct Box<T> {\n  var v: Int\n  init(_ x: Int) { v = x }\n  init(_ x: Int) where T: Equatable { v = x + 10 }\n  init(_ x: Int) where T == Int { v = x + 100 }\n}\nstruct Plain { }\nfunc main() {\n  let a = Box<Int>(1)\n  let b = Box<String>(1)\n  let c = Box<Plain>(1)\n  print(a.v, b.v, c.v)\n}";
    assert_eq!(run(source), "101 11 1\n");
}

#[test]
fn the_constrained_initializer_of_a_nested_type_is_chosen_when_its_requirement_holds() {
    let source = "struct Foo<T: Equatable> {\n  struct Inner<U: Hashable> {\n    init() { print(\"plain\") }\n    init() where U == T { print(\"same\") }\n  }\n}\nfunc main() {\n  _ = Foo<Int>.Inner<Bool>()\n  _ = Foo<Bool>.Inner<Bool>()\n}";
    assert_eq!(run(source), "plain\nsame\n");
}

#[test]
fn an_initializer_declared_twice_with_the_same_where_clause_is_still_a_duplicate() {
    let source = "struct Box<T> {\n  init(_ x: Int) where T == Int { }\n  init(_ x: Int) where T == Int { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

const BEAR: &str = "import StdlibUnittest\nenum E: Error { case x }\nfunc unwrap(_ b: Bool) throws -> Int {\n  if b { throw E.x }\n  return 0\n}\nclass Bear {\n  let x: LifetimeTracked\n  init(n: Int) { x = LifetimeTracked(0) }\n  init(n: Int, before: Bool) throws {\n    if before { throw E.x }\n    self.x = LifetimeTracked(0)\n  }\n  init(n: Int, after: Bool) throws {\n    self.x = LifetimeTracked(0)\n    if after { throw E.x }\n  }\n  convenience init(before: Bool) throws {\n    try unwrap(before)\n    self.init(n: 0)\n  }\n  convenience init(before2: Bool) throws {\n    try self.init(n: unwrap(before2))\n  }\n  convenience init(during: Bool) throws {\n    try self.init(n: 0, after: during)\n  }\n}\nclass Cub: Bear {\n  let y: LifetimeTracked\n  init(d: Bool, before: Bool) throws {\n    if before { throw E.x }\n    self.y = LifetimeTracked(0)\n    try super.init(n: 0, after: d)\n  }\n}\n";

#[test]
fn a_throwing_class_initializer_frees_what_it_built_when_it_fails_at_any_point() {
    let source = format!(
        "{BEAR}var Tests = TestSuite(\"T\")\nTests.test(\"bear\") {{\n  do {{ _ = try Bear(n: 0, before: true); expectUnreachable() }} catch {{}}\n  do {{ _ = try Bear(n: 0, before: false) }} catch {{ expectUnreachable() }}\n  do {{ _ = try Bear(n: 0, after: true); expectUnreachable() }} catch {{}}\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(run(&source), "[ RUN      ] T.bear\n[       OK ] T.bear\n");
}

#[test]
fn a_convenience_initializer_may_throw_before_or_while_it_delegates() {
    let source = format!(
        "{BEAR}var Tests = TestSuite(\"T\")\nTests.test(\"convenience\") {{\n  do {{ _ = try Bear(before: true); expectUnreachable() }} catch {{}}\n  do {{ _ = try Bear(before: false) }} catch {{ expectUnreachable() }}\n  do {{ _ = try Bear(before2: true); expectUnreachable() }} catch {{}}\n  do {{ _ = try Bear(during: true); expectUnreachable() }} catch {{}}\n  do {{ _ = try Bear(during: false) }} catch {{ expectUnreachable() }}\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(
        run(&source),
        "[ RUN      ] T.convenience\n[       OK ] T.convenience\n"
    );
}

#[test]
fn a_subclass_initializer_may_throw_before_or_through_a_throwing_super_init() {
    let source = format!(
        "{BEAR}var Tests = TestSuite(\"T\")\nTests.test(\"cub\") {{\n  do {{ _ = try Cub(d: false, before: true); expectUnreachable() }} catch {{}}\n  do {{ _ = try Cub(d: true, before: false); expectUnreachable() }} catch {{}}\n  do {{ _ = try Cub(d: false, before: false) }} catch {{ expectUnreachable() }}\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(run(&source), "[ RUN      ] T.cub\n[       OK ] T.cub\n");
}

const THROWING_VALUES: &str = "enum E: Error { case x }\nprotocol Made {\n  init(v: Int) throws\n}\nstruct S: Made {\n  var v: Int\n  init(v: Int) throws {\n    if v < 0 { throw E.x }\n    self.v = v\n  }\n}\nclass C: Made {\n  var v: Int\n  required init(v: Int) throws {\n    if v < 0 { throw E.x }\n    self.v = v\n  }\n}\nfunc make<T: Made>(_ type: T.Type, _ v: Int) throws -> T {\n  return try T(v: v)\n}\nenum Level {\n  case low, high\n  init(n: Int) throws {\n    if n < 0 { throw E.x }\n    self = n > 5 ? .high : .low\n  }\n}\n";

#[test]
fn structs_and_enums_may_have_throwing_initializers() {
    let source = format!(
        "{THROWING_VALUES}func main() {{\n  do {{ print(try S(v: 1).v, try Level(n: 9)) }} catch {{ print(\"no\") }}\n  do {{ _ = try S(v: -1) }} catch {{ print(\"s caught\") }}\n  do {{ _ = try Level(n: -1) }} catch {{ print(\"l caught\") }}\n}}"
    );
    assert_eq!(run(&source), "1 high\ns caught\nl caught\n");
}

#[test]
fn a_throwing_initializer_requirement_is_called_through_a_type_parameter() {
    let source = format!(
        "{THROWING_VALUES}func main() {{\n  do {{ print(try make(S.self, 3).v, try make(C.self, 4).v) }} catch {{ print(\"no\") }}\n  do {{ _ = try make(C.self, -1) }} catch {{ print(\"caught\") }}\n}}"
    );
    assert_eq!(run(&source), "3 4\ncaught\n");
}

#[test]
fn calling_a_throwing_initializer_without_try_is_rejected() {
    let source = format!("{THROWING_VALUES}func main() {{\n  let s = S(v: 1)\n}}");
    assert!(build_error(&source).contains("mark it with 'try'"));
}

const FAILABLE: &str = "import StdlibUnittest\nclass Base {\n  let t: LifetimeTracked\n  init?(n: Int) {\n    self.t = LifetimeTracked(n)\n    if n < 0 { return nil }\n  }\n  init(plain: Int) { self.t = LifetimeTracked(plain) }\n  convenience init?(viaSelf: Int) {\n    self.init(n: viaSelf)\n  }\n  init?(early: Bool) {\n    if early { return nil }\n    self.t = LifetimeTracked(0)\n  }\n}\nclass Derived: Base {\n  let u: LifetimeTracked\n  init?(m: Int) {\n    self.u = LifetimeTracked(1)\n    super.init(n: m)\n  }\n  init?(nilFirst: Bool) {\n    if nilFirst { return nil }\n    self.u = LifetimeTracked(2)\n    super.init(plain: 0)\n  }\n}\n";

#[test]
fn a_failable_class_initializer_returns_nil_and_frees_what_it_built() {
    let source = format!(
        "{FAILABLE}var Tests = TestSuite(\"F\")\nTests.test(\"base\") {{\n  expectNotNil(Base(n: 1))\n  expectNil(Base(n: -1))\n  expectNil(Base(early: true))\n  expectNotNil(Base(early: false))\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(run(&source), "[ RUN      ] F.base\n[       OK ] F.base\n");
}

#[test]
fn a_failable_initializer_may_delegate_to_another_one_and_nil_passes_through() {
    let source = format!(
        "{FAILABLE}var Tests = TestSuite(\"F\")\nTests.test(\"via\") {{\n  expectNotNil(Base(viaSelf: 3))\n  expectNil(Base(viaSelf: -3))\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(run(&source), "[ RUN      ] F.via\n[       OK ] F.via\n");
}

#[test]
fn a_failable_subclass_initializer_may_fail_before_or_through_super_init() {
    let source = format!(
        "{FAILABLE}var Tests = TestSuite(\"F\")\nTests.test(\"derived\") {{\n  expectNotNil(Derived(m: 1))\n  expectNil(Derived(m: -1))\n  expectNil(Derived(nilFirst: true))\n  expectNotNil(Derived(nilFirst: false))\n  expectEqual(0, LifetimeTracked.instances)\n}}\nrunAllTests()"
    );
    assert_eq!(
        run(&source),
        "[ RUN      ] F.derived\n[       OK ] F.derived\n"
    );
}

#[test]
fn structs_and_enums_may_have_failable_initializers() {
    let source = "struct P {\n  var a: Int\n  init?(a: Int) {\n    if a == 0 { return nil }\n    self.a = a\n  }\n}\nenum Level {\n  case low, high\n  init?(n: Int) {\n    if n < 0 { return nil }\n    self = n > 5 ? .high : .low\n  }\n}\nfunc main() {\n  print(P(a: 5)?.a ?? -1, P(a: 0)?.a ?? -1)\n  print(Level(n: 9) ?? .low, Level(n: -1) == nil)\n}";
    assert_eq!(run(source), "5 -1\nhigh true\n");
}

#[test]
fn a_failable_initializer_requirement_is_called_through_a_type_parameter() {
    let source = "protocol Maker {\n  init?(v: Int)\n}\nstruct S: Maker {\n  var v: Int\n  init?(v: Int) {\n    if v < 0 { return nil }\n    self.v = v\n  }\n}\nfunc make<T: Maker>(_ t: T.Type, _ v: Int) -> T? { return T(v: v) }\nfunc main() {\n  print(make(S.self, 4)?.v ?? -1, make(S.self, -4)?.v ?? -1)\n}";
    assert_eq!(run(source), "4 -1\n");
}

#[test]
fn a_plain_initializer_cannot_delegate_to_a_failable_one() {
    let source = "class A {\n  var n: Int\n  init?(n: Int) {\n    if n < 0 { return nil }\n    self.n = n\n  }\n  convenience init(plain: Int) {\n    self.init(n: plain)\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("can fail"));
}

#[test]
fn a_struct_initializer_may_replace_self_more_than_once() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init(twice: Int) {\n    self.init(x: 1)\n    self.init(x: twice)\n  }\n  init(mixed: Int) {\n    self = P(x: 1)\n    self.init(x: mixed)\n  }\n  init(either: Bool) {\n    if either { self = P(x: 3) } else { self.init(x: 4) }\n  }\n}\nprint(P(twice: 5).x, P(mixed: 6).x, P(either: true).x, P(either: false).x)"
        ),
        "5 6 3 4\n"
    );
}

#[test]
fn a_class_initializer_delegates_only_once() {
    let message = build_error(
        "class C {\n  var x: Int\n  init(x: Int) { self.x = x }\n  init() {\n    self.init(x: 1)\n    self.init(x: 2)\n  }\n}\nprint(1)",
    );
    assert!(message.contains("twice"), "{message}");
}
