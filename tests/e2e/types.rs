use super::*;

#[test]
fn a_nested_struct_has_members_and_methods_of_its_own() {
    let source = "struct Outer {\n  struct Inner {\n    var x: Int\n    func double() -> Int { return x * 2 }\n  }\n  var i: Inner\n  func total() -> Int { return i.double() + 1 }\n}\nfunc main() {\n  let o = Outer(i: Outer.Inner(x: 5))\n  print(o.total())\n  print(o.i.double())\n}";
    assert_eq!(run(source), "11\n10\n");
}

#[test]
fn a_nested_enum_works_in_a_switch_and_through_its_owner() {
    let source = "struct Machine {\n  enum State {\n    case idle\n    case running(Int)\n  }\n  var state: State\n  func describe() -> Int {\n    switch state {\n    case .idle: return 0\n    case .running(let n): return n\n    }\n  }\n}\nfunc main() {\n  print(Machine(state: .running(7)).describe())\n  print(Machine(state: Machine.State.idle).describe())\n}";
    assert_eq!(run(source), "7\n0\n");
}

#[test]
fn a_nested_class_and_a_nested_protocol_conformance_work() {
    let source = "protocol Shape {\n  func area() -> Int\n}\nstruct Shapes {\n  struct Square: Shape {\n    var side: Int\n    func area() -> Int { return side * side }\n  }\n  class Counter {\n    var n: Int\n    func bump() -> Int {\n      n += 1\n      return n\n    }\n  }\n}\nfunc total<T: Shape>(_ s: T) -> Int { return s.area() }\nfunc main() {\n  print(total(Shapes.Square(side: 3)))\n  let s: Shape = Shapes.Square(side: 2)\n  print(s.area())\n  let c = Shapes.Counter(n: 0)\n  print(c.bump() + c.bump())\n}";
    assert_eq!(run(source), "9\n4\n3\n");
}

#[test]
fn a_type_nested_in_an_extension_and_a_local_type_work() {
    let source = "struct Base {\n  var a: Int\n}\nextension Base {\n  struct Extra {\n    var b: Int\n    func sum(_ base: Base) -> Int { return b + base.a }\n  }\n  func extra() -> Extra { return Extra(b: 10) }\n}\nfunc local() -> Int {\n  struct Pair {\n    var l: Int\n    var r: Int\n    func plus() -> Int { return l + r }\n  }\n  return Pair(l: 3, r: 4).plus()\n}\nfunc main() {\n  let b = Base(a: 1)\n  print(b.extra().sum(b))\n  print(local())\n}";
    assert_eq!(run(source), "11\n7\n");
}

#[test]
fn a_local_type_in_a_method_may_use_the_types_around_it() {
    let source = "struct Outer {\n  struct Inner {\n    var n: Int\n  }\n  func make() -> Int {\n    struct Wrap {\n      var i: Inner\n    }\n    return Wrap(i: Inner(n: 8)).i.n\n  }\n}\nfunc main() {\n  print(Outer().make())\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn the_empty_tuple_is_a_value_that_can_be_stored_and_passed() {
    let source = "func note(_ n: Int) { print(n) }\nfunc take(_ d: (), _ n: Int) { print(n) }\nfunc give() -> () { return () }\nfunc main() {\n  var x = ()\n  x = ()\n  let u: Void = x\n  take(u, 1)\n  take((), 2)\n  let r = note(3)\n  take(r, 4)\n  take(give(), 5)\n}";
    assert_eq!(run(source), "1\n2\n3\n4\n5\n");
}

#[test]
fn the_empty_tuple_may_be_a_member_and_a_type_argument() {
    let source = "class Holder<E> {\n  var n: Int\n}\nstruct Wrap {\n  var unit: ()\n  var holder: Holder<()>\n  var n: Int\n}\nfunc main() {\n  let w = Wrap(unit: (), holder: Holder<()>(n: 6), n: 7)\n  let copy = w\n  print(copy.holder.n)\n  print(copy.n)\n}";
    assert_eq!(run(source), "6\n7\n");
}

#[test]
fn a_generic_function_may_take_and_return_the_empty_tuple() {
    let source = "func same<T>(_ x: T) -> T { return x }\nfunc apply<T>(_ x: T, _ f: (T) -> ()) { f(x) }\nfunc main() {\n  let u = same(())\n  let v: () = u\n  apply(v, { (_: ()) in print(8) })\n  apply(9, { (n: Int) in print(n) })\n  print(same(10))\n}";
    assert_eq!(run(source), "8\n9\n10\n");
}

#[test]
fn a_function_type_may_return_a_function_type_that_returns_the_empty_tuple() {
    let source = "func printer<T>(_ sub: @escaping (T) -> ()) -> (T?) -> () {\n  return { (v: T?) in\n    if let x = v { sub(x) }\n  }\n}\nfunc main() {\n  let p = printer({ (n: Int) in print(n) })\n  p(11)\n  p(nil)\n  p(12)\n}";
    assert_eq!(run(source), "11\n12\n");
}

#[test]
fn the_empty_tuple_prints_as_two_parentheses_and_runs_its_call() {
    let source = "func note() { print(1) }\nfunc main() {\n  print(())\n  print(note())\n  print(String(()))\n  print(\"\\(())\")\n}";
    assert_eq!(run(source), "()\n1\n()\n()\n()\n");
}

#[test]
fn a_type_alias_names_a_tuple_a_generic_instance_and_a_function_type() {
    let source = "typealias Interval = (lo: Int, hi: Int)\ntypealias Pair<T> = (T, T)\ntypealias Callback = (Int) -> ()\nstruct Box<T> {\n  var v: T\n  func get() -> T { return v }\n}\ntypealias IntBox = Box<Int>\nfunc width(_ i: Interval) -> Int { return i.hi - i.lo }\nfunc swapped<T>(_ p: Pair<T>) -> Pair<T> { return (p.1, p.0) }\nfunc main() {\n  print(width((lo: 3, hi: 10)))\n  let q = swapped((1, 2))\n  print(q.0)\n  let f: Callback = { (n: Int) in print(n) }\n  f(IntBox(v: 5).get())\n}";
    assert_eq!(run(source), "7\n2\n5\n");
}

#[test]
fn an_operator_function_may_use_a_type_alias_for_its_operands() {
    let source = "typealias Interval = (lo: Int, hi: Int)\ninfix operator <+>\nfunc <+>(a: Interval, b: Interval) -> Interval {\n  return (lo: a.lo + b.lo, hi: a.hi + b.hi)\n}\nfunc main() {\n  let r = (lo: 1, hi: 2) <+> (lo: 10, hi: 20)\n  print(r.lo)\n  print(r.hi)\n}";
    assert_eq!(run(source), "11\n22\n");
}

#[test]
fn a_type_alias_in_a_function_and_one_for_an_enum_work() {
    let source = "enum Mode {\n  case fast\n  case slow\n}\ntypealias M = Mode\nfunc work() -> Int {\n  typealias Pt = (x: Int, y: Int)\n  let p: Pt = (x: 3, y: 4)\n  return p.x * p.y\n}\nfunc main() {\n  print(work())\n  let m: M = M.slow\n  switch m {\n  case .fast: print(1)\n  case .slow: print(2)\n  }\n}";
    assert_eq!(run(source), "12\n2\n");
}

#[test]
fn a_type_alias_may_follow_statements_of_the_program() {
    let source = "struct B<T> {\n  var v: T\n}\nlet first = B(v: 1)\nprint(first.v)\ntypealias BInt = B<Int>\nlet second = BInt(v: 2)\nprint(second.v)";
    assert_eq!(run(source), "1\n2\n");
}

#[test]
fn zero_is_an_implicit_member_of_int() {
    let source = "func f(_ a: Int) -> Int { return a + 1 }\nfunc main() {\n  let x: Int = .zero\n  print(x, f(.zero))\n}";
    assert_eq!(run(source), "0 1\n");
}

#[test]
fn an_implicit_member_takes_the_type_a_generic_parameter_has_for_the_receiver() {
    let source = "struct B<T> {\n  func same(lhs: T, rhs: T) -> Bool { return true }\n}\nfunc main() {\n  print(B<Int>().same(lhs: .zero, rhs: .zero))\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn zero_is_not_a_member_of_a_type_that_does_not_declare_it() {
    let source = "func f(_ a: String) { }\nfunc main() {\n  f(.zero)\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_type_alias_declared_in_a_type_names_its_target_in_the_members_of_that_type() {
    assert_eq!(
        run(
            "struct Wrap<A, B> {\n  var a: A\n  var b: B\n}\nstruct Plain {\n  typealias N = Int\n  var x: N\n  var items: [N]\n  var pair: Wrap<N, N>\n  func twice(_ v: N) -> N {\n    return v * 2\n  }\n}\nstruct Generic<T> {\n  typealias Pair = Wrap<Int, T>\n  var p: Pair\n}\nlet p = Plain(x: 1, items: [2], pair: Wrap(a: 3, b: 4))\nprint(p.twice(p.x + p.items[0] + p.pair.b))\nlet g = Generic<String>(p: Wrap(a: 5, b: \"s\"))\nprint(g.p.a)\nprint(g.p.b)"
        ),
        "14\n5\ns\n"
    );
}

#[test]
fn an_associated_type_of_a_concrete_type_is_named_through_the_type() {
    assert_eq!(
        run(
            "protocol Source {\n  associatedtype Item\n}\nstruct Cell {\n  var v = 1\n}\nstruct Shelf: Source {\n  typealias Item = Cell\n}\nstruct Pair<T>: Source {\n  typealias Item = [T]\n  var items: Item\n}\nlet c: Shelf.Item = Cell(v: 4)\nlet p = Pair<Int>(items: [1, 2])\nlet q: Pair<Int>.Item = p.items\nprint(c.v)\nprint(q.count)\nprint(Shelf.Item.self)"
        ),
        "4\n2\nCell\n"
    );
}

#[test]
fn an_associated_type_of_a_concrete_type_can_construct_a_value() {
    assert_eq!(
        run(
            "protocol Source {\n  associatedtype Item\n}\nstruct Cell {\n  var v = 7\n}\nstruct Shelf: Source {\n  typealias Item = Cell\n}\nprint(Shelf.Item().v)\nprint(Shelf.Item(v: 2).v)"
        ),
        "7\n2\n"
    );
}

const TAGGED: &str =
    "enum Tag: Hashable {\n  case none\n  case num(Int)\n  case pair(String, Bool)\n}\n";

#[test]
fn an_enum_with_payloads_is_equal_when_the_case_and_the_payload_are_equal() {
    let source = format!(
        "{TAGGED}func main() {{\n  print(Tag.num(1) == Tag.num(1))\n  print(Tag.num(1) == Tag.num(2))\n  print(Tag.num(1) == Tag.none)\n  print(Tag.pair(\"a\", true) == Tag.pair(\"a\", true))\n  print(Tag.pair(\"a\", true) != Tag.pair(\"a\", false))\n  print(Tag.none == Tag.none)\n}}"
    );
    assert_eq!(run(&source), "true\nfalse\nfalse\ntrue\ntrue\ntrue\n");
}

#[test]
fn an_enum_with_payloads_hashes_by_case_and_payload() {
    let source = format!(
        "{TAGGED}func main() {{\n  var seen = Set<Tag>()\n  seen.insert(Tag.num(1))\n  seen.insert(Tag.num(1))\n  seen.insert(Tag.num(2))\n  seen.insert(Tag.none)\n  print(seen.count)\n  print(seen.contains(Tag.num(2)))\n  print(seen.contains(Tag.pair(\"x\", false)))\n}}"
    );
    assert_eq!(run(&source), "3\ntrue\nfalse\n");
}

#[test]
fn a_struct_holding_an_enum_with_payloads_is_hashable() {
    let source = format!(
        "{TAGGED}struct Key: Hashable {{\n  let tag: Tag\n  let n: Int\n}}\nfunc main() {{\n  var d = [Key: Int]()\n  d[Key(tag: Tag.num(1), n: 1)] = 5\n  print(d[Key(tag: Tag.num(1), n: 1)] ?? 0)\n  print(d[Key(tag: Tag.num(2), n: 1)] ?? 0)\n}}"
    );
    assert_eq!(run(&source), "5\n0\n");
}

#[test]
fn an_enum_with_a_payload_that_is_not_equatable_cannot_declare_equatable() {
    let source = "class K {}\nenum Bad: Equatable { case k(K) }\nfunc main() {}";
    assert!(build_error(source).contains("not Equatable"));
}
