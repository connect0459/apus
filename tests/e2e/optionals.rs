use super::*;

#[test]
fn an_optional_holds_a_value_or_nil() {
    let source = "func main() {\n  let a: Int? = 5\n  let b: Int? = nil\n  print(a == nil)\n  print(b == nil)\n  print(a != nil)\n  print(b != nil)\n  print(a!)\n}";
    assert_eq!(run(source), "false\ntrue\ntrue\nfalse\n5\n");
}

#[test]
fn a_value_is_promoted_to_an_optional_where_one_is_expected() {
    let source = "func half(_ n: Int) -> Int? {\n  if n % 2 == 0 { return n / 2 }\n  return nil\n}\nfunc show(_ x: Int?) -> Int {\n  if x == nil { return 0 - 1 }\n  return x!\n}\nfunc main() {\n  print(show(half(8)))\n  print(show(half(7)))\n  print(show(3))\n  print(show(nil))\n}";
    assert_eq!(run(source), "4\n-1\n3\n-1\n");
}

#[test]
fn an_optional_can_be_assigned_a_value_or_nil_later() {
    let source = "func main() {\n  var x: Int? = nil\n  print(x == nil)\n  x = 7\n  print(x!)\n  x = nil\n  print(x == nil)\n}";
    assert_eq!(run(source), "true\n7\ntrue\n");
}

#[test]
fn an_optional_can_hold_a_bool_a_string_or_an_enum() {
    let source = "enum Color { case red, green }\nfunc main() {\n  let b: Bool? = true\n  let s: String? = \"hi\"\n  let c: Color? = Color.green\n  print(b!)\n  print(s!)\n  print(c! == Color.green)\n}";
    assert_eq!(run(source), "true\nhi\ntrue\n");
}

#[test]
fn an_optional_can_be_a_member_of_a_struct_and_a_class() {
    let source = "struct S {\n  var v: Int?\n  var n: Int\n}\nclass C {\n  var v: Int?\n}\nfunc main() {\n  let s = S(v: 3, n: 1)\n  let t = S(v: nil, n: 2)\n  let c = C(v: nil)\n  print(s.v!)\n  print(t.v == nil)\n  c.v = 9\n  print(c.v!)\n  print(s.n + t.n)\n}";
    assert_eq!(run(source), "3\ntrue\n9\n3\n");
}

#[test]
fn an_optional_of_a_struct_keeps_the_whole_struct() {
    let source = "struct P { var x: Int\n var y: Int }\nfunc make(_ ok: Bool) -> P? {\n  if ok { return P(x: 1, y: 2) }\n  return nil\n}\nfunc main() {\n  let a = make(true)\n  let b = make(false)\n  print(a!.x)\n  print(a!.y)\n  print(b == nil)\n}";
    assert_eq!(run(source), "1\n2\ntrue\n");
}

#[test]
fn an_optional_of_an_optional_wraps_twice() {
    let source = "func main() {\n  let a: Int?? = 4\n  let b: Int?? = nil\n  print(a == nil)\n  print(b == nil)\n  print(a!!)\n}";
    assert_eq!(run(source), "false\ntrue\n4\n");
}

#[test]
fn an_optional_instance_is_retained_and_released_like_an_instance() {
    let source = tracked(
        "func main() {\n  var t: Tracked? = Tracked(id: 1)\n  print(10)\n  t = nil\n  print(20)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n20\n");
}

#[test]
fn an_optional_instance_goes_out_of_scope_with_its_variable() {
    let source = tracked(
        "func main() {\n  let t: Tracked? = Tracked(id: 1)\n  let u: Tracked? = t\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn a_class_can_refer_to_itself_through_an_optional() {
    let source = "class Node {\n  var value: Int\n  var next: Node?\n}\nfunc main() {\n  let c = Node(value: 3, next: nil)\n  let b = Node(value: 2, next: c)\n  let a = Node(value: 1, next: b)\n  print(a.next!.value)\n  print(a.next!.next!.value)\n  print(c.next == nil)\n}";
    assert_eq!(run(source), "2\n3\ntrue\n");
}

#[test]
fn a_linked_list_releases_every_node() {
    let source = "class Node {\n  var value: Int\n  var next: Node?\n  deinit { print(0 - self.value) }\n}\nfunc main() {\n  let c = Node(value: 3, next: nil)\n  let b = Node(value: 2, next: c)\n  let a = Node(value: 1, next: b)\n  print(10)\n}";
    assert_eq!(run(source), "10\n-1\n-2\n-3\n");
}

#[test]
fn unwrapping_nil_traps() {
    run_expecting_a_crash("func main() {\n  let x: Int? = nil\n  print(x!)\n}");
}

#[test]
fn nil_needs_a_type_from_its_context() {
    assert!(build_error("func main() {\n  let x = nil\n}").contains("nil"));
}

#[test]
fn comparing_a_value_that_is_not_an_optional_with_nil_is_rejected() {
    assert!(build_error("func main() {\n  let x = 1\n  print(x == nil)\n}").contains("optional"));
}

#[test]
fn unwrapping_a_value_that_is_not_an_optional_is_rejected() {
    assert!(build_error("func main() {\n  let x = 1\n  print(x!)\n}").contains("optional"));
}

#[test]
fn an_optional_is_not_accepted_where_its_wrapped_type_is_expected() {
    let source = "func f(_ n: Int) { }\nfunc main() {\n  let x: Int? = 1\n  f(x)\n}";
    assert!(build_error(source).contains("expected Int"));
}

#[test]
fn an_optional_type_prints_with_a_question_mark_in_errors() {
    let source = "func f(_ n: Int?) { }\nfunc main() {\n  f(true)\n}";
    assert!(build_error(source).contains("Int?"));
}

#[test]
fn a_subclass_instance_is_promoted_to_an_optional_superclass() {
    let source = "class A { var x: Int }\nclass B: A { var y: Int }\nfunc main() {\n  let a: A? = B(x: 1, y: 2)\n  print(a!.x)\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn nil_coalescing_takes_the_value_or_the_default() {
    let source = "func main() {\n  let a: Int? = 4\n  let b: Int? = nil\n  print(a ?? 0)\n  print(b ?? 9)\n  print((b ?? 1) + (a ?? 1))\n}";
    assert_eq!(run(source), "4\n9\n5\n");
}

#[test]
fn nil_coalescing_does_not_evaluate_the_default_when_there_is_a_value() {
    let source = "func noisy() -> Int {\n  print(100)\n  return 1\n}\nfunc main() {\n  let a: Int? = 4\n  print(a ?? noisy())\n  let b: Int? = nil\n  print(b ?? noisy())\n}";
    assert_eq!(run(source), "4\n100\n1\n");
}

#[test]
fn nil_coalescing_may_yield_an_optional() {
    let source = "func main() {\n  let a: Int? = nil\n  let b: Int? = 6\n  let c: Int? = a ?? b\n  let d: Int? = a ?? nil\n  print(c!)\n  print(d == nil)\n}";
    assert_eq!(run(source), "6\ntrue\n");
}

#[test]
fn nil_coalescing_chains_to_the_right() {
    let source = "func main() {\n  let a: Int? = nil\n  let b: Int? = nil\n  print(a ?? b ?? 3)\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn nil_coalescing_binds_tighter_than_comparison() {
    let source = "func main() {\n  let a: Int? = nil\n  print(a ?? 5 == 5)\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn nil_coalescing_retains_an_instance_it_returns() {
    let source = tracked(
        "func main() {\n  let a: Tracked? = Tracked(id: 1)\n  let t = a ?? Tracked(id: 2)\n  print(t.id)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n");
}

#[test]
fn nil_coalescing_releases_the_default_it_did_not_use() {
    let source = tracked(
        "func main() {\n  let a: Tracked? = nil\n  let t = a ?? Tracked(id: 2)\n  print(t.id)\n}",
    );
    assert_eq!(run(&source), "2\n-2\n");
}

#[test]
fn nil_coalescing_needs_an_optional_on_the_left() {
    assert!(build_error("func main() {\n  let a = 1\n  print(a ?? 2)\n}").contains("optional"));
}

#[test]
fn if_let_binds_the_value_when_there_is_one() {
    let source = "func show(_ x: Int?) {\n  if let v = x {\n    print(v)\n  } else {\n    print(0 - 1)\n  }\n}\nfunc main() {\n  show(5)\n  show(nil)\n}";
    assert_eq!(run(source), "5\n-1\n");
}

#[test]
fn if_let_without_else_skips_the_body_for_nil() {
    let source = "func main() {\n  let x: Int? = nil\n  if let v = x { print(v) }\n  print(1)\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn if_let_chains_through_else_if() {
    let source = "func pick(_ a: Int?, _ b: Int?) -> Int {\n  if let x = a {\n    return x\n  } else if let y = b {\n    return y + 100\n  } else {\n    return 0\n  }\n}\nfunc main() {\n  print(pick(1, 2))\n  print(pick(nil, 2))\n  print(pick(nil, nil))\n}";
    assert_eq!(run(source), "1\n102\n0\n");
}

#[test]
fn if_let_binding_is_scoped_to_its_body() {
    let source =
        "func main() {\n  let x: Int? = 3\n  if let v = x { print(v) }\n  let v = 8\n  print(v)\n}";
    assert_eq!(run(source), "3\n8\n");
}

#[test]
fn if_let_binds_an_instance_for_the_length_of_the_body() {
    let source = tracked(
        "func main() {\n  var a: Tracked? = Tracked(id: 1)\n  if let t = a {\n    a = nil\n    print(t.id)\n  }\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n");
}

#[test]
fn if_let_evaluates_a_temporary_once() {
    let source = tracked(
        "func make() -> Tracked? { return Tracked(id: 1) }\nfunc main() {\n  if let t = make() {\n    print(t.id)\n  }\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n");
}

#[test]
fn if_let_needs_an_optional() {
    assert!(
        build_error("func main() {\n  let a = 1\n  if let v = a { print(v) }\n}")
            .contains("optional")
    );
}

#[test]
fn optional_chaining_reads_a_member_through_an_optional() {
    let source = "class Node {\n  var value: Int\n  var next: Node?\n}\nfunc main() {\n  let b = Node(value: 2, next: nil)\n  let a = Node(value: 1, next: b)\n  print(a.next?.value ?? 0)\n  print(b.next?.value ?? 0)\n  let c: Node? = a\n  print(c?.value ?? 0)\n}";
    assert_eq!(run(source), "2\n0\n1\n");
}

#[test]
fn optional_chaining_flattens_an_optional_member() {
    let source = "class Node {\n  var value: Int\n  var next: Node?\n}\nfunc main() {\n  let c = Node(value: 3, next: nil)\n  let b = Node(value: 2, next: c)\n  let a = Node(value: 1, next: b)\n  print(a.next?.next?.value ?? 0)\n  print(c.next?.next?.value ?? 0)\n  print(a.next?.next == nil)\n}";
    assert_eq!(run(source), "3\n0\nfalse\n");
}

#[test]
fn optional_chaining_calls_a_method() {
    let source = "class Counter {\n  var n: Int\n  func doubled() -> Int { return self.n * 2 }\n  func bump() { self.n += 1 }\n}\nfunc main() {\n  let a: Counter? = Counter(n: 4)\n  let b: Counter? = nil\n  print(a?.doubled() ?? 0)\n  print(b?.doubled() ?? 0)\n  a?.bump()\n  b?.bump()\n  print(a!.n)\n}";
    assert_eq!(run(source), "8\n0\n5\n");
}

#[test]
fn optional_chaining_skips_the_call_for_nil() {
    let source = "func noisy() -> Int {\n  print(100)\n  return 1\n}\nclass C {\n  var n: Int\n  func add(_ k: Int) -> Int { return self.n + k }\n}\nfunc main() {\n  let b: C? = nil\n  print(b?.add(noisy()) ?? 0)\n}";
    assert_eq!(run(source), "0\n");
}

#[test]
fn optional_chaining_releases_the_instances_it_touches() {
    let source = tracked(
        "class Holder {\n  var item: Tracked?\n}\nfunc make() -> Holder? { return Holder(item: Tracked(id: 1)) }\nfunc main() {\n  print(make()?.item?.id ?? 0)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n");
}

#[test]
fn optional_chaining_needs_an_optional() {
    let source = "class C { var n: Int }\nfunc main() {\n  let c = C(n: 1)\n  print(c?.n ?? 0)\n}";
    assert!(build_error(source).contains("optional"));
}

pub(super) const WEAK_FAMILY: &str = "class Parent {\n  var id: Int\n  var child: Child?\n  deinit { print(0 - self.id) }\n}\nclass Child {\n  weak var parent: Parent?\n  var id: Int\n  deinit { print(0 - self.id) }\n}\n";

pub(super) fn weak_family(body: &str) -> String {
    format!("{WEAK_FAMILY}{body}")
}

#[test]
fn a_weak_member_reads_the_instance_while_it_is_alive() {
    let source = weak_family(
        "func main() {\n  let p = Parent(id: 1, child: nil)\n  let c = Child(parent: p, id: 2)\n  print(c.parent!.id)\n  print(c.parent == nil)\n}",
    );
    assert_eq!(run(&source), "1\nfalse\n-2\n-1\n");
}

#[test]
fn a_weak_member_does_not_keep_its_instance_alive() {
    let source = weak_family(
        "func main() {\n  let c = Child(parent: Parent(id: 1, child: nil), id: 2)\n  print(10)\n  print(c.parent == nil)\n}",
    );
    assert_eq!(run(&source), "-1\n10\ntrue\n-2\n");
}

#[test]
fn a_weak_member_becomes_nil_when_its_instance_is_released() {
    let source = weak_family(
        "func main() {\n  var p: Parent? = Parent(id: 1, child: nil)\n  let c = Child(parent: p, id: 2)\n  print(c.parent == nil)\n  p = nil\n  print(c.parent == nil)\n}",
    );
    assert_eq!(run(&source), "false\n-1\ntrue\n-2\n");
}

#[test]
fn a_parent_and_child_that_refer_to_each_other_are_both_released() {
    let source = weak_family(
        "func main() {\n  let p = Parent(id: 1, child: nil)\n  let c = Child(parent: p, id: 2)\n  p.child = c\n  print(10)\n  print(c.parent!.id)\n}",
    );
    assert_eq!(run(&source), "10\n1\n-1\n-2\n");
}

#[test]
fn a_weak_member_can_be_assigned_another_instance_or_nil() {
    let source = weak_family(
        "func main() {\n  let a = Parent(id: 1, child: nil)\n  let b = Parent(id: 3, child: nil)\n  let c = Child(parent: a, id: 2)\n  c.parent = b\n  print(c.parent!.id)\n  c.parent = nil\n  print(c.parent == nil)\n  c.parent = a\n  print(c.parent!.id)\n}",
    );
    assert_eq!(run(&source), "3\ntrue\n1\n-2\n-3\n-1\n");
}

#[test]
fn a_weak_member_can_be_bound_with_if_let_and_chained() {
    let source = weak_family(
        "func main() {\n  let p = Parent(id: 7, child: nil)\n  let c = Child(parent: p, id: 2)\n  if let q = c.parent {\n    print(q.id)\n  }\n  print(c.parent?.id ?? 0)\n  print(c.parent?.child?.id ?? 0 - 1)\n}",
    );
    assert_eq!(run(&source), "7\n7\n-1\n-2\n-7\n");
}

#[test]
fn a_binding_made_from_a_weak_member_keeps_the_instance_alive() {
    let source = weak_family(
        "func main() {\n  var p: Parent? = Parent(id: 1, child: nil)\n  let c = Child(parent: p, id: 2)\n  if let q = c.parent {\n    p = nil\n    print(10)\n    print(q.id)\n  }\n  print(20)\n  print(c.parent == nil)\n}",
    );
    assert_eq!(run(&source), "10\n1\n-1\n20\ntrue\n-2\n");
}

#[test]
fn a_weak_member_is_set_by_an_initializer() {
    let source = "class Parent {\n  var id: Int\n}\nclass Child {\n  weak var parent: Parent?\n  init(of p: Parent) { self.parent = p }\n}\nfunc main() {\n  let p = Parent(id: 8)\n  let c = Child(of: p)\n  print(c.parent!.id)\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn a_weak_member_is_inherited_by_subclasses() {
    let source = "class Parent {\n  var id: Int\n}\nclass Child {\n  weak var parent: Parent?\n}\nclass Grandchild: Child {\n  var n: Int\n}\nfunc main() {\n  let p = Parent(id: 7)\n  let g = Grandchild(parent: p, n: 1)\n  print(g.parent!.id)\n}";
    assert_eq!(run(source), "7\n");
}

#[test]
fn releasing_the_holder_of_a_weak_reference_to_a_dead_instance_is_safe() {
    let source = weak_family(
        "func make() -> Child {\n  let p = Parent(id: 1, child: nil)\n  return Child(parent: p, id: 2)\n}\nfunc main() {\n  let c = make()\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn weak_needs_an_optional_class_type() {
    let plain = "class P { var x: Int }\nclass C {\n  weak var p: P\n}\nfunc main() { }";
    assert!(build_error(plain).contains("weak"));
    let int = "class C {\n  weak var n: Int?\n}\nfunc main() { }";
    assert!(build_error(int).contains("weak"));
}

#[test]
fn weak_needs_var() {
    let source = "class P { var x: Int }\nclass C {\n  weak let p: P?\n}\nfunc main() { }";
    assert!(build_error(source).contains("weak"));
}

#[test]
fn weak_is_rejected_on_a_struct_member() {
    let source = "class P { var x: Int }\nstruct S {\n  weak var p: P?\n}\nfunc main() { }";
    assert!(build_error(source).contains("weak"));
}

#[test]
fn a_member_cannot_be_both_weak_and_unowned() {
    let source = "class P { var x: Int }\nclass C {\n  weak unowned var p: P?\n}\nfunc main() { }";
    assert!(build_error(source).contains("weak"));
}

#[test]
fn a_switch_can_match_the_cases_of_an_optional() {
    let source = "func show(_ x: Int?) {\n  switch x {\n  case .some(let v): print(v)\n  case .none: print(0 - 1)\n  }\n}\nfunc main() {\n  show(4)\n  show(nil)\n}";
    assert_eq!(run(source), "4\n-1\n");
}

#[test]
fn a_switch_on_an_optional_may_use_a_default() {
    let source = "func main() {\n  let y: Int? = nil\n  switch y {\n  case .some(let v): print(v)\n  default: print(9)\n  }\n}";
    assert_eq!(run(source), "9\n");
}

#[test]
fn a_switch_on_an_optional_must_be_exhaustive() {
    let source =
        "func main() {\n  let y: Int? = 1\n  switch y {\n  case .some(let v): print(v)\n  }\n}";
    assert!(build_error(source).contains("exhaustive") || build_error(source).contains("none"));
}

#[test]
fn a_switch_on_an_optional_instance_binds_it_with_ownership() {
    let source = tracked(
        "func main() {\n  var t: Tracked? = Tracked(id: 1)\n  switch t {\n  case .some(let v):\n    t = nil\n    print(v.id)\n  case .none: print(0)\n  }\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n");
}

#[test]
fn if_var_binds_a_variable_that_can_be_changed() {
    let source = "func main() {\n  let x: Int? = 4\n  if var v = x {\n    v += 1\n    print(v)\n  }\n  print(x!)\n}";
    assert_eq!(run(source), "5\n4\n");
}

#[test]
fn if_let_binds_a_constant() {
    let source = "func main() {\n  let x: Int? = 4\n  if let v = x {\n    v = 1\n  }\n}";
    assert!(build_error(source).contains("constant"));
}

#[test]
fn while_let_runs_until_the_value_is_nil() {
    let source = "class Node {\n  var value: Int\n  var next: Node?\n}\nfunc main() {\n  let c = Node(value: 3, next: nil)\n  let b = Node(value: 2, next: c)\n  let a = Node(value: 1, next: b)\n  var cursor: Node? = a\n  while let node = cursor {\n    print(node.value)\n    cursor = node.next\n  }\n  print(10)\n}";
    assert_eq!(run(source), "1\n2\n3\n10\n");
}

#[test]
fn while_let_does_not_run_for_nil() {
    let source =
        "func main() {\n  let x: Int? = nil\n  while let v = x { print(v) }\n  print(1)\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn while_let_evaluates_its_subject_on_every_iteration() {
    let source = "func next(_ n: Int) -> Int? {\n  print(100 + n)\n  if n < 3 { return n }\n  return nil\n}\nfunc main() {\n  var i = 0\n  while let v = next(i) {\n    print(v)\n    i += 1\n  }\n}";
    assert_eq!(run(source), "100\n0\n101\n1\n102\n2\n103\n");
}

#[test]
fn while_let_releases_its_binding_on_every_iteration() {
    let source = tracked(
        "func make(_ n: Int) -> Tracked? {\n  if n < 3 { return Tracked(id: n + 1) }\n  return nil\n}\nfunc main() {\n  var i = 0\n  while let t = make(i) {\n    print(10 + i)\n    i += 1\n  }\n  print(99)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n11\n-2\n12\n-3\n99\n");
}

#[test]
fn a_function_may_return_from_inside_while_let() {
    let source = "func first(_ x: Int?) -> Int {\n  while let v = x {\n    return v\n  }\n  return 0 - 1\n}\nfunc main() {\n  print(first(7))\n  print(first(nil))\n}";
    assert_eq!(run(source), "7\n-1\n");
}

#[test]
fn while_var_binds_a_variable_that_can_be_changed() {
    let source = "func main() {\n  var x: Int? = 2\n  while var v = x {\n    v += 10\n    print(v)\n    x = nil\n  }\n}";
    assert_eq!(run(source), "12\n");
}

#[test]
fn while_let_needs_an_optional() {
    assert!(
        build_error("func main() {\n  let a = 1\n  while let v = a { print(v) }\n}")
            .contains("optional")
    );
}

pub(super) const CHAIN: &str = "class Engine {\n  var power: Int\n  func boost(_ n: Int) -> Int { return self.power + n }\n  func idle() { print(0) }\n}\nclass Car {\n  var engine: Engine\n  var spare: Engine?\n  var name: Int\n}\n";

pub(super) fn chain(body: &str) -> String {
    format!("{CHAIN}{body}")
}

#[test]
fn an_optional_chain_continues_past_the_first_question_mark() {
    let source = chain(
        "func main() {\n  let car: Car? = Car(engine: Engine(power: 7), spare: nil, name: 1)\n  let none: Car? = nil\n  print(car?.engine.power ?? 0)\n  print(none?.engine.power ?? 0 - 1)\n}",
    );
    assert_eq!(run(&source), "7\n-1\n");
}

#[test]
fn an_optional_chain_continues_into_a_method_call() {
    let source = chain(
        "func main() {\n  let car: Car? = Car(engine: Engine(power: 7), spare: nil, name: 1)\n  print(car?.engine.boost(3) ?? 0)\n  car?.engine.idle()\n  let none: Car? = nil\n  none?.engine.idle()\n  print(none?.engine.boost(3) ?? 0 - 1)\n}",
    );
    assert_eq!(run(&source), "10\n0\n-1\n");
}

#[test]
fn an_optional_chain_may_pass_through_a_second_question_mark() {
    let source = chain(
        "func main() {\n  let car: Car? = Car(engine: Engine(power: 7), spare: Engine(power: 2), name: 1)\n  let bare: Car? = Car(engine: Engine(power: 7), spare: nil, name: 1)\n  print(car?.spare?.power ?? 0 - 1)\n  print(bare?.spare?.power ?? 0 - 1)\n  print(car?.spare?.boost(1) ?? 0 - 1)\n}",
    );
    assert_eq!(run(&source), "2\n-1\n3\n");
}

#[test]
fn an_optional_chain_flattens_an_optional_result() {
    let source = chain(
        "func main() {\n  let car: Car? = Car(engine: Engine(power: 7), spare: nil, name: 1)\n  print(car?.spare == nil)\n  let other: Car? = nil\n  print(other?.spare == nil)\n}",
    );
    assert_eq!(run(&source), "true\ntrue\n");
}

#[test]
fn an_optional_chain_may_unwrap_in_the_middle() {
    let source = chain(
        "func main() {\n  let car: Car? = Car(engine: Engine(power: 7), spare: Engine(power: 5), name: 1)\n  print(car?.spare!.power ?? 0)\n}",
    );
    assert_eq!(run(&source), "5\n");
}

#[test]
fn an_optional_chain_evaluates_its_subject_once_and_skips_the_rest_for_nil() {
    let source = "func noisy() -> Int {\n  print(100)\n  return 1\n}\nclass C {\n  var d: D\n}\nclass D {\n  var n: Int\n  func add(_ k: Int) -> Int { return self.n + k }\n}\nfunc make() -> C? {\n  print(50)\n  return C(d: D(n: 4))\n}\nfunc nothing() -> C? { return nil }\nfunc main() {\n  print(make()?.d.add(noisy()) ?? 0)\n  print(nothing()?.d.add(noisy()) ?? 0)\n}";
    assert_eq!(run(source), "50\n100\n5\n0\n");
}

#[test]
fn an_optional_chain_releases_what_it_creates() {
    let source = tracked(
        "class Box {\n  var item: Tracked\n}\nfunc make() -> Box? { return Box(item: Tracked(id: 1)) }\nfunc main() {\n  print(make()?.item.id ?? 0)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n");
}

#[test]
fn a_chain_without_an_optional_before_the_first_link_is_rejected() {
    let source = chain(
        "func main() {\n  let car = Car(engine: Engine(power: 1), spare: nil, name: 1)\n  print(car?.engine.power ?? 0)\n}",
    );
    assert!(build_error(&source).contains("optional"));
}

#[test]
fn a_mutating_call_inside_an_optional_chain_is_rejected() {
    let source = "struct S {\n  var n: Int\n  mutating func bump() { self.n += 1 }\n}\nclass C {\n  var s: S\n}\nfunc main() {\n  let c: C? = C(s: S(n: 1))\n  c?.s.bump()\n}";
    assert!(build_error(source).contains("mutating"));
}

#[test]
fn guard_let_binds_a_name_for_the_rest_of_the_block() {
    let source = "func double(_ x: Int?) -> Int {\n  guard let v = x else { return 0 - 1 }\n  return v * 2\n}\nfunc main() {\n  print(double(4))\n  print(double(nil))\n}";
    assert_eq!(run(source), "8\n-1\n");
}

#[test]
fn guard_let_binding_is_visible_in_nested_blocks_after_it() {
    let source = "func f(_ x: Int?) -> Int {\n  guard let v = x else { return 0 }\n  if v > 1 {\n    return v + 100\n  }\n  return v\n}\nfunc main() {\n  print(f(5))\n  print(f(1))\n  print(f(nil))\n}";
    assert_eq!(run(source), "105\n1\n0\n");
}

#[test]
fn guard_let_binding_is_not_visible_in_its_else_body() {
    let source = "func f(_ x: Int?) -> Int {\n  guard let v = x else { return v }\n  return v\n}\nfunc main() { }";
    assert!(build_error(source).contains("cannot find"));
}

#[test]
fn guard_var_binds_a_variable_that_can_be_changed() {
    let source = "func f(_ x: Int?) -> Int {\n  guard var v = x else { return 0 }\n  v += 10\n  return v\n}\nfunc main() {\n  print(f(1))\n}";
    assert_eq!(run(source), "11\n");
}

#[test]
fn guard_with_a_condition_continues_only_when_it_holds() {
    let source = "func f(_ n: Int) -> Int {\n  guard n > 0 else { return 0 - 1 }\n  return n\n}\nfunc main() {\n  print(f(3))\n  print(f(0))\n}";
    assert_eq!(run(source), "3\n-1\n");
}

#[test]
fn guard_may_be_used_inside_a_loop_body() {
    let source = "func find(_ limit: Int) -> Int {\n  var i = 0\n  while i < 10 {\n    guard i < limit else { return i }\n    i += 1\n  }\n  return 99\n}\nfunc main() {\n  print(find(3))\n  print(find(50))\n}";
    assert_eq!(run(source), "3\n99\n");
}

#[test]
fn the_else_body_of_a_guard_must_leave_the_scope() {
    let source =
        "func f(_ x: Int?) {\n  guard let v = x else { print(0) }\n  print(v)\n}\nfunc main() { }";
    assert!(build_error(source).contains("guard"));
}

#[test]
fn the_else_body_of_a_guard_may_leave_through_every_branch() {
    let source = "func f(_ x: Int?, _ flag: Bool) -> Int {\n  guard let v = x else {\n    if flag { return 1 } else { return 2 }\n  }\n  return v\n}\nfunc main() {\n  print(f(nil, true))\n  print(f(nil, false))\n  print(f(7, true))\n}";
    assert_eq!(run(source), "1\n2\n7\n");
}

#[test]
fn guard_let_needs_an_optional() {
    let source = "func f(_ x: Int) -> Int {\n  guard let v = x else { return 0 }\n  return v\n}\nfunc main() { }";
    assert!(build_error(source).contains("optional"));
}

#[test]
fn guard_let_keeps_an_instance_until_the_end_of_the_block() {
    let source = tracked(
        "func f(_ t: Tracked?) -> Int {\n  guard let v = t else { return 0 }\n  print(10)\n  return v.id\n}\nfunc main() {\n  print(f(Tracked(id: 1)))\n  print(20)\n}",
    );
    assert_eq!(run(&source), "10\n1\n-1\n20\n");
}

#[test]
fn an_early_exit_from_guard_releases_what_was_declared_before_it() {
    let source = tracked(
        "func f(_ x: Int?) -> Int {\n  let a = Tracked(id: 1)\n  guard let v = x else { return 0 }\n  print(v)\n  return 1\n}\nfunc main() {\n  print(f(nil))\n  print(f(5))\n}",
    );
    assert_eq!(run(&source), "-1\n0\n5\n-1\n1\n");
}

pub(super) const PETS: &str = "class Animal {\n  var legs: Int\n}\nclass Dog: Animal {\n  var tricks: Int\n}\nclass Puppy: Dog {\n  var age: Int\n}\nclass Cat: Animal {\n  var lives: Int\n}\n";

pub(super) fn pets(body: &str) -> String {
    format!("{PETS}{body}")
}

#[test]
fn is_tests_the_class_of_an_instance_and_its_superclasses() {
    let source = pets(
        "func main() {\n  let d: Animal = Dog(legs: 4, tricks: 2)\n  let c: Animal = Cat(legs: 4, lives: 9)\n  print(d is Dog)\n  print(d is Cat)\n  print(c is Cat)\n  print(d is Animal)\n}",
    );
    assert_eq!(run(&source), "true\nfalse\ntrue\ntrue\n");
}

#[test]
fn is_accepts_instances_of_a_subclass_of_the_tested_class() {
    let source = pets(
        "func main() {\n  let p: Animal = Puppy(legs: 4, tricks: 1, age: 1)\n  print(p is Dog)\n  print(p is Puppy)\n  print(p is Cat)\n}",
    );
    assert_eq!(run(&source), "true\ntrue\nfalse\n");
}

#[test]
fn as_question_yields_the_instance_or_nil() {
    let source = pets(
        "func main() {\n  let a: Animal = Dog(legs: 4, tricks: 7)\n  let b: Animal = Cat(legs: 4, lives: 9)\n  print(a as? Dog == nil)\n  print((b as? Dog) == nil)\n  print((a as? Dog)!.tricks)\n}",
    );
    assert_eq!(run(&source), "false\ntrue\n7\n");
}

#[test]
fn as_question_works_with_if_let_and_chaining() {
    let source = pets(
        "func tricks(_ a: Animal) -> Int {\n  if let d = a as? Dog {\n    return d.tricks\n  }\n  return 0 - 1\n}\nfunc main() {\n  print(tricks(Dog(legs: 4, tricks: 3)))\n  print(tricks(Cat(legs: 4, lives: 9)))\n  let a: Animal = Dog(legs: 4, tricks: 5)\n  print((a as? Dog)?.tricks ?? 0)\n  print((a as? Cat)?.lives ?? 0)\n}",
    );
    assert_eq!(run(&source), "3\n-1\n5\n0\n");
}

#[test]
fn as_exclamation_returns_the_instance_or_traps() {
    let ok = pets(
        "func main() {\n  let a: Animal = Dog(legs: 4, tricks: 7)\n  let d = a as! Dog\n  print(d.tricks)\n}",
    );
    assert_eq!(run(&ok), "7\n");
    let bad = pets(
        "func main() {\n  let a: Animal = Cat(legs: 4, lives: 9)\n  let d = a as! Dog\n  print(d.tricks)\n}",
    );
    run_expecting_a_crash(&bad);
}

#[test]
fn a_cast_to_the_class_of_a_subclass_instance_accepts_deeper_instances() {
    let source = pets(
        "func main() {\n  let p: Animal = Puppy(legs: 4, tricks: 1, age: 2)\n  let d = p as! Dog\n  print(d.tricks)\n  let u = p as! Puppy\n  print(u.age)\n}",
    );
    assert_eq!(run(&source), "1\n2\n");
}

#[test]
fn a_cast_up_to_a_superclass_always_succeeds() {
    let source = pets(
        "func main() {\n  let d = Dog(legs: 4, tricks: 7)\n  print((d as? Animal)!.legs)\n  print(d is Animal)\n}",
    );
    assert_eq!(run(&source), "4\ntrue\n");
}

#[test]
fn a_cast_looks_through_an_optional_source() {
    let source = pets(
        "func main() {\n  let a: Animal? = Dog(legs: 4, tricks: 7)\n  let b: Animal? = Cat(legs: 4, lives: 9)\n  let n: Animal? = nil\n  print(a is Dog)\n  print(b is Dog)\n  print(n is Dog)\n  print((a as? Dog)!.tricks)\n  print((b as? Dog) == nil)\n  print((n as? Dog) == nil)\n}",
    );
    assert_eq!(run(&source), "true\nfalse\nfalse\n7\ntrue\ntrue\n");
}

#[test]
fn a_cast_result_keeps_the_instance_alive() {
    let source = "class Base {\n  var id: Int\n  deinit { print(0 - self.id) }\n}\nclass Derived: Base {\n  var n: Int\n}\nfunc main() {\n  var a: Base? = Derived(id: 1, n: 2)\n  let d = a as? Derived\n  a = nil\n  print(10)\n  print(d!.n)\n}";
    assert_eq!(run(source), "10\n2\n-1\n");
}

#[test]
fn a_failed_cast_creates_nothing_to_release() {
    let source = "class Base {\n  var id: Int\n  deinit { print(0 - self.id) }\n}\nclass A: Base {\n  var n: Int\n}\nclass B: Base {\n  var m: Int\n}\nfunc main() {\n  let x: Base = A(id: 1, n: 2)\n  let y = x as? B\n  print(y == nil)\n}";
    assert_eq!(run(source), "true\n-1\n");
}

#[test]
fn is_works_as_a_condition_and_dispatch_still_follows_the_instance() {
    let source = "class Shape {\n  func area() -> Int { return 1 }\n}\nclass Square: Shape {\n  override func area() -> Int { return 4 }\n}\nfunc main() {\n  let s: Shape = Square()\n  if s is Square {\n    print(s.area())\n  }\n  print((s as! Square).area())\n}";
    assert_eq!(run(source), "4\n4\n");
}

#[test]
fn a_cast_between_unrelated_classes_is_rejected() {
    let source = "class A { var x: Int }\nclass B { var y: Int }\nfunc main() {\n  let a = A(x: 1)\n  print(a is B)\n}";
    assert!(build_error(source).contains("unrelated"));
}

#[test]
fn a_cast_needs_a_class_on_both_sides() {
    assert!(build_error("func main() {\n  let n = 1\n  print(n is Int)\n}").contains("class"));
    let target = "class A { var x: Int }\nfunc main() {\n  let a = A(x: 1)\n  print(a is Int)\n}";
    assert!(build_error(target).contains("class"));
}

#[test]
fn two_optionals_are_equal_when_both_are_nil_or_both_hold_equal_values() {
    let source = "func main() {\n  let a: Int? = 5\n  let b: Int? = 5\n  let c: Int? = 6\n  let n: Int? = nil\n  let m: Int? = nil\n  print(a == b)\n  print(a == c)\n  print(a == n)\n  print(n == a)\n  print(n == m)\n  print(a != b)\n  print(a != c)\n  print(a != n)\n  print(n != m)\n}";
    assert_eq!(
        run(source),
        "true\nfalse\nfalse\nfalse\ntrue\nfalse\ntrue\ntrue\nfalse\n"
    );
}

#[test]
fn an_optional_may_be_compared_with_a_plain_value_on_either_side() {
    let source = "func main() {\n  let a: Int? = 5\n  let n: Int? = nil\n  print(a == 5)\n  print(5 == a)\n  print(a != 5)\n  print(a == 6)\n  print(n == 5)\n  print(5 != n)\n  let s: String? = \"x\"\n  print(s == \"x\")\n  print(s == \"y\")\n}";
    assert_eq!(
        run(source),
        "true\ntrue\nfalse\nfalse\nfalse\ntrue\ntrue\nfalse\n"
    );
}

#[test]
fn optionals_of_strings_booleans_enums_and_structs_can_be_compared() {
    let source = "enum Color { case red, green }\nstruct P {\n  var x: Int\n  var tag: String\n}\nfunc main() {\n  let s1: String? = \"a\" + \"b\"\n  let s2: String? = \"ab\"\n  let b1: Bool? = true\n  let c1: Color? = .red\n  let c2: Color? = .green\n  let p1: P? = P(x: 1, tag: \"t\")\n  let p2: P? = P(x: 1, tag: \"t\")\n  let p3: P? = P(x: 2, tag: \"t\")\n  print(s1 == s2)\n  print(b1 == true)\n  print(c1 == c2)\n  print(c1 == .red)\n  print(p1 == p2)\n  print(p1 == p3)\n  print(p1 == nil)\n}";
    assert_eq!(run(source), "true\ntrue\nfalse\ntrue\ntrue\nfalse\nfalse\n");
}

#[test]
fn a_nested_optional_is_compared_level_by_level() {
    let source = "func main() {\n  let a: Int?? = 5\n  let b: Int?? = 5\n  let c: Int?? = .some(nil)\n  let d: Int?? = nil\n  print(a == b)\n  print(a == c)\n  print(c == d)\n  print(c == c)\n}";
    assert_eq!(run(source), "true\nfalse\nfalse\ntrue\n");
}

#[test]
fn each_operand_of_an_optional_comparison_is_evaluated_once_from_left_to_right() {
    let source = "func make(_ n: Int, _ v: Int?) -> Int? {\n  print(n)\n  return v\n}\nfunc main() {\n  print(make(1, 3) == make(2, 3))\n  print(make(3, nil) != make(4, 4))\n}";
    assert_eq!(run(source), "1\n2\ntrue\n3\n4\ntrue\n");
}

#[test]
fn comparing_optional_strings_in_a_loop_does_not_leak() {
    let source = "func main() {\n  var hits = 0\n  var i = 0\n  while i < 20000 {\n    let a: String? = \"k\" + String(i)\n    let b: String? = \"k\" + String(i)\n    if a == b { hits += 1 }\n    i += 1\n  }\n  print(hits)\n}";
    assert_eq!(run(source), "20000\n");
}

#[test]
fn an_optional_satisfies_equatable_when_its_wrapped_type_does() {
    let source = "func same<T: Equatable>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc maybe<T: Equatable>(_ a: T?, _ b: T?) -> Bool { return a == b }\nfunc main() {\n  let a: Int? = 1\n  let n: Int? = nil\n  print(same(a, a))\n  print(same(a, n))\n  print(same(n, n))\n  print(maybe(a, 1))\n  print(maybe(\"s\", \"s\"))\n  print(maybe(n, n))\n  print(maybe(1, 2))\n}";
    assert_eq!(run(source), "true\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\n");
}

#[test]
fn a_struct_with_an_optional_member_can_be_compared() {
    let source = "struct P: Equatable {\n  var x: Int?\n  var s: String?\n}\nfunc main() {\n  let a = P(x: 1, s: nil)\n  let b = P(x: 1, s: nil)\n  let c = P(x: nil, s: \"s\")\n  let d = P(x: nil, s: \"s\")\n  print(a == b)\n  print(a == c)\n  print(c == d)\n  print(c != d)\n}";
    assert_eq!(run(source), "true\nfalse\ntrue\nfalse\n");
}

#[test]
fn optionals_of_unequatable_types_cannot_be_compared() {
    let class = "class C { var x: Int }\nfunc main() {\n  let a: C? = C(x: 1)\n  print(a == a)\n}";
    assert!(build_error(class).contains("equality is not supported"));
    let mismatch = "func main() {\n  let a: Int? = 1\n  let s: String? = \"s\"\n  print(a == s)\n}";
    assert!(build_error(mismatch).contains("expected"));
    let unconstrained = "func f<T>(_ a: T?, _ b: T?) -> Bool { return a == b }\nfunc main() { }";
    assert!(!build_error(unconstrained).is_empty());
}

#[test]
fn a_force_unwrapped_variable_can_be_assigned_and_updated() {
    assert_eq!(
        main_printing("var x: Int? = 0\nx! = 2\nprint(x!)\nx! += 1\nprint(x!)"),
        "2\n3\n"
    );
}

#[test]
fn assigning_through_a_force_unwrap_of_nil_traps() {
    run_expecting_a_crash("func main() {\n  var x: Int? = nil\n  x! = 2\n}");
}

#[test]
fn an_implicitly_unwrapped_type_is_an_optional() {
    assert_eq!(
        main_printing("var x: Int! = 4\nprint(x!)\nx = nil\nprint(x == nil)"),
        "4\ntrue\n"
    );
}

#[test]
fn a_question_mark_before_an_assignment_operator_updates_a_value_that_is_there() {
    assert_eq!(
        main_printing(
            "func four() -> Int { print(\"four\"); return 4 }\nvar y: Int? = 1\ny? += four()\nprint(y!)\nvar n: Int? = nil\nn? += four()\nprint(n == nil)"
        ),
        "four\n5\ntrue\n"
    );
}

#[test]
fn an_element_of_a_force_unwrapped_array_can_be_assigned() {
    assert_eq!(
        main_printing(
            "var o: [Int]? = [1, 2]\no![0] = 4\no![1] += 5\nprint(o!)\nvar d = [\"k\": [1, 2]]\nd[\"k\"]![1] = 9\nprint(d[\"k\"]!)"
        ),
        "[4, 7]\n[1, 9]\n"
    );
}

#[test]
fn a_collection_method_can_change_a_force_unwrapped_value() {
    assert_eq!(
        main_printing(
            "var o: [Int]? = [1]\no!.append(2)\nprint(o!)\nvar d = [\"k\": [1]]\nd[\"k\"]!.append(8)\nprint(d)\nlet e: [String: Int] = [:]\nvar t: [String: Int]? = e\nt![\"a\"] = 1\nprint(t!)"
        ),
        "[1, 2]\n[\"k\": [1, 8]]\n[\"a\": 1]\n"
    );
}

#[test]
fn a_member_of_a_force_unwrapped_struct_can_be_assigned() {
    assert_eq!(
        run(
            "struct S { var x: Int\n  var list: [Int] }\nvar s: S? = S(x: 1, list: [])\ns!.x = 3\ns!.x += 1\ns!.list.append(7)\nprint(s!.x)\nprint(s!.list)"
        ),
        "4\n[7]\n"
    );
}

#[test]
fn changing_through_a_force_unwrap_of_nil_traps() {
    run_expecting_a_crash("func main() {\n  var o: [Int]? = nil\n  o!.append(1)\n}");
    run_expecting_a_crash("func main() {\n  var o: [Int]? = nil\n  o![0] = 1\n}");
}

#[test]
fn an_optional_local_var_without_a_value_starts_as_nil() {
    let source = "func main() {\n  var x: Int?\n  print(x == nil)\n  x = 4\n  print(x!)\n}";
    assert_eq!(run(source), "true\n4\n");
}

#[test]
fn an_implicitly_unwrapped_local_var_without_a_value_starts_as_nil() {
    let source = "func main() {\n  var x: Int!\n  print(x == nil)\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn an_optional_local_let_without_a_value_is_rejected() {
    assert!(
        build_error("func main() {\n  let x: Int?\n  print(x == nil)\n}").contains("initialized")
    );
}

#[test]
fn a_cast_to_an_optional_type_peels_the_layers_the_target_lacks() {
    let source = "class A {}\nclass B: A {}\nfunc rank(_ r: B??) -> Int {\n  if r == nil { return 0 }\n  if r! == nil { return 1 }\n  return 2\n}\nfunc rank3(_ r: B???) -> Int {\n  if r == nil { return 0 }\n  if r! == nil { return 1 }\n  if r!! == nil { return 2 }\n  return 3\n}\nfunc main() {\n  let full: A???? = .some(.some(.some(.some(B()))))\n  let plain: A???? = .some(.some(.some(.some(A()))))\n  let n3: A???? = .some(.some(.some(.none)))\n  let n2: A???? = .some(.some(.none))\n  let n1: A???? = .some(.none)\n  let n0: A???? = .none\n  print(rank(full as? B?))\n  print(rank(plain as? B?))\n  print(rank(n3 as? B?))\n  print(rank(n2 as? B?))\n  print(rank(n1 as? B?))\n  print(rank(n0 as? B?))\n  print(rank3(full as? B??))\n  print(rank3(n3 as? B??))\n  print(rank3(n2 as? B??))\n  print(rank3(n1 as? B??))\n}";
    assert_eq!(run(source), "2\n0\n1\n0\n0\n0\n3\n2\n1\n0\n");
}

#[test]
fn a_switch_over_nested_optionals_matches_nil_and_nested_cases() {
    let source = "func show(_ y: Int??) {\n  switch y {\n  case nil: print(\"nil\")\n  case .some(nil): print(\"some nil\")\n  case .some(.some(let v)) where v > 5: print(\"big \\(v)\")\n  case .some(let v): print(\"some \\(v!)\")\n  }\n}\nfunc main() {\n  let a: Int?? = nil\n  let b: Int?? = .some(nil)\n  let c: Int?? = 3\n  let d: Int?? = 9\n  show(a)\n  show(b)\n  show(c)\n  show(d)\n}";
    assert_eq!(run(source), "nil\nsome nil\nsome 3\nbig 9\n");
}

#[test]
fn a_class_conforms_to_equatable_through_its_equality_operator() {
    let source = "class Foo: Equatable {\n  var id: Int\n}\nfunc ==(a: Foo, b: Foo) -> Bool { return a.id == b.id }\nclass Plain {}\nfunc main() {\n  let x: Foo? = Foo(id: 1)\n  let y: Foo? = Foo(id: 1)\n  let z: Foo? = Foo(id: 2)\n  let n: Foo? = nil\n  print(x == y)\n  print(x == z)\n  print(x == n)\n  print(n == nil)\n  let p: Plain? = Plain()\n  print(p == nil)\n  print(nil != p)\n}";
    assert_eq!(run(source), "true\nfalse\nfalse\ntrue\nfalse\ntrue\n");
}

#[test]
fn an_optional_of_a_subclass_converts_to_an_optional_of_its_superclass() {
    let source = "class A {\n  var id: Int\n}\nclass B: A {}\nfunc show(_ x: A?) {\n  if let a = x { print(a.id) } else { print(0 - 1) }\n}\nfunc main() {\n  let b: B? = B(id: 4)\n  let n: B? = nil\n  show(b)\n  show(n)\n}";
    assert_eq!(run(source), "4\n-1\n");
}

#[test]
fn a_cast_to_a_class_looks_through_every_optional_layer_of_its_source() {
    let source = "class A {}\nclass B: A {}\nfunc main() {\n  let deep: A??? = .some(.some(.some(B())))\n  let gone: A??? = .some(.none)\n  print(deep as? B == nil)\n  print(gone as? B == nil)\n  print(deep is B)\n  print(gone is B)\n}";
    assert_eq!(run(source), "false\ntrue\ntrue\nfalse\n");
}

#[test]
fn a_closure_without_parameters_takes_the_parameter_types_that_every_overload_agrees_on() {
    let source = "func pick(_ v: Int, _ f: (Int) -> Int) { print(f(v)) }\nfunc pick(_ v: Int, _ f: (Int) -> String) { print(f(v)) }\nfunc main() {\n  pick(2, { $0 + 1 })\n  pick(2, { String($0) + \"!\" })\n}";
    assert_eq!(run(source), "3\n2!\n");
}
