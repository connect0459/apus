use super::*;

pub(super) const FAILURES: &str = "enum Oops: Error {\n  case bad\n  case worse(Int)\n}\n";

#[test]
fn a_throwing_function_returns_its_value_when_nothing_is_thrown() {
    let source = format!(
        "{FAILURES}func half(_ n: Int) throws -> Int {{\n  if n % 2 != 0 {{ throw Oops.worse(n) }}\n  return n / 2\n}}\nfunc quarter(_ n: Int) throws -> Int {{\n  let h = try half(n)\n  return try half(h)\n}}\nfunc report() throws {{\n  print(try quarter(8))\n  print(try quarter(8) + 100)\n}}\nfunc main() {{\n  print(1)\n}}"
    );
    assert_eq!(run(&source), "1\n");
}

pub(super) fn risky_program(main_body: &str) -> String {
    format!(
        "{FAILURES}func half(_ n: Int) throws -> Int {{\n  if n % 2 != 0 {{ throw Oops.worse(n) }}\n  return n / 2\n}}\nfunc main() {{\n{main_body}\n}}"
    )
}

#[test]
fn catch_runs_for_the_error_that_a_call_threw() {
    let source = risky_program(
        "  do {\n    print(try half(8))\n    print(try half(7))\n    print(0)\n  } catch Oops.worse(let n) {\n    print(n * 10)\n  } catch {\n    print(-1)\n  }",
    );
    assert_eq!(run(&source), "4\n70\n");
}

#[test]
fn a_catch_may_cast_the_error_or_take_any_error() {
    let source = risky_program(
        "  do {\n    try half(3)\n  } catch let e as Oops {\n    print(1)\n  } catch {\n    print(2)\n  }\n  do {\n    try half(5)\n  } catch is Oops {\n    print(3)\n  }\n",
    );
    let message = build_error(&source);
    assert!(message.contains("throw"), "{message}");
}

#[test]
fn try_question_mark_gives_nil_for_a_thrown_error() {
    let source = risky_program(
        "  let a = try? half(8)\n  let b = try? half(7)\n  print(a ?? -1)\n  print(b ?? -1)",
    );
    assert_eq!(run(&source), "4\n-1\n");
}

#[test]
fn try_bang_stops_the_program_when_an_error_is_thrown() {
    let source = risky_program("  print(try! half(8))\n  print(try! half(7))\n  print(0)");
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prog");
    build(&source, &exe).unwrap();
    let output = Command::new(&exe).output().unwrap();
    assert!(!output.status.success());
}

#[test]
fn an_error_that_a_catch_does_not_match_goes_to_the_caller() {
    let source = format!(
        "{FAILURES}func half(_ n: Int) throws -> Int {{\n  if n % 2 != 0 {{ throw Oops.worse(n) }}\n  return n / 2\n}}\nfunc outer(_ n: Int) throws -> Int {{\n  do {{\n    return try half(n)\n  }} catch Oops.bad {{\n    return -1\n  }}\n}}\nfunc main() {{\n  do {{\n    print(try outer(8))\n    print(try outer(7))\n  }} catch Oops.worse(let n) {{\n    print(n)\n  }} catch {{\n    print(-2)\n  }}\n}}"
    );
    assert_eq!(run(&source), "4\n7\n");
}

#[test]
fn deferred_blocks_run_when_the_scope_ends_in_reverse_order() {
    let source = "func work(_ n: Int) -> Int {\n  defer { print(100) }\n  defer { print(200) }\n  if n > 0 { return n }\n  print(0)\n  return -1\n}\nfunc main() {\n  print(work(5))\n  print(work(0))\n}";
    assert_eq!(run(source), "200\n100\n5\n0\n200\n100\n-1\n");
}

#[test]
fn a_deferred_block_runs_for_every_pass_of_a_loop_body() {
    let source = "func main() {\n  var i = 0\n  while i < 3 {\n    defer { i += 1 }\n    if i == 1 { continue }\n    print(i)\n  }\n}";
    assert_eq!(run(source), "0\n2\n");
}

#[test]
fn a_deferred_block_runs_when_an_error_leaves_the_function() {
    let source = format!(
        "{FAILURES}func work(_ n: Int) throws -> Int {{\n  defer {{ print(9) }}\n  if n < 0 {{ throw Oops.bad }}\n  return n\n}}\nfunc main() {{\n  do {{\n    print(try work(1))\n    print(try work(-1))\n  }} catch {{\n    print(-1)\n  }}\n}}"
    );
    assert_eq!(run(&source), "9\n1\n9\n-1\n");
}

pub(super) const WHERE_CATCH: &str = "enum Fail: Error {\n  case code(Int, String)\n  case plain\n}\nfunc fail(_ n: Int) throws {\n  throw Fail.code(n, \"x\")\n}\n";

#[test]
fn a_catch_pattern_may_name_its_error_type_with_as() {
    let source = format!(
        "{WHERE_CATCH}do {{\n  try fail(2)\n}} catch .code(let n, _) as Fail {{\n  print(n)\n}} catch {{\n  print(-1)\n}}"
    );
    assert_eq!(run(&source), "2\n");
}

#[test]
fn a_where_clause_on_a_catch_pattern_selects_the_clause_that_runs() {
    let source = format!(
        "{WHERE_CATCH}func attempt(_ n: Int) {{\n  do {{\n    try fail(n)\n  }} catch .code(let k, _) as Fail where k == 2 {{\n    print(\"two\")\n  }} catch .code(let k, _) as Fail where k > 5 {{\n    print(\"big\")\n  }} catch {{\n    print(\"other\")\n  }}\n}}\nattempt(2)\nattempt(9)\nattempt(3)"
    );
    assert_eq!(run(&source), "two\nbig\nother\n");
}

#[test]
fn a_where_clause_follows_a_cast_or_a_type_test_in_a_catch() {
    let source = format!(
        "{WHERE_CATCH}func attempt(_ n: Int) {{\n  do {{\n    try fail(n)\n  }} catch let e as Fail where n == 1 {{\n    print(\"cast\")\n  }} catch is Fail where n == 2 {{\n    print(\"is\")\n  }} catch {{\n    print(\"other\")\n  }}\n}}\nattempt(1)\nattempt(2)\nattempt(3)"
    );
    assert_eq!(run(&source), "cast\nis\nother\n");
}

#[test]
fn a_where_clause_on_a_catch_without_a_pattern_is_rejected() {
    let message = build_error(&format!(
        "{WHERE_CATCH}func main() {{\n  do {{\n    try fail(1)\n  }} catch where true {{\n  }}\n}}"
    ));
    assert!(message.contains("where"), "{message}");
}

#[test]
fn a_collection_literal_may_end_with_a_comma() {
    assert_eq!(
        run(
            "let a = [\n  1,\n  2,\n]\nlet d = [\"x\": 1, \"y\": 2,]\nprint(a.count)\nprint(d.count)"
        ),
        "2\n2\n"
    );
}

#[test]
fn a_try_at_the_top_level_runs_a_call_that_does_not_throw() {
    assert_eq!(
        run(
            "enum E: Error {\n  case bad\n}\nfunc half(_ n: Int) throws -> Int {\n  if n % 2 != 0 { throw E.bad }\n  return n / 2\n}\nprint(try half(8))\ntry half(2)"
        ),
        "4\n"
    );
}

#[test]
fn an_error_that_reaches_the_top_level_stops_the_program() {
    run_expecting_a_crash(
        "enum E: Error {\n  case bad\n}\nfunc half(_ n: Int) throws -> Int {\n  if n % 2 != 0 { throw E.bad }\n  return n / 2\n}\nprint(try half(7))",
    );
}

#[test]
fn a_do_block_at_the_top_level_catches_what_a_call_throws() {
    assert_eq!(
        run(
            "enum E: Error {\n  case bad\n}\nfunc half(_ n: Int) throws -> Int {\n  if n % 2 != 0 { throw E.bad }\n  return n / 2\n}\ndo {\n  print(try half(7))\n} catch {\n  print(\"caught\")\n}"
        ),
        "caught\n"
    );
}
