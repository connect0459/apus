use super::*;

#[test]
fn a_condition_list_mixes_expressions_bindings_and_patterns() {
    match body("if let a = x, case .some(let b) = y, a > b { }")[0].kind() {
        StmtKind::IfConds { conditions, .. } => {
            assert!(matches!(conditions[0], Condition::Let { .. }));
            assert!(matches!(conditions[1], Condition::Case { .. }));
            assert!(matches!(conditions[2], Condition::Expr(_)));
        }
        other => panic!("expected a condition list, got {other:?}"),
    }
    assert!(matches!(
        body("guard case .a = x else { return }")[0].kind(),
        StmtKind::GuardConds { .. }
    ));
    assert!(matches!(
        body("while case .a = x, n > 0 { }")[0].kind(),
        StmtKind::WhileConds { .. }
    ));
    assert!(matches!(
        body("if a, b { }")[0].kind(),
        StmtKind::IfConds { .. }
    ));
    assert!(matches!(body("if a { }")[0].kind(), StmtKind::If { .. }));
    assert!(matches!(
        body("guard let a = x else { return }")[0].kind(),
        StmtKind::GuardLet { .. }
    ));
}

#[test]
fn if_case_takes_a_pattern_an_equals_sign_and_a_subject() {
    let stmts = body("if case .circle(let r) = shape { use(r) } else { other() }");
    match stmts[0].kind() {
        StmtKind::IfCase {
            label: CaseLabel::Patterns(patterns),
            else_body,
            ..
        } => {
            assert_eq!(patterns.len(), 1);
            assert!(else_body.is_some());
        }
        other => panic!("expected an if case, got {other:?}"),
    }
    assert!(matches!(
        body("if case (0, let y) = t { }")[0].kind(),
        StmtKind::IfCase {
            label: CaseLabel::Tuples(_),
            ..
        }
    ));
    assert!(matches!(
        body("if case 1...5 = n { }")[0].kind(),
        StmtKind::IfCase {
            label: CaseLabel::Values(_),
            ..
        }
    ));
}

#[test]
fn if_var_and_while_var_bind_a_mutable_name() {
    let stmts = body("if var v = x { }\nwhile var w = y { }");
    assert!(matches!(
        stmts[0].kind(),
        StmtKind::IfLet { mutable: true, .. }
    ));
    assert!(matches!(
        stmts[1].kind(),
        StmtKind::WhileLet { mutable: true, .. }
    ));
    let lets = body("if let v = x { }\nwhile let w = y { }");
    assert!(matches!(
        lets[0].kind(),
        StmtKind::IfLet { mutable: false, .. }
    ));
    assert!(matches!(
        lets[1].kind(),
        StmtKind::WhileLet { mutable: false, .. }
    ));
}

#[test]
fn guard_takes_a_condition_or_a_binding_and_an_else_body() {
    let stmts = body(
        "guard x > 0 else { return }\nguard let v = y else { return }\nguard var w = z else { return }",
    );
    assert!(matches!(stmts[0].kind(), StmtKind::Guard { .. }));
    assert!(matches!(
        stmts[1].kind(),
        StmtKind::GuardLet { mutable: false, .. }
    ));
    assert!(matches!(
        stmts[2].kind(),
        StmtKind::GuardLet { mutable: true, .. }
    ));
}

#[test]
fn guard_needs_an_else_body() {
    assert!(try_parse("func f() { guard x > 0 { } }").is_err());
}

#[test]
fn a_function_may_declare_that_it_throws() {
    assert!(func("func f() throws -> Int { return 1 }").is_throwing());
    assert!(!func("func f() -> Int { return 1 }").is_throwing());
    assert!(func("func f() throws { }").is_throwing());
}

#[test]
fn rethrows_and_a_throwing_initializer_are_rejected_with_a_message() {
    assert!(try_parse("func f() rethrows { }").is_err());
    assert!(try_parse("struct S { init() throws { } }").is_err());
}

#[test]
fn try_covers_the_expression_to_its_right() {
    assert_eq!(
        expr("try f() + 1"),
        ex(ExprKind::Try {
            kind: TryKind::Propagate,
            expr: Box::new(bin(
                BinOp::Add,
                ex(ExprKind::Call {
                    callee: "f".to_string(),
                    args: Vec::new()
                }),
                int(1)
            )),
        })
    );
}

#[test]
fn try_may_be_optional_or_forced() {
    let kind = |src: &str| match expr(src).kind() {
        ExprKind::Try { kind, .. } => *kind,
        other => panic!("expected try, got {other:?}"),
    };
    assert_eq!(kind("try? f()"), TryKind::Optional);
    assert_eq!(kind("try! f()"), TryKind::Force);
    assert_eq!(kind("try f()"), TryKind::Propagate);
}

#[test]
fn throw_takes_an_expression() {
    assert_eq!(
        body("throw E.bad"),
        vec![st(StmtKind::Throw(member(id("E"), "bad")))]
    );
}

#[test]
fn defer_holds_a_block() {
    let found = body("defer { a = 1 }");
    assert!(matches!(found[0].kind(), StmtKind::Defer(inner) if inner.len() == 1));
}

#[test]
fn a_do_statement_lists_its_catch_clauses() {
    let found = body(
        "do { f() } catch E.bad(let n) { a = n } catch let e as F { } catch is G { } catch let e { } catch { }",
    );
    let StmtKind::Do { body, catches } = found[0].kind() else {
        panic!("expected do");
    };
    assert_eq!(body.len(), 1);
    let kinds: Vec<&CatchKind> = catches.iter().map(Catch::kind).collect();
    assert!(matches!(kinds[0], CatchKind::Case(_)));
    assert!(matches!(kinds[1], CatchKind::Is(_, Some(name)) if name == "e"));
    assert!(matches!(kinds[2], CatchKind::Is(_, None)));
    assert!(matches!(kinds[3], CatchKind::All(Some(_))));
    assert!(matches!(kinds[4], CatchKind::All(None)));
}

#[test]
fn a_do_statement_may_have_no_catch_clause() {
    let found = body("do { f() }");
    assert!(matches!(found[0].kind(), StmtKind::Do { catches, .. } if catches.is_empty()));
}

#[test]
fn a_case_may_test_a_type_or_bind_a_value_cast_to_a_type() {
    let found = body(
        "switch x {\ncase is A, is B: f()\ncase let a as C: f()\ncase var d as D: f()\ndefault: f()\n}",
    );
    let StmtKind::Switch { cases, .. } = found[0].kind() else {
        panic!("expected a switch");
    };
    let types = |at: usize| match cases[at].label() {
        CaseLabel::Types(found) => found.clone(),
        other => panic!("expected types, got {other:?}"),
    };
    assert_eq!(types(0).len(), 2);
    assert_eq!(types(0)[1].ty(), &TypeRef::from("B"));
    assert_eq!(types(1)[0].binding(), Some(("a", false)));
    assert_eq!(types(2)[0].binding(), Some(("d", true)));
}

#[test]
fn a_pattern_may_bind_a_payload_with_var() {
    let found = body(
        "switch x {\ncase .some(var v): f()\ncase .pair(let a, var b): f()\ncase var .triple(a, b, c): f()\ndefault: f()\n}",
    );
    let StmtKind::Switch { cases, .. } = found[0].kind() else {
        panic!("expected a switch");
    };
    let pattern = |at: usize| match cases[at].label() {
        CaseLabel::Patterns(found) => found[0].clone(),
        other => panic!("expected patterns, got {other:?}"),
    };
    assert!(pattern(0).is_mutable(0));
    assert!(!pattern(1).is_mutable(0) && pattern(1).is_mutable(1));
    assert!((0..3).all(|i| pattern(2).is_mutable(i)));
}

#[test]
fn if_case_may_test_a_type() {
    let found = body("if case is A = x { f() }\nif case let a as B = x { f() }");
    assert!(matches!(
        found[0].kind(),
        StmtKind::IfCase {
            label: CaseLabel::Types(_),
            ..
        } | StmtKind::IfConds { .. }
    ));
}

#[test]
fn if_chains_nest_else_if_inside_the_else_branch() {
    let stmts = body("if a { return 1 } else if b { return 2 } else { return 3 }");
    let StmtKind::If {
        else_body: Some(outer_else),
        ..
    } = stmts[0].kind()
    else {
        panic!("expected an if with else");
    };
    let StmtKind::If {
        else_body: Some(inner_else),
        ..
    } = outer_else[0].kind()
    else {
        panic!("expected a nested if with else");
    };
    assert_eq!(inner_else, &vec![st(StmtKind::Return(Some(int(3))))]);
}

#[test]
fn while_loops_take_a_condition_and_a_body() {
    assert_eq!(
        body("while a < 3 { a += 1 }"),
        vec![st(StmtKind::While {
            cond: bin(BinOp::Lt, id("a"), int(3)),
            body: vec![assign(id("a"), Some(BinOp::Add), int(1))],
        })]
    );
}

#[test]
fn for_loops_iterate_a_variable_over_a_range() {
    assert_eq!(
        body("for k in 0..<3 { }"),
        vec![st(StmtKind::For {
            var: "k".to_string(),
            iter: range(int(0), int(3), false),
            body: vec![],
        })]
    );
}

#[test]
fn return_takes_a_value_only_when_one_follows_on_the_same_line() {
    assert_eq!(body("return"), vec![st(StmtKind::Return(None))]);
    assert_eq!(
        body("return\n1"),
        vec![st(StmtKind::Return(None)), st(StmtKind::Expr(int(1)))]
    );
    assert_eq!(body("return 1"), vec![st(StmtKind::Return(Some(int(1))))]);
}

#[test]
fn break_and_continue_take_a_label_only_when_one_follows_on_the_same_line() {
    assert_eq!(body("break"), vec![st(StmtKind::Break(None))]);
    assert_eq!(body("continue"), vec![st(StmtKind::Continue(None))]);
    assert_eq!(
        body("break outer"),
        vec![st(StmtKind::Break(Some("outer".to_string())))]
    );
    assert_eq!(
        body("continue outer"),
        vec![st(StmtKind::Continue(Some("outer".to_string())))]
    );
    assert_eq!(
        body("break\nouter"),
        vec![st(StmtKind::Break(None)), st(StmtKind::Expr(id("outer")))]
    );
}

#[test]
fn a_label_names_the_loop_or_switch_that_follows_it() {
    assert_eq!(
        body("outer: while true { }"),
        vec![st(StmtKind::Labeled {
            label: "outer".to_string(),
            stmt: Box::new(st(StmtKind::While {
                cond: ex(ExprKind::Bool(true)),
                body: vec![],
            })),
        })]
    );
    assert_eq!(
        body("outer: for k in 0..<3 { }"),
        vec![st(StmtKind::Labeled {
            label: "outer".to_string(),
            stmt: Box::new(st(StmtKind::For {
                var: "k".to_string(),
                iter: range(int(0), int(3), false),
                body: vec![],
            })),
        })]
    );
}

#[test]
fn a_label_must_precede_a_loop_or_a_switch() {
    assert!(
        try_parse("func f() { outer: return }")
            .unwrap_err()
            .message()
            .contains("label")
    );
}

#[test]
fn statements_are_separated_by_newlines_or_semicolons() {
    assert_eq!(body("a = 1; b = 2\nc = 3").len(), 3);
}

#[test]
fn two_statements_on_one_line_need_a_separator() {
    assert!(try_parse("func f() { a = 1 b = 2 }").is_err());
}

#[test]
fn an_expression_ends_at_the_end_of_its_line() {
    assert_eq!(
        body("let a = 1\n-2"),
        vec![
            declare("a", false, None, Some(int(1))),
            st(StmtKind::Expr(unary(UnaryOp::Neg, int(2)))),
        ]
    );
}

fn parse_on_a_large_stack(src: String) -> Result<(), ParseError> {
    crate::limits::run_with_large_stack(move || try_parse(&src).map(|_| ()))
        .expect("the parser thread starts")
}

#[test]
fn nested_parentheses_are_limited_like_swift_structure_nesting() {
    let nested = |depth: usize| {
        format!(
            "func f() {{ let x = {}1{} }}",
            "(".repeat(depth),
            ")".repeat(depth)
        )
    };
    assert!(parse_on_a_large_stack(nested(200)).is_ok());
    let error = parse_on_a_large_stack(nested(300)).unwrap_err();
    assert!(
        error
            .message()
            .contains("structure nesting level exceeded maximum of 256"),
        "{}",
        error.message()
    );
}

#[test]
fn nested_blocks_are_limited_like_swift_structure_nesting() {
    let nested = |depth: usize| {
        format!(
            "func f() {{ {}{} }}",
            "if true { ".repeat(depth),
            "}".repeat(depth)
        )
    };
    assert!(parse_on_a_large_stack(nested(200)).is_ok());
    let error = parse_on_a_large_stack(nested(300)).unwrap_err();
    assert!(error.message().contains("structure nesting level"));
}

#[test]
fn a_chain_of_prefix_operators_counts_as_nesting() {
    let source = format!("func f() {{ let x = {}1 }}", "- ".repeat(300));
    let error = parse_on_a_large_stack(source).unwrap_err();
    assert!(error.message().contains("structure nesting level"));
}

#[test]
fn a_long_chain_of_operators_is_accepted_up_to_the_depth_limit() {
    let chain = |terms: usize| format!("func f() {{ let x = {} }}", vec!["1"; terms].join(" + "));
    assert!(parse_on_a_large_stack(chain(7000)).is_ok());
    let error = parse_on_a_large_stack(chain(9000)).unwrap_err();
    assert!(
        error
            .message()
            .contains("nesting depth exceeded the maximum of 8000"),
        "{}",
        error.message()
    );
}

#[test]
fn a_long_chain_of_member_accesses_counts_toward_the_depth_limit() {
    let chain = |links: usize| format!("func f() {{ let x = a{} }}", ".b".repeat(links));
    assert!(parse_on_a_large_stack(chain(7000)).is_ok());
    assert!(parse_on_a_large_stack(chain(9000)).is_err());
}

#[test]
fn a_long_else_if_chain_counts_toward_the_depth_limit() {
    let chain = |links: usize| {
        format!(
            "func f() {{ if a {{ }}{} }}",
            " else if a { }".repeat(links)
        )
    };
    assert!(parse_on_a_large_stack(chain(7000)).is_ok());
    assert!(parse_on_a_large_stack(chain(9000)).is_err());
}

#[test]
fn a_switch_with_very_many_cases_counts_toward_the_depth_limit() {
    let cases = |count: usize| {
        let mut body = String::new();
        for n in 0..count {
            body.push_str(&format!("case {n}: break\n"));
        }
        format!("func f() {{ switch a {{\n{body}default: break\n}} }}")
    };
    assert!(parse_on_a_large_stack(cases(7000)).is_ok());
    assert!(parse_on_a_large_stack(cases(9000)).is_err());
}

#[test]
fn a_statement_deep_in_blocks_adds_its_expression_depth_to_the_block_depth() {
    let source = format!(
        "func f() {{ {}let x = {}{} }}",
        "if true { ".repeat(200),
        vec!["1"; 7900].join(" + "),
        "}".repeat(200)
    );
    assert!(parse_on_a_large_stack(source).is_err());
}

#[test]
fn tokens_after_the_closing_brace_are_rejected() {
    let mut tokens = lex("func f() { }").unwrap();
    tokens.extend(lex("x").unwrap());
    assert!(parse_item(&tokens).is_err());
}

#[test]
fn errors_report_the_line_of_the_offending_token() {
    let err = try_parse("func f() {\n  let a = \n  )\n}").unwrap_err();
    assert_eq!(err.line(), 3);
}

#[test]
fn a_block_without_its_closing_brace_is_an_error() {
    assert!(try_parse("func f() { let a = 1").is_err());
}

#[test]
fn statements_remember_the_line_they_start_on() {
    let lines: Vec<u32> = body("a = 1\n\nb = 2").iter().map(Stmt::line).collect();
    assert_eq!(lines, vec![2, 4]);
}

#[test]
fn a_case_may_list_literals_and_ranges() {
    let stmts = body(
        "switch n {\ncase 1, -2:\nprint(1)\ncase 3...5, 6..<8:\nprint(2)\ncase \"a\":\nprint(3)\ncase true:\nprint(4)\ndefault:\nprint(5)\n}",
    );
    let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
        panic!("expected a switch");
    };
    assert_eq!(
        *cases[0].label(),
        CaseLabel::Values(vec![int(1), unary(UnaryOp::Neg, int(2))])
    );
    assert_eq!(
        *cases[1].label(),
        CaseLabel::Values(vec![
            range(int(3), int(5), true),
            range(int(6), int(8), false)
        ])
    );
    assert_eq!(
        *cases[2].label(),
        CaseLabel::Values(vec![ex(ExprKind::Str("a".to_string()))])
    );
    assert_eq!(
        *cases[3].label(),
        CaseLabel::Values(vec![ex(ExprKind::Bool(true))])
    );
}

#[test]
fn a_switch_has_case_labels_a_default_and_bodies() {
    let stmts = body("switch c {\ncase .red, Color.green:\nprint(1)\ndefault:\nprint(2)\n}");
    let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
        panic!("expected a switch");
    };
    assert_eq!(cases.len(), 2);
    assert_eq!(
        *cases[0].label(),
        CaseLabel::Patterns(vec![
            Pattern::new(None, "red".into(), None),
            Pattern::new(Some("Color".into()), "green".into(), None),
        ])
    );
    assert_eq!(cases[0].body().len(), 1);
    assert_eq!(*cases[1].label(), CaseLabel::Default);
}

#[test]
fn a_switch_case_may_have_an_empty_body() {
    let stmts = body("switch c {\ncase .red:\ndefault:\n}");
    let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
        panic!("expected a switch");
    };
    assert!(cases[0].body().is_empty());
}

#[test]
fn a_statement_directly_in_a_switch_body_is_an_error() {
    assert!(try_parse("func f() { switch c { print(1) } }").is_err());
}

#[test]
fn a_case_may_be_nil_and_a_payload_may_hold_nil_or_a_nested_case() {
    let stmts = body(
        "switch y {\ncase nil:\nprint(1)\ncase .some(nil):\nprint(2)\ncase .some(.some(let v)):\nprint(v)\ndefault:\nprint(4)\n}",
    );
    let StmtKind::Switch { cases, .. } = stmts[0].kind() else {
        panic!("expected a switch");
    };
    assert_eq!(
        *cases[0].label(),
        CaseLabel::Patterns(vec![Pattern::new(None, "none".into(), None)])
    );
    let CaseLabel::Patterns(second) = cases[1].label() else {
        panic!("expected patterns");
    };
    assert_eq!(second[0].nested(0), Some(&NestedPattern::Nil));
    let CaseLabel::Patterns(third) = cases[2].label() else {
        panic!("expected patterns");
    };
    let Some(NestedPattern::Case(inner)) = third[0].nested(0) else {
        panic!("expected a nested case");
    };
    assert_eq!(inner.case(), "some");
    assert_eq!(third[0].bound_names(), vec!["v"]);
}
