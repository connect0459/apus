use crate::lexer::{Spanned, Token};

const ARRAY: &str = include_str!("array_prelude.swift");
const LAZY: &str = include_str!("lazy_prelude.swift");
const DESCRIBABLE: &str = include_str!("describable_prelude.swift");
const SEQUENCE: &str = include_str!("sequence_prelude.swift");
const DOUBLE: &str = include_str!("double_prelude.swift");
const UNITTEST: &str = include_str!("unittest_prelude.swift");
const RADIX: &str = include_str!("radix_prelude.swift");
const MANAGED: &str = include_str!("managed_prelude.swift");
const HASHER: &str = include_str!("hasher_prelude.swift");

const ARRAY_WORDS: [&str; 6] = [
    "prefix",
    "suffix",
    "dropFirst",
    "dropLast",
    "reversed",
    "drop",
];

pub fn extras(tokens: &[Spanned]) -> String {
    let mut array = false;
    let mut lazy = false;
    let mut describable = false;
    let mut sequence = false;
    let mut managed = false;
    let mut radix = false;
    let mut unittest = false;
    let mut double = false;
    let mut hasher = false;
    for spanned in tokens {
        double |= matches!(spanned.token(), Token::Double(_));
        if let Token::Ident(word) = spanned.token() {
            array |= ARRAY_WORDS.contains(&word.as_str());
            lazy |= word == "lazy";
            describable |= word == "CustomStringConvertible";
            sequence |= matches!(
                word.as_str(),
                "Sequence" | "IteratorProtocol" | "Collection"
            );
            radix |= word == "radix";
            unittest |= word == "StdlibUnittest";
            double |= word == "Double";
            hasher |= word == "Hasher";
            managed |= matches!(word.as_str(), "ManagedBuffer" | "ManagedBufferPointer");
        }
    }
    let mut text = String::new();
    if array {
        text.push_str(ARRAY);
    }
    if lazy {
        text.push_str(LAZY);
    }
    if describable {
        text.push_str(DESCRIBABLE);
    }
    if sequence {
        text.push_str(SEQUENCE);
    }
    if hasher {
        text.push_str(HASHER);
    }
    if managed {
        text.push_str(MANAGED);
    }
    if radix {
        text.push_str(RADIX);
    }
    if unittest {
        text.push_str(UNITTEST);
    }
    if double {
        text.push_str(DOUBLE);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn extras_of(source: &str) -> String {
        extras(&lex(source).unwrap())
    }

    #[test]
    fn a_program_that_uses_none_of_the_library_words_gets_no_extra_source() {
        assert_eq!(extras_of("func main() { print(1) }"), "");
    }

    #[test]
    fn a_word_of_the_array_library_adds_its_source_only() {
        let text = extras_of("func main() { let a = [1].reversed() }");
        assert!(text.contains("func _arrayReversed"));
        assert!(!text.contains("LazySequence"));
    }

    #[test]
    fn a_floating_point_literal_adds_the_double_text_function() {
        let text = extras_of("func main() { print(2.5) }");
        assert!(text.contains("func _doubleText"));
    }

    #[test]
    fn the_double_word_adds_the_double_text_function() {
        let text = extras_of("func f(_ x: Double) { }");
        assert!(text.contains("func _doubleText"));
    }

    #[test]
    fn the_radix_word_adds_the_integer_text_function() {
        let text = extras_of("func main() { print(String(5, radix: 2)) }");
        assert!(text.contains("func _intText"));
    }

    #[test]
    fn the_collection_word_adds_the_sequence_library() {
        let text = extras_of("func f<C: Collection>(_ c: C) { }");
        assert!(text.contains("protocol Collection"));
    }

    #[test]
    fn the_custom_string_convertible_word_adds_its_protocol() {
        let text = extras_of("struct S: CustomStringConvertible { }");
        assert!(text.contains("protocol CustomStringConvertible"));
        assert!(!text.contains("LazySequence"));
    }

    #[test]
    fn the_sequence_words_add_the_sequence_protocols() {
        for source in ["struct S: Sequence { }", "struct S: IteratorProtocol { }"] {
            let text = extras_of(source);
            assert!(text.contains("protocol Sequence"));
            assert!(text.contains("protocol IteratorProtocol"));
        }
    }

    #[test]
    fn the_managed_buffer_words_add_the_managed_buffer_library() {
        for source in [
            "var b: ManagedBuffer<Int, Int>? = nil",
            "var p: ManagedBufferPointer<Int, Int>? = nil",
        ] {
            let text = extras_of(source);
            assert!(text.contains("class ManagedBuffer"));
            assert!(!text.contains("LazySequence"));
        }
    }

    #[test]
    fn the_lazy_word_adds_the_lazy_library() {
        let text = extras_of("func main() { let a = [1].lazy }");
        assert!(text.contains("struct LazySequence"));
        assert!(!text.contains("func _arrayReversed"));
    }
}
