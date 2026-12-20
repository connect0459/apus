use super::*;

#[test]
fn a_payload_value_may_carry_a_label_in_the_declaration_and_the_construction() {
    let source = format!(
        "{LABELED}func area(_ s: Shape) -> Int {{\n  switch s {{\n  case .circle(let r): return 3 * r * r\n  case .rect(let w, let h): return w * h\n  case .tag(let n, let name): return n + name.count\n  case .empty: return 0\n  }}\n}}\nfunc main() {{\n  print(area(Shape.circle(radius: 2)))\n  print(area(.rect(width: 3, height: 4)))\n  print(area(Shape.tag(1, name: \"abc\")))\n  let s: Shape = .rect(width: 5, height: 5)\n  print(area(s))\n}}"
    );
    assert_eq!(run(&source), "12\n12\n4\n25\n");
}

#[test]
fn a_pattern_may_repeat_the_labels_or_leave_them_out() {
    let source = format!(
        "{LABELED}func main() {{\n  let s: Shape = .rect(width: 2, height: 7)\n  switch s {{\n  case .rect(width: let w, height: let h): print(w * 10 + h)\n  default: print(0)\n  }}\n  switch s {{\n  case .rect(width: _, height: let h): print(h)\n  default: print(0)\n  }}\n  switch s {{\n  case .rect(let w, let h): print(w + h)\n  default: print(0)\n  }}\n  let t: Shape = .tag(4, name: \"x\")\n  switch t {{\n  case .tag(let n, name: let name): print(n + name.count)\n  default: print(0)\n  }}\n}}"
    );
    assert_eq!(run(&source), "27\n7\n9\n5\n");
}

#[test]
fn the_labels_of_a_generic_payload_are_kept_when_the_arguments_are_inferred() {
    let source = "enum Pair<T> {\n  case both(first: T, second: T)\n  case none\n}\nfunc sum(_ p: Pair<Int>) -> Int {\n  switch p {\n  case .both(first: let a, second: let b): return a + b\n  case .none: return 0\n  }\n}\nfunc main() {\n  let p = Pair.both(first: 3, second: 4)\n  print(sum(p))\n  print(sum(.both(first: 1, second: 1)))\n  print(sum(.none))\n}";
    assert_eq!(run(source), "7\n2\n0\n");
}

#[test]
fn a_payload_label_must_be_written_where_the_case_declares_it() {
    let missing = format!("{LABELED}func main() {{\n  let s = Shape.circle(2)\n}}");
    assert!(build_error(&missing).contains("radius"));
    let wrong = format!("{LABELED}func main() {{\n  let s = Shape.circle(size: 2)\n}}");
    assert!(build_error(&wrong).contains("radius"));
    let swapped = format!("{LABELED}func main() {{\n  let s = Shape.rect(height: 1, width: 2)\n}}");
    assert!(build_error(&swapped).contains("width"));
    let implicit = format!("{LABELED}func main() {{\n  let s: Shape = .circle(2)\n}}");
    assert!(build_error(&implicit).contains("radius"));
}

#[test]
fn a_payload_without_a_label_cannot_be_given_one() {
    let source = "enum E { case a(Int) }\nfunc main() {\n  let e = E.a(value: 1)\n}";
    assert!(build_error(source).contains("label"));
    let mixed = format!("{LABELED}func main() {{\n  let s = Shape.tag(num: 1, name: \"x\")\n}}");
    assert!(build_error(&mixed).contains("label"));
}

#[test]
fn a_pattern_cannot_name_a_label_that_the_case_does_not_have() {
    let wrong = format!(
        "{LABELED}func main() {{\n  let s: Shape = .empty\n  switch s {{\n  case .circle(size: let r): print(r)\n  default: print(0)\n  }}\n}}"
    );
    assert!(build_error(&wrong).contains("radius"));
    let unlabeled = "enum E { case a(Int) }\nfunc main() {\n  let e = E.a(1)\n  switch e {\n  case .a(value: let v): print(v)\n  }\n}";
    assert!(build_error(unlabeled).contains("label"));
}

pub(super) const MULTI: &str = "enum Shape {\n  case circle(Int)\n  case square(Int)\n  case rect(Int, Int)\n  case pair(Int, Int)\n  case label(String)\n  case empty\n}\n";

#[test]
fn one_case_may_list_several_patterns_that_bind_the_same_name() {
    let source = format!(
        "{MULTI}func size(_ s: Shape) -> Int {{\n  switch s {{\n  case .circle(let r), .square(let r): return r * 10\n  case .rect(let w, _), .pair(_, let w): return w\n  case .label(let t): return t.count\n  case .empty: return 0\n  }}\n}}\nfunc main() {{\n  print(size(.circle(2)))\n  print(size(.square(3)))\n  print(size(.rect(4, 9)))\n  print(size(.pair(9, 5)))\n  print(size(.label(\"abc\")))\n  print(size(.empty))\n}}"
    );
    assert_eq!(run(&source), "20\n30\n4\n5\n3\n0\n");
}

#[test]
fn a_shared_body_may_declare_locals_return_and_use_the_bound_name_many_times() {
    let source = format!(
        "{MULTI}func describe(_ s: Shape) -> Int {{\n  switch s {{\n  case .circle(let n), .square(let n), .rect(_, let n):\n    var total = 0\n    var i = 0\n    while i < n {{\n      total += i\n      i += 1\n    }}\n    if total > 5 {{ return total }}\n    return 0 - total\n  default:\n    return 99\n  }}\n}}\nfunc main() {{\n  print(describe(.circle(4)))\n  print(describe(.square(2)))\n  print(describe(.rect(1, 5)))\n  print(describe(.empty))\n}}"
    );
    assert_eq!(run(&source), "6\n-1\n10\n99\n");
}

#[test]
fn a_switch_over_several_patterns_with_bindings_is_exhaustive_without_a_default() {
    let source = "enum E {\n  case a(Int)\n  case b(Int)\n  case c(Int)\n}\nfunc f(_ e: E) -> Int {\n  switch e {\n  case .a(let x), .b(let x): return x\n  case .c(let y): return y + 100\n  }\n}\nfunc main() {\n  print(f(.a(1)))\n  print(f(.b(2)))\n  print(f(.c(3)))\n}";
    assert_eq!(run(source), "1\n2\n103\n");
}

#[test]
fn patterns_of_one_case_may_repeat_labels_and_mix_with_patterns_without_bindings() {
    let source = "enum E {\n  case a(x: Int)\n  case b(y: Int, z: Int)\n  case c\n  case d\n}\nfunc f(_ e: E) -> Int {\n  switch e {\n  case .a(x: let v), .b(y: _, z: let v): return v\n  case .c, .d: return 0\n  }\n}\nfunc main() {\n  print(f(.a(x: 5)))\n  print(f(.b(y: 1, z: 7)))\n  print(f(.c))\n}";
    assert_eq!(run(source), "5\n7\n0\n");
}

#[test]
fn a_class_bound_by_several_patterns_is_released_once() {
    let source = format!(
        "{TRACKED}enum Holder {{\n  case first(Tracked)\n  case second(Tracked, Int)\n}}\nfunc main() {{\n  let h = Holder.second(Tracked(id: 1), 0)\n  switch h {{\n  case .first(let t), .second(let t, _):\n    print(t.id)\n  }}\n  print(9)\n}}"
    );
    assert_eq!(run(&source), "1\n9\n-1\n");
}

#[test]
fn a_generic_enum_may_bind_one_name_in_several_patterns() {
    let source = "enum Either<T> {\n  case left(T)\n  case right(T)\n  case both(T, T)\n}\nfunc first<T>(_ e: Either<T>) -> T {\n  switch e {\n  case .left(let v), .right(let v), .both(let v, _): return v\n  }\n}\nfunc main() {\n  print(first(Either.left(1)))\n  print(first(Either.right(2)))\n  print(first(Either.both(3, 4)))\n  print(first(Either.right(\"s\")))\n}";
    assert_eq!(run(source), "1\n2\n3\ns\n");
}

#[test]
fn the_patterns_of_a_case_must_bind_the_same_names_with_the_same_types() {
    let names = format!(
        "{MULTI}func f(_ s: Shape) {{\n  switch s {{\n  case .circle(let a), .square(let b): print(a)\n  default: print(0)\n  }}\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&names).contains("same names"));
    let types = format!(
        "{MULTI}func f(_ s: Shape) {{\n  switch s {{\n  case .circle(let a), .label(let a): print(1)\n  default: print(0)\n  }}\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&types).contains("type"));
    let mixed = format!(
        "{MULTI}func f(_ s: Shape) {{\n  switch s {{\n  case .circle(let a), .empty: print(a)\n  default: print(0)\n  }}\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&mixed).contains("same names"));
}

#[test]
fn a_name_cannot_be_bound_twice_by_one_pattern() {
    let source = format!(
        "{MULTI}func f(_ s: Shape) {{\n  switch s {{\n  case .rect(let a, let a): print(a)\n  default: print(0)\n  }}\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&source).contains("already declared"));
}

#[test]
fn bound_names_are_not_visible_outside_their_case() {
    let source = format!(
        "{MULTI}func f(_ s: Shape) {{\n  switch s {{\n  case .circle(let a), .square(let a): print(a)\n  default: print(a)\n  }}\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&source).contains("cannot find 'a'"));
}

#[test]
fn if_case_tests_one_pattern_and_binds_its_names() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case square(Int)\n  case empty\n}\nfunc area(_ s: Shape) -> Int {\n  if case .circle(let r) = s {\n    return r * 3\n  } else if case .square(let w) = s {\n    return w * w\n  }\n  return 0\n}\nfunc main() {\n  print(area(.circle(4)))\n  print(area(Shape.square(5)))\n  print(area(.empty))\n  if case .circle(let r) = Shape.circle(7) {\n    print(r)\n  } else {\n    print(\"no\")\n  }\n  if case .square(_) = Shape.circle(1) {\n    print(\"square\")\n  } else {\n    print(\"not a square\")\n  }\n  let maybe: Int? = 9\n  if case .some(let v) = maybe { print(v) }\n  let none: Int? = nil\n  if case .none = none { print(\"nil\") }\n}"
        ),
        "12\n25\n0\n7\nnot a square\n9\nnil\n"
    );
}

#[test]
fn if_case_matches_tuples_values_and_ranges() {
    assert_eq!(
        main_printing(
            "let t = (0, 5)\nif case (0, let y) = t { print(y) }\nif case (1, _) = t { print(\"one\") } else { print(\"not one\") }\nlet n = 3\nif case 1...5 = n { print(\"in\") }\nif case 10 = n { print(\"ten\") } else { print(\"not ten\") }\nlet s = \"go\"\nif case \"go\" = s { print(\"matched\") }\nvar total = 0\nfor i in 0..<6 {\n  if case 2 = i { continue }\n  if case 4 = i { break }\n  total += i\n}\nprint(total)"
        ),
        "5\nnot one\nin\nnot ten\nmatched\n4\n"
    );
}

#[test]
fn if_case_bindings_do_not_outlive_the_statement_and_nested_ones_work() {
    assert_eq!(
        run(
            "enum Pair {\n  case two(Int, Int)\n  case one(Int)\n}\nfunc main() {\n  let p = Pair.two(3, 4)\n  let r = 100\n  if case .two(let a, let b) = p {\n    if case .one(let c) = Pair.one(a + b) {\n      print(c + r)\n    }\n  }\n  print(r)\n}"
        ),
        "107\n100\n"
    );
    assert!(
        build_error("enum E {\n  case a(Int)\n}\nfunc main() {\n  if case .a(let x) = E.a(1) { }\n  print(x)\n}")
            .contains("cannot find 'x'")
    );
}

#[test]
fn if_case_is_checked() {
    for (prelude, body, message) in [
        ("", "if case 1 = \"a\" { }", "expected"),
        ("", "if case .nope = Optional<Int>.none { }", "nope"),
        (
            "enum E {\n  case a\n}\n",
            "if case 5 = E.a { }",
            "cannot be a value",
        ),
        (
            "",
            "if case (1, 2, 3) = (1, 2) { }",
            "has 3 element(s), but the tuple has 2",
        ),
    ] {
        let source = format!("{prelude}func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn an_if_takes_several_conditions_of_every_kind() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case square(Int)\n}\nfunc describe(_ s: Shape?, _ limit: Int) -> String {\n  if let shape = s, case .circle(let r) = shape, r > limit {\n    return \"big circle \" + String(r)\n  } else if let shape = s, case .square(let w) = shape {\n    return \"square \" + String(w)\n  } else {\n    return \"other\"\n  }\n}\nfunc main() {\n  print(describe(.circle(9), 5))\n  print(describe(.circle(2), 5))\n  print(describe(.square(4), 5))\n  print(describe(nil, 5))\n  let a = 3\n  let b = 4\n  if a > 1, b > 3 { print(\"both\") }\n  if a > 1, b > 9 { print(\"no\") } else { print(\"else ran once\") }\n  let pair = (1, 2)\n  let maybe: Int? = 5\n  if case (1, let y) = pair, let m = maybe, y + m == 7 { print(\"sum \" + String(y + m)) }\n}"
        ),
        "big circle 9\nother\nsquare 4\nother\nboth\nelse ran once\nsum 7\n"
    );
}

#[test]
fn a_guard_binds_names_for_the_rest_of_the_scope_from_every_kind_of_condition() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case other\n}\nfunc radius(_ s: Shape, _ extra: Int?) -> Int {\n  guard case .circle(let r) = s, let e = extra, r > 0 else {\n    return -1\n  }\n  return r + e\n}\nfunc corner(_ p: (Int, Int)) -> String {\n  guard case (0, let y) = p else {\n    return \"away\"\n  }\n  return \"y=\" + String(y)\n}\nfunc main() {\n  print(radius(.circle(5), 2))\n  print(radius(.circle(0), 2))\n  print(radius(.other, 2))\n  print(radius(.circle(5), nil))\n  print(corner((0, 7)))\n  print(corner((1, 7)))\n  var total = 0\n  for i in 0..<5 {\n    guard case 0...2 = i, i != 1 else { continue }\n    total += i\n  }\n  print(total)\n}"
        ),
        "7\n-1\n-1\n-1\ny=7\naway\n2\n"
    );
}

#[test]
fn a_while_loops_while_every_condition_holds_and_re_evaluates_them() {
    assert_eq!(
        run(
            "enum Step {\n  case go(Int)\n  case stop\n}\nfunc next(_ n: Int) -> Step {\n  if n < 4 { return .go(n + 1) }\n  return .stop\n}\nfunc main() {\n  var n = 0\n  var seen = 0\n  while case .go(let m) = next(n) {\n    n = m\n    seen += 1\n  }\n  print(n)\n  print(seen)\n  var xs = [1, 2, 3, 0, 5]\n  var sum = 0\n  while let first = xs.first, first > 0 {\n    sum += first\n    xs.remove(at: 0)\n  }\n  print(sum)\n  print(xs.count)\n  var i = 0\n  var evens = 0\n  while i < 10, case 0...7 = i {\n    i += 1\n    if i % 2 == 1 { continue }\n    evens += 1\n    if evens == 3 { break }\n  }\n  print(i)\n  print(evens)\n}"
        ),
        "4\n4\n6\n2\n6\n3\n"
    );
}

#[test]
fn a_labeled_loop_with_conditions_can_be_left_from_an_inner_loop() {
    assert_eq!(
        main_printing(
            "var found = 0\nouter: while found < 100, case 0...99 = found {\n  var j = 0\n  while j < 5 {\n    j += 1\n    found += 10\n    if found >= 30 { break outer }\n  }\n}\nprint(found)"
        ),
        "30\n"
    );
}

#[test]
fn condition_lists_are_checked() {
    for (body, message) in [
        ("if 1 { }", "expected Bool"),
        ("let x = 1\n  if let v = x, v > 0 { }", "needs an optional"),
        (
            "let x = 1\n  guard case 1 = x, x > 0 else {\n    print(x)\n  }",
            "must leave the scope",
        ),
        ("while case .none = 5, true { }", "cannot match"),
        (
            "let t = (1, 2)\n  guard case (let a, let b) = t, case (0, _), 3 = t else { return }",
            "expected",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_let_before_the_pattern_binds_every_payload_name_in_a_switch_an_if_and_a_guard() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case rect(width: Int, height: Int)\n  case dot\n}\nfunc area(_ s: Shape) -> Int {\n  switch s {\n  case let .circle(r): return r * r\n  case let .rect(w, h): return w * h\n  case .dot: return 0\n  }\n}\nfunc radius(_ s: Shape) -> Int {\n  guard case let .circle(r) = s else { return -1 }\n  return r\n}\nfunc main() {\n  print(area(.circle(3)))\n  print(area(.rect(width: 2, height: 5)))\n  print(area(.dot))\n  print(radius(.circle(4)))\n  print(radius(.dot))\n  let o: Int? = 8\n  if case let .some(v) = o, v > 1 { print(v) }\n  switch Shape.rect(width: 1, height: 2) {\n  case let .rect(w, _): print(w)\n  default: print(0)\n  }\n  let b: Shape = .circle(6)\n  switch b {\n  case let .circle(r), .rect(width: let r, height: _): print(r)\n  default: print(0)\n  }\n}"
        ),
        "9\n10\n0\n4\n-1\n8\n1\n6\n"
    );
}

#[test]
fn a_let_before_the_pattern_is_checked_like_a_let_in_it() {
    for (body, message) in [
        (
            "let o: Int? = 1\n  switch o {\n  case let .some(v), .none: print(v)\n  }",
            "must bind the same names",
        ),
        (
            "let o: Int? = 1\n  if case let .some(let v) = o { print(v) }",
            "expected",
        ),
        (
            "let o: Int? = 1\n  if case let .some(v, w) = o { print(v) }",
            "carries 1 value",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_where_clause_skips_a_case_whose_condition_fails_and_falls_to_the_next_case() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case rect(Int, Int)\n  case dot\n}\nfunc label(_ s: Shape) -> String {\n  switch s {\n  case .circle(let r) where r > 10: return \"big circle\"\n  case .circle(let r) where r > 5: return \"medium circle\"\n  case .circle: return \"small circle\"\n  case .rect(let w, let h) where w == h: return \"square\"\n  case .rect(let w, _) where w > 100: return \"wide\"\n  case .rect: return \"rect\"\n  case .dot: return \"dot\"\n  }\n}\nfunc main() {\n  print(label(.circle(20)))\n  print(label(.circle(7)))\n  print(label(.circle(1)))\n  print(label(.rect(3, 3)))\n  print(label(.rect(200, 1)))\n  print(label(.rect(2, 1)))\n  print(label(.dot))\n}"
        ),
        "big circle\nmedium circle\nsmall circle\nsquare\nwide\nrect\ndot\n"
    );
}

#[test]
fn a_where_clause_on_values_and_tuples_and_with_a_default() {
    assert_eq!(
        run(
            "func kind(_ n: Int, _ even: Bool) -> String {\n  switch n {\n  case 0...9 where even: return \"small even\"\n  case 0...9: return \"small\"\n  case 10, 11 where !even: return \"ten or eleven odd\"\n  default: return \"large\"\n  }\n}\nfunc quadrant(_ p: (Int, Int)) -> String {\n  switch p {\n  case (let x, let y) where x == y: return \"diagonal\"\n  case (0, _), (_, 0) where p.0 + p.1 > 5: return \"far axis\"\n  case (let x, _) where x < 0: return \"left\"\n  default: return \"other\"\n  }\n}\nfunc main() {\n  print(kind(4, true))\n  print(kind(4, false))\n  print(kind(10, false))\n  print(kind(12, true))\n  print(quadrant((2, 2)))\n  print(quadrant((0, 1)))\n  print(quadrant((9, 0)))\n  print(quadrant((1, 0)))\n  print(quadrant((-3, 5)))\n}"
        ),
        "small even\nsmall\nten or eleven odd\nlarge\ndiagonal\nfar axis\nfar axis\nother\nleft\n"
    );
}

#[test]
fn a_where_clause_binds_only_the_last_pattern_of_a_case_and_can_leave_through_break() {
    assert_eq!(
        run(
            "enum E {\n  case a(Int)\n  case b(Int)\n}\nfunc main() {\n  for e in [E.a(1), E.b(1), E.b(9)] {\n    switch e {\n    case let .a(n), .b(let n) where n > 5:\n      print(\"hit \" + String(n))\n    case .a, .b:\n      print(\"miss\")\n    }\n  }\n  var total = 0\n  for i in 0..<6 {\n    switch i {\n    case 0...5 where i > 3: break\n    default: total += i\n    }\n  }\n  print(total)\n}"
        ),
        "hit 1\nmiss\nhit 9\n6\n"
    );
}

#[test]
fn a_where_clause_does_not_make_a_switch_exhaustive_and_must_be_a_bool() {
    for (body, message) in [
        (
            "let o: Int? = 1\n  switch o {\n  case .some(let v) where v > 0: print(v)\n  case .none: print(0)\n  }",
            "missing case 'some'",
        ),
        (
            "let b = true\n  switch b {\n  case true where b: print(1)\n  case false: print(0)\n  }",
            "missing case 'true'",
        ),
        (
            "let o: Int? = 1\n  switch o {\n  case .some(let v) where v: print(v)\n  default: print(0)\n  }",
            "expected Bool",
        ),
        (
            "let t = (1, 2)\n  switch t {\n  case (let a, let b) where a < b: print(a)\n  }",
            "needs a 'default'",
        ),
        (
            "let o: Int? = 1\n  switch o {\n  case .some(let v) where w > 0: print(v)\n  default: print(0)\n  }",
            "w",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn zip_pairs_a_range_a_string_a_set_and_a_dictionary_with_any_sequence() {
    assert_eq!(
        run(
            "func main() {\n  let names = [\"a\", \"b\", \"c\"]\n  for (i, n) in zip(0..<3, names) { print(String(i) + n) }\n  for (n, i) in zip(names, 1...2) { print(n + String(i)) }\n  for (c, k) in zip(\"xyz\", [10, 20]) { print(String(c) + String(k)) }\n  let s: Set<Int> = [7]\n  for (v, w) in zip(s, \"q\") { print(String(v) + String(w)) }\n  let d = [\"k\": 1]\n  for (pair, flag) in zip(d, [true]) { print(pair.0 + String(pair.1) + String(flag)) }\n  let lo = 2\n  let pairs = zip(lo..<5, lo...6)\n  print(pairs.count)\n  print(pairs[2].0 + pairs[2].1)\n  print(zip(\"ab\", \"cd\").count)\n  print(zip(0..<0, names).count)\n}"
        ),
        "0a\n1b\n2c\na1\nb2\nx10\ny20\n7q\nk1true\n3\n8\n2\n0\n"
    );
}

#[test]
fn zip_rejects_what_is_not_a_sequence() {
    for (body, message) in [
        ("print(zip(1, [2]).count)", "zip takes two sequences"),
        ("print(zip([1], true).count)", "zip takes two sequences"),
        ("print(zip(0..<\"a\", [1]).count)", "expected Int"),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_tuple_pattern_nests_tuples_and_enum_patterns_with_their_own_let() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case square(Int)\n}\nfunc nested(_ t: ((Int, Int), String)) -> String {\n  switch t {\n  case ((0, let y), _): return \"origin column \" + String(y)\n  case ((let a, let b), \"x\") where a == b: return \"diagonal x\"\n  case (_, let s): return s\n  }\n}\nfunc pair(_ t: (Shape, Int)) -> Int {\n  switch t {\n  case (.circle(let r), let n): return r * n\n  case (.square(let w), 0...3): return w\n  case (.square, _): return -1\n  default: return 0\n  }\n}\nfunc main() {\n  print(nested(((0, 5), \"q\")))\n  print(nested(((2, 2), \"x\")))\n  print(nested(((2, 3), \"x\")))\n  print(pair((.circle(3), 4)))\n  print(pair((.square(7), 2)))\n  print(pair((Shape.square(7), 9)))\n  if case (.circle(let r), (1, let k)) = (Shape.circle(5), (1, 8)) { print(r + k) }\n  if case ((_, _), .square(let w)) = ((1, 2), Shape.square(6)) { print(w) } else { print(\"no\") }\n}"
        ),
        "origin column 5\ndiagonal x\nx\n12\n7\n-1\n13\n6\n"
    );
}

#[test]
fn nested_tuple_patterns_are_checked() {
    for (body, message) in [
        (
            "let t = (1, 2)\n  switch t {\n  case ((let a, let b), _): print(a)\n  default: print(0)\n  }",
            "cannot match",
        ),
        (
            "let t = ((1, 2), 3)\n  switch t {\n  case ((let a, _, _), _): print(a)\n  default: print(0)\n  }",
            "element(s)",
        ),
        (
            "let t = (1, 2)\n  switch t {\n  case (.some(let a), _): print(a)\n  default: print(0)\n  }",
            "cannot match",
        ),
        (
            "let t = ((1, 2), 3)\n  switch t {\n  case ((let a, _), let a): print(a)\n  default: print(0)\n  }",
            "a",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_where_clause_filters_the_elements_of_a_for_loop_and_continue_still_works() {
    assert_eq!(
        run(
            "func main() {\n  var total = 0\n  for i in 0..<10 where i % 2 == 0 { total += i }\n  print(total)\n  for n in [3, 8, 5, 12] where n > 4 {\n    if n == 5 { continue }\n    print(n)\n  }\n  for c in \"a-b\" where c != \"-\" { print(c) }\n  let d = [\"x\": 1, \"y\": 2]\n  for (k, v) in d where v > 1 { print(k) }\n  var seen = 0\n  outer: for i in 0..<5 where i > 0 {\n    for j in 0..<5 where j == i {\n      seen += j\n      if seen > 5 { break outer }\n    }\n  }\n  print(seen)\n}"
        ),
        "20\n8\n12\na\nb\ny\n6\n"
    );
}

#[test]
fn a_where_clause_after_if_case_guard_case_and_while_case_adds_a_condition() {
    assert_eq!(
        run(
            "enum Shape {\n  case circle(Int)\n  case dot\n}\nfunc big(_ s: Shape) -> String {\n  if case .circle(let r) = s where r > 5 { return \"big\" } else { return \"not big\" }\n}\nfunc radius(_ s: Shape) -> Int {\n  guard case .circle(let r) = s where r > 0 else { return -1 }\n  return r\n}\nfunc main() {\n  print(big(.circle(9)))\n  print(big(.circle(2)))\n  print(big(.dot))\n  print(radius(.circle(4)))\n  print(radius(.circle(0)))\n  var queue = [1, 2, 5]\n  var sum = 0\n  while case .some(let r) = queue.first where r < 3 {\n    sum += r\n    queue.remove(at: 0)\n  }\n  print(sum)\n}"
        ),
        "big\nnot big\nnot big\n4\n-1\n3\n"
    );
}

pub(super) const ZOO_SOURCE: &str = "class Animal {\n  var legs: Int\n  func sound() -> Int { return 0 }\n}\nclass Dog: Animal {\n  override func sound() -> Int { return 1 }\n}\nclass Cat: Animal {\n  var lives: Int\n  override func sound() -> Int { return 2 }\n}\n";

#[test]
fn a_switch_tells_classes_apart_with_is_and_as() {
    let source = format!(
        "{ZOO_SOURCE}func kind(_ a: Animal) -> Int {{\n  switch a {{\n  case is Dog: return 10\n  case let c as Cat where c.lives > 5: return 20 + c.lives\n  case is Cat: return 30\n  default: return 40\n  }}\n}}\nfunc main() {{\n  print(kind(Dog(legs: 4)))\n  print(kind(Cat(legs: 4, lives: 9)))\n  print(kind(Cat(legs: 4, lives: 1)))\n  print(kind(Animal(legs: 2)))\n}}"
    );
    assert_eq!(run(&source), "10\n29\n30\n40\n");
}

#[test]
fn a_switch_over_any_takes_the_value_out_by_its_type() {
    let source = "func describe(_ a: Any) -> String {\n  switch a {\n  case let n as Int: return \"int \" + String(n)\n  case let s as String: return \"string \" + s\n  case is Bool: return \"bool\"\n  default: return \"other\"\n  }\n}\nfunc main() {\n  print(describe(7))\n  print(describe(\"hi\"))\n  print(describe(true))\n  print(describe(Character(\"c\")))\n}";
    assert_eq!(run(source), "int 7\nstring hi\nbool\nother\n");
}

#[test]
fn a_payload_pattern_may_bind_a_variable_that_the_body_changes() {
    let source = "func bump(_ x: Int?) -> Int {\n  switch x {\n  case .some(var v):\n    v += 10\n    return v\n  case .none:\n    return -1\n  }\n}\nfunc main() {\n  print(bump(5))\n  print(bump(nil))\n}";
    assert_eq!(run(source), "15\n-1\n");
}

#[test]
fn a_for_loop_with_a_case_pattern_walks_the_elements_that_match() {
    let source = "enum Shape { case circle(Int), square(Int), none }\nfunc main() {\n  let arr: [Int?] = [1, nil, 2, nil, 3, 4]\n  for case let i? in arr { print(i) }\n  for case let i? in arr where i != 3 { print(\"w\", i) }\n  let shapes = [Shape.circle(1), .square(2), .none, .circle(3)]\n  for case .circle(let r) in shapes { print(\"circle\", r) }\n}";
    assert_eq!(
        run(source),
        "1\n2\n3\n4\nw 1\nw 2\nw 4\ncircle 1\ncircle 3\n"
    );
}

#[test]
fn break_and_continue_work_inside_a_for_loop_with_a_case_pattern() {
    let source = "func main() {\n  let arr: [Int?] = [1, nil, 2, nil, 3, 4]\n  for case let i? in arr {\n    if i == 2 { continue }\n    if i == 4 { break }\n    print(i)\n  }\n}";
    assert_eq!(run(source), "1\n3\n");
}

#[test]
fn a_question_mark_pattern_binds_the_payload_of_an_optional() {
    let source = "func main() {\n  let o: Int? = 5\n  let n: Int? = nil\n  if case let i? = o { print(i) }\n  if case var j? = o { j += 1; print(j) }\n  if case let k? = n { print(k) } else { print(\"nil\") }\n}";
    assert_eq!(run(source), "5\n6\nnil\n");
}

#[test]
fn nested_optional_patterns_that_cover_every_case_need_no_default() {
    let source = "func d(_ v: Int??) -> String {\n  switch v {\n  case .some(.some(let b)): return \"some(some(\\(b)))\"\n  case .some(.none): return \"some(none)\"\n  case .none: return \"none\"\n  }\n}\nfunc main() {\n  let x: Int?? = 2\n  print(d(x))\n  print(d(.some(.none)))\n  print(d(.none))\n}";
    assert_eq!(run(source), "some(some(2))\nsome(none)\nnone\n");
}

#[test]
fn nested_optional_patterns_that_miss_a_case_are_not_exhaustive() {
    let source = "func d(_ v: Int??) -> Int {\n  switch v {\n  case .some(.some(let b)): return b\n  case .none: return 0\n  }\n}\nfunc main() {\n  print(d(1))\n}";
    assert!(build_error(source).contains("switch must be exhaustive"));
}

#[test]
fn each_pattern_of_a_case_may_carry_its_own_let() {
    let source = "enum A<K> {\n  case left(a: K, b: K)\n  case right(a: K, b: K)\n  var pair: [K] {\n    switch self {\n    case let .left(a, b), let .right(a, b):\n      return [a, b]\n    }\n  }\n}\nfunc main() {\n  print(A.left(a: 1, b: 2).pair, A.right(a: 3, b: 4).pair)\n}";
    assert_eq!(run(source), "[1, 2] [3, 4]\n");
}

#[test]
fn several_tuple_patterns_of_a_case_may_bind_the_same_names() {
    let source = "enum Foo { case a(Int), b(Int) }\nfunc bar(_ x: Foo, _ y: Foo) -> Int {\n  switch (x, y) {\n  case (.a(let n), .b(let m)), (.b(let n), .a(let m)):\n    return n * 10 + m\n  default:\n    return -1\n  }\n}\nfunc main() {\n  print(bar(.a(1), .b(2)), bar(.b(3), .a(4)), bar(.a(1), .a(2)))\n}";
    assert_eq!(run(source), "12 34 -1\n");
}

#[test]
fn a_where_clause_after_several_tuple_patterns_applies_to_the_last_one() {
    let source = "enum Foo { case a(Int), b(Int) }\nfunc foo(_ x: Foo, _ y: Foo, _ ok: (Int) -> Bool) -> String {\n  switch (x, y) {\n  case (.a(let n), _), (_, .a(let n)) where ok(n):\n    return \"hit \\(n)\"\n  default:\n    return \"miss\"\n  }\n}\nfunc main() {\n  print(foo(.a(1), .a(2), { _ in false }))\n  print(foo(.b(3), .a(4), { $0 > 3 }))\n  print(foo(.b(3), .a(4), { $0 > 5 }))\n  print(foo(.b(1), .b(2), { _ in true }))\n}";
    assert_eq!(run(source), "hit 1\nhit 4\nmiss\nmiss\n");
}

#[test]
fn tuple_patterns_that_bind_different_names_are_rejected() {
    let source = "enum Foo { case a(Int), b(Int) }\nfunc f(_ x: Foo, _ y: Foo) -> Int {\n  switch (x, y) {\n  case (.a(let n), _), (_, .b(let m)):\n    return 1\n  default:\n    return 0\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("same names"));
}

#[test]
fn a_let_before_a_tuple_pattern_binds_every_plain_name_in_it() {
    let source = "func f(_ p: (Int, Int)) -> Int {\n  switch p {\n  case let (x, 0): return x\n  case let (x, y): return x * 100 + y\n  }\n}\nfunc main() {\n  print(f((5, 0)), f((2, 3)))\n}";
    assert_eq!(run(source), "5 203\n");
}

#[test]
fn nested_tuple_patterns_may_bind_the_same_name_of_the_same_type_in_each_alternative() {
    let source = "func main() {\n  let t = ((1, 2), 3)\n  switch t {\n  case ((let a, _), _), (_, let a): print(a)\n  default: print(0)\n  }\n}";
    assert_eq!(run(source), "1\n");
}
