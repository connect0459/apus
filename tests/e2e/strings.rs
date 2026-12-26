use super::*;

#[test]
fn a_payload_enum_may_carry_a_string_and_another_type_at_the_same_position() {
    let source = "enum Value {\n  case number(Int)\n  case text(String)\n  case flag(Bool)\n  case pair(String, Int)\n}\nfunc show(_ v: Value) {\n  switch v {\n  case .number(let n): print(n)\n  case .text(let s): print(s)\n  case .flag(let b): print(b)\n  case .pair(let s, let n):\n    print(s)\n    print(n)\n  }\n}\nfunc main() {\n  show(Value.number(7))\n  show(Value.text(\"hi\"))\n  show(Value.flag(true))\n  show(Value.pair(\"k\", 3))\n}";
    assert_eq!(run(source), "7\nhi\ntrue\nk\n3\n");
}

#[test]
fn a_string_can_be_stored_copied_and_returned_through_every_kind_of_owner() {
    let source = "struct Label {\n  var text: String\n  var n: Int\n}\nclass Holder {\n  var label: Label\n  var name: String\n}\nfunc pick(_ flag: Bool) -> String {\n  let a = \"first\"\n  let b = \"second\"\n  if flag { return a }\n  return b\n}\nfunc main() {\n  var l = Label(text: \"x\", n: 1)\n  let copy = l\n  l.text = \"y\"\n  let h = Holder(label: copy, name: pick(false))\n  var o: String? = pick(true)\n  print(l.text)\n  print(copy.text)\n  print(h.label.text)\n  print(h.name)\n  if let s = o { print(s) }\n  o = nil\n  if o == nil { print(0) }\n}";
    assert_eq!(run(source), "y\nx\nx\nsecond\nfirst\n0\n");
}

#[test]
fn strings_can_be_concatenated_with_plus() {
    let source = "func main() {\n  let a = \"foo\"\n  let b = \"bar\"\n  let c = a + b\n  print(c)\n  print(a + \"-\" + b + \"!\")\n  print(\"\" + \"x\")\n  print(\"x\" + \"\")\n  print(\"\" + \"\")\n}";
    assert_eq!(run(source), "foobar\nfoo-bar!\nx\nx\n\n");
}

#[test]
fn a_string_can_be_extended_with_plus_equals() {
    let source = "func main() {\n  var s = \"a\"\n  s += \"b\"\n  s += \"cd\"\n  print(s)\n  s += s\n  print(s)\n  var t = \"\"\n  var i = 0\n  while i < 5 {\n    t += \"x\"\n    i += 1\n  }\n  print(t)\n}";
    assert_eq!(run(source), "abcd\nabcdabcd\nxxxxx\n");
}

#[test]
fn count_and_is_empty_describe_the_bytes_of_a_string() {
    let source = "func main() {\n  let s = \"hello\"\n  print(s.count)\n  print(s.isEmpty)\n  print(\"\".count)\n  print(\"\".isEmpty)\n  print((s + \" world\").count)\n  print((\"\" + \"\").isEmpty)\n  print(\"é\".count)\n}";
    assert_eq!(run(source), "5\nfalse\n0\ntrue\n11\ntrue\n2\n");
}

#[test]
fn a_concatenated_string_can_be_compared_switched_on_and_passed_around() {
    let source = "func twice(_ s: String) -> String { return s + s }\nfunc kind(_ s: String) -> Int {\n  switch s {\n  case \"ab\": return 1\n  case \"abab\": return 2\n  default: return 0\n  }\n}\nfunc main() {\n  let ab = \"a\" + \"b\"\n  print(ab == \"ab\")\n  print(kind(ab))\n  print(kind(twice(ab)))\n  print(kind(twice(twice(\"x\"))))\n  if twice(ab) == \"abab\" { print(1) }\n}";
    assert_eq!(run(source), "true\n1\n2\n0\n1\n");
}

#[test]
fn a_concatenated_string_can_be_stored_in_every_kind_of_owner() {
    let source = "struct Label {\n  var text: String\n}\nclass Holder {\n  var label: Label\n  var name: String\n}\nfunc build(_ n: Int) -> String {\n  var s = \"n\"\n  var i = 0\n  while i < n {\n    s += \"!\"\n    i += 1\n  }\n  return s\n}\nfunc main() {\n  let h = Holder(label: Label(text: build(1)), name: build(2))\n  h.name = h.name + h.label.text\n  h.label.text += \"?\"\n  var o: String? = build(3)\n  print(h.name)\n  print(h.label.text)\n  if let s = o { print(s + \".\") }\n  o = nil\n  if o == nil { print(0) }\n}";
    assert_eq!(run(source), "n!!n!\nn!?\nn!!!.\n0\n");
}

#[test]
fn many_concatenations_in_a_loop_do_not_crash() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    let s = \"item\" + \"-\" + \"x\"\n    total += s.count\n    i += 1\n  }\n  print(total)\n  var big = \"\"\n  var j = 0\n  while j < 1000 {\n    big += \"ab\"\n    j += 1\n  }\n  print(big.count)\n}";
    assert_eq!(run(source), "120000\n2000\n");
}

#[test]
fn a_string_cannot_be_combined_with_other_types_or_operators() {
    assert!(build_error("func main() { print(\"a\" + 1) }").contains("expected String"));
    assert!(build_error("func main() { print(1 + \"a\") }").contains("expected Int"));
    assert!(build_error("func main() { print(\"a\" - \"b\") }").contains("expected Int"));
    assert!(
        build_error("func main() {\n  var s = \"a\"\n  s -= \"b\"\n}").contains("expected Int")
    );
    assert!(build_error("func main() {\n  var s = \"a\"\n  s += 1\n}").contains("expected String"));
}

#[test]
fn a_string_has_only_the_members_count_and_is_empty() {
    assert!(build_error("func main() { print(\"a\".length) }").contains("length"));
    assert!(!build_error("func main() {\n  let s = \"a\"\n  s.count = 1\n}").is_empty());
}

#[test]
fn strings_are_ordered_by_their_bytes() {
    let source = "func main() {\n  print(\"a\" < \"b\")\n  print(\"b\" < \"a\")\n  print(\"a\" < \"ab\")\n  print(\"abc\" > \"ab\")\n  print(\"b\" > \"abc\")\n  print(\"ab\" <= \"ab\")\n  print(\"ab\" >= \"ab\")\n  print(\"ab\" < \"ab\")\n  print(\"\" < \"a\")\n  print(\"a\" <= \"\")\n  print(\"z\" < \"é\")\n  let x = \"ap\" + \"ple\"\n  print(x < \"pear\")\n}";
    assert_eq!(
        run(source),
        "true\nfalse\ntrue\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\n"
    );
}

#[test]
fn a_string_is_comparable_through_a_constraint() {
    let source = "func largest<T: Comparable>(_ a: T, _ b: T) -> T {\n  if a > b { return a }\n  return b\n}\nfunc main() {\n  print(largest(\"pear\", \"apple\"))\n  print(largest(\"a\" + \"z\", \"b\"))\n  print(largest(3, 9))\n}";
    assert_eq!(run(source), "pear\nb\n9\n");
}

#[test]
fn ordering_a_string_with_another_type_is_rejected() {
    assert!(build_error("func main() { print(\"a\" < 1) }").contains("expected String"));
    assert!(build_error("func main() { print(1 < \"a\") }").contains("expected Int"));
}

#[test]
fn a_string_can_be_made_from_an_integer_a_boolean_or_a_string() {
    let source = "func main() {\n  print(String(42))\n  print(String(0))\n  print(String(-7))\n  print(String(9223372036854775807))\n  print(String(-9223372036854775807 - 1))\n  print(String(true))\n  print(String(false))\n  print(String(\"same\"))\n  print(String(1 + 2) + \"!\")\n  print(\"n=\" + String(5))\n  print(String(12345).count)\n}";
    assert_eq!(
        run(source),
        "42\n0\n-7\n9223372036854775807\n-9223372036854775808\ntrue\nfalse\nsame\n3!\nn=5\n5\n"
    );
}

#[test]
fn a_string_can_be_made_from_an_enum_without_payloads() {
    let source = "enum Color { case red, green, blue }\nfunc name(_ c: Color) -> String { return String(c) }\nfunc main() {\n  print(String(Color.green))\n  print(name(Color.blue) + \"/\" + name(Color.red))\n}";
    assert_eq!(run(source), "green\nblue/red\n");
}

#[test]
fn converting_strings_in_a_loop_does_not_leak() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    total += String(i).count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "88890\n");
}

#[test]
fn a_string_can_be_tested_for_a_prefix_a_suffix_and_a_substring() {
    let source = "func main() {\n  let s = \"hello world\"\n  print(s.hasPrefix(\"hello\"))\n  print(s.hasPrefix(\"world\"))\n  print(s.hasSuffix(\"world\"))\n  print(s.hasSuffix(\"hello\"))\n  print(s.contains(\"o w\"))\n  print(s.contains(\"xyz\"))\n  print(s.hasPrefix(\"\"))\n  print(s.hasSuffix(\"\"))\n  print(s.contains(\"\"))\n  print(s.hasPrefix(s))\n  print(s.hasPrefix(s + \"!\"))\n  print(s.hasSuffix(s + \"!\"))\n  print(s.contains(s + \"!\"))\n  print(\"\".hasPrefix(\"a\"))\n  print(\"\".contains(\"\"))\n  print((\"ab\" + \"cd\").hasSuffix(\"cd\"))\n  print(\"é!\".hasPrefix(\"é\"))\n  print(\"abc\".contains(\"c\"))\n}";
    assert_eq!(
        run(source),
        "true\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn string_conversions_and_searches_are_rejected_when_misused() {
    assert!(
        build_error("struct P { var x: Int }\nfunc main() { print(String(P(x: 1))) }")
            .contains("cannot convert")
    );
    assert!(build_error("func main() { print(String()) }").contains("String"));
    assert!(build_error("func main() { print(String(1, 2)) }").contains("String"));
    assert!(build_error("func main() { print(String(value: 1)) }").contains("String"));
    assert!(build_error("func main() { print(\"a\".hasPrefix(1)) }").contains("expected String"));
    assert!(build_error("func main() { print(\"a\".hasPrefix()) }").contains("hasPrefix"));
    assert!(build_error("func main() { print(\"a\".shout()) }").contains("shout"));
}

#[test]
fn a_string_literal_may_embed_expressions() {
    let source = "enum Color { case red, green }\nstruct P {\n  var name: String\n}\nfunc twice(_ n: Int) -> Int { return n * 2 }\nfunc main() {\n  let a = 4\n  let s = \"hi\"\n  print(\"x=\\(1 + 2)\")\n  print(\"\\(a) and \\(s)!\")\n  print(\"\\(true)/\\(Color.green)\")\n  print(\"twice: \\(twice(a))\")\n  print(\"len \\(s.count)\")\n  print(\"\\(a)\")\n  print(\"\\(a)\\(a)\")\n  print(\"[\\(P(name: \"q\").name)]\")\n  print(\"\\(-a)\")\n}";
    assert_eq!(
        run(source),
        "x=3\n4 and hi!\ntrue/green\ntwice: 8\nlen 2\n4\n44\n[q]\n-4\n"
    );
}

#[test]
fn an_embedded_expression_may_contain_strings_and_interpolations() {
    let source = "func main() {\n  let n = 7\n  print(\"a\\(\"in\" + \"ner\")b\")\n  print(\"a\\(\"b\\(n)c\")d\")\n  print(\"(\\(n))\")\n  print(\"\\(\"\\(\"x\")\")\")\n}";
    assert_eq!(run(source), "ainnerb\nab7cd\n(7)\nx\n");
}

#[test]
fn an_escaped_backslash_does_not_start_an_interpolation() {
    let source =
        "func main() {\n  print(\"\\\\(1)\")\n  print(\"a\\nb\")\n  print(\"q\\\"\\(1)\\\"\")\n}";
    assert_eq!(run(source), "\\(1)\na\nb\nq\"1\"\n");
}

#[test]
fn an_interpolated_string_is_an_ordinary_string() {
    let source = "func label(_ n: Int) -> String { return \"#\\(n)\" }\nfunc main() {\n  var s = \"\"\n  var i = 0\n  while i < 3 {\n    s += label(i)\n    i += 1\n  }\n  print(s)\n  print(s.count)\n  switch label(2) {\n  case \"#2\": print(1)\n  default: print(0)\n  }\n  print(label(5) == \"#5\")\n  let t: String? = \"o\\(1)\"\n  if let u = t { print(u) }\n}";
    assert_eq!(run(source), "#0#1#2\n6\n1\ntrue\no1\n");
}

#[test]
fn interpolating_in_a_loop_does_not_leak() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    let s = \"item \\(i) of \\(i + 1)\"\n    total += s.count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "357784\n");
}

#[test]
fn a_value_of_an_unconstrained_type_parameter_is_interpolated_as_its_text() {
    let source =
        "func show<T>(_ x: T) {\n  print(\"\\(x)\")\n}\nfunc main() {\n  show(1)\n  show(\"a\")\n}";
    assert_eq!(run(source), "1\na\n");
}

#[test]
fn a_malformed_interpolation_is_an_error() {
    assert!(!build_error("func main() { print(\"a\\()\") }").is_empty());
    assert!(build_error("func main() { print(\"a\\(1\") }").contains("interpolation"));
    assert!(!build_error("func main() { print(\"a\\(1 +)\") }").is_empty());
}

pub(super) const SHAPES_ENUM: &str = "enum Color { case red, green }\nenum Shape {\n  case circle(Int)\n  case rect(Int, Int)\n  case tinted(Color)\n  case empty\n}\nfunc area(_ s: Shape) -> Int {\n  switch s {\n  case .circle(let r): return 3 * r * r\n  case .rect(let w, let h): return w * h\n  case .tinted(let c):\n    if c == Color.red { return 1 }\n    return 2\n  case .empty: return 0\n  }\n}\n";

#[test]
fn an_enum_case_may_omit_the_type_name_where_the_type_is_known() {
    let source = "enum Color { case red, green }\nenum Shape {\n  case circle(Int)\n  case rect(Int, Int)\n  case empty\n}\nfunc area(_ s: Shape) -> Int {\n  switch s {\n  case .circle(let r): return 3 * r * r\n  case .rect(let w, let h): return w * h\n  case .empty: return 0\n  }\n}\nfunc make(_ n: Int) -> Shape {\n  if n == 0 { return .empty }\n  return .circle(n)\n}\nfunc main() {\n  let a: Shape = .circle(2)\n  let b: Shape = .rect(3, 4)\n  var c: Shape = .empty\n  print(area(a))\n  print(area(b))\n  print(area(c))\n  c = .rect(1, 5)\n  print(area(c))\n  print(area(.circle(1)))\n  print(area(make(0)))\n  print(area(make(3)))\n  let g: Color = .green\n  print(g == Color.green)\n}";
    assert_eq!(run(source), "12\n12\n0\n5\n3\n0\n27\ntrue\n");
}

#[test]
fn an_implicit_case_works_as_a_member_value_a_payload_and_an_operand() {
    let source = "enum Color { case red, green }\nenum Mark {\n  case tint(Color)\n  case none\n}\nstruct Pixel {\n  var color: Color\n  var mark: Mark\n}\nfunc main() {\n  let p = Pixel(color: .green, mark: .tint(.red))\n  print(p.color == .green)\n  print(.green == p.color)\n  print(p.color != .red)\n  switch p.mark {\n  case .tint(let c): print(c == .red)\n  case .none: print(false)\n  }\n  var q = p\n  q.color = .red\n  print(q.color == Color.red)\n}";
    assert_eq!(run(source), "true\ntrue\ntrue\ntrue\ntrue\n");
}

#[test]
fn an_implicit_case_sees_through_an_optional() {
    let source = "enum Color { case red, green }\nfunc show(_ c: Color?) {\n  if let v = c { print(v == .red) } else { print(0) }\n}\nfunc main() {\n  let a: Color? = .red\n  let b: Color? = .none\n  let n: Int? = .some(4)\n  let m: Int? = .none\n  show(a)\n  show(b)\n  show(.green)\n  if let v = n { print(v) }\n  if m == nil { print(9) }\n}";
    assert_eq!(run(source), "true\n0\nfalse\n4\n9\n");
}

#[test]
fn an_implicit_case_of_a_generic_enum_takes_its_arguments_from_the_context() {
    let source = "enum Maybe<T> {\n  case some(T)\n  case nothing\n}\nfunc unwrap(_ m: Maybe<Int>, or d: Int) -> Int {\n  switch m {\n  case .some(let v): return v\n  case .nothing: return d\n  }\n}\nfunc main() {\n  let a: Maybe<Int> = .some(7)\n  let b: Maybe<Int> = .nothing\n  print(unwrap(a, or: 0))\n  print(unwrap(b, or: 5))\n  print(unwrap(.some(1), or: 0))\n}";
    assert_eq!(run(source), "7\n5\n1\n");
}

#[test]
fn an_implicit_case_is_checked_against_the_enum_of_the_context() {
    let source = format!(
        "{SHAPES_ENUM}func main() {{\n  let s: Shape = .tinted(.green)\n  print(area(s))\n  print(area(.tinted(.red)))\n}}"
    );
    assert_eq!(run(&source), "2\n1\n");
}

#[test]
fn an_implicit_case_without_a_context_is_rejected() {
    assert!(build_error("enum E { case a }\nfunc main() {\n  let x = .a\n}").contains("context"));
    assert!(build_error("enum E { case a }\nfunc main() {\n  print(.a)\n}").contains("context"));
}

#[test]
fn an_implicit_case_needs_an_enum_context_that_has_the_case() {
    let not_enum = "func main() {\n  let n: Int = .a\n}";
    assert!(build_error(not_enum).contains("enum"));
    let unknown = "enum E { case a }\nfunc main() {\n  let e: E = .b\n}";
    assert!(build_error(unknown).contains("'b'"));
    let optional_of_int = "func main() {\n  let n: Int? = .a\n}";
    assert!(!build_error(optional_of_int).is_empty());
}

#[test]
fn an_implicit_case_with_values_follows_the_rules_of_a_qualified_one() {
    let missing = "enum E { case a(Int) }\nfunc main() {\n  let e: E = .a\n}";
    assert!(build_error(missing).contains("carries values"));
    let count = "enum E { case a(Int) }\nfunc main() {\n  let e: E = .a(1, 2)\n}";
    assert!(build_error(count).contains("takes 1 value"));
    let wrong = "enum E { case a(Int) }\nfunc main() {\n  let e: E = .a(true)\n}";
    assert!(build_error(wrong).contains("expected Int"));
    let extra = "enum E { case a }\nfunc main() {\n  let e: E = .a(1)\n}";
    assert!(!build_error(extra).is_empty());
}

#[test]
fn a_local_named_like_the_enum_does_not_hide_an_implicit_case() {
    let source = "enum Color { case red, green }\nfunc main() {\n  let Color = 5\n  let c: Color = .red\n  print(c == .red)\n  print(Color)\n}";
    assert_eq!(run(source), "true\n5\n");
}

#[test]
fn a_string_literal_in_a_character_context_is_a_character() {
    let source = "func show(_ c: Character) { print(c) }\nfunc pick() -> Character { return \"z\" }\nfunc main() {\n  let a: Character = \"a\"\n  var b: Character = \"b\"\n  b = \"c\"\n  print(a)\n  print(b)\n  show(\"d\")\n  print(pick())\n  print(\"é\")\n}";
    assert_eq!(run(source), "a\nc\nd\nz\né\n");
}

#[test]
fn characters_are_compared_for_equality_and_order() {
    let source = "func main() {\n  let a: Character = \"a\"\n  let b: Character = \"b\"\n  print(a == a)\n  print(a == b)\n  print(a != b)\n  print(a < b)\n  print(b <= a)\n  print(a == \"a\")\n  print(\"b\" > a)\n  let e: Character = \"é\"\n  print(e > \"z\")\n}";
    assert_eq!(
        run(source),
        "true\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn a_character_becomes_a_string_with_its_utf8_bytes() {
    let source = "func main() {\n  let a: Character = \"a\"\n  let e: Character = \"é\"\n  let j: Character = \"あ\"\n  let s: Character = \"😀\"\n  print(String(a).count)\n  print(String(e).count)\n  print(String(j).count)\n  print(String(s).count)\n  print(String(e) + String(j) + String(s))\n  print(\"[\\(a)\\(e)]\")\n  print(String(a) == \"a\")\n}";
    assert_eq!(run(source), "1\n2\n3\n4\néあ😀\n[aé]\ntrue\n");
}

#[test]
fn a_for_loop_visits_the_characters_of_a_string() {
    let source = "func main() {\n  for c in \"héあ😀!\" {\n    print(c)\n  }\n  var count = 0\n  for c in \"abc\" + \"def\" {\n    count += 1\n    let ignored = c\n  }\n  print(count)\n  for c in \"\" { print(\"never\") }\n  var out = \"\"\n  for c in \"xyz\" { out += String(c) + \"-\" }\n  print(out)\n}";
    assert_eq!(run(source), "h\né\nあ\n😀\n!\n6\nx-y-z-\n");
}

#[test]
fn break_and_continue_work_in_a_loop_over_a_string() {
    let source = "func main() {\n  for c in \"abcde\" {\n    if c == \"b\" { continue }\n    if c == \"d\" { break }\n    print(c)\n  }\n  outer: for a in \"xy\" {\n    for b in \"12\" {\n      if b == \"2\" { continue outer }\n      print(String(a) + String(b))\n    }\n  }\n}";
    assert_eq!(run(source), "a\nc\nx1\ny1\n");
}

#[test]
fn a_switch_on_a_character_takes_literals_and_ranges() {
    let source = "func kind(_ c: Character) -> Int {\n  switch c {\n  case \"a\", \"e\", \"i\": return 1\n  case \"a\"...\"z\": return 2\n  case \"0\"...\"9\": return 3\n  default: return 0\n  }\n}\nfunc main() {\n  for c in \"ab5-e\" { print(kind(c)) }\n}";
    assert_eq!(run(source), "1\n2\n3\n0\n1\n");
}

#[test]
fn a_character_may_be_stored_optional_generic_and_compared_through_comparable() {
    let source = "struct Pair: Equatable {\n  var left: Character\n  var right: Character?\n}\nfunc largest<T: Comparable>(_ a: T, _ b: T) -> T { if a > b { return a }; return b }\nfunc main() {\n  let a: Character = \"a\"\n  let z: Character = \"z\"\n  print(largest(a, z))\n  let o: Character? = a\n  print(o == a)\n  print(o == nil)\n  let p = Pair(left: a, right: nil)\n  let q = Pair(left: a, right: nil)\n  print(p == q)\n}";
    assert_eq!(run(source), "z\ntrue\nfalse\ntrue\n");
}

#[test]
fn a_character_knows_its_ascii_class_and_its_value() {
    let source = "func main() {\n  for c in \"aZ5 !é\" {\n    print(c.isLetter)\n    print(c.isNumber)\n    print(c.isWhitespace)\n    print(c.isUppercase)\n    print(c.isLowercase)\n    print(c.unicodeValue)\n  }\n}";
    let expected = [
        ("a", "true", "false", "false", "false", "true", "97"),
        ("Z", "true", "false", "false", "true", "false", "90"),
        ("5", "false", "true", "false", "false", "false", "53"),
        (" ", "false", "false", "true", "false", "false", "32"),
        ("!", "false", "false", "false", "false", "false", "33"),
        ("é", "false", "false", "false", "false", "false", "233"),
    ];
    let text: String = expected
        .iter()
        .map(|(_, l, n, w, u, lo, v)| format!("{l}\n{n}\n{w}\n{u}\n{lo}\n{v}\n"))
        .collect();
    assert_eq!(run(source), text);
}

#[test]
fn a_character_can_be_made_from_a_value_or_a_one_character_string() {
    let source = "func main() {\n  print(Character(65))\n  print(Character(233))\n  print(Character(128512))\n  let s = \"q\" + \"\"\n  print(Character(s))\n  print(Character(\"w\"))\n}";
    assert_eq!(run(source), "A\né\n😀\nq\nw\n");
}

#[test]
fn a_unicode_scalar_is_another_name_of_a_character() {
    let source = "struct P { var c: UnicodeScalar\n  init(_ x: UnicodeScalar) { c = x } }\nfunc next(_ x: UnicodeScalar) -> Character { return x }\nfunc main() {\n  let p = P(\"a\")\n  var t: (Int, UnicodeScalar) = (1, \"b\")\n  t.1 = p.c\n  print(t.1)\n  print(next(\"z\"))\n}";
    assert_eq!(run(source), "a\nz\n");
}

#[test]
fn an_invalid_character_value_or_string_traps() {
    run_expecting_a_crash("func main() {\n  let n = 55296\n  print(Character(n))\n}");
    run_expecting_a_crash("func main() {\n  let n = -1\n  print(Character(n))\n}");
    run_expecting_a_crash("func main() {\n  let s = \"ab\" + \"\"\n  print(Character(s))\n}");
    run_expecting_a_crash("func main() {\n  let s = \"\" + \"\"\n  print(Character(s))\n}");
}

#[test]
fn a_character_literal_must_hold_exactly_one_character() {
    assert!(build_error("func main() {\n  let c: Character = \"ab\"\n}").contains("exactly one"));
    assert!(build_error("func main() {\n  let c: Character = \"\"\n}").contains("exactly one"));
    assert!(build_error("func main() {\n  print(Character(\"ab\"))\n}").contains("exactly one"));
}

#[test]
fn a_character_does_not_mix_with_strings_or_numbers() {
    let a = "func main() {\n  let a: Character = \"a\"\n  let s = \"s\"\n  print(a == s)\n}";
    assert!(build_error(a).contains("expected"));
    assert!(
        build_error("func main() {\n  let a: Character = \"a\"\n  print(a + a)\n}")
            .contains("expected")
    );
    assert!(
        build_error("func main() {\n  let a: Character = \"a\"\n  print(a == 97)\n}")
            .contains("expected")
    );
    assert!(build_error("func main() {\n  let n: Int = \"a\"\n}").contains("expected"));
    assert!(
        build_error("func main() {\n  let a: Character = \"a\"\n  print(a.shout)\n}")
            .contains("shout")
    );
}

#[test]
fn a_string_has_a_first_and_a_last_character_or_none() {
    let source = "func main() {\n  let s = \"héllo😀\"\n  if let f = s.first { print(f) }\n  if let l = s.last { print(l) }\n  let e = \"\" + \"\"\n  print(e.first == nil)\n  print(e.last == nil)\n  print(s.first == \"h\")\n  print(\"é\".last == \"é\")\n  print(\"x\".first == \"x\")\n  print((\"a\" + \"bc\").last == \"c\")\n}";
    assert_eq!(run(source), "h\n😀\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\n");
}

#[test]
fn a_string_can_be_reversed_by_characters() {
    let source = "func main() {\n  print(\"abc\".reversed())\n  print(\"héあ😀\".reversed())\n  print(\"\".reversed().isEmpty)\n  print(\"x\".reversed())\n  let s = \"ab\" + \"cd\"\n  print(s.reversed().reversed() == s)\n  print(\"héあ\".reversed().count)\n}";
    assert_eq!(run(source), "cba\n😀あéh\ntrue\nx\ntrue\n6\n");
}

#[test]
fn a_string_changes_the_case_of_its_ascii_letters_only() {
    let source = "func main() {\n  let s = \"Hello, World 123 é\"\n  print(s.uppercased())\n  print(s.lowercased())\n  print(\"\".uppercased().isEmpty)\n  print((\"ab\" + \"Cd\").uppercased())\n  let c: Character = \"q\"\n  print(c.uppercased())\n  print(\"Z\".lowercased())\n}";
    assert_eq!(
        run(source),
        "HELLO, WORLD 123 é\nhello, world 123 é\ntrue\nABCD\nQ\nz\n"
    );
}

#[test]
fn reversing_and_changing_case_in_a_loop_does_not_leak() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    let s = \"item\" + String(i)\n    total += s.reversed().uppercased().count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "168890\n");
}

#[test]
fn the_new_string_members_reject_misuse() {
    assert!(build_error("func main() { print(\"a\".reversed(1)) }").contains("reversed"));
    assert!(build_error("func main() { print(\"a\".uppercased(1)) }").contains("uppercased"));
    assert!(!build_error("func main() {\n  let s = \"a\"\n  s.first = \"b\"\n}").is_empty());
    assert!(build_error("func main() { print(\"a\".middle) }").contains("middle"));
}

#[test]
fn prefix_and_suffix_take_a_number_of_characters_from_either_end() {
    let source = "func main() {\n  let s = \"héあ😀z\"\n  print(s.prefix(0).isEmpty)\n  print(s.prefix(1))\n  print(s.prefix(3))\n  print(s.prefix(4))\n  print(s.prefix(5) == s)\n  print(s.prefix(99) == s)\n  print(s.suffix(1))\n  print(s.suffix(2))\n  print(s.suffix(4))\n  print(s.suffix(99) == s)\n  print(s.suffix(0).isEmpty)\n  print(\"\".prefix(3).isEmpty)\n}";
    assert_eq!(
        run(source),
        "true\nh\nhéあ\nhéあ😀\ntrue\ntrue\nz\n😀z\néあ😀z\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn drop_first_and_drop_last_remove_a_number_of_characters() {
    let source = "func main() {\n  let s = \"héあ😀z\"\n  print(s.dropFirst(0) == s)\n  print(s.dropFirst(1))\n  print(s.dropFirst(3))\n  print(s.dropFirst(5).isEmpty)\n  print(s.dropFirst(99).isEmpty)\n  print(s.dropLast(0) == s)\n  print(s.dropLast(1))\n  print(s.dropLast(3))\n  print(s.dropLast(5).isEmpty)\n  print(s.dropLast(99).isEmpty)\n  print(s.dropFirst(1).dropLast(1))\n}";
    assert_eq!(
        run(source),
        "true\néあ😀z\n😀z\ntrue\ntrue\ntrue\nhéあ😀\nhé\ntrue\ntrue\néあ😀\n"
    );
}

#[test]
fn the_pieces_of_a_string_are_new_strings_that_join_back_together() {
    let source = "func main() {\n  let s = \"ab\" + \"cdéf\"\n  var n = 0\n  while n <= 6 {\n    if s.prefix(n) + s.dropFirst(n) == s { print(n) }\n    if s.dropLast(n) + s.suffix(n) == s { print(n) }\n    n += 1\n  }\n}";
    assert_eq!(run(source), "0\n0\n1\n1\n2\n2\n3\n3\n4\n4\n5\n5\n6\n6\n");
}

#[test]
fn cutting_strings_in_a_loop_does_not_leak() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    let s = \"item\" + String(i)\n    total += s.prefix(2).count + s.dropFirst(2).count + s.suffix(3).count + s.dropLast(3).count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "337780\n");
}

#[test]
fn a_negative_count_traps_and_a_wrong_argument_is_rejected() {
    run_expecting_a_crash("func main() {\n  let n = -1\n  print(\"abc\".prefix(n))\n}");
    run_expecting_a_crash("func main() {\n  let n = -1\n  print(\"abc\".dropLast(n))\n}");
    assert!(build_error("func main() { print(\"a\".prefix()) }").contains("prefix"));
    assert!(build_error("func main() { print(\"a\".prefix(\"b\")) }").contains("expected Int"));
    assert!(build_error("func main() { print(\"a\".dropFirst(count: 1)) }").contains("dropFirst"));
}

#[test]
fn replacing_occurrences_replaces_every_non_overlapping_match_from_the_left() {
    let source = "func main() {\n  print(\"banana\".replacingOccurrences(of: \"an\", with: \"AN\"))\n  print(\"aaa\".replacingOccurrences(of: \"aa\", with: \"b\"))\n  print(\"abc\".replacingOccurrences(of: \"x\", with: \"y\"))\n  print(\"a-b-c\".replacingOccurrences(of: \"-\", with: \"\"))\n  print(\"ab\".replacingOccurrences(of: \"b\", with: \"longer\"))\n  print(\"héllo\".replacingOccurrences(of: \"é\", with: \"e\"))\n  print(\"abc\".replacingOccurrences(of: \"abc\", with: \"z\"))\n  print(\"abc\".replacingOccurrences(of: \"\", with: \"z\"))\n  print(\"\".replacingOccurrences(of: \"a\", with: \"b\").isEmpty)\n  let s = \"x\" + \"yx\"\n  print(s.replacingOccurrences(of: \"x\", with: \"[x]\").replacingOccurrences(of: \"y\", with: \"Y\"))\n}";
    assert_eq!(
        run(source),
        "bANANa\nba\nabc\nabc\nalonger\nhello\nz\nabc\ntrue\n[x]Y[x]\n"
    );
}

#[test]
fn trimmed_removes_ascii_whitespace_from_both_ends() {
    let source = "func main() {\n  print(\"  hi \\n\\t\".trimmed())\n  print(\"   \".trimmed().isEmpty)\n  print(\"\".trimmed().isEmpty)\n  print(\"a b\".trimmed())\n  print(\" é \".trimmed())\n  print((\" x\" + \"y \").trimmed().count)\n  print(\"none\".trimmed())\n}";
    assert_eq!(run(source), "hi\ntrue\ntrue\na b\né\n2\nnone\n");
}

#[test]
fn first_index_gives_the_character_offset_of_the_first_match() {
    let source = "func main() {\n  let s = \"héllo😀l\"\n  func at(_ i: String.Index?) -> Int {\n    if let k = i { return s.distance(from: s.startIndex, to: k) }\n    return -1\n  }\n  print(at(s.firstIndex(of: \"h\")))\n  print(at(s.firstIndex(of: \"l\")))\n  print(at(s.firstIndex(of: \"😀\")))\n  print(at(s.firstIndex(of: \"x\")))\n  print(at(\"\".firstIndex(of: \"a\")))\n  let c: Character = \"o\"\n  print(at(s.firstIndex(of: c)))\n}";
    assert_eq!(run(source), "0\n2\n5\n-1\n-1\n4\n");
}

#[test]
fn contains_accepts_a_character_as_well_as_a_string() {
    let source = "func main() {\n  let s = \"héllo\"\n  let e: Character = \"é\"\n  let z: Character = \"z\"\n  print(s.contains(e))\n  print(s.contains(z))\n  print(s.contains(\"ll\"))\n}";
    assert_eq!(run(source), "true\nfalse\ntrue\n");
}

#[test]
fn replacing_trimming_and_searching_in_a_loop_do_not_leak() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    let s = \" k\" + String(i) + \" \"\n    let t = s.trimmed().replacingOccurrences(of: \"k\", with: \"key\")\n    total += t.count\n    if let at = t.firstIndex(of: \"y\") { total += t.distance(from: t.startIndex, to: at) }\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "188890\n");
}

#[test]
fn the_search_and_replace_members_check_their_arguments() {
    assert!(
        build_error("func main() { print(\"a\".replacingOccurrences(\"a\", \"b\")) }")
            .contains("replacingOccurrences")
    );
    assert!(
        build_error("func main() { print(\"a\".replacingOccurrences(of: \"a\")) }")
            .contains("replacingOccurrences")
    );
    assert!(
        build_error("func main() { print(\"a\".replacingOccurrences(of: 1, with: \"b\")) }")
            .contains("expected String")
    );
    assert!(
        build_error("func main() { print(\"a\".firstIndex(of: 1)) }")
            .contains("expected Character")
    );
    assert!(build_error("func main() { print(\"a\".firstIndex(\"a\")) }").contains("firstIndex"));
    assert!(build_error("func main() { print(\"a\".trimmed(1)) }").contains("trimmed"));
}

#[test]
fn a_string_is_read_through_its_indices() {
    assert_eq!(
        run(
            "let s = \"héllo\"\nlet a = s.startIndex\nlet b = s.index(after: a)\nlet e = s.endIndex\nprint(s[a])\nprint(s[b])\nprint(s[s.index(before: e)])\nprint(s[s.index(a, offsetBy: 2)])\nprint(s.distance(from: a, to: e))\nprint(s[b..<e])\nprint(s[a...b])"
        ),
        "h\né\no\nl\n5\néllo\nhé\n"
    );
}

#[test]
fn string_indices_compare_by_position() {
    assert_eq!(
        run(
            "let s = \"abc\"\nlet a = s.startIndex\nlet b = s.index(after: a)\nprint(a < b)\nprint(b <= b)\nprint(a > b)\nprint(a == s.startIndex)\nprint(a != b)\nprint(s.endIndex >= b)"
        ),
        "true\ntrue\nfalse\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn an_index_of_a_string_walks_the_string() {
    assert_eq!(
        run(
            "let s = \"héllo\"\nvar i = s.startIndex\nvar n = 0\nwhile i < s.endIndex {\n  n += 1\n  i = s.index(after: i)\n}\nprint(n)\nprint(\"\".startIndex == \"\".endIndex)"
        ),
        "5\ntrue\n"
    );
}

#[test]
fn an_index_is_not_an_integer() {
    let message = build_error("func main() {\n  let s = \"ab\"\n  let n: Int = s.startIndex\n}");
    assert!(message.contains("String.Index"), "{message}");
    let message = build_error("func main() {\n  let s = \"ab\"\n  print(s.index(1))\n}");
    assert!(message.contains("index"), "{message}");
}

#[test]
fn a_unicode_scalar_from_an_integer_is_an_optional_that_is_nil_outside_the_scalar_values() {
    let source = "func main() {\n  print(UnicodeScalar(65)!, UnicodeScalar(0o104)!, UnicodeScalar(9731)!)\n  print(UnicodeScalar(-1) == nil, UnicodeScalar(0xD800) == nil, UnicodeScalar(0x110000) == nil, UnicodeScalar(0x10FFFF) == nil)\n  if let s = UnicodeScalar(66) { print(s) }\n}";
    assert_eq!(run(source), "A D \u{2603}\ntrue true true false\nB\n");
}

#[test]
fn a_unicode_scalar_from_a_character_or_a_literal_is_that_character() {
    let source = "func main() {\n  let c: Character = \"x\"\n  print(UnicodeScalar(c), UnicodeScalar(\"y\"))\n}";
    assert_eq!(run(source), "x y\n");
}

#[test]
fn a_string_from_an_integer_with_a_radix_writes_the_digits_of_that_base() {
    let source = "func main() {\n  print(String(5, radix: 2))\n  print(String(-255, radix: 16))\n  print(String(255, radix: 16, uppercase: true))\n  print(String(0, radix: 8))\n}";
    assert_eq!(run(source), "101\n-ff\nFF\n0\n");
}

#[test]
fn the_bit_width_of_an_integer_is_64() {
    assert_eq!(run("func main() {\n  print(3.bitWidth)\n}"), "64\n");
}

#[test]
fn a_collection_or_a_tuple_of_a_generic_type_reads_as_it_does_with_its_concrete_type() {
    assert_eq!(
        run(
            "func f<T>(_ x: T) {\n  print(\"\\(x)\")\n  print(String(x))\n  print(x)\n}\nf([2])\nf((3, \"a\"))\nf([1: \"b\"])\nf(Set([4]))\nf(Optional(5))"
        ),
        "[2]\n[2]\n[2]\n(3, \"a\")\n(3, \"a\")\n(3, \"a\")\n[1: \"b\"]\n[1: \"b\"]\n[1: \"b\"]\n[4]\n[4]\n[4]\nOptional(5)\nOptional(5)\nOptional(5)\n"
    );
}

#[test]
fn a_generic_value_keeps_quotes_only_where_it_is_inside_another_value() {
    assert_eq!(
        run(
            "func alone<T>(_ x: T) { print(x) }\nfunc wrapped<T>(_ x: T) {\n  print([x])\n  print(Optional(x))\n}\nalone(\"a\")\nwrapped(\"a\")"
        ),
        "a\n[\"a\"]\nOptional(\"a\")\n"
    );
}

#[test]
fn a_generic_class_instance_is_named_by_the_class_it_was_created_as() {
    assert_eq!(
        run(
            "class Base {}\nclass Derived: Base, CustomStringConvertible { var description: String { return \"derived\" } }\nfunc f<T>(_ x: T) { print(x) }\nlet b: Base = Derived()\nf(b)\nf(Base())"
        ),
        "derived\nmain.Base\n"
    );
}

#[test]
fn a_collection_or_a_tuple_held_in_any_reads_as_it_does_with_its_own_type() {
    assert_eq!(
        run(
            "let o: Int? = 5\nfunc show(_ a: Any) {\n  print(a)\n  print(\"\\(a)\")\n}\nshow([1, 2])\nshow((1, \"a\"))\nshow([1: \"b\"])\nshow(Set([4]))\nshow([[\"c\"]])\nshow(o)"
        ),
        "[1, 2]\n[1, 2]\n(1, \"a\")\n(1, \"a\")\n[1: \"b\"]\n[1: \"b\"]\n[4]\n[4]\n[[\"c\"]]\n[[\"c\"]]\nOptional(5)\nOptional(5)\n"
    );
}

#[test]
fn an_array_of_any_shows_each_value_by_what_it_holds() {
    assert_eq!(
        run("let all: [Any] = [1, \"a\", [2], (3, 4)]\nprint(all)"),
        "[1, \"a\", [2], (3, 4)]\n"
    );
}

#[test]
fn a_collection_of_values_without_a_text_can_be_built_and_held_in_any() {
    assert_eq!(
        run(
            "let text = \"ab\"\nlet starts = [text.startIndex]\nlet held: Any = starts\nprint(starts.count)"
        ),
        "1\n"
    );
}
