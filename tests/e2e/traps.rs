use super::*;

pub(super) fn run_failing(source: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prog");
    build(source, &exe).unwrap();
    let output = Command::new(&exe).output().unwrap();
    assert!(!output.status.success(), "program should have trapped");
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn fatal_error_writes_its_message_to_standard_error_and_stops_the_program() {
    let (stdout, stderr) =
        run_failing("func main() {\n  print(1)\n  fatalError(\"boom\")\n  print(2)\n}");
    assert_eq!(stdout, "1\n");
    assert_eq!(stderr, "Fatal error: boom\n");
}

#[test]
fn fatal_error_without_a_message_still_reports_itself() {
    let (_, stderr) = run_failing("func main() {\n  fatalError()\n}");
    assert_eq!(stderr, "Fatal error\n");
}

#[test]
fn fatal_error_ends_a_function_that_must_return_a_value() {
    let source = "func positive(_ n: Int) -> Int {\n  if n > 0 { return n }\n  fatalError(\"not positive\")\n}\nfunc main() {\n  print(positive(4))\n}";
    assert_eq!(run(source), "4\n");
    let (_, stderr) = run_failing(&source.replace("positive(4)", "positive(0 - 1)"));
    assert_eq!(stderr, "Fatal error: not positive\n");
}

#[test]
fn fatal_error_can_be_the_way_out_of_a_guard() {
    let source = "func double(_ x: Int?) -> Int {\n  guard let v = x else { fatalError(\"no value\") }\n  return v * 2\n}\nfunc check(_ ok: Bool) {\n  guard ok else { fatalError(\"not ok\") }\n  print(1)\n}\nfunc main() {\n  print(double(4))\n  check(true)\n}";
    assert_eq!(run(source), "8\n1\n");
    let (_, stderr) = run_failing(&source.replace("check(true)", "check(false)"));
    assert_eq!(stderr, "Fatal error: not ok\n");
}

#[test]
fn fatal_error_can_end_every_branch_of_a_switch_and_an_if() {
    let source = "enum E { case a, b }\nfunc pick(_ e: E) -> Int {\n  switch e {\n  case .a: return 1\n  case .b: fatalError(\"b\")\n  }\n}\nfunc sign(_ n: Int) -> Int {\n  if n > 0 { return 1 } else { fatalError(\"no\") }\n}\nfunc main() {\n  print(pick(E.a))\n  print(sign(3))\n}";
    assert_eq!(run(source), "1\n1\n");
}

#[test]
fn fatal_error_in_a_branch_that_is_not_taken_does_nothing() {
    let source = "func main() {\n  var i = 0\n  while i < 3 {\n    if i == 7 { fatalError(\"never\") }\n    i += 1\n  }\n  print(i)\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn fatal_error_does_not_run_the_deinit_of_live_objects() {
    let source =
        tracked("func main() {\n  let t = Tracked(id: 1)\n  print(1)\n  fatalError(\"stop\")\n}");
    let (stdout, stderr) = run_failing(&source);
    assert_eq!(stdout, "1\n");
    assert_eq!(stderr, "Fatal error: stop\n");
}

#[test]
fn fatal_error_takes_at_most_one_string_literal() {
    assert!(build_error("func main() {\n  fatalError(1)\n}").contains("fatalError"));
    assert!(build_error("func main() {\n  let s = \"a\"\n  fatalError(s)\n}").contains("literal"));
    assert!(build_error("func main() {\n  fatalError(\"a\", \"b\")\n}").contains("fatalError"));
    assert!(build_error("func main() {\n  fatalError(message: \"a\")\n}").contains("fatalError"));
}

#[test]
fn fatal_error_does_not_produce_a_value() {
    assert!(build_error("func main() {\n  let x = fatalError(\"a\")\n}").contains("fatalError"));
}

#[test]
fn fatal_error_is_a_reserved_function_name() {
    assert!(build_error("func fatalError() { }\nfunc main() { }").contains("fatalError"));
}

#[test]
fn a_long_chain_of_operators_builds_and_runs() {
    let source = format!("func main() {{ print({}) }}", vec!["1"; 7500].join(" + "));
    assert_eq!(run(&source), "7500\n");
}

#[test]
fn a_chain_of_operators_beyond_the_depth_limit_is_an_error_and_not_a_crash() {
    let source = format!("func main() {{ print({}) }}", vec!["1"; 9000].join(" + "));
    assert!(build_error(&source).contains("nesting depth exceeded"));
}

#[test]
fn a_long_else_if_chain_builds_and_runs() {
    let mut source = String::from("func pick(_ n: Int) -> Int {\n  if n == 0 { return 0 }");
    for k in 1..2000 {
        source.push_str(&format!(" else if n == {k} {{ return {k} }}"));
    }
    source.push_str(
        " else { return 0 - 1 }\n}\nfunc main() {\n  print(pick(1999))\n  print(pick(5000))\n}",
    );
    assert_eq!(run(&source), "1999\n-1\n");
}

#[test]
fn a_switch_with_many_cases_builds_and_runs() {
    let mut source = String::from("func pick(_ n: Int) -> Int {\n  switch n {\n");
    for k in 0..2000 {
        source.push_str(&format!("  case {k}: return {}\n", k + 1));
    }
    source.push_str("  default: return 0\n  }\n}\nfunc main() {\n  print(pick(0))\n  print(pick(1999))\n  print(pick(2000))\n}");
    assert_eq!(run(&source), "1\n2000\n0\n");
}

#[test]
fn deeply_nested_parentheses_and_blocks_within_the_limit_build_and_run() {
    let parens = format!(
        "func main() {{ print({}7{}) }}",
        "(".repeat(200),
        ")".repeat(200)
    );
    assert_eq!(run(&parens), "7\n");
    let blocks = format!(
        "func main() {{\n{}print(8)\n{}\n}}",
        "if true {\n".repeat(200),
        "}\n".repeat(200)
    );
    assert_eq!(run(&blocks), "8\n");
}

#[test]
fn nesting_beyond_the_structure_limit_is_an_error_and_not_a_crash() {
    let parens = format!(
        "func main() {{ print({}7{}) }}",
        "(".repeat(400),
        ")".repeat(400)
    );
    assert!(build_error(&parens).contains("structure nesting level exceeded"));
}

#[test]
fn a_long_chain_of_method_calls_builds_and_runs() {
    let source = format!(
        "struct Counter {{\n  var n: Int\n  func next() -> Counter {{ return Counter(n: n + 1) }}\n}}\nfunc main() {{\n  print(Counter(n: 0){}.n)\n}}",
        ".next()".repeat(3000)
    );
    assert_eq!(run(&source), "3000\n");
}

#[test]
fn the_remainder_of_the_smallest_integer_by_minus_one_traps() {
    run_expecting_a_crash(
        "func main() {\n  let m = -9223372036854775807 - 1\n  let d = -1\n  print(m % d)\n}",
    );
}

#[test]
fn the_remainder_by_minus_one_is_zero_for_every_other_value() {
    let source = "func main() {\n  let d = -1\n  print(7 % d)\n  print(0 % d)\n  let m = -9223372036854775807 - 1\n  print(m % 2)\n  print((m + 1) % d)\n}";
    assert_eq!(run(source), "0\n0\n0\n0\n");
}

#[test]
fn an_enum_without_payloads_prints_the_name_of_its_case() {
    let source = format!(
        "{LIGHT}func main() {{\n  print(Light.red)\n  var l = Light.green\n  print(l)\n  l.next()\n  print(l)\n}}"
    );
    assert_eq!(run(&source), "red\ngreen\nblue\n");
}

#[test]
fn an_enum_member_and_a_call_result_can_be_printed() {
    let source = "enum Color { case red, green }\nstruct Pixel {\n  var color: Color\n}\nfunc pick(_ n: Int) -> Color {\n  print(100 + n)\n  if n == 0 { return Color.red }\n  return Color.green\n}\nfunc main() {\n  let p = Pixel(color: Color.green)\n  print(p.color)\n  print(pick(0))\n  print(pick(1))\n}";
    assert_eq!(run(source), "green\n100\nred\n101\ngreen\n");
}

#[test]
fn printing_an_enum_evaluates_the_expression_once_and_works_in_a_loop() {
    let source = "enum Color { case red, green }\nfunc next(_ n: Int) -> Color {\n  print(n)\n  if n == 0 { return Color.red }\n  return Color.green\n}\nfunc main() {\n  var i = 0\n  while i < 2 {\n    print(next(i))\n    i += 1\n  }\n}";
    assert_eq!(run(source), "0\nred\n1\ngreen\n");
}

#[test]
fn an_enum_with_payloads_still_cannot_be_printed() {
    let source = "enum Shape { case circle(Int), empty }\nfunc main() {\n  print(Shape.empty)\n}";
    assert!(build_error(source).contains("cannot print"));
}

#[test]
fn print_does_not_break_a_loop_label_inside_an_enum_print() {
    let source = "enum Color { case red }\nfunc main() {\n  outer: for i in 0..<3 {\n    for j in 0..<3 {\n      print(Color.red)\n      if j == 1 { continue outer }\n    }\n  }\n}";
    assert_eq!(run(source), "red\nred\nred\nred\nred\nred\n");
}

#[test]
fn assertions_that_hold_let_the_program_go_on_and_do_not_evaluate_the_message() {
    let source = "func note() -> String {\n  print(\"evaluated\")\n  return \"message\"\n}\nfunc main() {\n  let n = 3\n  assert(n > 0)\n  assert(n == 3, note())\n  precondition(n < 10, \"too big\")\n  print(\"ok\")\n}";
    assert_eq!(run(source), "ok\n");
}

#[test]
fn a_failed_assertion_stops_the_program_and_writes_its_message_to_standard_error() {
    let source = "func main() {\n  let n = 7\n  print(\"before\")\n  assert(n < 5, \"n is \\(n)\")\n  print(\"after\")\n}";
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prog");
    build(source, &exe).unwrap();
    let output = Command::new(&exe).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "before\n");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Assertion failed: n is 7"), "{stderr}");
}

#[test]
fn a_failed_assertion_without_a_message_stops_the_program() {
    let source = "func main() {\n  precondition(1 > 2)\n  print(\"after\")\n}";
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prog");
    build(source, &exe).unwrap();
    let output = Command::new(&exe).output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Assertion failed")
    );
}

#[test]
fn precondition_failure_reports_its_message_and_traps() {
    let (stdout, stderr) =
        run_failing("func main() {\n  print(1)\n  preconditionFailure(\"boom\")\n  print(2)\n}");
    assert_eq!(stdout, "1\n");
    assert_eq!(stderr, "Fatal error: boom\n");
}

#[test]
fn precondition_failure_without_a_message_still_reports_itself() {
    let (_, stderr) = run_failing("func main() {\n  preconditionFailure()\n}");
    assert_eq!(stderr, "Fatal error\n");
}

#[test]
fn precondition_failure_ends_a_function_and_the_else_body_of_a_guard() {
    let source = "func double(_ x: Int?) -> Int {\n  guard let v = x else { preconditionFailure(\"no value\") }\n  return v * 2\n}\nfunc stop() -> Int { preconditionFailure(\"never\") }\nfunc main() {\n  print(double(4))\n}";
    assert_eq!(run(source), "8\n");
}
