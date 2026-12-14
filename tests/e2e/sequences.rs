use super::*;

#[test]
fn an_array_takes_prefixes_suffixes_drops_and_reverses_into_new_arrays() {
    assert_eq!(
        main_printing(
            "func show(_ xs: [Int]) {\n  print(xs.map { String($0) }.joined(separator: \",\"))\n}\nlet a = [1, 2, 3, 4, 5]\nshow(a.prefix(2))\nshow(a.suffix(2))\nshow(a.dropFirst())\nshow(a.dropFirst(3))\nshow(a.dropLast())\nshow(a.dropLast(4))\nshow(a.reversed())\nprint(a.prefix(10).count)\nshow(a.prefix(while: { $0 < 3 }))\nshow(a.drop(while: { $0 < 3 }))\nprint([\"a\", \"b\"].reversed().joined(separator: \"\"))\nlet e: [Int] = []\nprint(e.reversed().count)\nprint(a.dropFirst(9).count)"
        ),
        "1,2\n4,5\n2,3,4,5\n4,5\n1,2,3,4\n1\n5,4,3,2,1\n5\n1,2\n3,4,5\nba\n0\n0\n"
    );
}

#[test]
fn a_string_takes_a_prefix_or_drops_while_a_condition_holds() {
    assert_eq!(
        main_printing(
            "let s = \"aab1c\"\nprint(s.prefix(while: { $0 != \"1\" }))\nprint(s.drop(while: { $0 == \"a\" }))"
        ),
        "aab\nb1c\n"
    );
}

#[test]
fn a_negative_count_to_prefix_traps() {
    run_expecting_a_crash("func main() {\n  let a = [1, 2]\n  print(a.prefix(-1).count)\n}");
}

#[test]
fn a_lazy_sequence_evaluates_only_the_elements_that_a_result_needs() {
    assert_eq!(
        main_printing(
            "func show(_ xs: [Int]) {\n  print(xs.map { String($0) }.joined(separator: \",\"))\n}\nvar seen = 0\nlet doubled = [1, 2, 3, 4, 5, 6].lazy.map { (x: Int) -> Int in\n  seen += 1\n  return x * 2\n}\nlet big = doubled.filter { $0 > 4 }\nprint(seen)\nprint(big.first ?? -1)\nprint(seen)\nshow(Array(big.prefix(2)))\nprint(seen)"
        ),
        "0\n6\n3\n6,8\n7\n"
    );
}

#[test]
fn a_lazy_sequence_can_be_restarted_looped_over_and_stopped_early() {
    assert_eq!(
        main_printing(
            "var seen = 0\nlet l = [5, 6, 7, 8].lazy.map { (x: Int) -> Int in\n  seen += 1\n  return x + 1\n}\nfor x in l {\n  if x > 7 { break }\n  print(x)\n}\nprint(seen)\nprint(l.count)\nprint(seen)\nprint(l.isEmpty)\nfor y in l.filter({ $0 % 2 == 0 }) { print(y) }"
        ),
        "6\n7\n3\n4\n7\nfalse\n6\n8\n"
    );
}

#[test]
fn lazy_sequences_offer_the_filtering_and_searching_members() {
    assert_eq!(
        main_printing(
            "func show(_ xs: [Int]) {\n  print(xs.map { String($0) }.joined(separator: \",\"))\n}\nlet a = [1, 2, 3, 4, 5, 6]\nprint(a.lazy.prefix(while: { $0 < 4 }).reduce(0, +))\nshow(Array(a.lazy.drop(while: { $0 < 4 })))\nshow(Array(a.lazy.dropFirst(4)))\nshow(Array(a.lazy.compactMap { (x: Int) -> Int? in\n  if x % 2 == 0 { return x * 10 }\n  return nil\n}))\nprint(a.lazy.first(where: { $0 > 3 }) ?? 0)\nprint(a.lazy.contains(where: { $0 == 9 }))\nprint(a.lazy.allSatisfy { $0 > 0 })\nvar total = 0\na.lazy.filter { $0 > 4 }.forEach { total += $0 }\nprint(total)\nshow(Array(a.lazy.enumerated().map { $0.offset * $0.element }.prefix(3)))\nprint(Set(a.lazy.map { $0 % 3 }).count)"
        ),
        "6\n4,5,6\n5,6\n20,40,60\n4\nfalse\ntrue\n11\n0,2,6\n3\n"
    );
}

#[test]
fn a_lazy_sequence_can_start_from_a_string_a_set_a_dictionary_or_a_range() {
    assert_eq!(
        main_printing(
            "func show(_ xs: [Int]) {\n  print(xs.map { String($0) }.joined(separator: \",\"))\n}\nprint(Array(\"abc\".lazy.map { String($0) + \"!\" }).joined(separator: \"\"))\nlet s: Set<Int> = [4]\nshow(Array(s.lazy.map { $0 + 1 }))\nlet d = [\"k\": 1]\nshow(Array(d.lazy.map { $0.1 }))\nshow(Array((1...4).lazy.filter { $0 % 2 == 1 }))\nshow(Array((0..<3).lazy.map { $0 * $0 }))"
        ),
        "a!b!c!\n5\n1\n1,3\n0,1,4\n"
    );
}

#[test]
fn a_member_named_lazy_still_works_on_a_type_that_declares_it() {
    assert_eq!(
        run(
            "struct Flags {\n  var lazy: Int\n}\nfunc main() {\n  let f = Flags(lazy: 3)\n  print(f.lazy)\n}"
        ),
        "3\n"
    );
}

#[test]
fn the_library_members_reject_wrong_arguments() {
    for (body, message) in [
        (
            "let a = [1]\n  let b = a.prefix()",
            "takes 1 argument(s), but 0 were given",
        ),
        ("let b = 5.lazy", "has no members"),
        (
            "let a = [1]\n  let b = a.reversed(1)",
            "takes 0 argument(s), but 1 were given",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        assert!(build_error(&source).contains(message), "{body}");
    }
}

const COUNTER: &str = "struct Counter: IteratorProtocol {\n  var i: Int\n  var end: Int\n  mutating func next() -> Int? {\n    if i >= end { return nil }\n    i += 1\n    return i\n  }\n}\nstruct Upto: Sequence {\n  var end: Int\n  func makeIterator() -> Counter { return Counter(i: 0, end: end) }\n}\n";

#[test]
fn a_for_loop_walks_a_type_that_conforms_to_sequence() {
    let source = format!(
        "{COUNTER}func main() {{\n  for x in Upto(end: 3) {{\n    if x == 2 {{ continue }}\n    print(x)\n  }}\n}}"
    );
    assert_eq!(run(&source), "1\n3\n");
}

#[test]
fn a_for_loop_walks_a_value_of_a_type_parameter_bounded_by_sequence() {
    let source = format!(
        "{COUNTER}func total<S: Sequence>(_ s: S) -> Int {{\n  var n = 0\n  for _ in s {{ n += 1 }}\n  return n\n}}\nfunc main() {{\n  print(total(Upto(end: 4)), total([1, 2]), total(Set([5, 6, 7])), total([\"a\": 1]))\n}}"
    );
    assert_eq!(run(&source), "4 2 3 1\n");
}

#[test]
fn the_elements_of_nested_sequences_are_reached_through_associated_types() {
    let source = "func flatten<Element, Seq: Sequence, Inner: Sequence>(_ outer: Seq) -> [Element]\n    where Seq.Iterator.Element == Inner, Inner.Iterator.Element == Element {\n  var result = [Element]()\n  for inner in outer {\n    for x in inner { result.append(x) }\n  }\n  return result\n}\nfunc main() {\n  print(flatten([[1, 2], [3]]))\n}";
    assert_eq!(run(source), "[1, 2, 3]\n");
}

#[test]
fn append_contents_of_adds_every_element_of_a_sequence() {
    let source = "func main() {\n  var a = [1]\n  a.append(contentsOf: [2, 3])\n  a.append(contentsOf: 4...5)\n  print(a)\n}";
    assert_eq!(run(source), "[1, 2, 3, 4, 5]\n");
}

#[test]
fn lazy_reversed_walks_a_sequence_from_its_end() {
    let source = "func main() {\n  let r = [1, 2, 3, 4].lazy.reversed()\n  print(Array(r.filter { $0 % 2 == 0 }.map { $0 / 2 }))\n}";
    assert_eq!(run(source), "[2, 1]\n");
}

#[test]
fn a_for_loop_over_something_that_is_not_a_sequence_is_rejected() {
    let source = "struct S { var n: Int }\nfunc main() {\n  for x in S(n: 1) { print(x) }\n}";
    assert!(build_error(source).contains("Sequence"));
}

#[test]
fn a_string_and_the_ranges_conform_to_sequence() {
    let source = "func total<S: Sequence>(_ s: S) -> Int {\n  var n = 0\n  for _ in s { n += 1 }\n  return n\n}\nfunc first<S: Sequence>(_ s: S) -> S.Iterator.Element? {\n  var it = s.makeIterator()\n  return it.next()\n}\nfunc main() {\n  print(total(\"h\u{e9}llo\"), total(0..<5), total(1...5), total(2..<2))\n  print(first(\"abc\")!, first(3..<9)!, first(1...2)!)\n}";
    assert_eq!(run(source), "5 5 5 0\na 3 1\n");
}

#[test]
fn append_contents_of_takes_a_range_held_as_a_value() {
    let source = "func main() {\n  var a = [Int]()\n  a.append(contentsOf: 3..<6)\n  print(a)\n}";
    assert_eq!(run(source), "[3, 4, 5]\n");
}

#[test]
fn a_range_is_not_a_value_where_no_sequence_is_named() {
    let source = "func main() {\n  let r = 0..<3\n}";
    assert!(build_error(source).contains("range"));
}

#[test]
fn a_sequence_has_map_filter_compact_map_and_reduce() {
    let source = format!(
        "{COUNTER}func main() {{\n  print(Upto(end: 4).map {{ $0 * 2 }}, Upto(end: 5).filter {{ $0 % 2 == 1 }})\n  print((1...4).compactMap {{ $0 % 2 == 0 ? $0 : nil }}, (1...4).reduce(10) {{ $0 + $1 }})\n  print(\"abc\".map {{ String($0) + \".\" }})\n}}"
    );
    assert_eq!(
        run(&source),
        "[2, 4, 6, 8] [1, 3, 5]\n[2, 4] 20\n[\"a.\", \"b.\", \"c.\"]\n"
    );
}

#[test]
fn a_sequence_has_first_where_contains_where_all_satisfy_and_for_each() {
    let source = format!(
        "{COUNTER}func main() {{\n  let s = Upto(end: 3)\n  print(s.first(where: {{ $0 > 1 }})!, s.contains(where: {{ $0 == 9 }}), s.allSatisfy {{ $0 > 0 }})\n  s.forEach {{ print($0) }}\n}}"
    );
    assert_eq!(run(&source), "2 false true\n1\n2\n3\n");
}

#[test]
fn the_element_of_a_sequence_is_written_without_the_iterator() {
    let source = "func sum<S: Sequence>(_ s: S) -> Int where S.Element == Int {\n  return s.reduce(0) { $0 + $1 }\n}\nfunc first<S: Sequence>(_ s: S) -> S.Element? {\n  var it = s.makeIterator()\n  return it.next()\n}\nfunc main() {\n  print(sum(1...4), sum([1, 2]), first(\"xy\")!)\n}";
    assert_eq!(run(source), "10 3 x\n");
}

#[test]
fn the_builtin_methods_of_an_array_win_over_those_of_a_sequence() {
    let source = "func total<S: Sequence>(_ s: S) -> Int { var n = 0\n  for _ in s { n += 1 }\n  return n }\nfunc main() {\n  print([1, 2, 3].map { $0 + 1 }, total([1]))\n}";
    assert_eq!(run(source), "[2, 3, 4] 1\n");
}

#[test]
fn a_protocol_extension_may_name_an_associated_type_without_self() {
    let source = "protocol Bag {\n  associatedtype Item\n  func first() -> Item\n}\nextension Bag {\n  func again() -> Item { return first() }\n}\nstruct Ints: Bag { func first() -> Int { return 5 } }\nfunc main() {\n  print(Ints().again())\n}";
    assert_eq!(run(source), "5\n");
}
