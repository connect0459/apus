use super::*;

pub fn tuple_type_name(count: usize, labels: &[Option<String>]) -> String {
    if labels.iter().all(Option::is_none) {
        return format!("$Tuple{count}");
    }
    let shown: Vec<&str> = labels.iter().map(|l| l.as_deref().unwrap_or("")).collect();
    format!("$Tuple{count}({})", shown.join(","))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeRef {
    name: String,
    args: Vec<TypeRef>,
}

impl TypeRef {
    pub fn new(name: String, args: Vec<TypeRef>) -> Self {
        Self { name, args }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn args(&self) -> &[TypeRef] {
        &self.args
    }
}

impl From<&str> for TypeRef {
    fn from(name: &str) -> Self {
        Self::new(name.to_string(), Vec::new())
    }
}

impl From<String> for TypeRef {
    fn from(name: String) -> Self {
        Self::new(name, Vec::new())
    }
}

impl std::fmt::Display for TypeRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)?;
        if !self.args.is_empty() {
            f.write_str("<")?;
            for (index, arg) in self.args.iter().enumerate() {
                if index > 0 {
                    f.write_str(",")?;
                }
                write!(f, "{arg}")?;
            }
            f.write_str(">")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    Func(FuncDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Protocol(ProtocolDecl),
    Extension(ExtensionDecl),
    Alias(AliasDecl),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AliasDecl {
    line: u32,
    name: String,
    generics: Vec<String>,
    target: TypeRef,
}

impl AliasDecl {
    pub fn new(line: u32, name: String, generics: Vec<String>, target: TypeRef) -> Self {
        Self {
            line,
            name,
            generics,
            target,
        }
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn generics(&self) -> &[String] {
        &self.generics
    }

    pub fn target(&self) -> &TypeRef {
        &self.target
    }
}

impl Decl {
    pub fn name(&self) -> &str {
        match self {
            Decl::Alias(a) => a.name(),
            Decl::Func(f) => f.name(),
            Decl::Struct(s) => s.name(),
            Decl::Enum(e) => e.name(),
            Decl::Protocol(p) => p.name(),
            Decl::Extension(e) => e.type_name(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    Conforms(Vec<String>),
    SameType(TypeRef),
}

#[derive(Debug, Clone, PartialEq)]
pub struct WhereRequirement {
    name: String,
    constraint: Constraint,
}

impl WhereRequirement {
    pub fn new(name: String, constraint: Constraint) -> Self {
        Self { name, constraint }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn constraint(&self) -> &Constraint {
        &self.constraint
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionDecl {
    line: u32,
    type_name: String,
    conformances: Vec<String>,
    aliases: Vec<(String, TypeRef)>,
    requirements: Vec<WhereRequirement>,
}

impl ExtensionDecl {
    pub fn new(
        line: u32,
        type_name: String,
        conformances: Vec<String>,
        aliases: Vec<(String, TypeRef)>,
        requirements: Vec<WhereRequirement>,
    ) -> Self {
        Self {
            line,
            type_name,
            conformances,
            aliases,
            requirements,
        }
    }

    pub fn requirements(&self) -> &[WhereRequirement] {
        &self.requirements
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    pub fn conformances(&self) -> &[String] {
        &self.conformances
    }

    pub fn aliases(&self) -> &[(String, TypeRef)] {
        &self.aliases
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FuncDecl {
    line: u32,
    name: String,
    generics: Vec<String>,
    bounds: Vec<Vec<String>>,
    context: Vec<WhereRequirement>,
    params: Vec<Param>,
    ret: Option<TypeName>,
    body: Vec<Stmt>,
    owner: Option<String>,
    mutating: bool,
    overriding: bool,
    init: bool,
    deinit: bool,
    top_level: bool,
    throwing: bool,
    failable: bool,
    in_extension: bool,
    packs: Vec<String>,
}

impl FuncDecl {
    pub fn with_packs(mut self, packs: Vec<String>) -> Self {
        self.packs = packs;
        self
    }

    pub fn packs(&self) -> &[String] {
        &self.packs
    }

    pub fn is_failable(&self) -> bool {
        self.failable
    }

    pub fn as_failable(mut self) -> Self {
        self.failable = true;
        self
    }

    pub fn is_throwing(&self) -> bool {
        self.throwing
    }

    pub fn as_throwing(mut self) -> Self {
        self.throwing = true;
        self
    }

    pub fn new(
        line: u32,
        name: String,
        params: Vec<Param>,
        ret: Option<TypeName>,
        body: Vec<Stmt>,
    ) -> Self {
        Self {
            packs: Vec::new(),
            line,
            name,
            generics: Vec::new(),
            bounds: Vec::new(),
            context: Vec::new(),
            params,
            ret,
            body,
            owner: None,
            mutating: false,
            overriding: false,
            init: false,
            deinit: false,
            in_extension: false,
            top_level: false,
            throwing: false,
            failable: false,
        }
    }

    pub fn with_generics(mut self, generics: Vec<String>) -> Self {
        self.generics = generics;
        self
    }

    pub fn with_bounds(mut self, bounds: Vec<Vec<String>>) -> Self {
        self.bounds = bounds;
        self
    }

    pub fn bound(&self, index: usize) -> &[String] {
        self.bounds.get(index).map_or(&[], Vec::as_slice)
    }

    pub fn with_context(mut self, context: Vec<WhereRequirement>) -> Self {
        self.context = context;
        self
    }

    pub fn context(&self) -> &[WhereRequirement] {
        &self.context
    }

    pub fn as_mutating(mut self) -> Self {
        self.mutating = true;
        self
    }

    pub fn as_nonmutating(mut self) -> Self {
        self.mutating = false;
        self
    }

    pub fn as_deinit(mut self) -> Self {
        self.deinit = true;
        self
    }

    pub fn as_override(mut self) -> Self {
        self.overriding = true;
        self
    }

    pub fn in_extension(mut self) -> Self {
        self.in_extension = true;
        self
    }

    pub fn is_in_extension(&self) -> bool {
        self.in_extension
    }

    pub fn as_init(mut self) -> Self {
        self.init = true;
        self
    }

    pub fn as_top_level(mut self) -> Self {
        self.top_level = true;
        self
    }

    pub fn is_top_level(&self) -> bool {
        self.top_level
    }

    pub(super) fn overloadable(&self) -> bool {
        self.owner.is_none()
            && !self.top_level
            && !self.init
            && !self.deinit
            && !self.name.starts_with('$')
    }

    pub(super) fn member_overloadable(&self) -> bool {
        !self.init
            && !self.deinit
            && (!self.name.starts_with('$') || SUBSCRIPT_ACCESSORS.contains(&self.name.as_str()))
            && !self.top_level
    }

    pub(super) fn member_base(&self) -> Option<String> {
        let owner = self.owner.as_deref()?;
        self.name
            .strip_prefix(owner)
            .and_then(|rest| rest.strip_prefix('.'))
            .filter(|base| !base.starts_with('$') || SUBSCRIPT_ACCESSORS.contains(base))
            .map(str::to_string)
    }

    pub(super) fn named_by_context(mut self) -> Self {
        let shown: Vec<String> = self
            .context
            .iter()
            .map(|requirement| match requirement.constraint() {
                Constraint::Conforms(names) => {
                    format!("{}:{}", requirement.name(), names.join("&"))
                }
                Constraint::SameType(ty) => format!("{}=={ty}", requirement.name()),
            })
            .collect();
        self.name = format!("{}[{}]", self.name, shown.join(","));
        self
    }

    pub(super) fn named_by_bounds(mut self) -> Self {
        let shown: Vec<String> = self
            .generics
            .iter()
            .enumerate()
            .map(|(index, name)| format!("{name}:{}", self.bound(index).join("&")))
            .collect();
        self.name = format!("{}[{}]", self.name, shown.join(","));
        self
    }

    pub(super) fn named_by_shape(mut self) -> Self {
        self.name = format!("{}{}", self.name, param_shape(&self.params));
        self
    }

    pub fn with_owner(mut self, owner: &str) -> Self {
        self.name = if self.init {
            format!("{owner}.{}", init_shape(&self.params))
        } else {
            format!("{owner}.{}", self.name)
        };
        self.owner = Some(owner.to_string());
        self
    }

    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    pub fn is_mutating(&self) -> bool {
        self.mutating
    }

    pub fn is_static(&self) -> bool {
        self.name.rsplit('.').next().is_some_and(|last| {
            last.starts_with("$sget_") || last.starts_with("$sset_") || last.starts_with("$sfn_")
        })
    }

    pub fn is_setter(&self) -> bool {
        self.name.rsplit('.').next().is_some_and(|last| {
            last.starts_with("$set_")
                || last.starts_with("$modify_")
                || last.starts_with("$willSet_")
                || last.starts_with("$didSet_")
        })
    }

    pub fn is_init(&self) -> bool {
        self.init
    }

    pub fn is_deinit(&self) -> bool {
        self.deinit
    }

    pub fn is_override(&self) -> bool {
        self.overriding
    }

    pub fn generics(&self) -> &[String] {
        &self.generics
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn params(&self) -> &[Param] {
        &self.params
    }

    pub fn ret(&self) -> Option<&TypeRef> {
        self.ret.as_ref()
    }

    pub fn body(&self) -> &[Stmt] {
        &self.body
    }
}

pub fn init_shape(params: &[Param]) -> String {
    format!("init{}", param_shape(params))
}

pub fn param_shape(params: &[Param]) -> String {
    let shape: Vec<String> = params
        .iter()
        .map(|p| format!("{}:{}", p.label().unwrap_or("_"), p.ty()))
        .collect();
    format!("({})", shape.join(","))
}

pub fn disambiguate_overloads(decls: Vec<Decl>) -> Vec<Decl> {
    let mut initializers: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for decl in &decls {
        if let Decl::Func(func) = decl
            && func.init
            && func.owner.is_some()
        {
            *initializers.entry(func.name().to_string()).or_default() += 1;
        }
    }
    let decls: Vec<Decl> = decls
        .into_iter()
        .map(|decl| match decl {
            Decl::Func(func) if func.init && initializers.get(func.name()) > Some(&1) => {
                Decl::Func(func.named_by_context())
            }
            other => other,
        })
        .collect();
    let mut functions: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut shapes: std::collections::HashMap<(String, String), std::collections::HashSet<String>> =
        std::collections::HashMap::new();
    for decl in &decls {
        match decl {
            Decl::Func(func) if func.overloadable() => {
                *functions.entry(func.name().to_string()).or_default() += 1;
            }
            Decl::Func(func) if func.member_overloadable() => {
                if let Some(base) = func.member_base() {
                    shapes
                        .entry((func.owner().unwrap_or_default().to_string(), base))
                        .or_default()
                        .insert(param_shape(&func.params));
                }
            }
            Decl::Protocol(protocol) => {
                for requirement in protocol.requirements() {
                    if requirement.member_overloadable() {
                        shapes
                            .entry((protocol.name().to_string(), requirement.name().to_string()))
                            .or_default()
                            .insert(param_shape(&requirement.params));
                    }
                }
            }
            _ => {}
        }
    }
    let mut same_shape: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();
    for decl in &decls {
        if let Decl::Func(func) = decl
            && func.member_overloadable()
            && func.member_base().is_some()
        {
            *same_shape
                .entry((func.name().to_string(), param_shape(&func.params)))
                .or_default() += 1;
        }
    }
    let mut top_level_shapes: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();
    for decl in &decls {
        if let Decl::Func(func) = decl
            && func.overloadable()
        {
            *top_level_shapes
                .entry((func.name().to_string(), param_shape(&func.params)))
                .or_default() += 1;
        }
    }
    let duplicated = |func: &FuncDecl| {
        same_shape
            .get(&(func.name().to_string(), param_shape(&func.params)))
            .is_some_and(|count| *count > 1)
    };
    for decl in &decls {
        if let Decl::Func(func) = decl
            && func.member_overloadable()
            && duplicated(func)
            && let Some(base) = func.member_base()
        {
            shapes
                .entry((func.owner().unwrap_or_default().to_string(), base))
                .or_default()
                .insert("$context".to_string());
        }
    }
    let overloaded: std::collections::HashSet<String> = shapes
        .into_iter()
        .filter(|(_, set)| set.len() > 1)
        .map(|((_, base), _)| base)
        .collect();
    decls
        .into_iter()
        .map(|decl| match decl {
            Decl::Func(func) if func.overloadable() && functions[func.name()] > 1 => {
                if top_level_shapes
                    .get(&(func.name().to_string(), param_shape(&func.params)))
                    .is_some_and(|count| *count > 1)
                {
                    Decl::Func(func.named_by_shape().named_by_bounds())
                } else {
                    Decl::Func(func.named_by_shape())
                }
            }
            Decl::Func(func)
                if func.member_overloadable()
                    && func.member_base().is_some_and(|b| overloaded.contains(&b)) =>
            {
                if duplicated(&func) {
                    Decl::Func(func.named_by_shape().named_by_context())
                } else {
                    Decl::Func(func.named_by_shape())
                }
            }
            Decl::Protocol(protocol) => {
                let requirements = protocol
                    .requirements()
                    .iter()
                    .cloned()
                    .map(|r| {
                        if r.member_overloadable() && overloaded.contains(r.name()) {
                            r.named_by_shape()
                        } else {
                            r
                        }
                    })
                    .collect();
                Decl::Protocol(protocol.with_requirements(requirements))
            }
            other => other,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    label: Option<String>,
    name: String,
    ty: TypeName,
    inout: bool,
    autoclosure: bool,
    default: Option<Expr>,
    variadic: bool,
    pack: bool,
}

impl Param {
    pub fn new(label: Option<String>, name: String, ty: impl Into<TypeRef>) -> Self {
        Self {
            label,
            name,
            ty: ty.into(),
            inout: false,
            autoclosure: false,
            default: None,
            variadic: false,
            pack: false,
        }
    }

    pub fn unlabeled(mut self) -> Self {
        self.label = None;
        self
    }

    pub fn as_variadic(mut self) -> Self {
        self.variadic = true;
        self
    }

    pub fn is_variadic(&self) -> bool {
        self.variadic
    }

    pub fn as_pack(mut self) -> Self {
        self.pack = true;
        self
    }

    pub fn is_pack(&self) -> bool {
        self.pack
    }

    pub fn with_default(mut self, default: Expr) -> Self {
        self.default = Some(default);
        self
    }

    pub fn default(&self) -> Option<&Expr> {
        self.default.as_ref()
    }

    pub fn as_inout(mut self) -> Self {
        self.inout = true;
        self
    }

    pub fn is_inout(&self) -> bool {
        self.inout
    }

    pub fn as_autoclosure(mut self) -> Self {
        self.autoclosure = true;
        self
    }

    pub fn is_autoclosure(&self) -> bool {
        self.autoclosure
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn ty(&self) -> &TypeRef {
        &self.ty
    }
}
