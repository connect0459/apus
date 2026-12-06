use super::*;

fn declared(declarations: &str, src: &str) -> Result<Expr, ParseError> {
    let tokens = lex(&format!("{declarations}\nfunc f() {{\nlet x = {src}\n}}")).unwrap();
    let items = crate::items::split_items(&tokens).unwrap();
    let item = items
        .iter()
        .find(|i| i.kind() == crate::items::ItemKind::Func)
        .unwrap();
    match parse_item(item.tokens())? {
        Decl::Func(f) => match f.body()[0].kind() {
            StmtKind::Let { init: Some(e), .. } => Ok(e.clone()),
            other => panic!("expected a let with initializer, got {other:?}"),
        },
        other => panic!("expected a func, got {other:?}"),
    }
}

#[test]
fn a_custom_group_between_two_standard_groups_binds_between_them() {
    assert_eq!(
        declared(BETWEEN, "a + b ^^ c * d").unwrap(),
        bin(
            BinOp::Add,
            id("a"),
            operator_call("^^", vec![id("b"), bin(BinOp::Mul, id("c"), id("d"))])
        )
    );
}

#[test]
fn a_right_associative_group_groups_to_the_right() {
    assert_eq!(
        declared(BETWEEN, "a ^^ b ^^ c").unwrap(),
        operator_call(
            "^^",
            vec![id("a"), operator_call("^^", vec![id("b"), id("c")])]
        )
    );
}

#[test]
fn an_operator_in_the_addition_group_shares_its_level_with_plus() {
    let decl = "infix operator <+>: AdditionPrecedence";
    assert_eq!(
        declared(decl, "a + b <+> c").unwrap(),
        operator_call("<+>", vec![bin(BinOp::Add, id("a"), id("b")), id("c")])
    );
    assert_eq!(
        declared(decl, "a <+> b * c").unwrap(),
        operator_call("<+>", vec![id("a"), bin(BinOp::Mul, id("b"), id("c"))])
    );
}

#[test]
fn an_operator_of_a_group_without_associativity_cannot_be_chained() {
    let decl =
        "precedencegroup Flat {\n  higherThan: AdditionPrecedence\n}\ninfix operator <=>: Flat";
    assert!(declared(decl, "a <=> b <=> c").is_err());
    assert!(declared(decl, "(a <=> b) <=> c").is_ok());
}

#[test]
fn a_group_that_binds_tighter_than_every_standard_group_still_parses() {
    let decl = "precedencegroup Top {\n  associativity: left\n  higherThan: BitwiseShiftPrecedence\n}\ninfix operator **: Top";
    assert_eq!(
        declared(decl, "a * b ** c").unwrap(),
        bin(
            BinOp::Mul,
            id("a"),
            operator_call("**", vec![id("b"), id("c")])
        )
    );
}

#[test]
fn a_group_below_the_default_precedence_still_parses() {
    let decl = "precedencegroup Low {\n  associativity: left\n  lowerThan: DefaultPrecedence\n}\ninfix operator <<<: Low\ninfix operator <+>";
    assert_eq!(
        declared(decl, "a <+> b <<< c").unwrap(),
        operator_call(
            "<<<",
            vec![operator_call("<+>", vec![id("a"), id("b")]), id("c")]
        )
    );
}

fn postfix_call(op: &str, operand: Expr) -> Expr {
    operator_call(&format!("{}{op}", crate::items::POSTFIX_KEY), vec![operand])
}

#[test]
fn a_postfix_operator_applies_to_the_operand_before_it() {
    let decl = "postfix operator ++";
    assert_eq!(
        declared(decl, "a++ + 1").unwrap(),
        bin(BinOp::Add, postfix_call("++", id("a")), int(1))
    );
    assert_eq!(
        declared(decl, "a.b++").unwrap(),
        postfix_call("++", member(id("a"), "b"))
    );
    assert_eq!(
        declared(decl, "a++++").unwrap(),
        postfix_call("++", postfix_call("++", id("a")))
    );
}

#[test]
fn a_prefix_operator_must_be_declared_as_prefix() {
    assert!(declared("postfix operator ++", "++a").is_err());
    assert!(declared("prefix operator ++", "++a").is_ok());
}

#[test]
fn a_symbol_that_is_both_infix_and_postfix_is_told_apart_by_the_next_token() {
    let decl = "infix operator ++\npostfix operator ++";
    assert_eq!(
        declared(decl, "a ++ b").unwrap(),
        operator_call("++", vec![id("a"), id("b")])
    );
    assert_eq!(declared(decl, "a++").unwrap(), postfix_call("++", id("a")));
}

#[test]
fn a_custom_infix_operator_applies_to_its_two_operands() {
    assert_eq!(
        operator_expr("infix operator <+>", "a <+> b"),
        operator_call("<+>", vec![id("a"), id("b")])
    );
}

#[test]
fn a_custom_infix_operator_binds_looser_than_every_builtin_binary_operator() {
    assert_eq!(
        operator_expr("infix operator <+>", "a + 1 <+> b || c"),
        operator_call(
            "<+>",
            vec![
                bin(BinOp::Add, id("a"), int(1)),
                bin(BinOp::Or, id("b"), id("c"))
            ]
        )
    );
}

#[test]
fn custom_infix_operators_associate_to_the_left() {
    assert_eq!(
        operator_expr("infix operator <+>", "a <+> b <+> c"),
        operator_call(
            "<+>",
            vec![operator_call("<+>", vec![id("a"), id("b")]), id("c")]
        )
    );
}

#[test]
fn a_custom_prefix_operator_applies_to_the_operand_that_follows() {
    assert_eq!(
        operator_expr("prefix operator !!", "!!a + 1"),
        bin(BinOp::Add, operator_call("!!", vec![id("a")]), int(1))
    );
}

#[test]
fn identity_operators_bind_like_equality() {
    let e = expr("a === b && c !== d");
    assert_eq!(
        e,
        bin(
            BinOp::And,
            bin(BinOp::Is, id("a"), id("b")),
            bin(BinOp::IsNot, id("c"), id("d"))
        )
    );
}
