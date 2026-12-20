use super::*;

#[test]
fn an_array_literal_has_a_count_and_elements_read_by_index() {
    assert_eq!(
        main_printing("let a = [10, 20, 30]\nprint(a.count)\nprint(a[0] + a[2])\nprint(a[1])"),
        "3\n40\n20\n"
    );
}

#[test]
fn an_empty_array_takes_its_type_from_the_annotation() {
    assert_eq!(
        main_printing(
            "let e: [Int] = []\nprint(e.count)\nprint(e.isEmpty)\nlet f = [1]\nprint(f.isEmpty)"
        ),
        "0\ntrue\nfalse\n"
    );
}

#[test]
fn a_for_loop_visits_the_elements_in_order() {
    assert_eq!(
        main_printing(
            "let names = [\"ada\", \"grace\", \"alan\"]\nfor n in names {\n  print(n)\n}\nvar total = 0\nfor x in [1, 2, 3, 4] {\n  if x == 3 { continue }\n  total += x\n}\nprint(total)"
        ),
        "ada\ngrace\nalan\n7\n"
    );
}

#[test]
fn an_array_is_a_parameter_a_result_and_an_element_of_another_array() {
    assert_eq!(
        run(
            "func sum(_ xs: [Int]) -> Int {\n  var t = 0\n  for x in xs { t += x }\n  return t\n}\nfunc make() -> [Int] { return [4, 5, 6] }\nfunc main() {\n  print(sum(make()))\n  let grid = [[1, 2], [3, 4, 5]]\n  print(grid[1][2])\n  print(grid.count)\n}"
        ),
        "15\n5\n2\n"
    );
}

#[test]
fn reading_past_the_end_of_an_array_traps() {
    run_expecting_a_crash("func main() {\n  let a = [1, 2]\n  var i = 2\n  print(a[i])\n}");
    run_expecting_a_crash("func main() {\n  let a = [1, 2]\n  var i = -1\n  print(a[i])\n}");
}

#[test]
fn an_array_of_class_instances_releases_them_with_the_array() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  do_it()\n  print(0)\n}\nfunc do_it() {\n  let boxes = [Box(n: 1), Box(n: 2)]\n  let first = boxes[0]\n  print(first.n)\n}"
        ),
        "1\n1\n2\n0\n"
    );
}

#[test]
fn an_array_holds_values_of_a_generic_element_type() {
    assert_eq!(
        run(
            "func first<T>(_ xs: [T]) -> T { return xs[0] }\nfunc main() {\n  print(first([7, 8]))\n  print(first([\"x\", \"y\"]))\n}"
        ),
        "7\nx\n"
    );
}

#[test]
fn array_misuse_is_rejected_with_a_message() {
    assert!(build_error("func main() { let a = [] \n print(a.count) }").contains("empty array"));
    assert!(build_error("func main() { let a = [1, \"x\"] }").contains("expected Int"));
    assert!(build_error("func main() { let a = [1]\n print(a[true]) }").contains("expected Int"));
    assert!(
        build_error("func main() { let a = 5\n print(a[0]) }").contains("cannot be subscripted")
    );
    assert!(build_error("func main() { let a = [1]\n a.count = 2 }").contains("count"));
}

#[test]
fn arrays_built_and_dropped_in_a_loop_keep_their_contents_intact() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 200000 {\n    let a = [String(i), \"k\", String(i + 1)]\n    let b = [a, a]\n    total += b[1][2].count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "1088895\n");
}

#[test]
fn append_adds_an_element_at_the_end() {
    assert_eq!(
        main_printing(
            "var a = [1]\na.append(2)\na.append(3)\nprint(a.count)\nprint(a[0] + a[1] + a[2])\nvar e: [String] = []\ne.append(\"x\")\nprint(e[0])"
        ),
        "3\n6\nx\n"
    );
}

#[test]
fn assigning_an_element_replaces_it() {
    assert_eq!(
        main_printing(
            "var a = [1, 2, 3]\na[1] = 20\na[2] += 5\nprint(a[0])\nprint(a[1])\nprint(a[2])"
        ),
        "1\n20\n8\n"
    );
}

#[test]
fn a_copy_of_an_array_is_independent_of_the_original() {
    assert_eq!(
        main_printing(
            "var a = [1, 2]\nlet b = a\na.append(3)\na[0] = 9\nprint(a.count)\nprint(b.count)\nprint(a[0])\nprint(b[0])"
        ),
        "3\n2\n9\n1\n"
    );
}

#[test]
fn an_array_passed_to_a_function_is_not_changed_by_the_callee() {
    assert_eq!(
        run(
            "func grow(_ xs: [Int]) -> [Int] {\n  var ys = xs\n  ys.append(100)\n  return ys\n}\nfunc main() {\n  let a = [1]\n  let b = grow(a)\n  print(a.count)\n  print(b.count)\n}"
        ),
        "1\n2\n"
    );
}

#[test]
fn an_array_grows_past_its_first_capacity() {
    assert_eq!(
        main_printing(
            "var a: [Int] = []\nvar i = 0\nwhile i < 1000 {\n  a.append(i)\n  i += 1\n}\nvar total = 0\nfor x in a { total += x }\nprint(total)\nprint(a.count)"
        ),
        "499500\n1000\n"
    );
}

#[test]
fn an_array_member_of_a_struct_or_class_can_be_appended_to() {
    assert_eq!(
        run(
            "struct Bag {\n  var items: [Int]\n}\nclass Log {\n  var lines: [String]\n  init() { self.lines = [] }\n  func add(_ s: String) { lines.append(s) }\n}\nfunc main() {\n  var bag = Bag(items: [1])\n  bag.items.append(2)\n  let copy = bag\n  bag.items.append(3)\n  print(bag.items.count)\n  print(copy.items.count)\n  let log = Log()\n  log.add(\"a\")\n  log.add(\"b\")\n  print(log.lines.count)\n}"
        ),
        "3\n2\n2\n"
    );
}

#[test]
fn replacing_and_appending_class_elements_runs_deinit_when_they_are_dropped() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  var a = [Box(n: 1)]\n  a.append(Box(n: 2))\n  a[0] = Box(n: 3)\n  print(0)\n}"
        ),
        "1\n0\n3\n2\n"
    );
}

#[test]
fn a_loop_variable_copy_keeps_the_original_array_while_it_is_modified() {
    assert_eq!(
        main_printing(
            "var a = [1, 2, 3]\nvar seen = 0\nfor x in a {\n  a.append(x)\n  seen += 1\n}\nprint(seen)\nprint(a.count)"
        ),
        "3\n6\n"
    );
}

#[test]
fn appending_the_wrong_type_or_to_a_constant_is_rejected() {
    assert!(build_error("func main() { var a = [1]\n a.append(\"x\") }").contains("expected Int"));
    assert!(build_error("func main() { let a = [1]\n a.append(2) }").contains("constant"));
    assert!(build_error("func main() { var a = [1]\n a.append() }").contains("append"));
    assert!(build_error("func main() { let a = [1]\n a[0] = 2 }").contains("constant"));
    assert!(build_error("func main() { var a = [1]\n a[0] = true }").contains("expected Int"));
}

#[test]
fn a_generic_function_can_append_to_an_array_of_its_type_parameter() {
    assert_eq!(
        run(
            "func pushed<T>(_ xs: [T], _ x: T) -> [T] {\n  var ys = xs\n  ys.append(x)\n  ys[0] = x\n  return ys\n}\nfunc main() {\n  let a = pushed([1, 2], 9)\n  print(a[0])\n  print(a.count)\n  let b = pushed([\"p\"], \"q\")\n  print(b[1])\n}"
        ),
        "9\n3\nq\n"
    );
}

#[test]
fn only_a_variable_or_a_member_can_be_the_array_that_is_changed() {
    assert!(build_error("func main() { [1][0] = 2 }").contains("can be changed"));
    assert!(build_error("func main() { var a = [1]\n a.append(x: 2) }").contains("append"));
    assert!(build_error("func main() { var a = [1]\n a.append(1, 2) }").contains("append"));
    assert!(build_error("func main() { var n = 5\n n[0] = 1 }").contains("not an array"));
}

#[test]
fn an_array_holds_structs_and_updates_them_in_place() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var y: Int\n}\nfunc main() {\n  var ps = [P(x: 1, y: 2)]\n  ps.append(P(x: 3, y: 4))\n  ps.append(ps[0])\n  ps[0] = P(x: 9, y: 8)\n  ps[1] = ps[2]\n  let copy = ps\n  ps.append(P(x: 7, y: 7))\n  var sum = 0\n  for p in ps { sum += p.x * 10 + p.y }\n  print(sum)\n  print(ps[0].x)\n  print(ps[1].y)\n  print(copy.count)\n  print(ps.count)\n}"
        ),
        "199\n9\n2\n3\n4\n"
    );
}

#[test]
fn an_array_holds_optionals_and_enums_with_payloads() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case square(Int)\n}\nfunc main() {\n  var a: [Int?] = [1, nil]\n  a.append(3)\n  a[1] = 2\n  var total = 0\n  for x in a {\n    if let v = x { total += v }\n  }\n  print(total)\n  var names: [String?] = []\n  names.append(\"n\")\n  names.append(nil)\n  print(names[0] ?? \"-\")\n  print(names[1] ?? \"-\")\n  var shapes = [Shape.circle(1)]\n  shapes.append(.square(5))\n  switch shapes[1] {\n  case .circle(let r): print(r)\n  case .square(let s): print(s * 2)\n  }\n}"
        ),
        "6\nn\n-\n10\n"
    );
}

#[test]
fn structs_with_counted_members_in_an_array_are_released_with_it() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nstruct H {\n  var box: Box\n  var tag: Int\n}\nfunc main() {\n  var hs = [H(box: Box(n: 1), tag: 1)]\n  hs.append(H(box: Box(n: 2), tag: 2))\n  let copy = hs\n  hs[0] = H(box: Box(n: 3), tag: 3)\n  print(0)\n  var os: [Box?] = [Box(n: 4)]\n  os[0] = nil\n  print(5)\n}"
        ),
        "0\n4\n5\n1\n3\n2\n"
    );
}

#[test]
fn arrays_of_structs_built_and_dropped_in_a_loop_keep_their_contents() {
    let source = "struct P {\n  var s: String\n  var n: Int\n}\nfunc main() {\n  var total = 0\n  var i = 0\n  while i < 100000 {\n    var a = [P(s: String(i), n: 1)]\n    a.append(P(s: \"k\", n: 2))\n    let b = a\n    a[0] = P(s: \"z\", n: 3)\n    total += b[0].s.count + a[0].n + b[1].n\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "988890\n");
}

#[test]
fn first_and_last_are_optionals_that_are_nil_for_an_empty_array() {
    assert_eq!(
        main_printing(
            "let a = [4, 5, 6]\nprint(a.first ?? -1)\nprint(a.last ?? -1)\nlet e: [Int] = []\nprint(e.first ?? -1)\nprint(e.last == nil)\nlet s = [\"x\", \"y\"]\nif let l = s.last { print(l) }"
        ),
        "4\n6\n-1\ntrue\ny\n"
    );
}

#[test]
fn removing_the_last_element_shrinks_the_array_and_traps_when_empty() {
    assert_eq!(
        main_printing(
            "var a = [1, 2, 3]\nlet b = a\na.removeLast()\nprint(a.count)\nprint(b.count)\nprint(a.last ?? 0)\na.removeLast()\na.removeLast()\nprint(a.isEmpty)"
        ),
        "2\n3\n2\ntrue\n"
    );
    run_expecting_a_crash("func main() {\n  var a: [Int] = []\n  a.removeLast()\n}");
}

#[test]
fn removed_class_elements_run_deinit() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  var a = [Box(n: 1), Box(n: 2)]\n  a.removeLast()\n  print(0)\n}"
        ),
        "2\n0\n1\n"
    );
}

#[test]
fn insert_places_an_element_at_a_position_and_shifts_the_rest() {
    assert_eq!(
        main_printing(
            "var a = [1, 3]\na.insert(2, at: 1)\na.insert(0, at: 0)\na.insert(4, at: 4)\nvar t = 0\nfor x in a { t = t * 10 + x }\nprint(t)\nprint(a.count)"
        ),
        "1234\n5\n"
    );
    run_expecting_a_crash("func main() {\n  var a = [1]\n  a.insert(2, at: 3)\n}");
}

#[test]
fn insert_works_for_structs_strings_and_a_shared_array() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var y: Int\n}\nfunc main() {\n  var ps = [P(x: 1, y: 1), P(x: 3, y: 3)]\n  let old = ps\n  ps.insert(P(x: 2, y: 2), at: 1)\n  print(ps[1].x)\n  print(old.count)\n  var ss = [\"a\"]\n  ss.insert(\"b\", at: 0)\n  print(ss[0] + ss[1])\n}"
        ),
        "2\n2\nba\n"
    );
}

#[test]
fn arrays_are_concatenated_with_plus_and_plus_equals() {
    assert_eq!(
        main_printing(
            "let a = [1, 2]\nlet b = a + [3]\nvar c = b + []\nc += a\nprint(b.count)\nprint(c.count)\nprint(c[4])\nprint(a.count)\nlet s = [\"x\"] + [\"y\", \"z\"]\nprint(s[2])"
        ),
        "3\n5\n2\n2\nz\n"
    );
}

#[test]
fn arrays_compare_by_length_and_elements() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nfunc main() {\n  print([1, 2] == [1, 2])\n  print([1, 2] != [1, 3])\n  print([1] == [1, 2])\n  print([\"a\"] == [\"a\"])\n  print([[1], [2]] == [[1], [2]])\n  let e: [Int] = []\n  print(e == [])\n  print([P(x: 1)] == [P(x: 1)])\n  let n: [Int?] = [nil]\n  print(n == [nil])\n}"
        ),
        "true\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn contains_searches_by_equality() {
    assert_eq!(
        main_printing(
            "let a = [1, 2, 3]\nprint(a.contains(2))\nprint(a.contains(5))\nlet s = [\"x\", \"y\"]\nprint(s.contains(\"y\"))\nlet n: [Int?] = [1, nil]\nprint(n.contains(nil))\nlet g = [[1], [2]]\nprint(g.contains([2]))"
        ),
        "true\nfalse\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn array_equality_and_contains_work_in_generic_code() {
    assert_eq!(
        run(
            "func has<T: Equatable>(_ xs: [T], _ x: T) -> Bool { return xs.contains(x) }\nfunc same<T: Equatable>(_ a: [T], _ b: [T]) -> Bool { return a == b }\nfunc main() {\n  print(has([1, 2], 2))\n  print(has([\"a\"], \"b\"))\n  print(same([1], [1]))\n  print(same([[1]], [[2]]))\n}"
        ),
        "true\nfalse\ntrue\nfalse\n"
    );
}

#[test]
fn the_new_array_members_reject_misuse() {
    assert!(
        build_error("class C {}\nfunc main() { let a = [C()]\n print(a.contains(C())) }")
            .contains("equality")
    );
    assert!(build_error("func main() { let a = [1]\n print(a.contains()) }").contains("contains"));
    assert!(
        build_error("func main() { let a = [1]\n print(a.contains(x: 1)) }").contains("contains")
    );
    assert!(
        build_error("func main() { let a = [1]\n let b = a.removeLast() }").contains("constant")
    );
    assert!(build_error("func main() { var a = [1]\n let b = a.append(1) }").contains("statement"));
    assert!(build_error("func main() { var a = [1]\n a.removeLast(1) }").contains("removeLast"));
    assert!(build_error("func main() { var a = [1]\n a.insert(1) }").contains("insert"));
    assert!(build_error("func main() { var a = [1]\n a.insert(1, 0) }").contains("insert"));
    assert!(build_error("func main() { let a = [1]\n print(a.shuffled()) }").contains("no method"));
    assert!(build_error("func main() { let a = [1] + [\"x\"] }").contains("expected"));
    assert!(build_error("func main() { print([1] == [\"x\"]) }").contains("expected"));
    assert!(build_error("func main() { let a = [1]\n a.first = 2 }").contains("no member"));
}

#[test]
fn remove_at_deletes_an_element_and_closes_the_gap() {
    assert_eq!(
        main_printing(
            "var a = [1, 2, 3, 4]\nlet b = a\na.remove(at: 1)\na.remove(at: 2)\na.remove(at: 0)\nprint(a.count)\nprint(a[0])\nprint(b.count)\nvar t = 0\nfor x in b { t = t * 10 + x }\nprint(t)"
        ),
        "1\n3\n4\n1234\n"
    );
    run_expecting_a_crash("func main() {\n  var a = [1]\n  a.remove(at: 1)\n}");
    run_expecting_a_crash("func main() {\n  var a = [1]\n  a.remove(at: -1)\n}");
}

#[test]
fn remove_at_releases_the_removed_element_and_handles_structs() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nstruct H {\n  var box: Box\n  var tag: Int\n}\nfunc main() {\n  var bs = [Box(n: 1), Box(n: 2), Box(n: 3)]\n  bs.remove(at: 1)\n  print(0)\n  var hs = [H(box: Box(n: 4), tag: 4), H(box: Box(n: 5), tag: 5)]\n  hs.remove(at: 0)\n  print(hs[0].tag)\n  var s = [\"a\", \"b\", \"c\"]\n  s.remove(at: 0)\n  print(s[0] + s[1])\n}"
        ),
        "2\n0\n4\n5\nbc\n5\n1\n3\n"
    );
}

#[test]
fn remove_at_checks_its_arguments_and_is_a_statement() {
    assert!(build_error("func main() { var a = [1]\n a.remove(0) }").contains("remove"));
    assert!(build_error("func main() { var a = [1]\n a.remove(at: 0, 1) }").contains("remove"));
    assert!(
        build_error("func main() { let a = [1]\n let x = a.remove(at: 0) }").contains("constant")
    );
    assert!(build_error("func main() { let a = [1]\n a.remove(at: 0) }").contains("constant"));
}

#[test]
fn an_element_of_an_element_can_be_assigned_and_changed() {
    assert_eq!(
        main_printing(
            "var g = [[1, 2], [3]]\ng[0][1] = 20\ng[1][0] += 5\ng[1].append(9)\ng[0].insert(7, at: 0)\ng[0].remove(at: 1)\ng[1].removeLast()\nprint(g[0][0])\nprint(g[0][1])\nprint(g[0].count)\nprint(g[1][0])\nprint(g[1].count)"
        ),
        "7\n20\n2\n8\n1\n"
    );
}

#[test]
fn changing_an_element_of_an_element_does_not_touch_a_copy() {
    assert_eq!(
        main_printing(
            "var g = [[1, 2], [3, 4]]\nlet h = g\ng[0][0] = 100\ng[1].append(5)\nprint(g[0][0])\nprint(h[0][0])\nprint(g[1].count)\nprint(h[1].count)\nvar k = g\nk[0][1] = 7\nprint(g[0][1])\nprint(k[0][1])"
        ),
        "100\n1\n3\n2\n2\n7\n"
    );
}

#[test]
fn a_row_shared_between_two_arrays_is_copied_when_one_changes() {
    assert_eq!(
        main_printing(
            "let row = [1, 2]\nvar g = [row, row]\ng[0][0] = 9\nprint(g[0][0])\nprint(g[1][0])\nprint(row[0])"
        ),
        "9\n1\n1\n"
    );
}

#[test]
fn deeper_and_member_paths_of_elements_can_be_changed() {
    assert_eq!(
        run(
            "class Board {\n  var cells: [[Int]]\n  init() { self.cells = [[0, 0], [0, 0]] }\n  func set(_ r: Int, _ c: Int, _ v: Int) { cells[r][c] = v }\n}\nstruct Bag {\n  var rows: [[String]]\n}\nfunc main() {\n  let b = Board()\n  b.set(1, 0, 5)\n  print(b.cells[1][0])\n  var bag = Bag(rows: [[\"a\"]])\n  bag.rows[0][0] += \"b\"\n  bag.rows[0].append(\"c\")\n  print(bag.rows[0][0] + bag.rows[0][1])\n  var cube = [[[1]]]\n  cube[0][0][0] = 4\n  cube[0][0].append(5)\n  print(cube[0][0][0] + cube[0][0][1])\n}"
        ),
        "5\nabc\n9\n"
    );
}

#[test]
fn nested_updates_release_replaced_elements_and_trap_out_of_range() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  var g = [[Box(n: 1)], [Box(n: 2)]]\n  g[0][0] = Box(n: 3)\n  print(0)\n}"
        ),
        "1\n0\n3\n2\n"
    );
    run_expecting_a_crash("func main() {\n  var g = [[1]]\n  g[0][1] = 2\n}");
    run_expecting_a_crash("func main() {\n  var g = [[1]]\n  g[1][0] = 2\n}");
}

#[test]
fn an_element_of_a_constant_array_cannot_be_changed() {
    assert!(build_error("func main() { let g = [[1]]\n g[0][0] = 2 }").contains("constant"));
    assert!(build_error("func main() { var g = [1]\n g[0][0] = 2 }").contains("not an array"));
}

#[test]
fn remove_last_and_remove_at_produce_the_removed_element() {
    assert_eq!(
        main_printing(
            "var a = [10, 20, 30, 40]\nlet b = a\nlet last = a.removeLast()\nlet mid = a.remove(at: 1)\nprint(last)\nprint(mid)\nprint(a.count)\nprint(b.count)\nprint(a.removeLast() + a.removeLast())\nprint(a.isEmpty)"
        ),
        "40\n20\n2\n4\n40\ntrue\n"
    );
}

#[test]
fn a_removed_element_keeps_its_instance_alive_until_it_is_dropped() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nstruct H {\n  var box: Box\n  var tag: Int\n}\nfunc main() {\n  var bs = [Box(n: 1), Box(n: 2)]\n  let taken = bs.removeLast()\n  print(0)\n  print(taken.n)\n  var hs = [H(box: Box(n: 3), tag: 3), H(box: Box(n: 4), tag: 4)]\n  let h = hs.remove(at: 0)\n  print(h.tag)\n  print(hs[0].tag)\n  var ss = [\"a\", \"b\"]\n  print(ss.removeLast() + ss.removeLast())\n}"
        ),
        "0\n2\n3\n4\nba\n3\n4\n2\n1\n"
    );
}

#[test]
fn pop_last_returns_nil_for_an_empty_array_and_drains_in_a_loop() {
    assert_eq!(
        main_printing(
            "var a = [1, 2, 3]\nvar order = 0\nwhile let x = a.popLast() {\n  order = order * 10 + x\n}\nprint(order)\nprint(a.popLast() == nil)\nvar s = [\"p\"]\nif let v = s.popLast() { print(v) }\nprint(s.count)\nvar e: [Int] = []\ne.popLast()\nprint(e.count)"
        ),
        "321\ntrue\np\n0\n0\n"
    );
}

#[test]
fn taking_from_an_empty_array_traps_and_a_shared_array_is_not_changed() {
    run_expecting_a_crash(
        "func main() {\n  var a: [Int] = []\n  let x = a.removeLast()\n  print(x)\n}",
    );
    run_expecting_a_crash("func main() {\n  var a = [1]\n  let x = a.remove(at: 1)\n  print(x)\n}");
    assert_eq!(
        main_printing(
            "var g = [[1, 2], [3, 4]]\nlet h = g\nlet row = g[0].removeLast()\nlet gone = g.remove(at: 1)\nprint(row)\nprint(gone[1])\nprint(g.count)\nprint(g[0].count)\nprint(h[0].count)\nprint(h.count)"
        ),
        "2\n4\n1\n1\n2\n2\n"
    );
}

#[test]
fn remove_all_empties_an_array_without_touching_a_copy() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  var a = [1, 2, 3]\n  let b = a\n  a.removeAll()\n  print(a.count)\n  print(b.count)\n  a.append(9)\n  print(a[0])\n  var bs = [Box(n: 1)]\n  bs.removeAll()\n  print(0)\n  var g = [[1], [2]]\n  g[0].removeAll()\n  print(g[0].count + g[1].count)\n}"
        ),
        "0\n3\n9\n1\n0\n1\n"
    );
}

#[test]
fn the_taking_members_check_their_arguments() {
    assert!(build_error("func main() { var a = [1]\n let x = a.popLast(1) }").contains("popLast"));
    assert!(
        build_error("func main() { var a = [1]\n let x = a.removeLast(1) }").contains("removeLast")
    );
    assert!(build_error("func main() { var a = [1]\n let x = a.remove(0) }").contains("remove"));
    assert!(build_error("func main() { var a = [1]\n a.removeAll(1) }").contains("removeAll"));
    assert!(
        build_error("func main() { var a = [1]\n let x = a.removeAll() }").contains("statement")
    );
    assert!(build_error("func main() { let a = [1]\n a.removeAll() }").contains("constant"));
}

#[test]
fn a_member_of_a_struct_element_can_be_assigned() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var y: Int\n}\nfunc main() {\n  var ps = [P(x: 1, y: 2), P(x: 3, y: 4)]\n  ps[0].x = 10\n  ps[1].y += 5\n  ps[1].x *= 2\n  print(ps[0].x)\n  print(ps[0].y)\n  print(ps[1].x)\n  print(ps[1].y)\n}"
        ),
        "10\n2\n6\n9\n"
    );
}

#[test]
fn assigning_a_member_of_an_element_does_not_touch_a_copy() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nfunc main() {\n  var ps = [P(x: 1), P(x: 2)]\n  let copy = ps\n  ps[0].x = 9\n  print(ps[0].x)\n  print(copy[0].x)\n  var other = ps\n  other[1].x = 7\n  print(ps[1].x)\n  print(other[1].x)\n}"
        ),
        "9\n1\n2\n7\n"
    );
}

#[test]
fn members_of_members_arrays_and_classes_under_an_element_can_be_changed() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nstruct Inner {\n  var v: Int\n}\nstruct Outer {\n  var inner: Inner\n  var items: [Int]\n  var box: Box\n  var name: String\n}\nfunc main() {\n  var os = [Outer(inner: Inner(v: 1), items: [1], box: Box(n: 1), name: \"a\")]\n  os[0].inner.v = 5\n  os[0].items.append(2)\n  os[0].items[0] = 8\n  os[0].name += \"b\"\n  os[0].box = Box(n: 2)\n  os[0].box.n = 3\n  print(os[0].inner.v)\n  print(os[0].items[0] + os[0].items[1])\n  print(os[0].name)\n  print(os[0].box.n)\n}"
        ),
        "1\n5\n10\nab\n3\n3\n"
    );
}

#[test]
fn a_member_of_an_element_of_a_nested_array_and_of_a_class_element_can_be_assigned() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nclass C {\n  var n: Int\n}\nfunc main() {\n  var g = [[P(x: 1)], [P(x: 2)]]\n  let h = g\n  g[1][0].x = 20\n  print(g[1][0].x)\n  print(h[1][0].x)\n  let cs = [C(n: 1)]\n  cs[0].n = 4\n  print(cs[0].n)\n}"
        ),
        "20\n2\n4\n"
    );
}

#[test]
fn assigning_a_member_of_a_struct_element_traps_out_of_range_and_checks_constants() {
    run_expecting_a_crash(
        "struct P {\n  var x: Int\n}\nfunc main() {\n  var ps = [P(x: 1)]\n  ps[1].x = 2\n}",
    );
    assert!(
        build_error(
            "struct P {\n  var x: Int\n}\nfunc main() {\n  let ps = [P(x: 1)]\n  ps[0].x = 2\n}"
        )
        .contains("constant")
    );
    assert!(
        build_error(
            "struct P {\n  let x: Int\n}\nfunc main() {\n  var ps = [P(x: 1)]\n  ps[0].x = 2\n}"
        )
        .contains("constant")
    );
    assert!(
        build_error(
            "struct P {\n  var x: Int\n}\nfunc main() {\n  var ps = [P(x: 1)]\n  ps[0].z = 2\n}"
        )
        .contains("no member")
    );
}

#[test]
fn split_cuts_a_string_at_a_separator_and_skips_empty_pieces() {
    assert_eq!(
        main_printing(
            "let parts = \"a,b,,c\".split(separator: \",\")\nprint(parts.count)\nprint(parts[0] + parts[1] + parts[2])\nlet words = \"  one two  three \".split(separator: \" \")\nprint(words.count)\nprint(words[2])\nlet c: Character = \"-\"\nprint(\"x-y\".split(separator: c).count)\nprint(\"abc\".split(separator: \"abc\").count)\nprint(\"\".split(separator: \",\").count)\nprint(\"a::b\".split(separator: \"::\").count)\nprint(\"abc\".split(separator: \"\").count)"
        ),
        "3\nabc\n3\nthree\n2\n0\n0\n2\n1\n"
    );
}

#[test]
fn split_handles_multibyte_text_and_returns_independent_strings() {
    assert_eq!(
        main_printing(
            "let parts = \"héllo→wörld→!\".split(separator: \"→\")\nprint(parts[0])\nprint(parts[1])\nprint(parts[2])\nvar total = 0\nfor p in parts { total += p.count }\nprint(total)"
        ),
        "héllo\nwörld\n!\n13\n"
    );
}

#[test]
fn joined_concatenates_strings_with_a_separator() {
    assert_eq!(
        main_printing(
            "let a = [\"x\", \"y\", \"z\"]\nprint(a.joined(separator: \", \"))\nprint(a.joined())\nlet e: [String] = []\nprint(e.joined(separator: \"-\").isEmpty)\nprint(\"1 2 3\".split(separator: \" \").joined(separator: \"+\"))\nprint([\"solo\"].joined(separator: \"/\"))"
        ),
        "x, y, z\nxyz\ntrue\n1+2+3\nsolo\n"
    );
}

#[test]
fn a_string_is_subscripted_by_scalar_offset_and_by_range() {
    assert_eq!(
        main_printing(
            "let s = \"héllo\"\nprint(s[0])\nprint(s[1])\nprint(s[4])\nprint(s[1..<3])\nprint(s[0...1])\nprint(s[2..<2].isEmpty)\nprint(s[0..<5] == s)\nvar i = 3\nprint(s[i])"
        ),
        "h\né\no\nél\nhé\ntrue\ntrue\nl\n"
    );
}

#[test]
fn a_string_subscript_outside_the_string_traps() {
    for access in ["s[5]", "s[-1]", "s[2..<9]", "s[3..<2]", "s[-1..<2]"] {
        run_expecting_a_crash(&format!(
            "func main() {{\n  let s = \"héllo\"\n  var a = 0\n  a += 0\n  print({access})\n}}"
        ));
    }
}

#[test]
fn the_new_string_members_check_their_arguments() {
    assert!(build_error("func main() { print(\"a\".split(\",\")) }").contains("split"));
    assert!(
        build_error("func main() { print(\"a\".split(separator: 1)) }").contains("expected String")
    );
    assert!(build_error("func main() { print([1].joined()) }").contains("joined"));
    assert!(build_error("func main() { print([\"a\"].joined(\",\")) }").contains("joined"));
    assert!(
        build_error("func main() { print([\"a\"].joined(separator: 1)) }")
            .contains("expected String")
    );
    assert!(build_error("func main() { print(\"a\"[true]) }").contains("expected Int"));
    assert!(
        build_error("func main() {\n var s = \"ab\"\n s[0] = \"x\"\n}").contains("not an array")
    );
}

#[test]
fn splitting_joining_and_slicing_in_a_loop_keep_their_results() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 50000 {\n    let line = \"k\" + String(i) + \",v,\" + String(i + 1)\n    let parts = line.split(separator: \",\")\n    let back = parts.joined(separator: \";\")\n    total += back.count + parts[1].count + back[0..<2].count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "827784\n");
}

#[test]
fn an_array_prints_its_elements_between_brackets() {
    assert_eq!(
        run(
            "let a = [1, 2, 3]\nlet e: [Int] = []\nprint(a)\nprint(e)\nprint([\"a\", \"b\"])\nprint([true, false])\nlet c: Character = \"x\"\nprint([c])\nprint([[1, 2], [3]])\nprint([(1, \"p\"), (2, \"q\")])"
        ),
        "[1, 2, 3]\n[]\n[\"a\", \"b\"]\n[true, false]\n[\"x\"]\n[[1, 2], [3]]\n[(1, \"p\"), (2, \"q\")]\n"
    );
}

#[test]
fn an_array_prints_among_other_items_and_inside_a_tuple() {
    assert_eq!(
        run(
            "let a = [1, 2]\nprint(\"v\", a, separator: \"=\")\nprint((a, 3))\nenum Color {\n  case red\n  case blue\n}\nprint([Color.red, Color.blue])"
        ),
        "v=[1, 2]\n([1, 2], 3)\n[red, blue]\n"
    );
}

#[test]
fn a_variadic_parameter_prints_as_an_array() {
    assert_eq!(
        run("func show(_ names: String...) {\n  print(names)\n}\nshow(\"a\", \"b\")\nshow()"),
        "[\"a\", \"b\"]\n[]\n"
    );
}

#[test]
fn an_array_reports_its_start_and_end_index() {
    assert_eq!(
        run(
            "func main() {\n  var a = [5, 6, 7]\n  print(a.startIndex)\n  print(a.endIndex)\n  a.removeLast()\n  print(a.endIndex)\n}"
        ),
        "0\n3\n2\n"
    );
}

#[test]
fn contiguous_array_is_another_name_of_array() {
    let source = "func main() {\n  var c = ContiguousArray([1, 2, 3])\n  c.append(4)\n  let d: ContiguousArray<Int> = [9]\n  print(c.count, d[0])\n}";
    assert_eq!(run(source), "4 9\n");
}
