use super::*;
use crate::lexer::lex;

mod declarations;
mod expressions;
mod operators;
mod statements;

fn try_parse(src: &str) -> Result<Decl, ParseError> {
    parse_item(&lex(src).unwrap())
}

fn func(src: &str) -> FuncDecl {
    match try_parse(src).unwrap() {
        Decl::Func(f) => f,
        other => panic!("expected a func, got {other:?}"),
    }
}

fn operator_body(declarations: &str, src: &str) -> Vec<Stmt> {
    let tokens = lex(&format!("{declarations}\nfunc f() {{\n{src}\n}}")).unwrap();
    let skip = declarations.lines().count() * 3;
    match parse_item(&tokens[skip..]).unwrap() {
        Decl::Func(f) => f.body().to_vec(),
        other => panic!("expected a func, got {other:?}"),
    }
}

fn operator_expr(declarations: &str, src: &str) -> Expr {
    match operator_body(declarations, &format!("let x = {src}"))
        .remove(0)
        .kind()
    {
        StmtKind::Let { init: Some(e), .. } => e.clone(),
        other => panic!("expected a let with initializer, got {other:?}"),
    }
}

fn operator_call(op: &str, args: Vec<Expr>) -> Expr {
    ex(ExprKind::Call {
        callee: crate::items::operator_call_name(op),
        args: args.into_iter().map(|a| Arg::new(None, a)).collect(),
    })
}

fn body(src: &str) -> Vec<Stmt> {
    func(&format!("func f() {{\n{src}\n}}")).body().to_vec()
}

fn expr(src: &str) -> Expr {
    match body(&format!("let x = {src}")).remove(0).kind() {
        StmtKind::Let { init: Some(e), .. } => e.clone(),
        other => panic!("expected a let with initializer, got {other:?}"),
    }
}

fn ex(kind: ExprKind) -> Expr {
    Expr::new(0, kind)
}

fn st(kind: StmtKind) -> Stmt {
    Stmt::new(0, kind)
}

fn int(n: i64) -> Expr {
    ex(ExprKind::Int(n))
}

fn closure_of(expression: &Expr) -> &ClosureExpr {
    match expression.kind() {
        ExprKind::Closure(closure) => closure,
        other => panic!("expected a closure, got {other:?}"),
    }
}

const BETWEEN: &str = "precedencegroup Between {\n  associativity: right\n  higherThan: AdditionPrecedence\n  lowerThan: MultiplicationPrecedence\n}\ninfix operator ^^: Between";

fn id(s: &str) -> Expr {
    ex(ExprKind::Ident(s.to_string()))
}

fn bin(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
    ex(ExprKind::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    })
}

fn unary(op: UnaryOp, e: Expr) -> Expr {
    ex(ExprKind::Unary {
        op,
        expr: Box::new(e),
    })
}

fn member(base: Expr, name: &str) -> Expr {
    ex(ExprKind::Member {
        base: Box::new(base),
        name: name.to_string(),
    })
}

fn range(lo: Expr, hi: Expr, inclusive: bool) -> Expr {
    ex(ExprKind::Range {
        lo: Box::new(lo),
        hi: Box::new(hi),
        inclusive,
    })
}

fn declare(name: &str, mutable: bool, ty: Option<&str>, init: Option<Expr>) -> Stmt {
    st(StmtKind::Let {
        name: name.to_string(),
        mutable,
        ty: ty.map(TypeRef::from),
        init,
    })
}

fn assign(target: Expr, op: Option<BinOp>, value: Expr) -> Stmt {
    st(StmtKind::Assign { target, op, value })
}

fn param(label: Option<&str>, name: &str, ty: &str) -> Param {
    Param::new(label.map(str::to_string), name.to_string(), ty.to_string())
}

fn field(name: &str, mutable: bool, ty: &str) -> Field {
    Field::new(name.to_string(), mutable, ty.to_string())
}
