use super::*;

#[derive(Debug, Clone)]
pub struct Expr {
    line: u32,
    kind: ExprKind,
    depth: u32,
}

pub(super) fn depth_of(kind: &ExprKind) -> u32 {
    let deepest = |args: &[Arg]| args.iter().map(|a| a.value().depth).max().unwrap_or(0);
    1 + match kind {
        ExprKind::Try { expr, .. } => expr.depth,
        ExprKind::Nil
        | ExprKind::Closure(_)
        | ExprKind::ChainValue
        | ExprKind::Int(_)
        | ExprKind::Double(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Ident(_)
        | ExprKind::GenericName { .. } => 0,
        ExprKind::ImplicitMember { args, .. } => args.as_deref().map_or(0, deepest),
        ExprKind::ArrayLiteral(items) | ExprKind::Tuple(items, _) => {
            items.iter().map(|e| e.depth).max().unwrap_or(0)
        }
        ExprKind::DictLiteral(pairs) => pairs
            .iter()
            .map(|(k, v)| k.depth.max(v.depth))
            .max()
            .unwrap_or(0),
        ExprKind::Index { base, index } => base.depth.max(index.depth),
        ExprKind::IndexDefault {
            base,
            index,
            default,
        } => base.depth.max(index.depth).max(default.depth),
        ExprKind::Unwrap(expr)
        | ExprKind::InOut(expr)
        | ExprKind::Unary { expr, .. }
        | ExprKind::Cast { expr, .. }
        | ExprKind::Coerce { expr, .. }
        | ExprKind::Member { base: expr, .. } => expr.depth,
        ExprKind::Ternary {
            cond,
            then,
            otherwise,
        } => cond.depth.max(then.depth).max(otherwise.depth),
        ExprKind::Coalesce { lhs, rhs } | ExprKind::Binary { lhs, rhs, .. } => {
            lhs.depth.max(rhs.depth)
        }
        ExprKind::OptionalChain { subject, link } => subject.depth.max(link.depth),
        ExprKind::Range { lo, hi, .. } => lo.depth.max(hi.depth),
        ExprKind::Call { args, .. }
        | ExprKind::GenericCall { args, .. }
        | ExprKind::TypeCall { args, .. } => deepest(args),
        ExprKind::Apply { func, args } => func.depth.max(deepest(args)),
        ExprKind::MemberCall { base, args, .. }
        | ExprKind::GenericMemberCall { base, args, .. } => base.depth.max(deepest(args)),
    }
}

impl Expr {
    pub fn new(line: u32, kind: ExprKind) -> Self {
        let depth = depth_of(&kind);
        Self { line, kind, depth }
    }

    pub fn depth(&self) -> usize {
        self.depth as usize
    }

    pub fn into_kind(self) -> ExprKind {
        self.kind
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn kind(&self) -> &ExprKind {
        &self.kind
    }
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClosureParam {
    name: String,
    ty: Option<TypeRef>,
}

impl ClosureParam {
    pub fn new(name: String, ty: Option<TypeRef>) -> Self {
        Self { name, ty }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn ty(&self) -> Option<&TypeRef> {
        self.ty.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureKind {
    Strong,
    Weak,
    Unowned,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptureEntry {
    name: String,
    kind: CaptureKind,
    value: Option<Expr>,
}

impl CaptureEntry {
    pub fn new(name: String, kind: CaptureKind) -> Self {
        Self {
            name,
            kind,
            value: None,
        }
    }

    pub fn with_value(mut self, value: Expr) -> Self {
        self.value = Some(value);
        self
    }

    pub fn value(&self) -> Option<&Expr> {
        self.value.as_ref()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> CaptureKind {
        self.kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClosureExpr {
    captures: Vec<CaptureEntry>,
    params: Option<Vec<ClosureParam>>,
    ret: Option<TypeRef>,
    body: Vec<Stmt>,
    throwing: bool,
}

impl ClosureExpr {
    pub fn new(params: Option<Vec<ClosureParam>>, ret: Option<TypeRef>, body: Vec<Stmt>) -> Self {
        Self {
            captures: Vec::new(),
            params,
            ret,
            body,
            throwing: false,
        }
    }

    pub fn with_throws(mut self, throwing: bool) -> Self {
        self.throwing = throwing;
        self
    }

    pub fn is_throwing(&self) -> bool {
        self.throwing
    }

    pub fn with_captures(mut self, captures: Vec<CaptureEntry>) -> Self {
        self.captures = captures;
        self
    }

    pub fn captures(&self) -> &[CaptureEntry] {
        &self.captures
    }

    pub fn params(&self) -> Option<&[ClosureParam]> {
        self.params.as_deref()
    }

    pub fn ret(&self) -> Option<&TypeRef> {
        self.ret.as_ref()
    }

    pub fn body(&self) -> &[Stmt] {
        &self.body
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Nil,
    Try {
        kind: TryKind,
        expr: Box<Expr>,
    },
    ArrayLiteral(Vec<Expr>),
    DictLiteral(Vec<(Expr, Expr)>),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    IndexDefault {
        base: Box<Expr>,
        index: Box<Expr>,
        default: Box<Expr>,
    },
    Unwrap(Box<Expr>),
    InOut(Box<Expr>),
    Coalesce {
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Ternary {
        cond: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    Cast {
        expr: Box<Expr>,
        ty: TypeRef,
        forced: bool,
        checked: bool,
    },
    Coerce {
        expr: Box<Expr>,
        ty: TypeRef,
    },
    OptionalChain {
        subject: Box<Expr>,
        link: Box<Expr>,
    },
    ChainValue,
    Int(i64),
    Double(f64),
    Bool(bool),
    Str(String),
    Ident(String),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Range {
        lo: Box<Expr>,
        hi: Box<Expr>,
        inclusive: bool,
    },
    Call {
        callee: String,
        args: Vec<Arg>,
    },
    Member {
        base: Box<Expr>,
        name: String,
    },
    MemberCall {
        base: Box<Expr>,
        name: String,
        args: Vec<Arg>,
    },
    ImplicitMember {
        name: String,
        args: Option<Vec<Arg>>,
    },
    GenericMemberCall {
        base: Box<Expr>,
        name: String,
        type_args: Vec<TypeRef>,
        args: Vec<Arg>,
    },
    GenericName {
        name: String,
        type_args: Vec<TypeRef>,
    },
    GenericCall {
        callee: String,
        type_args: Vec<TypeRef>,
        args: Vec<Arg>,
    },
    TypeCall {
        ty: TypeRef,
        args: Vec<Arg>,
    },
    Apply {
        func: Box<Expr>,
        args: Vec<Arg>,
    },
    Tuple(Vec<Expr>, Vec<Option<String>>),
    Closure(Box<ClosureExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    label: Option<String>,
    value: Expr,
    trailing: bool,
}

impl Arg {
    pub fn new(label: Option<String>, value: Expr) -> Self {
        Self {
            label,
            value,
            trailing: false,
        }
    }

    pub fn trailing(value: Expr) -> Self {
        Self {
            label: None,
            value,
            trailing: true,
        }
    }

    pub fn is_trailing(&self) -> bool {
        self.trailing
    }

    pub fn fits(&self, label: Option<&str>) -> bool {
        self.trailing || self.label() == label
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn value(&self) -> &Expr {
        &self.value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    BitNot,
    ToDouble,
    ToInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Is,
    IsNot,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    FAdd,
    FSub,
    FMul,
    FDiv,
}

impl BinOp {
    pub fn for_double(self) -> BinOp {
        match self {
            BinOp::Add => BinOp::FAdd,
            BinOp::Sub => BinOp::FSub,
            BinOp::Mul => BinOp::FMul,
            BinOp::Div => BinOp::FDiv,
            other => other,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Is => "===",
            BinOp::IsNot => "!==",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::Le => "<=",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::FAdd => "+",
            BinOp::FSub => "-",
            BinOp::FMul => "*",
            BinOp::FDiv => "/",
        }
    }
}

pub fn composition_name(members: &[String]) -> String {
    let mut sorted: Vec<&str> = members.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.join(COMPOSITION_SEPARATOR)
}

pub fn composition_members(name: &str) -> Option<Vec<&str>> {
    name.contains(COMPOSITION_SEPARATOR)
        .then(|| name.split(COMPOSITION_SEPARATOR).collect())
}
