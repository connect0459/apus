use super::*;

#[test]
fn a_closure_lists_its_parameters_before_in() {
    let e = expr("{ a, b in a + b }");
    let closure = closure_of(&e);
    let names: Vec<&str> = closure
        .params()
        .map(|p| p.iter().map(ClosureParam::name).collect())
        .unwrap_or_default();
    assert_eq!(names, vec!["a", "b"]);
    assert_eq!(closure.body().len(), 1);
}

#[test]
fn a_closure_may_annotate_its_parameters_and_result() {
    let e = expr("{ (a: Int, b: Int) -> Int in a + b }");
    let closure = closure_of(&e);
    let params = closure.params().unwrap();
    assert_eq!(params[0].ty(), Some(&TypeRef::from("Int")));
    assert_eq!(closure.ret(), Some(&TypeRef::from("Int")));
}

#[test]
fn a_closure_without_in_has_no_parameter_list_and_dollar_names_are_identifiers() {
    let e = expr("{ $0 + $1 }");
    let closure = closure_of(&e);
    assert!(closure.params().is_none());
    assert_eq!(
        closure.body()[0].kind(),
        &StmtKind::Expr(ex(ExprKind::Binary {
            op: BinOp::Add,
            lhs: Box::new(ex(ExprKind::Ident("$0".to_string()))),
            rhs: Box::new(ex(ExprKind::Ident("$1".to_string()))),
        }))
    );
}

#[test]
fn a_closure_after_a_call_or_a_member_is_its_last_argument() {
    match expr("xs.map { $0 }").kind() {
        ExprKind::MemberCall { name, args, .. } => {
            assert_eq!(name, "map");
            assert_eq!(args.len(), 1);
        }
        other => panic!("{other:?}"),
    }
    match expr("apply(1) { $0 }").kind() {
        ExprKind::Call { callee, args } => {
            assert_eq!(callee, "apply");
            assert_eq!(args.len(), 2);
        }
        other => panic!("{other:?}"),
    }
    match expr("run { }").kind() {
        ExprKind::Call { args, .. } => assert_eq!(args.len(), 1),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_brace_after_a_condition_opens_the_body_and_not_a_closure() {
    let stmts = body(
        "if ready { go() }\nwhile ready { stop() }\nfor x in xs { use(x) }\nguard ready else { return }",
    );
    assert_eq!(stmts.len(), 4);
    assert!(matches!(stmts[0].kind(), StmtKind::If { .. }));
    assert!(matches!(stmts[2].kind(), StmtKind::For { .. }));
}

#[test]
fn a_function_type_names_its_parameters_and_result() {
    let f = func("func f(a: (Int, String) -> Bool, b: () -> Void) {\n}");
    assert_eq!(
        f.params()[0].ty(),
        &TypeRef::new(
            "->".to_string(),
            vec![
                TypeRef::from("Int"),
                TypeRef::from("String"),
                TypeRef::from("Bool")
            ]
        )
    );
    assert_eq!(
        f.params()[1].ty(),
        &TypeRef::new("->".to_string(), vec![TypeRef::from("Void")])
    );
}

#[test]
fn a_function_may_be_declared_inside_a_body() {
    let stmts = body("func add(_ a: Int) -> Int { return a + 1 }\nlet x = add(2)");
    assert!(matches!(stmts[0].kind(), StmtKind::LocalFunc(_)));
    assert_eq!(stmts.len(), 2);
}

#[test]
fn a_dictionary_literal_lists_key_value_pairs() {
    assert_eq!(
        expr("[1: 2, 3: 4]"),
        ex(ExprKind::DictLiteral(vec![
            (int(1), int(2)),
            (int(3), int(4))
        ]))
    );
    assert_eq!(expr("[:]"), ex(ExprKind::DictLiteral(Vec::new())));
}

#[test]
fn a_dictionary_type_names_its_key_and_value() {
    let f = func("func f(a: [String: Int], b: [Int: [Int]]) {\n}");
    let array = |inner: TypeRef| TypeRef::new("Array".to_string(), vec![inner]);
    let dict = |k: TypeRef, v: TypeRef| TypeRef::new("Dictionary".to_string(), vec![k, v]);
    assert_eq!(
        f.params()[0].ty(),
        &dict(TypeRef::from("String"), TypeRef::from("Int"))
    );
    assert_eq!(
        f.params()[1].ty(),
        &dict(TypeRef::from("Int"), array(TypeRef::from("Int")))
    );
}

#[test]
fn a_for_loop_may_name_the_key_and_the_value() {
    assert_eq!(
        body("for (k, v) in d { }"),
        vec![st(StmtKind::ForPair {
            key: "k".to_string(),
            value: "v".to_string(),
            iter: ex(ExprKind::Ident("d".to_string())),
            body: vec![],
        })]
    );
}

#[test]
fn an_array_literal_lists_its_elements() {
    assert_eq!(
        expr("[1, 2, 3]"),
        ex(ExprKind::ArrayLiteral(vec![int(1), int(2), int(3)]))
    );
    assert_eq!(expr("[]"), ex(ExprKind::ArrayLiteral(Vec::new())));
}

#[test]
fn a_subscript_indexes_the_expression_before_it_on_the_same_line() {
    assert_eq!(
        expr("a[1 + 2]"),
        ex(ExprKind::Index {
            base: Box::new(ex(ExprKind::Ident("a".to_string()))),
            index: Box::new(ex(ExprKind::Binary {
                op: BinOp::Add,
                lhs: Box::new(int(1)),
                rhs: Box::new(int(2)),
            })),
        })
    );
}

#[test]
fn a_bracket_on_the_next_line_starts_a_new_array_literal() {
    let stmts = body("let a = b\n[1]");
    assert_eq!(stmts.len(), 2);
}

#[test]
fn an_array_type_in_brackets_means_array_of_its_element() {
    let f = func("func f(a: [Int], b: [[String]]) -> [Bool] {\n}");
    assert_eq!(
        f.params()[0].ty(),
        &TypeRef::new("Array".to_string(), vec![TypeRef::from("Int")])
    );
    assert_eq!(
        f.params()[1].ty(),
        &TypeRef::new(
            "Array".to_string(),
            vec![TypeRef::new(
                "Array".to_string(),
                vec![TypeRef::from("String")]
            )]
        )
    );
    assert_eq!(
        f.ret(),
        Some(&TypeRef::new(
            "Array".to_string(),
            vec![TypeRef::from("Bool")]
        ))
    );
}

#[test]
fn an_optional_array_and_an_array_of_optionals_are_both_written() {
    let f = func("func f(a: [Int]?, b: [Int?]) {\n}");
    let array = |inner: TypeRef| TypeRef::new("Array".to_string(), vec![inner]);
    let optional = |inner: TypeRef| TypeRef::new("Optional".to_string(), vec![inner]);
    assert_eq!(f.params()[0].ty(), &optional(array(TypeRef::from("Int"))));
    assert_eq!(f.params()[1].ty(), &array(optional(TypeRef::from("Int"))));
}

#[test]
fn nil_coalescing_binds_looser_than_addition_and_tighter_than_comparison() {
    assert_eq!(
        expr("a ?? b + 1 == c"),
        bin(
            BinOp::Eq,
            ex(ExprKind::Coalesce {
                lhs: Box::new(id("a")),
                rhs: Box::new(bin(BinOp::Add, id("b"), int(1))),
            }),
            id("c")
        )
    );
}

#[test]
fn nil_coalescing_associates_to_the_right() {
    let e = expr("a ?? b ?? c");
    let ExprKind::Coalesce { lhs, rhs } = e.kind() else {
        panic!("expected a coalescing");
    };
    assert_eq!(lhs.kind(), &ExprKind::Ident("a".to_string()));
    assert!(matches!(rhs.kind(), ExprKind::Coalesce { .. }));
}

#[test]
fn a_question_mark_before_a_dot_starts_a_chain_that_runs_to_the_end_of_the_postfix() {
    let e = expr("a?.b?.m(1).c");
    let ExprKind::OptionalChain { subject, link } = e.kind() else {
        panic!("expected an optional chain");
    };
    assert_eq!(subject.kind(), &ExprKind::Ident("a".to_string()));
    let ExprKind::OptionalChain { subject, link } = link.kind() else {
        panic!("expected a nested chain");
    };
    assert!(matches!(subject.kind(), ExprKind::Member { .. }));
    let ExprKind::Member { base, name } = link.kind() else {
        panic!("expected a member read after the call");
    };
    assert_eq!(name, "c");
    assert!(matches!(base.kind(), ExprKind::MemberCall { .. }));
}

#[test]
fn an_exclamation_mark_after_a_value_unwraps_it() {
    assert_eq!(expr("a!"), ex(ExprKind::Unwrap(Box::new(id("a")))));
}

#[test]
fn nil_is_a_literal_and_not_a_name() {
    assert_eq!(expr("nil"), ex(ExprKind::Nil));
    assert!(try_parse("func f() { let nil = 1 }").is_err());
}

#[test]
fn a_question_mark_after_a_type_makes_it_optional() {
    let f = func("func f(_ x: Int??) -> Node? { }");
    let param = &f.params()[0];
    assert_eq!(param.ty().name(), "Optional");
    assert_eq!(param.ty().args()[0].name(), "Optional");
    assert_eq!(f.ret().map(|t| t.name()), Some("Optional"));
}

#[test]
fn casts_bind_tighter_than_nil_coalescing_and_looser_than_range() {
    let e = expr("a as? B ?? c");
    let ExprKind::Coalesce { lhs, .. } = e.kind() else {
        panic!("expected a coalescing");
    };
    assert!(matches!(
        lhs.kind(),
        ExprKind::Cast {
            forced: false,
            checked: true,
            ..
        }
    ));
}

#[test]
fn is_as_question_and_as_exclamation_differ_in_their_flags() {
    for (src, forced, checked) in [
        ("a is B", false, false),
        ("a as? B", false, true),
        ("a as! B", true, true),
    ] {
        let e = expr(src);
        let ExprKind::Cast {
            forced: f,
            checked: c,
            ty,
            ..
        } = e.kind()
        else {
            panic!("expected a cast");
        };
        assert_eq!((*f, *c), (forced, checked), "{src}");
        assert_eq!(ty.name(), "B");
    }
}

#[test]
fn a_plain_as_coerces_to_a_type() {
    let e = expr("a as [Int]");
    let ExprKind::Coerce { ty, .. } = e.kind() else {
        panic!("expected a coercion");
    };
    assert_eq!(ty.name(), "Array");
}

#[test]
fn if_let_binds_a_name_to_an_expression() {
    let stmts = body("if let v = x {\n print(v)\n} else if let w = y {\n print(w)\n}");
    let StmtKind::IfLet {
        name, else_body, ..
    } = stmts[0].kind()
    else {
        panic!("expected an if let");
    };
    assert_eq!(name, "v");
    let chained = else_body.as_ref().expect("an else branch");
    assert!(matches!(chained[0].kind(), StmtKind::IfLet { .. }));
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_eq!(
        expr("1 + 2 * 3"),
        bin(BinOp::Add, int(1), bin(BinOp::Mul, int(2), int(3)))
    );
}

#[test]
fn bitwise_and_binds_like_multiplication_and_or_and_xor_like_addition() {
    assert_eq!(
        expr("1 | 2 & 3"),
        bin(BinOp::BitOr, int(1), bin(BinOp::BitAnd, int(2), int(3)))
    );
    assert_eq!(
        expr("1 | 2 ^ 3"),
        bin(BinOp::BitXor, bin(BinOp::BitOr, int(1), int(2)), int(3))
    );
    assert_eq!(
        expr("1 + 2 & 3"),
        bin(BinOp::Add, int(1), bin(BinOp::BitAnd, int(2), int(3)))
    );
}

#[test]
fn a_shift_binds_tighter_than_multiplication_and_looser_than_the_operand() {
    assert_eq!(
        expr("1 + 2 << 3"),
        bin(BinOp::Add, int(1), bin(BinOp::Shl, int(2), int(3)))
    );
    assert_eq!(
        expr("2 * 3 >> 1"),
        bin(BinOp::Mul, int(2), bin(BinOp::Shr, int(3), int(1)))
    );
}

#[test]
fn bitwise_results_compare_after_the_bitwise_operation() {
    assert_eq!(
        expr("a & 1 == 0"),
        bin(BinOp::Eq, bin(BinOp::BitAnd, id("a"), int(1)), int(0))
    );
}

#[test]
fn bitwise_not_is_a_prefix_operator() {
    assert_eq!(
        expr("~a & b"),
        bin(BinOp::BitAnd, unary(UnaryOp::BitNot, id("a")), id("b"))
    );
}

#[test]
fn assignment_may_combine_with_a_bitwise_operator() {
    assert_eq!(
        body("a &= 1\na |= 2\na ^= 3\na <<= 4\na >>= 5"),
        vec![
            assign(id("a"), Some(BinOp::BitAnd), int(1)),
            assign(id("a"), Some(BinOp::BitOr), int(2)),
            assign(id("a"), Some(BinOp::BitXor), int(3)),
            assign(id("a"), Some(BinOp::Shl), int(4)),
            assign(id("a"), Some(BinOp::Shr), int(5)),
        ]
    );
}

#[test]
fn an_in_out_argument_is_not_a_bitwise_and() {
    assert!(try_parse("func f() { g(&x) }").is_ok());
}

#[test]
fn binary_operators_of_equal_precedence_associate_to_the_left() {
    assert_eq!(
        expr("1 - 2 - 3"),
        bin(BinOp::Sub, bin(BinOp::Sub, int(1), int(2)), int(3))
    );
}

#[test]
fn parentheses_override_precedence() {
    assert_eq!(
        expr("(1 + 2) * 3"),
        bin(BinOp::Mul, bin(BinOp::Add, int(1), int(2)), int(3))
    );
}

#[test]
fn comparison_binds_looser_than_arithmetic_and_logic_looser_still() {
    assert_eq!(
        expr("a + 1 < b || c && d"),
        bin(
            BinOp::Or,
            bin(BinOp::Lt, bin(BinOp::Add, id("a"), int(1)), id("b")),
            bin(BinOp::And, id("c"), id("d")),
        )
    );
}

#[test]
fn unary_operators_apply_to_the_operand_that_follows() {
    assert_eq!(
        expr("-a * !b"),
        bin(
            BinOp::Mul,
            unary(UnaryOp::Neg, id("a")),
            unary(UnaryOp::Not, id("b")),
        )
    );
}

#[test]
fn literals_cover_integers_booleans_and_strings() {
    assert_eq!(expr("true"), ex(ExprKind::Bool(true)));
    assert_eq!(expr("false"), ex(ExprKind::Bool(false)));
    assert_eq!(expr("\"hi\""), ex(ExprKind::Str("hi".to_string())));
}

#[test]
fn calls_carry_optional_argument_labels() {
    assert_eq!(
        expr("P(x: 1, 2)"),
        ex(ExprKind::Call {
            callee: "P".to_string(),
            args: vec![
                Arg::new(Some("x".to_string()), int(1)),
                Arg::new(None, int(2))
            ],
        })
    );
}

#[test]
fn member_access_chains_to_the_left() {
    assert_eq!(expr("a.b.c"), member(member(id("a"), "b"), "c"));
}

#[test]
fn ranges_are_half_open_or_closed_and_bind_looser_than_addition() {
    assert_eq!(
        expr("0..<n + 1"),
        range(int(0), bin(BinOp::Add, id("n"), int(1)), false)
    );
    assert_eq!(expr("1...3"), range(int(1), int(3), true));
}

#[test]
fn assignment_may_combine_with_an_arithmetic_operator() {
    assert_eq!(
        body("s = 1\ns += 2\np.x *= 3"),
        vec![
            assign(id("s"), None, int(1)),
            assign(id("s"), Some(BinOp::Add), int(2)),
            assign(member(id("p"), "x"), Some(BinOp::Mul), int(3)),
        ]
    );
}

#[test]
fn only_variables_and_members_can_be_assigned() {
    assert!(try_parse("func f() { 1 = 2 }").is_err());
}

#[test]
fn a_method_call_may_carry_explicit_type_arguments() {
    assert_eq!(
        expr("a.map<Int, Bool>(1)"),
        ex(ExprKind::GenericMemberCall {
            base: Box::new(id("a")),
            name: "map".to_string(),
            type_args: vec![TypeRef::from("Int"), TypeRef::from("Bool")],
            args: vec![Arg::new(None, int(1))],
        })
    );
}

#[test]
fn a_comparison_after_a_member_is_not_taken_for_type_arguments() {
    assert_eq!(
        expr("a.b < c"),
        bin(BinOp::Lt, member(id("a"), "b"), id("c"))
    );
    assert_eq!(
        expr("a.b < c.d"),
        bin(BinOp::Lt, member(id("a"), "b"), member(id("c"), "d"))
    );
}

#[test]
fn type_arguments_may_be_followed_by_a_member_chain_on_the_result() {
    let call = expr("a.map<Int>(1).x");
    let ExprKind::Member { base, name } = call.kind() else {
        panic!("expected a member access");
    };
    assert_eq!(name, "x");
    assert!(matches!(base.kind(), ExprKind::GenericMemberCall { .. }));
}

#[test]
fn an_interpolated_string_is_a_concatenation_of_text_and_string_conversions() {
    let text = |s: &str| ex(ExprKind::Str(s.to_string()));
    let conversion = |inner: Expr| {
        ex(ExprKind::Call {
            callee: "String".to_string(),
            args: vec![Arg::new(Some("describing".to_string()), inner)],
        })
    };
    assert_eq!(
        expr("\"a\\(x)b\""),
        bin(
            BinOp::Add,
            bin(BinOp::Add, text("a"), conversion(id("x"))),
            text("b")
        )
    );
    assert_eq!(expr("\"\\(x)\""), conversion(id("x")));
    assert_eq!(
        expr("\"\\(1 + 2)\""),
        conversion(bin(BinOp::Add, int(1), int(2)))
    );
}

#[test]
fn a_leading_dot_names_an_enum_case_whose_type_comes_from_the_context() {
    assert_eq!(
        expr(".red"),
        ex(ExprKind::ImplicitMember {
            name: "red".to_string(),
            args: None,
        })
    );
    assert_eq!(
        expr(".circle(5)"),
        ex(ExprKind::ImplicitMember {
            name: "circle".to_string(),
            args: Some(vec![Arg::new(None, int(5))]),
        })
    );
    assert_eq!(
        expr(".rect(.red, 2)"),
        ex(ExprKind::ImplicitMember {
            name: "rect".to_string(),
            args: Some(vec![
                Arg::new(
                    None,
                    ex(ExprKind::ImplicitMember {
                        name: "red".to_string(),
                        args: None,
                    })
                ),
                Arg::new(None, int(2))
            ]),
        })
    );
}

#[test]
fn an_implicit_member_may_be_compared() {
    assert_eq!(
        expr("c == .red"),
        bin(
            BinOp::Eq,
            id("c"),
            ex(ExprKind::ImplicitMember {
                name: "red".to_string(),
                args: None,
            })
        )
    );
}

#[test]
fn expressions_remember_the_line_they_start_on() {
    let stmts = body("a = 1\nb = a + 2");
    let StmtKind::Assign { value, .. } = stmts[1].kind() else {
        panic!("expected an assignment");
    };
    let ExprKind::Binary { lhs, rhs, .. } = value.kind() else {
        panic!("expected a binary expression");
    };
    assert_eq!((value.line(), lhs.line(), rhs.line()), (3, 3, 3));
}

#[test]
fn an_operand_may_continue_on_the_next_line_after_its_operator() {
    let stmts = body("let a = 1 +\n  2");
    let StmtKind::Let {
        init: Some(value), ..
    } = stmts[0].kind()
    else {
        panic!("expected a declaration");
    };
    let ExprKind::Binary { lhs, rhs, .. } = value.kind() else {
        panic!("expected a binary expression");
    };
    assert_eq!((lhs.line(), rhs.line()), (2, 3));
}

#[test]
fn nodes_with_the_same_shape_are_equal_whatever_their_lines() {
    assert_eq!(
        Expr::new(1, ExprKind::Int(7)),
        Expr::new(9, ExprKind::Int(7))
    );
    assert_ne!(
        Expr::new(1, ExprKind::Int(7)),
        Expr::new(1, ExprKind::Int(8))
    );
}

#[test]
fn type_positions_accept_type_arguments_including_nested_ones() {
    let decl = func("func f(_ x: Box<Maybe<Int>>) -> Pair<Int, Bool> { }");
    assert_eq!(decl.params()[0].ty().to_string(), "Box<Maybe<Int>>");
    assert_eq!(decl.ret().unwrap().to_string(), "Pair<Int,Bool>");
}

#[test]
fn a_name_with_type_arguments_before_a_call_or_member_is_generic() {
    let call = expr("Box<Int>(value: 1)");
    let ExprKind::GenericCall {
        callee, type_args, ..
    } = call.kind()
    else {
        panic!("expected a generic call");
    };
    assert_eq!(callee, "Box");
    assert_eq!(type_args.len(), 1);
    let member = expr("Maybe<Int>.none");
    let ExprKind::Member { base, .. } = member.kind() else {
        panic!("expected a member");
    };
    assert!(matches!(base.kind(), ExprKind::GenericName { .. }));
}

#[test]
fn comparisons_are_not_mistaken_for_type_arguments() {
    let e = expr("a < b");
    assert!(matches!(e.kind(), ExprKind::Binary { .. }));
    let e = expr("a < b && c > (d)");
    assert!(matches!(e.kind(), ExprKind::Binary { .. }));
}

#[test]
fn an_unowned_modifier_wraps_a_local_declaration() {
    for source in [
        "unowned let a = b",
        "unowned var a = b",
        "unowned(unsafe) let a = b",
    ] {
        let stmts = body(source);
        assert!(matches!(stmts[0].kind(), StmtKind::Unowned(_)), "{source}");
    }
}

#[test]
fn a_cast_may_name_an_optional_type_and_a_spaced_question_mark_stays_a_ternary() {
    let e = expr("a as? B??");
    let ExprKind::Cast { ty, .. } = e.kind() else {
        panic!("expected a cast");
    };
    assert_eq!(ty.name(), "Optional");
    assert_eq!(ty.args()[0].name(), "Optional");
    assert_eq!(ty.args()[0].args()[0].name(), "B");
    assert!(matches!(
        expr("a is B ? b : c").kind(),
        ExprKind::Ternary { .. }
    ));
}

#[test]
fn a_closure_signature_may_say_throws() {
    let found = func(
        "func f() {\n  let a = { () throws -> Int in return 1 }\n  let b = { () throws in }\n  let c = { 1 }\n}",
    );
    let throwing: Vec<bool> = found
        .body()
        .iter()
        .map(|stmt| match stmt.kind() {
            StmtKind::Let {
                init: Some(init), ..
            } => match init.kind() {
                ExprKind::Closure(closure) => closure.is_throwing(),
                other => panic!("expected a closure, got {other:?}"),
            },
            other => panic!("expected a let, got {other:?}"),
        })
        .collect();
    assert_eq!(throwing, [true, true, false]);
}
