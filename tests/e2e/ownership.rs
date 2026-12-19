use super::*;

#[test]
fn an_instance_is_deinitialized_when_its_last_variable_goes_out_of_scope() {
    let source = tracked("func main() {\n  let a = Tracked(id: 1)\n  print(10)\n}");
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn variables_are_released_in_reverse_order_of_declaration() {
    let source = tracked(
        "func main() {\n  let a = Tracked(id: 1)\n  let b = Tracked(id: 2)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-2\n-1\n");
}

#[test]
fn a_copied_reference_keeps_the_instance_alive_until_the_last_copy_goes() {
    let source = tracked(
        "func main() {\n  let a = Tracked(id: 1)\n  if true {\n    let b = a\n    print(10)\n  }\n  print(20)\n}",
    );
    assert_eq!(run(&source), "10\n20\n-1\n");
}

#[test]
fn assigning_a_variable_releases_the_instance_it_held() {
    let source = tracked(
        "func main() {\n  var a = Tracked(id: 1)\n  print(10)\n  a = Tracked(id: 2)\n  print(20)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n20\n-2\n");
}

#[test]
fn a_block_releases_its_variables_on_every_iteration() {
    let source = tracked(
        "func main() {\n  var i = 0\n  while i < 3 {\n    let t = Tracked(id: i + 1)\n    print(i)\n    i += 1\n  }\n}",
    );
    assert_eq!(run(&source), "0\n-1\n1\n-2\n2\n-3\n");
}

#[test]
fn a_parameter_does_not_own_its_argument() {
    let source = tracked(
        "func show(_ t: Tracked) { print(t.id) }\nfunc main() {\n  let a = Tracked(id: 1)\n  show(a)\n  show(a)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n1\n10\n-1\n");
}

#[test]
fn a_function_result_transfers_ownership_to_the_caller() {
    let source = tracked(
        "func make(_ id: Int) -> Tracked { return Tracked(id: id) }\nfunc main() {\n  let a = make(1)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn a_returned_local_survives_the_end_of_its_function() {
    let source = tracked(
        "func make() -> Tracked {\n  let t = Tracked(id: 1)\n  print(5)\n  return t\n}\nfunc main() {\n  let a = make()\n  print(10)\n}",
    );
    assert_eq!(run(&source), "5\n10\n-1\n");
}

#[test]
fn a_temporary_is_released_at_the_end_of_its_statement() {
    let source = tracked(
        "func make() -> Tracked { return Tracked(id: 1) }\nfunc main() {\n  print(make().id)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n");
}

#[test]
fn a_discarded_result_is_released_immediately() {
    let source = tracked(
        "func make() -> Tracked { return Tracked(id: 1) }\nfunc main() {\n  make()\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n");
}

#[test]
fn an_early_return_releases_the_variables_declared_so_far() {
    let source = tracked(
        "func f(_ early: Bool) -> Int {\n  let a = Tracked(id: 1)\n  if early { return 5 }\n  let b = Tracked(id: 2)\n  return 6\n}\nfunc main() {\n  print(f(true))\n  print(f(false))\n}",
    );
    assert_eq!(run(&source), "-1\n5\n-2\n-1\n6\n");
}

#[test]
fn an_instance_releases_the_instances_its_members_refer_to() {
    let source = tracked(
        "class Holder {\n  var item: Tracked\n  deinit { print(100) }\n}\nfunc main() {\n  let h = Holder(item: Tracked(id: 1))\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n100\n-1\n");
}

#[test]
fn assigning_a_member_releases_the_instance_it_held() {
    let source = tracked(
        "class Holder {\n  var item: Tracked\n}\nfunc main() {\n  let h = Holder(item: Tracked(id: 1))\n  h.item = Tracked(id: 2)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn a_subclass_runs_its_deinitializer_before_its_superclass() {
    let source = "class A {\n  var x: Int\n  deinit { print(1) }\n}\nclass B: A {\n  deinit { print(2) }\n}\n\
         func main() {\n  let a: A = B(x: 0)\n  print(10)\n}";
    assert_eq!(run(source), "10\n2\n1\n");
}

#[test]
fn a_subclass_initializer_does_not_deinitialize_a_phantom_superclass_instance() {
    let source = "class A {\n  var x: Int\n  init(x: Int) { self.x = x }\n  deinit { print(1) }\n}\nclass B: A {\n  var y: Int\n  init(y: Int) {\n    self.y = y\n    super.init(x: 5)\n  }\n  deinit { print(2) }\n}\n\
         func main() {\n  let b = B(y: 1)\n  print(10)\n}";
    assert_eq!(run(source), "10\n2\n1\n");
}

#[test]
fn a_struct_that_holds_an_instance_retains_it_when_copied() {
    let source = tracked(
        "struct Pair {\n  var first: Tracked\n  var n: Int\n}\nfunc main() {\n  let p = Pair(first: Tracked(id: 1), n: 0)\n  if true {\n    let q = p\n    print(10)\n  }\n  print(20)\n}",
    );
    assert_eq!(run(&source), "10\n20\n-1\n");
}

#[test]
fn a_struct_returned_from_a_function_keeps_its_instance_alive() {
    let source = tracked(
        "struct Pair {\n  var first: Tracked\n  var n: Int\n}\nfunc make() -> Pair { return Pair(first: Tracked(id: 1), n: 0) }\nfunc main() {\n  let p = make()\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn a_mutating_method_releases_the_member_it_replaces() {
    let source = tracked(
        "struct Slot {\n  var item: Tracked\n  mutating func put(_ t: Tracked) { self.item = t }\n}\nfunc main() {\n  var s = Slot(item: Tracked(id: 1))\n  s.put(Tracked(id: 2))\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn a_generic_container_holds_an_instance_until_it_is_released() {
    let source = tracked(
        "class Box<T> {\n  var value: T\n}\nfunc main() {\n  let b = Box(value: Tracked(id: 1))\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn a_method_called_on_a_temporary_instance_keeps_it_alive_for_the_call() {
    let source = tracked(
        "class Counter {\n  var n: Int\n  func read() -> Int { return self.n }\n  deinit { print(99) }\n}\nfunc main() {\n  print(Counter(n: 4).read())\n  print(10)\n}",
    );
    assert_eq!(run(&source), "4\n99\n10\n");
}

#[test]
fn a_condition_that_creates_an_instance_releases_it_before_the_branch() {
    let source = tracked(
        "func make() -> Tracked { return Tracked(id: 1) }\nfunc main() {\n  if make().id == 1 {\n    print(10)\n  }\n}",
    );
    assert_eq!(run(&source), "-1\n10\n");
}

#[test]
fn a_loop_condition_releases_its_temporaries_on_every_test() {
    let source = tracked(
        "func make(_ n: Int) -> Tracked { return Tracked(id: n) }\nfunc main() {\n  var i = 1\n  while make(i).id < 3 {\n    i += 1\n  }\n}",
    );
    assert_eq!(run(&source), "-1\n-2\n-3\n");
}

#[test]
fn many_instances_can_be_created_and_released() {
    let source = "class Node {\n  var v: Int\n}\nfunc main() {\n  var i = 0\n  var total = 0\n  while i < 1000000 {\n    let n = Node(v: i)\n    total += n.v - i + 1\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "1000000\n");
}

#[test]
fn assigning_a_variable_to_itself_keeps_its_instance() {
    let source = tracked("func main() {\n  var a = Tracked(id: 1)\n  a = a\n  print(a.id)\n}");
    assert_eq!(run(&source), "1\n-1\n");
}

#[test]
fn a_method_can_return_the_instance_held_by_a_member() {
    let source = tracked(
        "class Holder {\n  var item: Tracked\n  func get() -> Tracked { return self.item }\n}\nfunc main() {\n  let h = Holder(item: Tracked(id: 1))\n  let t = h.get()\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn a_member_can_be_assigned_from_another_member() {
    let source = tracked(
        "class Pair {\n  var a: Tracked\n  var b: Tracked\n}\nfunc main() {\n  let p = Pair(a: Tracked(id: 1), b: Tracked(id: 2))\n  p.a = p.b\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn a_recursive_function_passes_instances_through_its_frames() {
    let source = tracked(
        "func build(_ n: Int) -> Tracked {\n  if n == 0 { return Tracked(id: 100) }\n  let inner = build(n - 1)\n  return inner\n}\nfunc main() {\n  let t = build(3)\n  print(t.id)\n}",
    );
    assert_eq!(run(&source), "100\n-100\n");
}

#[test]
fn an_instance_passed_to_an_initializer_is_owned_by_the_new_instance() {
    let source = tracked(
        "class Holder {\n  var item: Tracked\n  init(item: Tracked) { self.item = item }\n}\nfunc main() {\n  let t = Tracked(id: 1)\n  let h = Holder(item: t)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "10\n-1\n");
}

#[test]
fn a_virtual_call_keeps_a_temporary_argument_alive() {
    let source = tracked(
        "class Base {\n  func use(_ t: Tracked) -> Int { return t.id }\n}\nclass Derived: Base {\n  override func use(_ t: Tracked) -> Int { return t.id + 1 }\n}\nfunc main() {\n  let b: Base = Derived()\n  print(b.use(Tracked(id: 5)))\n  print(10)\n}",
    );
    assert_eq!(run(&source), "6\n-5\n10\n");
}

#[test]
fn an_instance_created_in_a_for_loop_is_released_on_every_iteration() {
    let source = tracked(
        "func main() {\n  for i in 1...3 {\n    let t = Tracked(id: i)\n    print(i * 10)\n  }\n}",
    );
    assert_eq!(run(&source), "10\n-1\n20\n-2\n30\n-3\n");
}

#[test]
fn a_for_loop_bound_that_creates_an_instance_releases_it() {
    let source = tracked(
        "func make() -> Tracked { return Tracked(id: 3) }\nfunc main() {\n  for i in 1...make().id {\n    print(i)\n  }\n}",
    );
    assert_eq!(run(&source), "-3\n1\n2\n3\n");
}

#[test]
fn a_printed_expression_that_creates_an_instance_releases_it() {
    let source = tracked("func main() {\n  print(Tracked(id: 7).id)\n}");
    assert_eq!(run(&source), "7\n-7\n");
}

#[test]
fn a_short_circuit_that_skips_a_temporary_releases_nothing_twice() {
    let source = tracked(
        "func make() -> Tracked { return Tracked(id: 1) }\nfunc main() {\n  var i = 0\n  while i < 3 {\n    if i == 0 && make().id == 1 { print(10) }\n    if i == 5 && make().id == 1 { print(20) }\n    i += 1\n  }\n}",
    );
    assert_eq!(run(&source), "-1\n10\n");
}

#[test]
fn a_temporary_struct_holding_an_instance_is_released_after_the_call() {
    let source = tracked(
        "struct Pair {\n  var first: Tracked\n  var n: Int\n}\nfunc make() -> Pair { return Pair(first: Tracked(id: 1), n: 5) }\nfunc size(_ p: Pair) -> Int { return p.n }\nfunc main() {\n  print(size(make()))\n  print(10)\n}",
    );
    assert_eq!(run(&source), "5\n-1\n10\n");
}

#[test]
fn assigning_a_struct_variable_releases_the_instance_it_held() {
    let source = tracked(
        "struct Pair {\n  var first: Tracked\n  var n: Int\n}\nfunc main() {\n  var p = Pair(first: Tracked(id: 1), n: 0)\n  p = Pair(first: Tracked(id: 2), n: 0)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

pub(super) const FAMILY: &str = "class Parent {\n  var id: Int\n  deinit { print(0 - self.id) }\n}\nclass Child {\n  unowned var parent: Parent\n  var id: Int\n  deinit { print(0 - self.id) }\n}\n";

pub(super) fn family(body: &str) -> String {
    format!("{FAMILY}{body}")
}

#[test]
fn an_unowned_member_reads_the_instance_it_refers_to() {
    let source = family(
        "func main() {\n  let p = Parent(id: 1)\n  let c = Child(parent: p, id: 2)\n  print(c.parent.id)\n}",
    );
    assert_eq!(run(&source), "1\n-2\n-1\n");
}

#[test]
fn an_unowned_member_does_not_keep_its_instance_alive() {
    let source =
        family("func main() {\n  let c = Child(parent: Parent(id: 1), id: 2)\n  print(10)\n}");
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn reading_an_unowned_member_after_its_instance_died_traps() {
    let source = family(
        "func make() -> Child {\n  let p = Parent(id: 1)\n  return Child(parent: p, id: 2)\n}\nfunc main() {\n  let c = make()\n  print(c.parent.id)\n}",
    );
    run_expecting_a_crash(&source);
}

#[test]
fn an_unowned_reference_to_a_dead_instance_can_be_released_without_reading_it() {
    let source = family(
        "func make() -> Child {\n  let p = Parent(id: 1)\n  return Child(parent: p, id: 2)\n}\nfunc main() {\n  let c = make()\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn assigning_an_unowned_member_switches_the_instance_it_refers_to() {
    let source = family(
        "func main() {\n  let a = Parent(id: 1)\n  let b = Parent(id: 3)\n  let c = Child(parent: a, id: 2)\n  c.parent = b\n  print(c.parent.id)\n}",
    );
    assert_eq!(run(&source), "3\n-2\n-3\n-1\n");
}

#[test]
fn a_variable_initialized_from_an_unowned_member_keeps_the_instance_alive() {
    let source = family(
        "func make() -> Child {\n  let p = Parent(id: 1)\n  return Child(parent: p, id: 2)\n}\nfunc main() {\n  let p = Parent(id: 5)\n  let c = Child(parent: p, id: 6)\n  let q = c.parent\n  print(q.id)\n}",
    );
    assert_eq!(run(&source), "5\n-6\n-5\n");
}

#[test]
fn an_unowned_member_can_be_passed_to_a_function() {
    let source = family(
        "func read(_ p: Parent) -> Int { return p.id }\nfunc main() {\n  let p = Parent(id: 4)\n  let c = Child(parent: p, id: 6)\n  print(read(c.parent))\n}",
    );
    assert_eq!(run(&source), "4\n-6\n-4\n");
}

#[test]
fn an_unowned_member_is_inherited_by_subclasses() {
    let source = "class Parent {\n  var id: Int\n}\nclass Child {\n  unowned let parent: Parent\n}\nclass Grandchild: Child {\n  var n: Int\n}\n\
         func main() {\n  let p = Parent(id: 7)\n  let g = Grandchild(parent: p, n: 1)\n  print(g.parent.id)\n}";
    assert_eq!(run(source), "7\n");
}

#[test]
fn an_unowned_member_is_released_by_an_initializer_that_sets_it() {
    let source = "class Parent {\n  var id: Int\n}\nclass Child {\n  unowned var parent: Parent\n  init(of p: Parent) { self.parent = p }\n}\n\
         func main() {\n  let p = Parent(id: 8)\n  let c = Child(of: p)\n  print(c.parent.id)\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn unowned_is_rejected_on_a_member_that_is_not_a_class() {
    let source = "class C {\n  unowned var n: Int\n}\nfunc main() { }";
    assert!(build_error(source).contains("unowned"));
}

pub(super) const REGION: &str = "struct Point {\n  var x: Int\n  var y: Int\n}\nstruct Region {\n  var origin: Point\n  var size: Int\n  var visible: Bool\n}\n";

#[test]
fn a_struct_can_hold_another_struct() {
    let source = format!(
        "{REGION}func main() {{\n  let r = Region(origin: Point(x: 1, y: 2), size: 3, visible: true)\n  print(r.origin.x)\n  print(r.origin.y)\n  print(r.size)\n  print(r.visible)\n}}"
    );
    assert_eq!(run(&source), "1\n2\n3\ntrue\n");
}

#[test]
fn a_nested_struct_is_copied_by_value() {
    let source = format!(
        "{REGION}func main() {{\n  var r = Region(origin: Point(x: 1, y: 2), size: 3, visible: true)\n  let copy = r\n  r.origin = Point(x: 9, y: 8)\n  print(copy.origin.x)\n  print(r.origin.x)\n  let p = r.origin\n  r.origin = Point(x: 0, y: 0)\n  print(p.y)\n}}"
    );
    assert_eq!(run(&source), "1\n9\n8\n");
}

#[test]
fn a_struct_holding_a_struct_can_be_passed_and_returned() {
    let source = format!(
        "{REGION}func grow(_ r: Region) -> Region {{\n  return Region(origin: r.origin, size: r.size + 1, visible: r.visible)\n}}\n\
         func main() {{\n  let r = grow(Region(origin: Point(x: 4, y: 5), size: 1, visible: false))\n  print(r.origin.y)\n  print(r.size)\n  print(r.visible)\n}}"
    );
    assert_eq!(run(&source), "5\n2\nfalse\n");
}

#[test]
fn a_member_of_a_nested_struct_stays_in_place_when_a_neighbour_is_assigned() {
    let source = format!(
        "{REGION}func main() {{\n  var r = Region(origin: Point(x: 1, y: 2), size: 3, visible: true)\n  r.size = 7\n  r.visible = false\n  print(r.origin.x)\n  print(r.origin.y)\n  print(r.size)\n  print(r.visible)\n}}"
    );
    assert_eq!(run(&source), "1\n2\n7\nfalse\n");
}

#[test]
fn a_mutating_method_can_replace_a_nested_struct() {
    let source = "struct Point {\n  var x: Int\n}\nstruct Box {\n  var corner: Point\n  var n: Int\n  mutating func move(to p: Point) { self.corner = p }\n  func cornerX() -> Int { return corner.x }\n}\n\
         func main() {\n  var b = Box(corner: Point(x: 1), n: 0)\n  b.move(to: Point(x: 6))\n  print(b.cornerX())\n}";
    assert_eq!(run(source), "6\n");
}

#[test]
fn a_class_can_hold_a_struct_member() {
    let source = "struct Point {\n  var x: Int\n  var y: Int\n}\nclass Sprite {\n  var at: Point\n  var id: Int\n  func shift() { self.at = Point(x: self.at.x + 1, y: self.at.y) }\n}\n\
         func main() {\n  let s = Sprite(at: Point(x: 1, y: 2), id: 5)\n  s.shift()\n  print(s.at.x)\n  print(s.at.y)\n  print(s.id)\n}";
    assert_eq!(run(source), "2\n2\n5\n");
}

#[test]
fn an_initializer_can_set_a_struct_member() {
    let source = "struct Point {\n  var x: Int\n}\nstruct Wrap {\n  var p: Point\n  var n: Int\n  init(x: Int) {\n    self.p = Point(x: x)\n    self.n = x + 1\n  }\n}\n\
         func main() {\n  let w = Wrap(x: 4)\n  print(w.p.x)\n  print(w.n)\n}";
    assert_eq!(run(source), "4\n5\n");
}

#[test]
fn an_enum_with_payloads_can_be_a_struct_member() {
    let source = "enum Shape {\n  case empty\n  case circle(Int)\n}\nstruct Slot {\n  var shape: Shape\n  var n: Int\n}\n\
         func main() {\n  let s = Slot(shape: Shape.circle(7), n: 2)\n  switch s.shape {\n  case .empty: print(0)\n  case .circle(let r): print(r)\n  }\n  print(s.n)\n}";
    assert_eq!(run(source), "7\n2\n");
}

#[test]
fn a_struct_cannot_contain_itself() {
    let source = "struct Loop {\n  var inner: Loop\n}\nfunc main() { }";
    assert!(build_error(source).contains("contain itself"));
}

#[test]
fn a_struct_nested_two_levels_deep_keeps_every_member() {
    let source = "struct A { var a: Int }\nstruct B { var x: Int\n var a: A }\nstruct C { var y: Int\n var b: B\n var z: Int }\n\
         func main() {\n  let c = C(y: 1, b: B(x: 2, a: A(a: 3)), z: 4)\n  let d = c\n  print(d.y)\n  print(d.b.x)\n  print(d.b.a.a)\n  print(d.z)\n}";
    assert_eq!(run(source), "1\n2\n3\n4\n");
}

#[test]
fn a_nested_struct_that_holds_an_instance_retains_it_on_copy() {
    let source = tracked(
        "struct Inner {\n  var item: Tracked\n}\nstruct Outer {\n  var inner: Inner\n  var n: Int\n}\nfunc main() {\n  let o = Outer(inner: Inner(item: Tracked(id: 1)), n: 0)\n  if true {\n    let q = o\n    print(10)\n  }\n  print(20)\n}",
    );
    assert_eq!(run(&source), "10\n20\n-1\n");
}

#[test]
fn replacing_a_nested_struct_releases_the_instance_it_held() {
    let source = tracked(
        "struct Inner {\n  var item: Tracked\n}\nclass Holder {\n  var inner: Inner\n}\nfunc main() {\n  let h = Holder(inner: Inner(item: Tracked(id: 1)))\n  h.inner = Inner(item: Tracked(id: 2))\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn an_unowned_local_reads_the_instance_it_refers_to() {
    let source =
        tracked("func main() {\n  let a = Tracked(id: 1)\n  unowned let b = a\n  print(b.id)\n}");
    assert_eq!(run(&source), "1\n-1\n");
}

#[test]
fn an_unowned_local_does_not_keep_the_instance_alive() {
    let source = tracked(
        "func main() {\n  var a = Tracked(id: 1)\n  unowned let b = a\n  a = Tracked(id: 2)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn reading_an_unowned_local_after_its_instance_is_gone_traps() {
    let source = tracked(
        "func main() {\n  var a = Tracked(id: 1)\n  unowned let b = a\n  a = Tracked(id: 2)\n  print(b.id)\n}",
    );
    run_expecting_a_crash(&source);
}

#[test]
fn an_unowned_variable_may_be_assigned_another_instance() {
    let source = tracked(
        "func main() {\n  let a = Tracked(id: 1)\n  let b = Tracked(id: 2)\n  unowned var c = a\n  print(c.id)\n  c = b\n  print(c.id)\n}",
    );
    assert_eq!(run(&source), "1\n2\n-2\n-1\n");
}

#[test]
fn an_unowned_unsafe_local_is_accepted() {
    let source = tracked(
        "func main() {\n  let a = Tracked(id: 1)\n  unowned(unsafe) let b = a\n  print(b.id)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n");
}

#[test]
fn an_unowned_optional_local_starts_as_nil_and_refers_to_an_instance_after_assignment() {
    let source = tracked(
        "func show(_ x: Tracked?) { print(x != nil) }\nfunc main() {\n  unowned var w: Tracked?\n  show(w)\n  var c = Tracked(id: 1)\n  show(w)\n  w = c\n  show(w)\n  c = Tracked(id: 2)\n}",
    );
    assert_eq!(run(&source), "false\nfalse\ntrue\n-1\n-2\n");
}

#[test]
fn an_unowned_implicitly_unwrapped_local_starts_as_nil() {
    let source = tracked(
        "func show(_ x: Tracked?) { print(x != nil) }\nfunc main() {\n  unowned var w: Tracked!\n  show(w)\n  let c = Tracked(id: 1)\n  w = c\n  show(w)\n}",
    );
    assert_eq!(run(&source), "false\ntrue\n-1\n");
}

#[test]
fn an_unowned_local_must_hold_a_class_instance() {
    assert!(build_error("func main() {\n  unowned let n = 5\n  print(n)\n}").contains("unowned"));
}

#[test]
fn an_unowned_local_needs_an_initial_value() {
    let source = tracked("func main() {\n  unowned var b: Tracked\n}");
    assert!(build_error(&source).contains("unowned"));
}

#[test]
fn a_closure_cannot_capture_an_unowned_local() {
    let source = tracked(
        "func main() {\n  let a = Tracked(id: 1)\n  unowned let b = a\n  let f = { b.id }\n  print(f())\n}",
    );
    assert!(build_error(&source).contains("unowned"));
}

const UNOWNED_HOLDER: &str = "struct Holder {\n  unowned var item: Tracked\n}\nstruct Maybe {\n  unowned var item: Tracked? = nil\n}\n";

fn with_holders(body: &str) -> String {
    format!("{TRACKED}{UNOWNED_HOLDER}{body}")
}

#[test]
fn an_unowned_member_of_a_struct_reads_the_instance_it_refers_to() {
    let source = with_holders(
        "func main() {\n  let a = Tracked(id: 1)\n  var h = Holder(item: a)\n  print(h.item.id)\n  let b = Tracked(id: 2)\n  h.item = b\n  print(h.item.id)\n}",
    );
    assert_eq!(run(&source), "1\n2\n-2\n-1\n");
}

#[test]
fn a_copy_of_a_struct_with_an_unowned_member_does_not_keep_the_instance_alive() {
    let source = with_holders(
        "func main() {\n  var a = Tracked(id: 1)\n  let h = Holder(item: a)\n  let copy = h\n  a = Tracked(id: 2)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn reading_an_unowned_member_of_a_struct_after_its_instance_is_gone_traps() {
    let source = with_holders(
        "func main() {\n  var a = Tracked(id: 1)\n  let h = Holder(item: a)\n  a = Tracked(id: 2)\n  print(h.item.id)\n}",
    );
    run_expecting_a_crash(&source);
}

#[test]
fn a_struct_with_an_unowned_member_inside_an_instance_is_released_with_it() {
    let source = with_holders(
        "class Box {\n  var h: Holder\n}\nfunc main() {\n  var a = Tracked(id: 1)\n  let box = Box(h: Holder(item: a))\n  a = Tracked(id: 2)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "-1\n10\n-2\n");
}

#[test]
fn an_array_of_structs_with_unowned_members_does_not_keep_the_instances_alive() {
    let source = with_holders(
        "func main() {\n  var a = Tracked(id: 1)\n  var list = [Holder(item: a)]\n  list.append(Holder(item: a))\n  a = Tracked(id: 2)\n  print(list.count)\n}",
    );
    assert_eq!(run(&source), "-1\n2\n-2\n");
}

#[test]
fn an_optional_unowned_member_starts_as_nil_and_holds_an_instance_weakly() {
    let source = with_holders(
        "func main() {\n  var a = Tracked(id: 1)\n  var m = Maybe()\n  print(m.item == nil)\n  m.item = a\n  print(m.item!.id)\n  a = Tracked(id: 2)\n  print(10)\n  m.item = nil\n  print(m.item == nil)\n}",
    );
    assert_eq!(run(&source), "true\n1\n-1\n10\ntrue\n-2\n");
}

#[test]
fn reading_an_optional_unowned_member_after_its_instance_is_gone_traps() {
    let source = with_holders(
        "func main() {\n  var a = Tracked(id: 1)\n  let m = Maybe(item: a)\n  a = Tracked(id: 2)\n  print(m.item == nil)\n}",
    );
    run_expecting_a_crash(&source);
}

#[test]
fn an_optional_unowned_member_may_hold_any_object() {
    let source = "struct Context {\n  unowned(unsafe) var x: AnyObject? = nil\n}\nfunc test(x: Context) -> Context? {\n  return x\n}\nfunc main() {\n  if test(x: Context()) == nil {\n    print(\"bug\")\n  } else {\n    print(\"works\")\n  }\n  var g: [Context] = [Context()]\n  print(g.endIndex)\n  let last = g.removeLast()\n  print(last.x == nil)\n}";
    assert_eq!(run(source), "works\n1\ntrue\n");
}

#[test]
fn an_optional_unowned_member_of_a_class_holds_an_instance_without_retaining_it() {
    let source = with_holders(
        "class Link {\n  unowned var item: Tracked?\n}\nfunc main() {\n  var a = Tracked(id: 1)\n  let link = Link(item: a)\n  print(link.item!.id)\n  a = Tracked(id: 2)\n  print(10)\n}",
    );
    assert_eq!(run(&source), "1\n-1\n10\n-2\n");
}

#[test]
fn an_unowned_member_must_hold_a_class_type() {
    assert!(
        build_error("struct S {\n  unowned var n: Int\n}\nfunc main() { }").contains("unowned")
    );
    assert!(
        build_error("struct S {\n  unowned var n: Int?\n}\nfunc main() { }").contains("unowned")
    );
}

#[test]
fn releasing_a_very_long_chain_of_instances_does_not_overflow_the_stack() {
    let source = "class Node {\n  var next: Node?\n}\n\
        func build() -> Node? {\n  var first: Node? = nil\n  var i = 0\n  while i < 1000000 {\n    let n = Node()\n    n.next = first\n    first = n\n    i += 1\n  }\n  return first\n}\n\
        func main() {\n  var list = build()\n  list = nil\n  print(1)\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn every_instance_of_a_very_long_chain_is_deinitialized() {
    let source = "var gone = 0\n\
        class Node {\n  var next: Node?\n  deinit { gone += 1 }\n}\n\
        func build() -> Node? {\n  var first: Node? = nil\n  var i = 0\n  while i < 1000000 {\n    let n = Node()\n    n.next = first\n    first = n\n    i += 1\n  }\n  return first\n}\n\
        var list = build()\n\
        list = nil\n\
        print(gone)";
    assert_eq!(run(source), "1000000\n");
}
