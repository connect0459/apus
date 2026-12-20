use super::*;

#[test]
fn a_tuple_groups_values_and_is_read_by_position_and_by_pattern() {
    assert_eq!(
        run(
            "func divide(_ a: Int, _ b: Int) -> (Int, Int) {\n  return (a / b, a % b)\n}\nfunc main() {\n  let t = (1, \"one\")\n  print(t.0)\n  print(t.1)\n  let (q, r) = divide(17, 5)\n  print(q * 10 + r)\n  var v = (1, 2, 3)\n  v.1 = 20\n  let (a, _, c) = v\n  print(a + v.1 + c)\n  let nested = ((1, 2), 3)\n  print(nested.0.1 + nested.1)\n  let copy = v\n  v.0 = 9\n  print(copy.0)\n  print((1, \"a\") == (1, \"a\"))\n  print((1, 2) != (1, 3))\n  var swapped = (\"x\", 5)\n  swapped.0 += \"y\"\n  print(swapped.0)\n}"
        ),
        "1\none\n32\n24\n5\n1\ntrue\ntrue\nxy\n"
    );
}

#[test]
fn tuples_are_array_elements_dictionary_keys_and_closure_results() {
    assert_eq!(
        run(
            "func main() {\n  let pairs = [(1, \"a\"), (2, \"b\")]\n  print(pairs[1].1)\n  var total = 0\n  for (n, s) in pairs {\n    total += n + s.count\n  }\n  print(total)\n  var grid: [(Int, Int): String] = [:]\n  grid[(1, 2)] = \"x\"\n  print(grid[(1, 2)] ?? \"none\")\n  print(grid[(2, 1)] == nil)\n  let squares = [1, 2, 3].map { ($0, $0 * $0) }\n  print(squares[2].1)\n  let ordered = [(3, \"c\"), (1, \"a\")].sorted { $0.0 < $1.0 }\n  print(ordered[0].1)\n  let cases: [(Int, Int)] = [(1, 2)]\n  print(cases.count)\n}"
        ),
        "b\n5\nx\ntrue\n9\na\n1\n"
    );
}

#[test]
fn zip_and_enumerated_make_arrays_of_pairs() {
    assert_eq!(
        run(
            "func main() {\n  let names = [\"a\", \"b\", \"c\"]\n  let ages = [10, 20]\n  let z = zip(names, ages)\n  print(z.count)\n  print(z[1].0 + String(z[1].1))\n  for (n, a) in zip(names, ages) { print(n + String(a)) }\n  for (i, n) in names.enumerated() { print(String(i) + n) }\n  let e = names.enumerated()\n  print(e[2].0)\n  var total = 0\n  for (i, v) in [5, 6, 7].enumerated() { total += i * v }\n  print(total)\n}"
        ),
        "2\nb20\na10\nb20\n0a\n1b\n2c\n2\n20\n"
    );
}

#[test]
fn a_dictionary_is_built_from_an_array_of_pairs() {
    assert_eq!(
        run(
            "func main() {\n  let d = Dictionary(uniqueKeysWithValues: [(\"a\", 1), (\"b\", 2)])\n  print(d.count)\n  print(d[\"b\"] ?? 0)\n  let e = Dictionary(uniqueKeysWithValues: zip([1, 2, 3], [\"x\", \"y\", \"z\"]))\n  print(e[3] ?? \"\")\n  let f = Dictionary(uniqueKeysWithValues: [1, 2, 3].map { ($0, $0 * 10) })\n  print(f[2] ?? 0)\n  let g: [Int: Int] = Dictionary(uniqueKeysWithValues: [(1, 1)])\n  print(g.count)\n  let h = Dictionary(uniqueKeysWithValues: [(Int, Int)]())\n  print(h.count)\n}"
        ),
        "2\n2\nz\n20\n1\n0\n"
    );
}

#[test]
fn duplicate_keys_in_unique_keys_with_values_trap() {
    run_expecting_a_crash(
        "func main() {\n  let d = Dictionary(uniqueKeysWithValues: [(1, \"a\"), (1, \"b\")])\n  print(d.count)\n}",
    );
}

#[test]
fn tuple_misuse_is_rejected_with_a_message() {
    for (body, message) in [
        ("let t = (1, 2)\n  print(t.2)", "has no member '2'"),
        ("let (a, b) = 5", "is not a tuple"),
        (
            "let (a, b, c) = (1, 2)",
            "names 3 element(s), but the tuple has 2",
        ),
        ("let t = (1, 2)\n  t.0 = 3", "constant"),
        ("let t = (1, 2)\n  print(t == (1, \"a\"))", "expected"),
        (
            "let d = Dictionary(uniqueKeysWithValues: [1, 2])",
            "needs an array of pairs",
        ),
        (
            "let d = Dictionary(uniqueKeysWithValues: 3)",
            "needs an array of pairs",
        ),
        ("print(zip([1]))", "zip takes two sequences"),
        ("print(zip(1, 2))", "zip takes two sequences"),
        (
            "let xs = [1]\n  print(xs.enumerated(1))",
            "enumerated takes no arguments",
        ),
        (
            "for (a, b) in [1, 2] { }",
            "needs a dictionary or an array of pairs",
        ),
        ("let t = (1, 2, 3, 4, 5, 6)", "at most five elements"),
        (
            "let (a, b, c, d, e, f) = (1, 2, 3, 4, 5, 6)",
            "two to five elements",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_member_of_a_dictionary_entry_is_assigned_through_an_optional_chain() {
    assert_eq!(
        run(
            "struct Stats {\n  var count: Int\n  var name: String\n}\nclass Counter {\n  var n: Int\n}\nstruct Outer {\n  var inner: Stats\n}\nfunc main() {\n  var d = [\"a\": Stats(count: 1, name: \"x\")]\n  d[\"a\"]?.count += 5\n  d[\"a\"]?.name = \"renamed\"\n  d[\"missing\"]?.count = 99\n  print(d[\"a\"]?.count ?? -1)\n  print(d[\"a\"]?.name ?? \"\")\n  print(d.count)\n  let copy = d\n  d[\"a\"]?.count = 0\n  print(copy[\"a\"]?.count ?? -1)\n  var cs = [1: Counter(n: 1)]\n  cs[1]?.n += 10\n  cs[2]?.n = 5\n  print(cs[1]?.n ?? 0)\n  var os = [\"k\": Outer(inner: Stats(count: 0, name: \"i\"))]\n  os[\"k\"]?.inner.count = 7\n  print(os[\"k\"]?.inner.count ?? 0)\n}"
        ),
        "6\nrenamed\n1\n6\n11\n7\n"
    );
}

#[test]
fn a_collection_is_changed_through_an_optional_chain_only_when_the_entry_exists() {
    assert_eq!(
        run(
            "struct Team {\n  var members: [String]\n}\nfunc main() {\n  var groups = [\"a\": [1]]\n  groups[\"a\"]?.append(2)\n  groups[\"b\"]?.append(3)\n  print(groups[\"a\"]?.count ?? 0)\n  print(groups[\"b\"] == nil)\n  groups[\"a\"]?.removeLast()\n  groups[\"a\"]?.insert(7, at: 0)\n  print(groups[\"a\"]?[0] ?? 0)\n  var teams = [\"x\": Team(members: [\"p\"])]\n  teams[\"x\"]?.members.append(\"q\")\n  teams[\"y\"]?.members.append(\"z\")\n  print(teams[\"x\"]?.members.count ?? 0)\n  print(teams.count)\n}"
        ),
        "2\ntrue\n7\n2\n1\n"
    );
}

#[test]
fn a_member_of_an_optional_variable_or_member_is_assigned_through_a_chain() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var items: [Int]\n}\nclass Node {\n  var value: Int\n}\nclass Holder {\n  var p: P?\n  var node: Node?\n  init() {\n    self.p = P(x: 1, items: [])\n    self.node = nil\n  }\n}\nfunc main() {\n  var maybe: P? = P(x: 1, items: [])\n  maybe?.x = 5\n  maybe?.items.append(9)\n  print(maybe?.x ?? 0)\n  print(maybe?.items.count ?? 0)\n  var none: P? = nil\n  none?.x = 3\n  print(none == nil)\n  let h = Holder()\n  h.p?.x += 10\n  h.node?.value = 4\n  print(h.p?.x ?? 0)\n  print(h.node == nil)\n  let copy = maybe\n  maybe?.x = 0\n  print(copy?.x ?? -1)\n}"
        ),
        "5\n1\ntrue\n11\ntrue\n5\n"
    );
}

#[test]
fn an_optional_chain_can_subscript_its_value() {
    assert_eq!(
        main_printing(
            "let d = [\"a\": [10, 20]]\nprint(d[\"a\"]?[1] ?? -1)\nprint(d[\"z\"]?[0] ?? -1)\nlet maybe: [Int]? = [4]\nprint(maybe?[0] ?? -1)"
        ),
        "20\n-1\n4\n"
    );
}

#[test]
fn an_assignment_through_a_chain_is_checked() {
    for (body, message) in [
        ("var d = [1: 2]\n  d[1]?.foo = 3", "has no members"),
        ("var x = 5\n  x?.y = 1", "an assignment through '?.'"),
        ("let d = [\"a\": [1]]\n  d[\"a\"]?.append(1)", "constant"),
        ("var d = [1: (1, 2)]\n  d[1]?.0 = \"s\"", "expected Int"),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_member_of_a_struct_is_assigned_through_a_default_entry() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var name: String\n}\nstruct Outer {\n  var inner: P\n  var tags: [String]\n}\nclass Counter {\n  var n: Int\n}\nfunc main() {\n  var d: [String: P] = [:]\n  d[\"a\", default: P(x: 0, name: \"\")].x = 5\n  d[\"a\", default: P(x: 0, name: \"\")].x += 1\n  d[\"b\", default: P(x: 10, name: \"n\")].name = \"m\"\n  print(d.count)\n  print(d[\"a\"]?.x ?? -1)\n  print(d[\"b\"]?.x ?? -1)\n  print(d[\"b\"]?.name ?? \"\")\n  let copy = d\n  d[\"a\", default: P(x: 0, name: \"\")].x = 0\n  print(copy[\"a\"]?.x ?? -1)\n  var os: [Int: Outer] = [:]\n  os[1, default: Outer(inner: P(x: 0, name: \"i\"), tags: [])].inner.x = 3\n  os[1, default: Outer(inner: P(x: 0, name: \"i\"), tags: [])].tags.append(\"t\")\n  print(os[1]?.inner.x ?? 0)\n  print(os[1]?.tags.count ?? 0)\n  var cs: [Int: Counter] = [:]\n  cs[1, default: Counter(n: 0)].n += 4\n  cs[1, default: Counter(n: 100)].n += 4\n  print(cs[1]?.n ?? 0)\n}"
        ),
        "2\n6\n10\nm\n6\n3\n1\n8\n"
    );
}

#[test]
fn a_default_entry_member_assignment_checks_its_use() {
    for (body, message) in [
        (
            "let d: [Int: (Int, Int)] = [:]\n  d[1, default: (0, 0)].0 = 1",
            "constant",
        ),
        (
            "var d: [Int: (Int, Int)] = [:]\n  d[1, default: (0, 0)].2 = 1",
            "has no member '2'",
        ),
        (
            "var d: [Int: (Int, Int)] = [:]\n  d[1, default: (0, 0)].0 = \"s\"",
            "expected Int",
        ),
        (
            "var d: [Int: (Int, Int)] = [:]\n  d[1, default: (0, 0, 0)].0 = 1",
            "expected",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_tuple_member_is_read_and_assigned_by_label() {
    assert_eq!(
        run(
            "func bounds(_ xs: [Int]) -> (min: Int, max: Int) {\n  var lo = xs[0]\n  var hi = xs[0]\n  for x in xs {\n    if x < lo { lo = x }\n    if x > hi { hi = x }\n  }\n  return (min: lo, max: hi)\n}\nfunc main() {\n  let r = bounds([3, 9, 1, 4])\n  print(r.min)\n  print(r.max)\n  print(r.0 + r.1)\n  var p = (x: 1, y: 2)\n  p.x = 10\n  p.y += 5\n  print(p.x * 100 + p.y)\n  let (a, b) = p\n  print(a + b)\n  let named: (id: Int, name: String) = (id: 7, name: \"seven\")\n  print(named.name)\n  for (i, n) in [\"a\", \"b\"].enumerated() { print(String(i) + n) }\n  let e = [5, 6].enumerated()\n  print(e[1].offset + e[1].element)\n}"
        ),
        "1\n9\n10\n1007\n17\nseven\n0a\n1b\n7\n"
    );
}

#[test]
fn labeled_and_unlabeled_tuples_convert_where_the_labels_agree() {
    assert_eq!(
        run(
            "func pair() -> (Int, Int) { return (x: 1, y: 2) }\nfunc named(_ p: (a: Int, b: Int)) -> Int { return p.a * 10 + p.b }\nfunc main() {\n  let plain: (Int, Int) = (x: 3, y: 4)\n  print(plain.0 + plain.1)\n  let labeled: (x: Int, y: Int) = (5, 6)\n  print(labeled.y)\n  let p = pair()\n  print(p.1)\n  print(named((7, 8)))\n  print(named((a: 1, b: 2)))\n  let u = (1, 2)\n  let again: (first: Int, second: Int) = u\n  print(again.second)\n  print((x: 1, y: 2) == (1, 2))\n}"
        ),
        "7\n6\n2\n78\n12\n2\ntrue\n"
    );
}

#[test]
fn tuple_labels_are_checked() {
    for (body, message) in [
        ("let t = (x: 1, y: 2)\n  print(t.z)", "has no member 'z'"),
        (
            "let t: (a: Int, b: Int) = (x: 1, y: 2)",
            "does not match the expected label",
        ),
        ("let t = (x: 1)", "at least two elements"),
        (
            "let u: (a: Int, b: Int) = (1, 2)\n  let v: (c: Int, d: Int) = u",
            "expected",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_tuple_of_places_is_assigned_from_a_tuple_at_once() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var y: Int\n}\nfunc fib(_ n: Int) -> Int {\n  var (a, b) = (0, 1)\n  var i = 0\n  while i < n {\n    (a, b) = (b, a + b)\n    i += 1\n  }\n  return a\n}\nfunc main() {\n  var a = 1\n  var b = 2\n  (a, b) = (b, a)\n  print(a * 10 + b)\n  print(fib(10))\n  var p = P(x: 1, y: 2)\n  (p.x, p.y) = (p.y, p.x)\n  print(p.x * 10 + p.y)\n  var xs = [1, 2, 3]\n  (xs[0], xs[2]) = (xs[2], xs[0])\n  print(xs[0] * 100 + xs[1] * 10 + xs[2])\n  var s = \"a\"\n  var n = 0\n  (s, _) = (\"b\", 5)\n  (n, _) = (7, \"ignored\")\n  print(s)\n  print(n)\n  let pair = (4, 5)\n  (a, b) = pair\n  print(a + b)\n}"
        ),
        "21\n55\n21\n321\nb\n7\n9\n"
    );
}

#[test]
fn a_tuple_assignment_is_checked() {
    for (body, message) in [
        ("var a = 1\n  var b = 2\n  (a, b) = 5", "is not a tuple"),
        (
            "var a = 1\n  var b = 2\n  (a, b) = (1, 2, 3)",
            "assigns 2 element(s), but the tuple has 3",
        ),
        (
            "var a = 1\n  var b = 2\n  (a, b) += (1, 2)",
            "compound operator",
        ),
        ("let a = 1\n  var b = 2\n  (a, b) = (3, 4)", "constant"),
        (
            "var a = 1\n  var b = 2\n  (a, b) = (\"s\", 2)",
            "expected Int",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_switch_matches_the_elements_of_a_tuple() {
    assert_eq!(
        run(
            "func describe(_ p: (Int, Int)) -> String {\n  switch p {\n  case (0, 0):\n    return \"origin\"\n  case (0, _):\n    return \"on y\"\n  case (_, 0):\n    return \"on x\"\n  case (let a, let b):\n    return \"at \" + String(a) + \",\" + String(b)\n  }\n}\nfunc main() {\n  print(describe((0, 0)))\n  print(describe((0, 5)))\n  print(describe((3, 0)))\n  print(describe((2, 7)))\n}"
        ),
        "origin\non y\non x\nat 2,7\n"
    );
}

#[test]
fn a_tuple_switch_takes_values_ranges_alternatives_strings_and_a_default() {
    assert_eq!(
        run(
            "func grade(_ score: Int, _ pass: Bool) -> String {\n  switch (score, pass) {\n  case (90...100, true):\n    return \"A\"\n  case (60..<90, true), (95, false):\n    return \"B\"\n  default:\n    return \"F\"\n  }\n}\nfunc kind(_ name: String, _ n: Int) -> String {\n  switch (name, n) {\n  case (\"x\", _):\n    return \"x\"\n  case (_, -1):\n    return \"minus\"\n  case (\"y\", let m):\n    return \"y\" + String(m)\n  default:\n    return \"none\"\n  }\n}\nfunc main() {\n  print(grade(95, true))\n  print(grade(70, true))\n  print(grade(95, false))\n  print(grade(30, true))\n  print(kind(\"x\", 5))\n  print(kind(\"z\", -1))\n  print(kind(\"y\", 4))\n  print(kind(\"q\", 4))\n  var found = 0\n  for (i, v) in [3, 0, 5].enumerated() {\n    switch (i, v) {\n    case (_, 0):\n      found = i\n    default:\n      break\n    }\n  }\n  print(found)\n}"
        ),
        "A\nB\nB\nF\nx\nminus\ny4\nnone\n1\n"
    );
}

#[test]
fn a_tuple_switch_is_checked() {
    for (body, message) in [
        (
            "switch (1, 2) {\n  case (1, _):\n    break\n  }",
            "needs a 'default' or a last case that matches every tuple",
        ),
        (
            "switch (1, 2) {\n  case (1, _, _):\n    break\n  default:\n    break\n  }",
            "has 3 element(s), but the tuple has 2",
        ),
        (
            "switch (1, 2) {\n  case 1:\n    break\n  default:\n    break\n  }",
            "needs a tuple pattern",
        ),
        (
            "switch (1, 2) {\n  case (1, \"a\"):\n    break\n  default:\n    break\n  }",
            "expected Int",
        ),
        (
            "switch (1, 2) {\n  case (let a, 1), (2, 2):\n    print(a)\n  default:\n    break\n  }",
            "must bind the same names",
        ),
        (
            "switch 5 {\n  case (1, 2):\n    break\n  default:\n    break\n  }",
            "cannot match",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_tuple_is_printed_and_converted_to_a_string_like_swift_does() {
    assert_eq!(
        run(
            "enum Color {\n  case red\n}\nfunc main() {\n  print((1, 2))\n  print((1, \"a\"))\n  print((x: 3, y: true))\n  let c: Character = \"c\"\n  print((c, Color.red))\n  let t = (1, (2, 3))\n  print(t)\n  let s = String((4, \"z\"))\n  print(s + \"!\")\n  print(\"pair \\((5, 6))\")\n  print([(1, \"a\"), (2, \"b\")][1])\n  print((offset: 0, element: \"q\"))\n}"
        ),
        "(1, 2)\n(1, \"a\")\n(x: 3, y: true)\n(\"c\", red)\n(1, (2, 3))\n(4, \"z\")!\npair (5, 6)\n(2, \"b\")\n(offset: 0, element: \"q\")\n"
    );
}

#[test]
fn a_tuple_that_holds_an_unprintable_value_is_rejected() {
    assert!(
        build_error("func show<T>(_ x: T) {\n  print((1, x))\n}\nfunc main() {\n  show(2)\n}")
            .contains("cannot print a tuple that holds")
    );
}

#[test]
fn a_tuple_holds_up_to_five_elements() {
    assert_eq!(
        run(
            "func make(_ n: Int) -> (Int, String, Bool, Character, Int) {\n  return (n, \"s\", n > 1, \"c\", n * 2)\n}\nfunc main() {\n  let t = make(3)\n  print(t.0 + t.4)\n  let (a, b, c, d, e) = t\n  print(b + String(d) + String(c) + String(a + e))\n  var u = (1, 2, 3, 4, 5)\n  u.4 += 10\n  (u.0, u.1) = (u.1, u.0)\n  print(u)\n  print(u == (2, 1, 3, 4, 15))\n  let named = (a: 1, b: 2, c: 3, d: 4, e: 5)\n  print(named.e)\n  switch u {\n  case (2, _, _, _, let last): print(last)\n  default: print(0)\n  }\n  var seen: Set<Int> = []\n  for v in [(1, 2, 3, 4, 5), (1, 2, 3, 4, 5)] { seen.insert(v.2) }\n  print(seen.count)\n}"
        ),
        "9\nsctrue9\n(2, 1, 3, 4, 15)\ntrue\n5\n15\n1\n"
    );
}

#[test]
fn parentheses_around_one_name_group_it_because_there_is_no_one_element_tuple() {
    assert_eq!(
        main_printing(
            "let (a) = 4\nvar (b) = (a + 1)\nb += 1\nlet c: (Int) = (b)\nprint(a + b + c)"
        ),
        "16\n"
    );
}

const INTERVAL: &str = "typealias Interval = (lo: Int, hi: Int)\ninfix operator <+>\nfunc <+>(a: Interval, b: Interval) -> Interval {\n  return (a.lo + b.lo, a.hi + b.hi)\n}\n";

#[test]
fn a_custom_operator_on_a_labeled_tuple_type_takes_unlabeled_operands() {
    let source = format!(
        "{INTERVAL}func main() {{\n  let r = (1, 2) <+> (3, 4)\n  print(r.lo)\n  print(r.hi)\n}}"
    );
    assert_eq!(run(&source), "4\n6\n");
}

#[test]
fn a_custom_operator_on_a_labeled_tuple_type_takes_operands_with_the_same_labels() {
    let source = format!(
        "{INTERVAL}func main() {{\n  let a: Interval = (lo: 1, hi: 2)\n  let r = a <+> (lo: 3, hi: 4)\n  print(r.hi)\n}}"
    );
    assert_eq!(run(&source), "6\n");
}

#[test]
fn a_tuple_with_the_labels_in_another_order_is_reordered_by_label() {
    let source = format!(
        "{INTERVAL}func main() {{\n  let r = (hi: 2, lo: 1) <+> (lo: 3, hi: 4)\n  print(r.lo)\n  print(r.hi)\n}}"
    );
    assert_eq!(run(&source), "4\n6\n");
}

#[test]
fn a_tuple_variable_is_reordered_by_label_and_evaluated_once() {
    let source = "func next() -> Int {\n  print(0)\n  return 5\n}\nfunc main() {\n  let a = (y: next(), x: 1)\n  let b: (x: Int, y: Int) = a\n  print(b.x)\n  print(b.y)\n}";
    assert_eq!(run(source), "0\n1\n5\n");
}

#[test]
fn a_tuple_with_different_labels_is_not_an_operand() {
    let source =
        format!("{INTERVAL}func main() {{\n  let r = (a: 1, b: 2) <+> (3, 4)\n  print(r.lo)\n}}");
    assert!(build_error(&source).contains("no operator"));
}
