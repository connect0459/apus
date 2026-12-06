use super::*;

#[test]
fn break_leaves_the_innermost_while_loop() {
    let source = "func main() {\n  var i = 0\n  while true {\n    if i == 3 { break }\n    print(i)\n    i += 1\n  }\n  print(99)\n}";
    assert_eq!(run(source), "0\n1\n2\n99\n");
}

#[test]
fn continue_skips_the_rest_of_a_while_iteration() {
    let source = "func main() {\n  var i = 0\n  while i < 5 {\n    i += 1\n    if i == 3 { continue }\n    print(i)\n  }\n}";
    assert_eq!(run(source), "1\n2\n4\n5\n");
}

#[test]
fn break_and_continue_work_in_a_for_loop() {
    let source = "func main() {\n  for i in 0..<10 {\n    if i == 2 { continue }\n    if i == 5 { break }\n    print(i)\n  }\n  for j in 1...4 {\n    if j == 2 { continue }\n    print(j)\n  }\n}";
    assert_eq!(run(source), "0\n1\n3\n4\n1\n3\n4\n");
}

#[test]
fn continue_on_the_last_value_of_an_inclusive_range_ends_the_loop() {
    let source = "func main() {\n  for j in 1...3 {\n    if j == 3 { continue }\n    print(j)\n  }\n  print(9)\n}";
    assert_eq!(run(source), "1\n2\n9\n");
}

#[test]
fn break_affects_only_the_innermost_loop() {
    let source = "func main() {\n  for i in 0..<3 {\n    for j in 0..<3 {\n      if j == 1 { break }\n      print(i * 10 + j)\n    }\n  }\n}";
    assert_eq!(run(source), "0\n10\n20\n");
}

#[test]
fn a_labeled_break_leaves_the_named_loop() {
    let source = "func main() {\n  outer: for i in 0..<3 {\n    for j in 0..<3 {\n      if i == 1 && j == 1 { break outer }\n      print(i * 10 + j)\n    }\n  }\n  print(99)\n}";
    assert_eq!(run(source), "0\n1\n2\n10\n99\n");
}

#[test]
fn a_labeled_continue_starts_the_next_iteration_of_the_named_loop() {
    let source = "func main() {\n  outer: for i in 0..<3 {\n    for j in 0..<3 {\n      if j == 1 { continue outer }\n      print(i * 10 + j)\n    }\n  }\n}";
    assert_eq!(run(source), "0\n10\n20\n");
}

#[test]
fn break_inside_a_switch_leaves_only_the_switch() {
    let source = "enum Light { case red, green }\nfunc main() {\n  for i in 0..<2 {\n    let l = Light.red\n    switch l {\n    case .red:\n      print(1)\n      if i == 0 { break }\n      print(2)\n    case .green:\n      print(3)\n    }\n    print(10 + i)\n  }\n}";
    assert_eq!(run(source), "1\n10\n1\n2\n11\n");
}

#[test]
fn a_labeled_break_leaves_a_loop_from_inside_a_switch() {
    let source = "enum Light { case red, green }\nfunc main() {\n  loop: for i in 0..<3 {\n    let l = Light.red\n    switch l {\n    case .red:\n      if i == 1 { break loop }\n      print(i)\n    case .green:\n      print(3)\n    }\n  }\n  print(99)\n}";
    assert_eq!(run(source), "0\n99\n");
}

#[test]
fn continue_inside_a_switch_continues_the_enclosing_loop() {
    let source = "enum Light { case red, green }\nfunc main() {\n  for i in 0..<3 {\n    let l = Light.red\n    switch l {\n    case .red:\n      if i == 1 { continue }\n    case .green:\n      print(3)\n    }\n    print(i)\n  }\n}";
    assert_eq!(run(source), "0\n2\n");
}

#[test]
fn a_labeled_switch_can_be_left_from_a_nested_loop() {
    let source = "enum Light { case red }\nfunc main() {\n  let l = Light.red\n  pick: switch l {\n  case .red:\n    for i in 0..<5 {\n      if i == 2 { break pick }\n      print(i)\n    }\n    print(50)\n  }\n  print(99)\n}";
    assert_eq!(run(source), "0\n1\n99\n");
}

#[test]
fn break_and_continue_work_in_while_let() {
    let source = "func main() {\n  var i = 0\n  while let v = next(i) {\n    i += 1\n    if v == 1 { continue }\n    if v == 3 { break }\n    print(v)\n  }\n  print(99)\n}\nfunc next(_ n: Int) -> Int? {\n  if n < 10 { return n }\n  return nil\n}";
    assert_eq!(run(source), "0\n2\n99\n");
}

#[test]
fn guard_may_leave_a_loop_with_break_or_continue() {
    let source = "func main() {\n  for i in 0..<5 {\n    guard i != 1 else { continue }\n    guard i < 3 else { break }\n    print(i)\n  }\n  print(99)\n}";
    assert_eq!(run(source), "0\n2\n99\n");
}

#[test]
fn guard_let_may_leave_a_loop_with_break() {
    let source = "func main() {\n  var i = 0\n  while true {\n    guard let v = pick(i) else { break }\n    print(v)\n    i += 1\n  }\n}\nfunc pick(_ n: Int) -> Int? {\n  if n < 2 { return n + 5 }\n  return nil\n}";
    assert_eq!(run(source), "5\n6\n");
}

#[test]
fn break_releases_the_variables_of_the_loop_body() {
    let source = tracked(
        "func main() {\n  var i = 0\n  while true {\n    let t = Tracked(id: i + 1)\n    if i == 1 { break }\n    print(i)\n    i += 1\n  }\n  print(99)\n}",
    );
    assert_eq!(run(&source), "0\n-1\n-2\n99\n");
}

#[test]
fn continue_releases_the_variables_of_the_loop_body() {
    let source = tracked(
        "func main() {\n  for i in 0..<3 {\n    let t = Tracked(id: i + 1)\n    if i == 1 { continue }\n    print(i)\n  }\n}",
    );
    assert_eq!(run(&source), "0\n-1\n-2\n2\n-3\n");
}

#[test]
fn a_labeled_break_releases_the_variables_of_every_loop_it_leaves() {
    let source = tracked(
        "func main() {\n  outer: for i in 0..<2 {\n    let a = Tracked(id: 1)\n    for j in 0..<2 {\n      let b = Tracked(id: 2)\n      break outer\n    }\n  }\n  print(99)\n}",
    );
    assert_eq!(run(&source), "-2\n-1\n99\n");
}

#[test]
fn continue_re_evaluates_a_while_condition_that_owns_temporaries() {
    let source = tracked(
        "func make(_ n: Int) -> Tracked { return Tracked(id: n) }\nfunc main() {\n  var i = 1\n  while make(i).id < 4 {\n    i += 1\n    if i == 2 { continue }\n    print(100 + i)\n  }\n}",
    );
    assert_eq!(run(&source), "-1\n-2\n103\n-3\n104\n-4\n");
}

#[test]
fn a_function_may_end_after_a_loop_that_only_breaks() {
    let source =
        "func f() -> Int {\n  while true { break }\n  return 7\n}\nfunc main() { print(f()) }";
    assert_eq!(run(source), "7\n");
}

#[test]
fn break_outside_a_loop_or_switch_is_rejected() {
    assert!(build_error("func main() { break }").contains("break"));
}

#[test]
fn continue_outside_a_loop_is_rejected() {
    assert!(build_error("func main() { continue }").contains("continue"));
    let in_switch = "enum E { case a }\nfunc main() {\n  let e = E.a\n  switch e {\n  case .a:\n    continue\n  }\n}";
    assert!(build_error(in_switch).contains("continue"));
}

#[test]
fn a_label_that_names_nothing_is_rejected() {
    assert!(build_error("func main() {\n  while true { break nowhere }\n}").contains("nowhere"));
}

#[test]
fn continue_cannot_target_a_labeled_switch() {
    let source = "enum E { case a }\nfunc main() {\n  let e = E.a\n  pick: switch e {\n  case .a:\n    while true { continue pick }\n  }\n}";
    assert!(build_error(source).contains("pick"));
}

#[test]
fn a_label_name_cannot_be_reused_by_a_nested_statement() {
    let source =
        "func main() {\n  a: while true {\n    a: while true { break a }\n    break a\n  }\n}";
    assert!(build_error(source).contains("label"));
}

#[test]
fn strings_with_the_same_text_are_equal() {
    let source = "func main() {\n  let a = \"hello\"\n  let b = \"hel\"\n  print(a == \"hello\")\n  print(a == b)\n  print(a != b)\n  print(\"\" == \"\")\n  print(\"ab\" == \"abc\")\n  print(\"abc\" == \"ab\")\n  print(\"abc\" == \"abd\")\n}";
    assert_eq!(
        run(source),
        "true\nfalse\ntrue\ntrue\nfalse\nfalse\nfalse\n"
    );
}

#[test]
fn strings_are_compared_by_content_and_not_by_address() {
    let source = "func same(_ a: String, _ b: String) -> Bool { return a == b }\nfunc main() {\n  let x = \"abc\"\n  print(same(x, \"abc\"))\n  print(same(x, \"abd\"))\n}";
    assert_eq!(run(source), "true\nfalse\n");
}

#[test]
fn a_string_cannot_be_compared_with_another_type() {
    assert!(build_error("func main() { print(\"a\" == 1) }").contains("expected"));
}

pub(super) const POINT_DECL: &str = "struct Point {\n  var x: Int\n  var y: Int\n}\n";

#[test]
fn structs_with_equal_members_are_equal() {
    let source = format!(
        "{POINT_DECL}func main() {{\n  let a = Point(x: 1, y: 2)\n  let b = Point(x: 1, y: 2)\n  let c = Point(x: 1, y: 3)\n  print(a == b)\n  print(a == c)\n  print(a != c)\n  print(a != b)\n}}"
    );
    assert_eq!(run(&source), "true\nfalse\ntrue\nfalse\n");
}

#[test]
fn struct_equality_compares_nested_structs_strings_and_enums() {
    let source = "enum Color { case red, green }\nstruct Inner {\n  var n: Int\n  var ok: Bool\n}\nstruct Outer {\n  var name: String\n  var color: Color\n  var inner: Inner\n}\nfunc main() {\n  let a = Outer(name: \"a\", color: Color.red, inner: Inner(n: 1, ok: true))\n  let b = Outer(name: \"a\", color: Color.red, inner: Inner(n: 1, ok: true))\n  let c = Outer(name: \"b\", color: Color.red, inner: Inner(n: 1, ok: true))\n  let d = Outer(name: \"a\", color: Color.green, inner: Inner(n: 1, ok: true))\n  let e = Outer(name: \"a\", color: Color.red, inner: Inner(n: 2, ok: true))\n  print(a == b)\n  print(a == c)\n  print(a == d)\n  print(a == e)\n}";
    assert_eq!(run(source), "true\nfalse\nfalse\nfalse\n");
}

#[test]
fn struct_equality_evaluates_each_operand_once() {
    let source = format!(
        "{POINT_DECL}func make(_ n: Int) -> Point {{\n  print(n)\n  return Point(x: 1, y: 2)\n}}\nfunc main() {{\n  print(make(1) == make(2))\n}}"
    );
    assert_eq!(run(&source), "1\n2\ntrue\n");
}

#[test]
fn struct_equality_works_in_conditions_and_on_mutated_values() {
    let source = format!(
        "{POINT_DECL}func main() {{\n  var p = Point(x: 0, y: 0)\n  let goal = Point(x: 2, y: 0)\n  while p != goal {{\n    p.x += 1\n  }}\n  print(p == goal)\n}}"
    );
    assert_eq!(run(&source), "true\n");
}

#[test]
fn a_struct_with_a_class_member_cannot_be_compared() {
    let source = "class Box { var v: Int }\nstruct Holder {\n  var b: Box\n}\nfunc main() {\n  let a = Holder(b: Box(v: 1))\n  print(a == a)\n}";
    assert!(build_error(source).contains("equality is not supported"));
}

#[test]
fn a_struct_with_a_payload_enum_member_cannot_be_compared() {
    let source = "enum Shape { case circle(Int), empty }\nstruct Holder {\n  var s: Shape\n}\nfunc main() {\n  let a = Holder(s: Shape.empty)\n  print(a == a)\n}";
    assert!(build_error(source).contains("equality is not supported"));
}

#[test]
fn structs_of_different_types_cannot_be_compared() {
    let source = format!(
        "{POINT_DECL}struct Other {{\n  var x: Int\n  var y: Int\n}}\nfunc main() {{\n  print(Point(x: 1, y: 2) == Other(x: 1, y: 2))\n}}"
    );
    assert!(build_error(&source).contains("expected"));
}

#[test]
fn an_int_switch_runs_the_case_that_lists_the_value() {
    let source = "func name(_ n: Int) -> Int {\n  switch n {\n  case 1, 2:\n    return 10\n  case 3:\n    return 30\n  default:\n    return 0\n  }\n}\nfunc main() {\n  print(name(1))\n  print(name(2))\n  print(name(3))\n  print(name(4))\n}";
    assert_eq!(run(source), "10\n10\n30\n0\n");
}

#[test]
fn an_int_switch_accepts_negative_literals() {
    let source = "func main() {\n  let n = 0 - 5\n  switch n {\n  case -5:\n    print(1)\n  default:\n    print(2)\n  }\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn an_int_switch_accepts_closed_and_half_open_ranges() {
    let source = "func kind(_ n: Int) -> Int {\n  switch n {\n  case 0..<3:\n    return 1\n  case 3...5:\n    return 2\n  case -9...-1:\n    return 3\n  default:\n    return 4\n  }\n}\nfunc main() {\n  print(kind(0))\n  print(kind(2))\n  print(kind(3))\n  print(kind(5))\n  print(kind(6))\n  print(kind(-1))\n  print(kind(-10))\n}";
    assert_eq!(run(source), "1\n1\n2\n2\n4\n3\n4\n");
}

#[test]
fn the_first_matching_case_of_a_switch_wins() {
    let source = "func main() {\n  switch 2 {\n  case 1...3:\n    print(1)\n  case 2:\n    print(2)\n  default:\n    print(3)\n  }\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn a_string_switch_compares_by_content() {
    let source = "func code(_ s: String) -> Int {\n  switch s {\n  case \"a\", \"b\":\n    return 1\n  case \"abc\":\n    return 2\n  default:\n    return 0\n  }\n}\nfunc main() {\n  print(code(\"b\"))\n  print(code(\"abc\"))\n  print(code(\"ab\"))\n}";
    assert_eq!(run(source), "1\n2\n0\n");
}

#[test]
fn a_bool_switch_is_exhaustive_with_true_and_false() {
    let source = "func word(_ b: Bool) -> Int {\n  switch b {\n  case true:\n    return 1\n  case false:\n    return 2\n  }\n}\nfunc main() {\n  print(word(true))\n  print(word(false))\n}";
    assert_eq!(run(source), "1\n2\n");
}

#[test]
fn a_switch_evaluates_its_subject_once() {
    let source = "func next() -> Int {\n  print(7)\n  return 2\n}\nfunc main() {\n  switch next() {\n  case 1:\n    print(1)\n  case 2:\n    print(2)\n  default:\n    print(3)\n  }\n}";
    assert_eq!(run(source), "7\n2\n");
}

#[test]
fn break_leaves_a_value_switch() {
    let source = "func main() {\n  switch 1 {\n  case 1:\n    print(1)\n    break\n  default:\n    print(2)\n  }\n  print(3)\n}";
    assert_eq!(run(source), "1\n3\n");
}

#[test]
fn an_int_switch_needs_a_default() {
    let source = "func main() {\n  switch 1 {\n  case 1:\n    print(1)\n  }\n}";
    assert!(build_error(source).contains("default"));
}

#[test]
fn a_string_switch_needs_a_default() {
    let source = "func main() {\n  switch \"a\" {\n  case \"a\":\n    print(1)\n  }\n}";
    assert!(build_error(source).contains("default"));
}

#[test]
fn a_bool_switch_must_cover_both_values_without_a_default() {
    let source = "func main() {\n  switch true {\n  case true:\n    print(1)\n  }\n}";
    assert!(build_error(source).contains("exhaustive"));
}

#[test]
fn a_case_value_must_have_the_type_of_the_subject() {
    let source = "func main() {\n  switch 1 {\n  case \"a\":\n    print(1)\n  default:\n    print(2)\n  }\n}";
    assert!(build_error(source).contains("expected"));
}

#[test]
fn a_case_value_must_be_a_literal() {
    let source = "func main() {\n  let k = 1\n  switch 1 {\n  case k:\n    print(1)\n  default:\n    print(2)\n  }\n}";
    assert!(build_error(source).contains("literal"));
}

#[test]
fn ranges_are_allowed_only_in_int_switches() {
    let source = "func main() {\n  switch \"a\" {\n  case 1...2:\n    print(1)\n  default:\n    print(2)\n  }\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn an_enum_switch_rejects_value_cases() {
    let source = "enum E { case a }\nfunc main() {\n  let e = E.a\n  switch e {\n  case 1:\n    print(1)\n  default:\n    print(2)\n  }\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn a_value_switch_rejects_enum_patterns() {
    let source = "enum E { case a }\nfunc main() {\n  switch 1 {\n  case .a:\n    print(1)\n  default:\n    print(2)\n  }\n}";
    assert!(!build_error(source).is_empty());
}
