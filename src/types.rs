#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructId(usize);

impl StructId {
    pub fn new(index: usize) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnumId(usize);

impl EnumId {
    pub fn new(index: usize) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ty {
    Int,
    Double,
    Bool,
    Str,
    Char,
    Void,
    Struct(StructId),
    Class(StructId),
    Enum(EnumId),
    Param(usize),
    Assoc(usize),
    Func(usize),
    Tag(usize),
}

impl Ty {
    pub fn assoc(index: usize, id: usize) -> Ty {
        Ty::assoc_path(index, &[id])
    }

    pub const MAX_ASSOC_DEPTH: usize = 3;

    pub fn assoc_path(index: usize, ids: &[usize]) -> Ty {
        let depth = ids.len().clamp(1, Self::MAX_ASSOC_DEPTH);
        let mut packed = ((depth - 1) << 62) | ((index & 0x3fff) << 48);
        for (position, id) in ids.iter().take(depth).enumerate() {
            packed |= (id & 0xffff) << (32 - 16 * position);
        }
        Ty::Assoc(packed)
    }

    pub fn assoc_parts(packed: usize) -> (usize, Vec<usize>) {
        let depth = (packed >> 62) + 1;
        let index = (packed >> 48) & 0x3fff;
        let ids = (0..depth)
            .map(|position| (packed >> (32 - 16 * position)) & 0xffff)
            .collect();
        (index, ids)
    }

    pub fn split_assoc(packed: usize) -> (usize, usize) {
        let (index, ids) = Ty::assoc_parts(packed);
        (index, ids[ids.len() - 1])
    }

    pub fn from_builtin_name(name: &str) -> Option<Ty> {
        match name {
            "Int" => Some(Ty::Int),
            "Double" => Some(Ty::Double),
            "Bool" => Some(Ty::Bool),
            "String" => Some(Ty::Str),
            "Character" | "UnicodeScalar" => Some(Ty::Char),
            _ => None,
        }
    }

    pub fn is_param_like(self) -> bool {
        matches!(self, Ty::Param(_) | Ty::Assoc(_))
    }

    pub fn is_struct(self) -> bool {
        matches!(self, Ty::Struct(_))
    }

    pub fn is_class(self) -> bool {
        matches!(self, Ty::Class(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_handle_stays_two_words_so_that_deep_expressions_fit_the_default_stack() {
        assert!(std::mem::size_of::<Ty>() <= 16);
    }

    #[test]
    fn a_projection_of_a_projection_keeps_the_whole_path() {
        let Ty::Assoc(packed) = Ty::assoc_path(5, &[7, 0, 300]) else {
            panic!("expected an associated type");
        };
        assert_eq!(Ty::assoc_parts(packed), (5, vec![7, 0, 300]));
        let Ty::Assoc(single) = Ty::assoc_path(5, &[0]) else {
            panic!("expected an associated type");
        };
        assert_ne!(single, packed);
        assert_eq!(Ty::assoc_parts(single), (5, vec![0]));
    }

    #[test]
    fn an_associated_type_keeps_its_parameter_and_its_identifier() {
        let Ty::Assoc(packed) = Ty::assoc(3, 9) else {
            panic!("expected an associated type");
        };
        assert_eq!(Ty::split_assoc(packed), (3, 9));
    }
}
