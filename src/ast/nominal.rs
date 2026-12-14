use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ProtocolDecl {
    line: u32,
    name: String,
    requirements: Vec<FuncDecl>,
    associated: Vec<String>,
    associated_bounds: Vec<Vec<String>>,
    associated_defaults: Vec<Option<TypeRef>>,
    inherited: Vec<String>,
    class_only: bool,
}

impl ProtocolDecl {
    pub fn new(line: u32, name: String, requirements: Vec<FuncDecl>) -> Self {
        Self {
            line,
            name,
            requirements,
            associated: Vec::new(),
            associated_bounds: Vec::new(),
            associated_defaults: Vec::new(),
            inherited: Vec::new(),
            class_only: false,
        }
    }

    pub fn with_associated_bounds(mut self, bounds: Vec<Vec<String>>) -> Self {
        self.associated_bounds = bounds;
        self
    }

    pub fn with_associated_defaults(mut self, defaults: Vec<Option<TypeRef>>) -> Self {
        self.associated_defaults = defaults;
        self
    }

    pub fn associated_default(&self, item: &str) -> Option<&TypeRef> {
        let index = self.associated.iter().position(|a| a == item)?;
        self.associated_defaults.get(index)?.as_ref()
    }

    pub fn associated_bounds(&self) -> &[Vec<String>] {
        &self.associated_bounds
    }

    pub fn with_inherited(mut self, inherited: Vec<String>, class_only: bool) -> Self {
        self.inherited = inherited;
        self.class_only = class_only;
        self
    }

    pub fn inherited(&self) -> &[String] {
        &self.inherited
    }

    pub fn is_class_only(&self) -> bool {
        self.class_only
    }

    pub fn with_associated(mut self, associated: Vec<String>) -> Self {
        self.associated = associated;
        self
    }

    pub fn associated(&self) -> &[String] {
        &self.associated
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn requirements(&self) -> &[FuncDecl] {
        &self.requirements
    }

    pub fn with_requirements(mut self, requirements: Vec<FuncDecl>) -> Self {
        self.requirements = requirements;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    line: u32,
    name: String,
    generics: Vec<String>,
    bounds: Vec<Vec<String>>,
    fields: Vec<Field>,
    class: bool,
    superclass: Option<TypeRef>,
    conformances: Vec<String>,
    aliases: Vec<(String, TypeRef)>,
    context: Vec<WhereRequirement>,
}

impl StructDecl {
    pub fn new(line: u32, name: String, fields: Vec<Field>) -> Self {
        Self {
            line,
            name,
            generics: Vec::new(),
            bounds: Vec::new(),
            fields,
            class: false,
            superclass: None,
            conformances: Vec::new(),
            aliases: Vec::new(),
            context: Vec::new(),
        }
    }

    pub fn with_context(mut self, context: Vec<WhereRequirement>) -> Self {
        self.context = context;
        self
    }

    pub fn context(&self) -> &[WhereRequirement] {
        &self.context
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

    pub fn with_conformances(mut self, conformances: Vec<String>) -> Self {
        self.conformances = conformances;
        self
    }

    pub fn conformances(&self) -> &[String] {
        &self.conformances
    }

    pub fn with_aliases(mut self, aliases: Vec<(String, TypeRef)>) -> Self {
        self.aliases = aliases;
        self
    }

    pub fn aliases(&self) -> &[(String, TypeRef)] {
        &self.aliases
    }

    pub fn without_superclass(mut self) -> Self {
        self.superclass = None;
        self
    }

    pub fn as_class(mut self) -> Self {
        self.class = true;
        self
    }

    pub fn with_superclass(mut self, superclass: TypeRef) -> Self {
        self.superclass = Some(superclass);
        self
    }

    pub fn is_class(&self) -> bool {
        self.class
    }

    pub fn superclass(&self) -> Option<&TypeRef> {
        self.superclass.as_ref()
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

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumCaseDecl {
    name: String,
    payload: Vec<TypeRef>,
    labels: Vec<Option<String>>,
}

impl EnumCaseDecl {
    pub fn new(name: String, payload: Vec<TypeRef>) -> Self {
        let labels = vec![None; payload.len()];
        Self {
            name,
            payload,
            labels,
        }
    }

    pub fn with_labels(mut self, labels: Vec<Option<String>>) -> Self {
        self.labels = labels;
        self
    }

    pub fn labels(&self) -> &[Option<String>] {
        &self.labels
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn payload(&self) -> &[TypeRef] {
        &self.payload
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    line: u32,
    name: String,
    generics: Vec<String>,
    bounds: Vec<Vec<String>>,
    cases: Vec<EnumCaseDecl>,
    conformances: Vec<String>,
    aliases: Vec<(String, TypeRef)>,
}

impl EnumDecl {
    pub fn new(line: u32, name: String, cases: Vec<EnumCaseDecl>) -> Self {
        Self {
            line,
            name,
            generics: Vec::new(),
            bounds: Vec::new(),
            cases,
            conformances: Vec::new(),
            aliases: Vec::new(),
        }
    }

    pub fn with_generics(mut self, generics: Vec<String>) -> Self {
        self.generics = generics;
        self
    }

    pub fn generics(&self) -> &[String] {
        &self.generics
    }

    pub fn with_bounds(mut self, bounds: Vec<Vec<String>>) -> Self {
        self.bounds = bounds;
        self
    }

    pub fn bound(&self, index: usize) -> &[String] {
        self.bounds.get(index).map_or(&[], Vec::as_slice)
    }

    pub fn with_conformances(mut self, conformances: Vec<String>) -> Self {
        self.conformances = conformances;
        self
    }

    pub fn conformances(&self) -> &[String] {
        &self.conformances
    }

    pub fn with_aliases(mut self, aliases: Vec<(String, TypeRef)>) -> Self {
        self.aliases = aliases;
        self
    }

    pub fn aliases(&self) -> &[(String, TypeRef)] {
        &self.aliases
    }

    pub fn has_payload(&self) -> bool {
        self.cases.iter().any(|c| !c.payload.is_empty())
    }

    pub fn line(&self) -> u32 {
        self.line
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn cases(&self) -> &[EnumCaseDecl] {
        &self.cases
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    name: String,
    mutable: bool,
    ty: TypeName,
    unowned: bool,
    weak: bool,
    default: Option<Expr>,
}

impl Field {
    pub fn new(name: String, mutable: bool, ty: impl Into<TypeRef>) -> Self {
        Self {
            name,
            mutable,
            ty: ty.into(),
            unowned: false,
            weak: false,
            default: None,
        }
    }

    pub fn with_default(mut self, default: Expr) -> Self {
        self.default = Some(default);
        self
    }

    pub fn default(&self) -> Option<&Expr> {
        self.default.as_ref()
    }

    pub fn as_weak(mut self) -> Self {
        self.weak = true;
        self
    }

    pub fn is_weak(&self) -> bool {
        self.weak
    }

    pub fn as_unowned(mut self) -> Self {
        self.unowned = true;
        self
    }

    pub fn is_unowned(&self) -> bool {
        self.unowned
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_mutable(&self) -> bool {
        self.mutable
    }

    pub fn ty(&self) -> &TypeRef {
        &self.ty
    }
}
