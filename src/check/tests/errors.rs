use super::*;

fn failing(rest: &str) -> String {
    format!("{FAILING}{rest}")
}

#[test]
fn a_throwing_function_throws_and_is_called_with_try() {
    let funcs = check_all(&failing(
            "func f(_ n: Int) throws -> Int {\nif n < 0 { throw Oops.bad }\nreturn n\n}\nfunc g() throws -> Int {\nlet a = try f(1)\nreturn try f(a) + 1\n}\nfunc main() { }",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "g"));
}

#[test]
fn a_throwing_function_without_a_result_may_end_without_return() {
    let funcs = check_all(&failing(
            "func f() throws { throw Oops.worse(3) }\nfunc g() throws {\ntry f()\nprint(1)\n}\nfunc main() { }",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "g"));
}

#[test]
fn a_call_that_can_throw_needs_try() {
    let (line, message) = rejected_at(&failing(
        "func f() throws -> Int { return 1 }\nfunc g() throws -> Int {\nreturn f()\n}\nfunc main() { }",
    ));
    assert_eq!(line, 5);
    assert!(message.contains("try"), "{message}");
}

#[test]
fn throw_is_only_allowed_in_a_throwing_function() {
    let (line, _) = rejected_at(&failing("func f() {\nthrow Oops.bad\n}\nfunc main() { }"));
    assert_eq!(line, 4);
}

#[test]
fn a_thrown_value_must_conform_to_error() {
    let (_, message) = rejected_at("func f() throws {\nthrow 5\n}\nfunc main() { }");
    assert!(message.contains("Error"), "{message}");
}

#[test]
fn a_throwing_function_with_a_result_must_return_on_every_path() {
    let (line, _) = rejected_at(&failing(
        "func f(_ n: Int) throws -> Int {\nif n > 0 { return 1 }\n}\nfunc main() { }",
    ));
    assert_eq!(line, 3);
}

#[test]
fn try_cannot_appear_on_the_right_of_a_short_circuit_operator() {
    let (_, message) = rejected_at(&failing(
        "func f() throws -> Bool { return true }\nfunc g() throws -> Bool {\nreturn true && (try f())\n}\nfunc main() { }",
    ));
    assert!(message.contains("try"), "{message}");
}

fn risky(main_body: &str) -> String {
    failing(&format!("{RISKY}func main() {{\n{main_body}\n}}"))
}

#[test]
fn do_catch_handles_every_error_so_a_plain_function_may_use_try() {
    let funcs = check_all(&risky(
            "do {\nlet a = try f(1)\nprint(a)\n} catch Oops.worse(let n) {\nprint(n)\n} catch {\nprint(error is Oops)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn catch_may_bind_and_cast_the_error() {
    let funcs = check_all(&risky(
            "do {\nprint(try f(1))\n} catch let e as Oops {\nprint(1)\n} catch is Oops {\nprint(2)\n} catch let other {\nprint(3)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn a_catch_that_is_not_exhaustive_needs_a_throwing_function() {
    let (_, message) = rejected_at(&risky(
        "do {\nprint(try f(1))\n} catch Oops.bad {\nprint(1)\n}",
    ));
    assert!(message.contains("throw"), "{message}");
}

#[test]
fn a_catch_that_is_not_exhaustive_is_fine_in_a_throwing_function() {
    let funcs = check_all(&failing(
            "func g() throws {\ndo {\nprint(try f2(1))\n} catch Oops.bad {\nprint(1)\n}\n}\nfunc f2(_ n: Int) throws -> Int { return n }\nfunc main() { }",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "g"));
}

#[test]
fn break_inside_do_leaves_the_enclosing_loop() {
    let funcs = check_all(&risky(
        "while true {\ndo {\nprint(try f(1))\nbreak\n} catch {\ncontinue\n}\n}",
    ))
    .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn try_question_mark_gives_an_optional_and_try_bang_a_value() {
    let funcs = check_all(&risky(
        "let a: Int? = try? f(1)\nlet b: Int = try! f(2)\nprint(a == nil)\nprint(b)",
    ))
    .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn try_question_mark_does_not_nest_an_optional() {
    let funcs = check_all(&failing(
            "func g(_ n: Int) throws -> Int? { return n }\nfunc main() {\nlet a: Int? = try? g(1)\nprint(a == nil)\n}",
        ))
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

fn deferred_runs(src: &str, message: &str) -> usize {
    let funcs = check_all(src).unwrap();
    let body = format!("{:?}", funcs.iter().find(|f| f.name() == "main").unwrap());
    body.matches(&format!("Fatal error: {message}")).count()
}

#[test]
fn a_deferred_block_runs_at_the_end_of_its_scope() {
    let runs = deferred_runs(
        "func main() {\ndefer { fatalError(\"d\") }\nprint(1)\n}",
        "d",
    );
    assert_eq!(runs, 1);
}

#[test]
fn a_deferred_block_runs_before_every_return() {
    let runs = deferred_runs(
        "func f(_ c: Bool) -> Int {\ndefer { fatalError(\"d\") }\nif c { return 1 }\nreturn 2\n}\nfunc main() { }",
        "d",
    );
    assert_eq!(runs, 0, "main has none");
    let funcs = check_all(
            "func f(_ c: Bool) -> Int {\ndefer { fatalError(\"d\") }\nif c { return 1 }\nreturn 2\n}\nfunc main() { }",
        )
        .unwrap();
    let body = format!("{:?}", funcs.iter().find(|f| f.name() == "f").unwrap());
    assert_eq!(body.matches("Fatal error: d").count(), 2);
}

#[test]
fn deferred_blocks_run_in_reverse_order() {
    let funcs = check_all(
            "func main() {\ndefer { fatalError(\"first\") }\ndefer { fatalError(\"second\") }\nprint(1)\n}",
        )
        .unwrap();
    let body = format!("{funcs:?}");
    let first = body.find("Fatal error: first").unwrap();
    let second = body.find("Fatal error: second").unwrap();
    assert!(second < first);
}

#[test]
fn a_deferred_block_runs_when_break_or_continue_leaves_its_scope() {
    let runs = deferred_runs(
        "func main() {\nwhile true {\ndefer { fatalError(\"d\") }\nif 1 > 2 { continue }\nbreak\n}\n}",
        "d",
    );
    assert_eq!(runs, 2);
}

#[test]
fn a_deferred_block_runs_when_try_leaves_the_function() {
    let funcs = check_all(&failing(
            "func f() throws -> Int { return 1 }\nfunc g() throws -> Int {\ndefer { fatalError(\"d\") }\nreturn try f()\n}\nfunc main() { }",
        ))
        .unwrap();
    let body = format!("{:?}", funcs.iter().find(|f| f.name() == "g").unwrap());
    assert_eq!(body.matches("Fatal error: d").count(), 2);
}

#[test]
fn assert_and_precondition_take_a_condition_and_an_optional_message() {
    let funcs = check_all(
            "func main() {\nlet n = 3\nassert(n > 0)\nassert(n == 3, \"n was \\(n)\")\nprecondition(n < 10, \"too big\")\nprecondition(true)\n}",
        )
        .unwrap();
    assert!(funcs.iter().any(|f| f.name() == "main"));
}

#[test]
fn assert_checks_its_condition_and_stops_with_the_message() {
    let funcs = check_all("func main() {\nassert(1 > 2, \"nope\")\n}").unwrap();
    let text = format!("{funcs:?}");
    assert!(text.contains("FatalText"), "{text}");
}

#[test]
fn the_condition_of_assert_must_be_a_boolean_and_its_message_a_string() {
    let (line, message) = rejected_at("func main() {\nassert(1)\n}");
    assert_eq!(line, 2);
    assert!(message.contains("Bool"), "{message}");
    let (_, message) = rejected_at("func main() {\nassert(true, 5)\n}");
    assert!(message.contains("String"), "{message}");
    assert!(check_all("func main() {\nassert()\n}").is_err());
    assert!(check_all("func main() {\nassert(true, \"a\", \"b\")\n}").is_err());
}

#[test]
fn assert_is_a_statement_and_a_user_function_of_that_name_wins() {
    let (_, message) = rejected_at("func main() {\nlet a = assert(true)\n}");
    assert!(message.contains("statement"), "{message}");
    let funcs = check_all(
        "func assert(_ ok: Bool, _ code: Int) { print(code) }\nfunc main() {\nassert(true, 4)\n}",
    )
    .unwrap();
    assert!(!format!("{funcs:?}").contains("FatalText"));
}
