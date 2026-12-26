use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct Descriptor {
    name: String,
    class: StructId,
    drop: String,
    parent: Option<Box<Descriptor>>,
    methods: Vec<String>,
    type_name: String,
    witnesses: Vec<String>,
    shows: Vec<String>,
}

impl Descriptor {
    pub fn new(
        name: String,
        class: StructId,
        drop: String,
        parent: Option<Box<Descriptor>>,
        methods: Vec<String>,
    ) -> Self {
        Self {
            name,
            class,
            drop,
            parent,
            methods,
            type_name: String::new(),
            witnesses: Vec::new(),
            shows: Vec::new(),
        }
    }

    pub fn with_witnesses(mut self, witnesses: Vec<String>) -> Self {
        self.witnesses = witnesses;
        self
    }

    pub fn witnesses(&self) -> &[String] {
        &self.witnesses
    }

    /// The functions that give the text of an instance: on its own, then inside
    /// another value.
    pub fn with_shows(mut self, shows: Vec<String>) -> Self {
        self.shows = shows;
        self
    }

    pub fn shows(&self) -> &[String] {
        &self.shows
    }

    pub fn with_type_name(mut self, type_name: String) -> Self {
        self.type_name = type_name;
        self
    }

    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn class(&self) -> StructId {
        self.class
    }

    pub fn drop(&self) -> &str {
        &self.drop
    }

    pub fn parent(&self) -> Option<&Descriptor> {
        self.parent.as_deref()
    }

    pub fn methods(&self) -> &[String] {
        &self.methods
    }

    pub fn chain(&self) -> Vec<&Descriptor> {
        let mut found = vec![self];
        let mut current = self.parent();
        while let Some(parent) = current {
            found.push(parent);
            current = parent.parent();
        }
        found
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayOp {
    Buffer,
    Get,
    Append,
    Set,
    Insert,
    RemoveLast,
    Concat,
    Remove,
    Unique,
}

impl ArrayOp {
    pub fn code(self) -> u8 {
        match self {
            ArrayOp::Buffer => 1,
            ArrayOp::Get => 2,
            ArrayOp::Append => 3,
            ArrayOp::Set => 4,
            ArrayOp::Insert => 5,
            ArrayOp::RemoveLast => 6,
            ArrayOp::Concat => 7,
            ArrayOp::Remove => 8,
            ArrayOp::Unique => 9,
        }
    }

    pub fn allocates(self) -> bool {
        !matches!(self, ArrayOp::Buffer | ArrayOp::Get)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictOp {
    Find,
    Set,
    Remove,
    Key,
    Value,
    Live,
    Ensure,
    Store,
}

impl DictOp {
    pub fn code(self) -> u8 {
        match self {
            DictOp::Find => 1,
            DictOp::Set => 2,
            DictOp::Remove => 3,
            DictOp::Key => 4,
            DictOp::Value => 5,
            DictOp::Live => 6,
            DictOp::Ensure => 7,
            DictOp::Store => 8,
        }
    }

    pub fn allocates(self) -> bool {
        matches!(
            self,
            DictOp::Set | DictOp::Remove | DictOp::Ensure | DictOp::Store
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrOp {
    Concat,
    Count,
    IsEmpty,
    FromInt,
    HasPrefix,
    HasSuffix,
    Contains,
    FromChar,
    CharAt,
    CharWidth,
    CharValue,
    CharFromInt,
    CharFromString,
    LastChar,
    Reversed,
    Uppercased,
    Lowercased,
    Prefix,
    Suffix,
    DropFirst,
    DropLast,
    Replace,
    Trimmed,
    ByteIndex,
    ScalarCount,
    ByteIndexFrom,
    ByteSlice,
    ScalarAt,
    ScalarSlice,
    Hash,
    DoubleExp,
    ParseDouble,
}

impl StrOp {
    pub fn result(self) -> Ty {
        match self {
            StrOp::Concat
            | StrOp::FromInt
            | StrOp::DoubleExp
            | StrOp::FromChar
            | StrOp::Reversed
            | StrOp::Uppercased
            | StrOp::Lowercased
            | StrOp::Prefix
            | StrOp::Suffix
            | StrOp::DropFirst
            | StrOp::DropLast
            | StrOp::Replace
            | StrOp::Trimmed
            | StrOp::ByteSlice
            | StrOp::ScalarSlice => Ty::Str,
            StrOp::Count
            | StrOp::CharWidth
            | StrOp::CharValue
            | StrOp::ByteIndex
            | StrOp::ByteIndexFrom
            | StrOp::Hash
            | StrOp::ScalarCount => Ty::Int,
            StrOp::CharAt
            | StrOp::ScalarAt
            | StrOp::CharFromInt
            | StrOp::CharFromString
            | StrOp::LastChar => Ty::Char,
            StrOp::ParseDouble => Ty::Double,
            StrOp::IsEmpty | StrOp::HasPrefix | StrOp::HasSuffix | StrOp::Contains => Ty::Bool,
        }
    }

    pub fn allocates(self) -> bool {
        matches!(
            self,
            StrOp::Concat
                | StrOp::FromInt
                | StrOp::DoubleExp
                | StrOp::FromChar
                | StrOp::Reversed
                | StrOp::Uppercased
                | StrOp::Lowercased
                | StrOp::Prefix
                | StrOp::Suffix
                | StrOp::DropFirst
                | StrOp::DropLast
                | StrOp::Replace
                | StrOp::Trimmed
                | StrOp::ByteSlice
                | StrOp::ScalarSlice
        )
    }

    pub fn code(self) -> u8 {
        match self {
            StrOp::Concat => 1,
            StrOp::Count => 2,
            StrOp::IsEmpty => 3,
            StrOp::FromInt => 4,
            StrOp::HasPrefix => 5,
            StrOp::HasSuffix => 6,
            StrOp::Contains => 7,
            StrOp::FromChar => 8,
            StrOp::CharAt => 9,
            StrOp::CharWidth => 10,
            StrOp::CharValue => 11,
            StrOp::CharFromInt => 12,
            StrOp::CharFromString => 13,
            StrOp::LastChar => 14,
            StrOp::Reversed => 15,
            StrOp::Uppercased => 16,
            StrOp::Lowercased => 17,
            StrOp::Prefix => 18,
            StrOp::Suffix => 19,
            StrOp::DropFirst => 20,
            StrOp::DropLast => 21,
            StrOp::Replace => 22,
            StrOp::Trimmed => 23,
            StrOp::ByteIndex => 24,
            StrOp::ScalarCount => 25,
            StrOp::ByteIndexFrom => 26,
            StrOp::ByteSlice => 27,
            StrOp::ScalarAt => 28,
            StrOp::ScalarSlice => 29,
            StrOp::Hash => 30,
            StrOp::DoubleExp => 31,
            StrOp::ParseDouble => 32,
        }
    }
}
