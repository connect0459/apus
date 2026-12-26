use super::*;

#[derive(Debug, Clone)]
pub struct Stmt {
    line: u32,
    kind: StmtKind,
}

impl Stmt {
    pub fn new(line: u32, kind: StmtKind) -> Self {
        Self { line, kind }
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn kind(&self) -> &StmtKind {
        &self.kind
    }
}

impl PartialEq for Stmt {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Let {
        name: String,
        mutable: bool,
        ty: Option<TypeName>,
        init: Option<Expr>,
    },
    Assign {
        target: Expr,
        op: Option<BinOp>,
        value: Expr,
    },
    Return(Option<Expr>),
    Break(Option<String>),
    Continue(Option<String>),
    Labeled {
        label: String,
        stmt: Box<Stmt>,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
    },
    IfLet {
        name: String,
        mutable: bool,
        value: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    IfConds {
        conditions: Vec<Condition>,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
    },
    WhileConds {
        conditions: Vec<Condition>,
        body: Vec<Stmt>,
    },
    GuardConds {
        conditions: Vec<Condition>,
        else_body: Vec<Stmt>,
    },
    IfCase {
        label: CaseLabel,
        subject: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
    },
    WhileLet {
        name: String,
        mutable: bool,
        value: Expr,
        body: Vec<Stmt>,
    },
    Guard {
        cond: Expr,
        else_body: Vec<Stmt>,
    },
    GuardLet {
        name: String,
        mutable: bool,
        value: Expr,
        else_body: Vec<Stmt>,
    },
    For {
        var: String,
        iter: Expr,
        body: Vec<Stmt>,
    },
    ForPack {
        var: String,
        pack: Expr,
        body: Vec<Stmt>,
    },
    ForPair {
        key: String,
        value: String,
        iter: Expr,
        body: Vec<Stmt>,
    },
    LocalFunc(Box<FuncDecl>),
    Unowned(Box<Stmt>),
    LetTuple {
        names: Vec<Option<String>>,
        mutable: bool,
        init: Expr,
    },
    Switch {
        subject: Expr,
        cases: Vec<SwitchCase>,
    },
    Expr(Expr),
    Throw(Expr),
    Do {
        body: Vec<Stmt>,
        catches: Vec<Catch>,
    },
    Defer(Vec<Stmt>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CatchKind {
    All(Option<String>),
    Is(TypeName, Option<String>),
    Case(Pattern),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Catch {
    kind: CatchKind,
    guard: Option<Expr>,
    body: Vec<Stmt>,
}

impl Catch {
    pub fn new(kind: CatchKind, body: Vec<Stmt>) -> Self {
        Self {
            kind,
            guard: None,
            body,
        }
    }

    pub fn with_guard(mut self, guard: Expr) -> Self {
        self.guard = Some(guard);
        self
    }

    pub fn guard(&self) -> Option<&Expr> {
        self.guard.as_ref()
    }

    pub fn kind(&self) -> &CatchKind {
        &self.kind
    }

    pub fn body(&self) -> &[Stmt] {
        &self.body
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryKind {
    Propagate,
    Optional,
    Force,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    line: u32,
    label: CaseLabel,
    guard: Option<Expr>,
    body: Vec<Stmt>,
}

impl SwitchCase {
    pub fn new(line: u32, label: CaseLabel, body: Vec<Stmt>) -> Self {
        Self {
            line,
            label,
            guard: None,
            body,
        }
    }

    pub fn with_guard(mut self, guard: Option<Expr>) -> Self {
        self.guard = guard;
        self
    }

    pub fn guard(&self) -> Option<&Expr> {
        self.guard.as_ref()
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn label(&self) -> &CaseLabel {
        &self.label
    }

    pub fn body(&self) -> &[Stmt] {
        &self.body
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    Expr(Expr),
    Let {
        name: String,
        mutable: bool,
        value: Expr,
    },
    Case {
        label: CaseLabel,
        subject: Expr,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TuplePart {
    Wild,
    Bind(String),
    Value(Expr),
    Tuple(Vec<TuplePart>),
    Enum(Pattern),
}

impl TuplePart {
    pub fn leaves(alternatives: &[Vec<TuplePart>]) -> Vec<&TuplePart> {
        let mut found = Vec::new();
        for part in alternatives.iter().flatten() {
            part.collect_leaves(&mut found);
        }
        found
    }

    pub(super) fn collect_leaves<'a>(&'a self, found: &mut Vec<&'a TuplePart>) {
        match self {
            TuplePart::Tuple(parts) => parts.iter().for_each(|part| part.collect_leaves(found)),
            leaf => found.push(leaf),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeCase {
    ty: TypeName,
    binding: Option<(String, bool)>,
}

impl TypeCase {
    pub fn new(ty: TypeName, binding: Option<(String, bool)>) -> Self {
        Self { ty, binding }
    }

    pub fn ty(&self) -> &TypeName {
        &self.ty
    }

    pub fn binding(&self) -> Option<(&str, bool)> {
        self.binding
            .as_ref()
            .map(|(name, mutable)| (name.as_str(), *mutable))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CaseLabel {
    Patterns(Vec<Pattern>),
    Types(Vec<TypeCase>),
    Values(Vec<Expr>),
    Tuples(Vec<Vec<TuplePart>>),
    Default,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    type_name: Option<String>,
    case: String,
    bindings: Option<Vec<Option<String>>>,
    labels: Vec<Option<String>>,
    mutable: Vec<bool>,
    nested: Vec<Option<NestedPattern>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NestedPattern {
    Nil,
    Case(Box<Pattern>),
}

impl Pattern {
    pub fn new(
        type_name: Option<String>,
        case: String,
        bindings: Option<Vec<Option<String>>>,
    ) -> Self {
        let labels = vec![None; bindings.as_ref().map_or(0, Vec::len)];
        Self {
            type_name,
            case,
            bindings,
            labels,
            mutable: Vec::new(),
            nested: Vec::new(),
        }
    }

    pub fn with_nested(mut self, nested: Vec<Option<NestedPattern>>) -> Self {
        self.nested = nested;
        self
    }

    pub fn nested(&self, position: usize) -> Option<&NestedPattern> {
        self.nested.get(position).and_then(Option::as_ref)
    }

    pub fn has_nested(&self) -> bool {
        self.nested.iter().any(Option::is_some)
    }

    pub fn bound_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .bindings()
            .unwrap_or_default()
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        for nested in self.nested.iter().flatten() {
            if let NestedPattern::Case(inner) = nested {
                names.extend(inner.bound_names());
            }
        }
        names
    }

    pub fn with_mutable(mut self, mutable: Vec<bool>) -> Self {
        self.mutable = mutable;
        self
    }

    pub fn is_mutable(&self, position: usize) -> bool {
        self.mutable.get(position).copied().unwrap_or(false)
    }

    pub fn with_labels(mut self, labels: Vec<Option<String>>) -> Self {
        self.labels = labels;
        self
    }

    pub fn labels(&self) -> &[Option<String>] {
        &self.labels
    }

    pub fn with_type_name(mut self, type_name: String) -> Self {
        self.type_name = Some(type_name);
        self
    }

    pub fn bindings(&self) -> Option<&[Option<String>]> {
        self.bindings.as_deref()
    }

    pub fn type_name(&self) -> Option<&str> {
        self.type_name.as_deref()
    }

    pub fn case(&self) -> &str {
        &self.case
    }
}
