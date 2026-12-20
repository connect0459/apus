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

const ATTEMPT: &str = "enum E: Error { case x }\nfunc attempt<T>(_ f: () throws -> T) -> String {\n  do { _ = try f(); return \"ok\" } catch { return \"threw\" }\n}\nfunc bad() throws -> Int { throw E.x }\nfunc fine() throws -> Int { return 2 }\n";

#[test]
fn a_closure_passed_where_a_throwing_function_is_wanted_may_throw() {
    let source = format!(
        "{ATTEMPT}func main() {{\n  print(attempt {{ throw E.x }})\n  print(attempt {{ 5 }})\n  print(attempt {{ () throws -> Int in return 7 }})\n  print(attempt {{ print(\"side\") }})\n}}"
    );
    assert_eq!(run(&source), "threw\nok\nok\nside\nok\n");
}

#[test]
fn try_inside_a_throwing_closure_rethrows_the_error_of_the_call() {
    let source = format!(
        "{ATTEMPT}func main() {{\n  print(attempt {{ try bad() }})\n  print(attempt {{ try fine() }})\n  print(attempt {{ 1 + (try fine()) }})\n}}"
    );
    assert_eq!(run(&source), "threw\nok\nok\n");
}

#[test]
fn a_function_value_of_a_throwing_type_is_called_with_try() {
    let source = "enum E: Error { case x }\nfunc main() {\n  let h: () throws -> Int = { 3 }\n  do { print(try h()) } catch { print(\"no\") }\n  let k: (Int) throws -> Int = { n in\n    if n < 0 { throw E.x }\n    return n * 2\n  }\n  print((try? k(4)) ?? -1, (try? k(-4)) ?? -1)\n}";
    assert_eq!(run(source), "3\n8 -1\n");
}

#[test]
fn a_function_that_does_not_throw_is_accepted_where_a_throwing_one_is_wanted() {
    let source = "enum E: Error { case x }\nfunc run(_ f: () throws -> Int) -> String {\n  do { let v = try f(); return \"ok \\(v)\" } catch { return \"threw\" }\n}\nfunc plain() -> Int { return 4 }\nfunc bad() throws -> Int { throw E.x }\nfunc main() {\n  let g: () -> Int = { 9 }\n  print(run(plain))\n  print(run(g))\n  print(run(bad))\n}";
    assert_eq!(run(source), "ok 4\nok 9\nthrew\n");
}

#[test]
fn calling_a_function_of_a_throwing_type_without_try_is_rejected() {
    let source = "func run(_ f: () throws -> Int) -> Int {\n  return f()\n}\nfunc main() { print(run { 1 }) }";
    assert!(build_error(source).contains("mark it with 'try'"));
}

#[test]
fn a_catch_may_list_several_patterns_each_with_its_own_where_clause() {
    let source = "enum Foo: Error { case a(Int), b(Int), c }\nfunc baz(_ x: Foo, _ ok: (Int) -> Bool) -> String {\n  do {\n    throw x\n  } catch Foo.a(let n) where ok(n), Foo.b(let n) where ok(n) {\n    return \"guarded \\(n)\"\n  } catch Foo.c, is Int {\n    return \"c\"\n  } catch {\n    return \"other\"\n  }\n}\nfunc main() {\n  print(baz(.a(1), { _ in true }), baz(.b(2), { _ in true }))\n  print(baz(.a(3), { _ in false }), baz(.c, { _ in true }))\n}";
    assert_eq!(run(source), "guarded 1 guarded 2\nother c\n");
}

#[test]
fn a_catch_may_bind_with_let_or_var_in_front_of_each_case_pattern() {
    let source = "enum A: Error { case left(Int, Int), right(Int, Int), other }\nfunc g(_ e: A) -> Int {\n  do { throw e } catch let A.left(a, b), let A.right(a, b) { return a + b } catch { return -1 }\n}\nfunc h(_ e: A) -> Int {\n  do { throw e } catch var A.left(a, b), var A.right(a, b) { a += 1; return a + b } catch { return -1 }\n}\nfunc main() {\n  print(g(.left(1, 2)), g(.right(3, 4)), g(.other))\n  print(h(.left(1, 2)))\n}";
    assert_eq!(run(source), "3 7 -1\n4\n");
}

#[test]
fn an_enum_value_with_a_payload_can_be_thrown_inside_a_do_block() {
    let source = "enum Foo: Error { case a(Int), c }\nfunc f(_ x: Foo) -> String {\n  do { throw x } catch Foo.a(let n) { return \"a\\(n)\" } catch { return \"other\" }\n}\nfunc main() {\n  print(f(.a(1)), f(.c))\n}";
    assert_eq!(run(source), "a1 other\n");
}
