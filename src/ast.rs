pub const MAX_TUPLE: usize = 5;
pub type TypeName = TypeRef;
const SUBSCRIPT_ACCESSORS: [&str; 2] = ["$get_subscript", "$set_subscript"];
pub const COMPOSITION_SEPARATOR: &str = " & ";

mod declarations;
pub use declarations::{
    AliasDecl, Constraint, Decl, ExtensionDecl, FuncDecl, Param, TypeRef, WhereRequirement,
    disambiguate_overloads, init_shape, param_shape, tuple_type_name,
};
mod expressions;
pub use expressions::{
    Arg, BinOp, CaptureEntry, CaptureKind, ClosureExpr, ClosureParam, Expr, ExprKind, UnaryOp,
    composition_members, composition_name,
};
mod nominal;
pub use nominal::{EnumCaseDecl, EnumDecl, Field, ProtocolDecl, StructDecl};
mod statements;
pub use statements::{
    CaseLabel, Catch, CatchKind, Condition, NestedPattern, Pattern, Stmt, StmtKind, SwitchCase,
    TryKind, TuplePart, TypeCase,
};
