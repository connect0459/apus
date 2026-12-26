use super::*;

#[test]
fn a_closure_is_passed_to_a_function_and_called() {
    assert_eq!(
        run(
            "func apply(_ f: (Int) -> Int, _ x: Int) -> Int {\n  return f(x)\n}\nfunc twice(_ f: (Int) -> Int, _ x: Int) -> Int {\n  return f(f(x))\n}\nfunc main() {\n  print(apply({ x in x + 1 }, 4))\n  print(apply({ $0 * 3 }, 4))\n  print(twice({ $0 + 10 }, 1))\n  print(apply({ (a: Int) -> Int in return a - 1 }, 4))\n}"
        ),
        "5\n12\n21\n3\n"
    );
}

#[test]
fn a_trailing_closure_is_the_last_argument() {
    assert_eq!(
        run(
            "func repeatTwice(_ n: Int, _ body: (Int) -> Void) {\n  body(n)\n  body(n + 1)\n}\nfunc main() {\n  repeatTwice(5) { i in\n    print(i)\n  }\n}"
        ),
        "5\n6\n"
    );
}

#[test]
fn a_closure_reads_and_changes_the_variables_it_captures() {
    assert_eq!(
        run(
            "func each(_ n: Int, _ body: (Int) -> Void) {\n  var i = 0\n  while i < n {\n    body(i)\n    i += 1\n  }\n}\nfunc main() {\n  var total = 0\n  let bonus = 100\n  each(4) { i in\n    total += i + bonus\n  }\n  print(total)\n  var log = \"\"\n  each(3) { i in log += String(i) }\n  print(log)\n  total = 0\n  each(2) { _i in total += 1 }\n  print(total)\n}"
        ),
        "406\n012\n2\n"
    );
}

#[test]
fn a_function_declared_inside_a_function_captures_and_recurses() {
    assert_eq!(
        run(
            "func main() {\n  var calls = 0\n  let base = 10\n  func add(_ x: Int) -> Int {\n    calls += 1\n    return x + base\n  }\n  func fact(_ n: Int) -> Int {\n    if n <= 1 { return 1 }\n    return n * fact(n - 1)\n  }\n  func greet(name: String) -> String {\n    return \"hi \" + name\n  }\n  print(add(1) + add(2))\n  print(calls)\n  print(fact(5))\n  print(greet(name: \"x\"))\n}"
        ),
        "23\n2\n120\nhi x\n"
    );
}

#[test]
fn a_local_function_can_call_an_earlier_one_and_be_passed_on() {
    assert_eq!(
        run(
            "func apply(_ f: (Int) -> Int, _ x: Int) -> Int { return f(x) }\nfunc main() {\n  func inc(_ x: Int) -> Int { return x + 1 }\n  func inc2(_ x: Int) -> Int { return inc(inc(x)) }\n  print(apply(inc2, 5))\n  let triple = { (x: Int) -> Int in x * 3 }\n  print(apply(triple, 4))\n  print(triple(5))\n  let shout: (String) -> String = { $0 + \"!\" }\n  print(shout(\"hey\"))\n}"
        ),
        "7\n12\n15\nhey!\n"
    );
}

#[test]
fn closures_nest_and_capture_through_each_other() {
    assert_eq!(
        run(
            "func apply(_ f: (Int) -> Int, _ x: Int) -> Int { return f(x) }\nfunc main() {\n  var total = 0\n  let k = 7\n  let r = apply({ a in\n    apply({ b in\n      total += a + b + k\n      return total\n    }, 2)\n  }, 1)\n  print(r)\n  print(total)\n}"
        ),
        "10\n10\n"
    );
}

#[test]
fn a_closure_captures_loop_variables_strings_arrays_and_instances() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(\"free\") }\n}\nfunc run(_ body: () -> Void) { body() }\nfunc main() {\n  var words: [String] = []\n  for i in 0..<3 {\n    let label = \"w\" + String(i)\n    run { words.append(label) }\n  }\n  print(words.joined(separator: \",\"))\n  let box = Box(n: 1)\n  run { box.n += 5 }\n  print(box.n)\n  var s = \"a\"\n  run { s += \"b\" }\n  run { s += \"c\" }\n  print(s)\n}"
        ),
        "w0,w1,w2\n6\nabc\nfree\n"
    );
}

#[test]
fn a_closure_result_type_is_inferred_for_a_generic_function() {
    assert_eq!(
        run(
            "func transform<T, U>(_ x: T, _ f: (T) -> U) -> U { return f(x) }\nfunc main() {\n  print(transform(3) { $0 + 1 })\n  print(transform(\"a\") { $0 + \"b\" })\n  print(transform(5) { String($0) + \"!\" })\n  print(transform(2, { x in x * x }))\n  let n: Int = transform(\"abc\") { $0.count }\n  print(n)\n}"
        ),
        "4\nab\n5!\n4\n3\n"
    );
}

#[test]
fn a_generic_function_may_build_and_call_its_own_closures() {
    assert_eq!(
        run(
            "func wrap<T>(_ x: T, _ f: (T) -> T) -> T {\n  let g = { (a: T) -> T in f(a) }\n  return g(x)\n}\nfunc both<T>(_ x: T, _ f: (T) -> T) -> T {\n  func again(_ v: T) -> T { return f(f(v)) }\n  return again(x)\n}\nfunc main() {\n  print(wrap(2) { $0 + 5 })\n  print(wrap(\"a\") { $0 + \"!\" })\n  print(both(1) { $0 * 10 })\n  print(both(\"x\") { $0 + $0 })\n}"
        ),
        "7\na!\n100\nxxxx\n"
    );
}

#[test]
fn methods_and_initializers_take_closures() {
    assert_eq!(
        run(
            "struct Counter {\n  var n: Int\n  func apply(_ f: (Int) -> Int) -> Int { return f(n) }\n  func each(_ body: (Int) -> Void) {\n    var i = 0\n    while i < n {\n      body(i)\n      i += 1\n    }\n  }\n}\nclass Box<T> {\n  var value: T\n  func with<U>(_ f: (T) -> U) -> U { return f(value) }\n}\nfunc main() {\n  let c = Counter(n: 3)\n  print(c.apply { $0 * 7 })\n  var s = 0\n  c.each { s += $0 }\n  print(s)\n  let b = Box(value: 4)\n  print(b.with { $0 + 1 })\n  print(b.with { String($0) })\n}"
        ),
        "21\n3\n5\n4\n"
    );
}

#[test]
fn a_method_closure_uses_self_and_its_members() {
    assert_eq!(
        run(
            "func run(_ body: () -> Void) { body() }\nclass Counter {\n  var n: Int\n  func bump(by k: Int) {\n    run { n += k }\n  }\n  func twice() {\n    run { bump(by: 1) }\n    run { self.bump(by: 2) }\n  }\n}\nfunc main() {\n  let c = Counter(n: 0)\n  c.twice()\n  print(c.n)\n}"
        ),
        "3\n"
    );
}

#[test]
fn closure_misuse_is_rejected_with_a_message() {
    let head = "func apply(_ f: (Int) -> Int, _ x: Int) -> Int { return f(x) }\n";
    for (body, message) in [
        (
            "print(apply({ a, b in a }, 1))",
            "takes 2 parameter(s), but 1 are expected",
        ),
        ("print(apply({ $1 }, 1))", "cannot find '$1' in scope"),
        ("print(apply({ \"x\" }, 1))", "expected Int"),
        ("print(apply({ x in x + true }, 1))", "expected Int"),
        (
            "let f = { x in x }\n  print(f(1))",
            "cannot infer the type of 'x'",
        ),
        (
            "let n = 1\n  print(apply({ x in n = 2\n return x }, 1))",
            "constant",
        ),
        ("print(apply(5, 1))", "expected"),
        ("print(apply({ (x: String) -> Int in 1 }, 1))", "expected"),
        (
            "let g = { (x: Int) -> Int in x }\n  print(g(1, 2))",
            "takes 1 argument(s), but 2 were given",
        ),
        (
            "let g = { (x: Int) -> Int in x }\n  print(g(\"s\"))",
            "expected Int",
        ),
        (
            "print(apply({ (x: Int) -> Int in\n if x > 0 { return 1 }\n }, 1))",
            "must return a value on every path",
        ),
    ] {
        let source = format!("{head}func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_local_function_checks_its_signature_and_labels() {
    assert!(
        build_error("func main() {\n  func f(a: Int) -> Int { return a }\n  print(f(1))\n}")
            .contains("label")
    );
    assert!(
        build_error(
            "func main() {\n  func f(_ a: Int) -> Int {\n    if a > 0 { return 1 }\n  }\n}"
        )
        .contains("must return a value on every path")
    );
}

#[test]
fn map_filter_and_reduce_build_arrays_and_values_from_closures() {
    assert_eq!(
        main_printing(
            "let xs = [1, 2, 3, 4, 5]\nlet doubled = xs.map { $0 * 2 }\nlet evens = xs.filter { $0 % 2 == 0 }\nlet total = xs.reduce(0) { $0 + $1 }\nlet words = xs.map { String($0) }\nprint(doubled.count)\nprint(doubled[4])\nprint(evens.count)\nprint(evens[1])\nprint(total)\nprint(words.joined(separator: \"-\"))\nlet joined = xs.reduce(\"\") { acc, x in acc + String(x) }\nprint(joined)\nprint(xs.map { $0 > 2 }.filter { $0 }.count)\nlet nested = [[1, 2], [3]].map { $0.count }\nprint(nested[0] + nested[1])"
        ),
        "5\n10\n2\n4\n15\n1-2-3-4-5\n12345\n3\n3\n"
    );
}

#[test]
fn for_each_contains_where_and_first_where_search_with_closures() {
    assert_eq!(
        main_printing(
            "let xs = [3, 8, 5, 12]\nvar total = 0\nxs.forEach { total += $0 }\nprint(total)\nprint(xs.contains { $0 > 10 })\nprint(xs.contains(where: { $0 > 20 }))\nprint(xs.first { $0 > 4 } ?? -1)\nprint(xs.first(where: { $0 > 99 }) == nil)\nprint(xs.firstIndex { $0 == 5 } ?? -1)\nprint(xs.allSatisfy { $0 > 2 })\nprint(xs.allSatisfy { $0 > 3 })\nlet e: [Int] = []\nprint(e.allSatisfy { $0 > 100 })\nvar seen: [String] = []\n[\"a\", \"b\"].forEach { seen.append($0 + \"!\") }\nprint(seen.joined())"
        ),
        "28\ntrue\nfalse\n8\ntrue\n2\ntrue\nfalse\ntrue\na!b!\n"
    );
}

#[test]
fn sorted_orders_comparable_elements_and_takes_a_comparison_closure() {
    assert_eq!(
        main_printing(
            "let xs = [5, 2, 9, 1, 5, 6]\nlet up = xs.sorted()\nlet down = xs.sorted { $0 > $1 }\nvar a = 0\nfor x in up { a = a * 10 + x }\nvar b = 0\nfor x in down { b = b * 10 + x }\nprint(a)\nprint(b)\nprint(xs.count)\nlet names = [\"pear\", \"apple\", \"fig\"]\nprint(names.sorted().joined(separator: \",\"))\nprint(names.sorted(by: { $0.count < $1.count }).joined(separator: \",\"))\nlet e: [Int] = []\nprint(e.sorted().count)\nprint([7].sorted()[0])\nlet chars: [Character] = [\"c\", \"a\", \"b\"]\nprint(String(chars.sorted()[0]))"
        ),
        "125569\n965521\n6\napple,fig,pear\nfig,pear,apple\n0\n7\na\n"
    );
}

#[test]
fn sorting_is_stable_and_works_on_large_arrays_and_structs() {
    assert_eq!(
        run(
            "struct P {\n  var key: Int\n  var tag: Int\n}\nfunc main() {\n  let ps = [P(key: 2, tag: 0), P(key: 1, tag: 1), P(key: 2, tag: 2), P(key: 1, tag: 3)]\n  let sorted = ps.sorted { $0.key < $1.key }\n  var order = 0\n  for p in sorted { order = order * 10 + p.tag }\n  print(order)\n  var big: [Int] = []\n  var i = 0\n  while i < 5000 {\n    big.append((i * 7919) % 5003)\n    i += 1\n  }\n  let s = big.sorted()\n  var ok = true\n  var j = 1\n  while j < s.count {\n    if s[j - 1] > s[j] { ok = false }\n    j += 1\n  }\n  print(ok)\n  print(s.count)\n}"
        ),
        "1302\ntrue\n5000\n"
    );
}

#[test]
fn closures_that_map_classes_and_strings_release_everything() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  let boxes = [Box(n: 1), Box(n: 2)]\n  let ids = boxes.map { $0.n * 10 }\n  print(ids[1])\n  let kept = boxes.filter { $0.n > 1 }\n  print(kept.count)\n  print(boxes.contains { $0.n == 2 })\n}"
        ),
        "20\n1\ntrue\n1\n2\n"
    );
}

#[test]
fn a_function_value_can_be_given_to_a_higher_order_member() {
    assert_eq!(
        run(
            "func double(_ x: Int) -> Int { return x * 2 }\nfunc main() {\n  func triple(_ x: Int) -> Int { return x * 3 }\n  let f = { (x: Int) -> Int in x + 1 }\n  print([1, 2].map(triple)[1])\n  print([1, 2].map(f)[0])\n  print([4].reduce(0, { $0 + $1 }))\n}"
        ),
        "6\n2\n4\n"
    );
}

#[test]
fn higher_order_members_check_their_closures() {
    let head = "func main() {\n  let xs = [1, 2]\n  ";
    for (body, message) in [
        (
            "print(xs.map { }.count)",
            "map needs a closure that returns a value",
        ),
        ("print(xs.filter { $0 }.count)", "expected Bool"),
        ("print(xs.map { $0 + \"a\" }.count)", "expected Int"),
        ("print(xs.reduce(0) { $0 + $1 + true })", "expected Int"),
        ("print(xs.reduce(0, 5))", "expected"),
        (
            "print([[1]].sorted().count)",
            "needs elements that can be ordered",
        ),
        (
            "print(xs.map({ a, b in a }).count)",
            "takes 2 parameter(s), but 1 are expected",
        ),
        ("print(xs.sorted(by: 5).count)", "expected"),
        (
            "print(xs.filter(where: { $0 > 1 }).count)",
            "takes a closure",
        ),
    ] {
        let source = format!("{head}{body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_set_offers_the_higher_order_members_of_an_array() {
    assert_eq!(
        main_printing(
            "let s: Set<Int> = [3, 1, 2, 5]\nlet doubled = s.map { $0 * 2 }\nlet big = s.filter { $0 > 1 }\nprint(doubled.count)\nprint(doubled[0])\nprint(big.count)\nprint(big.contains(5))\nprint(big.contains(1))\nprint(s.reduce(0) { $0 + $1 })\nvar sum = 0\ns.forEach { sum += $0 }\nprint(sum)\nprint(s.contains { $0 > 4 })\nprint(s.allSatisfy { $0 > 0 })\nprint(s.first { $0 > 2 } ?? 0)\nlet sorted = s.sorted()\nprint(sorted[0] * 10 + sorted[3])\nprint(s.sorted { $0 > $1 }[0])\nprint(s.contains(3))"
        ),
        "4\n6\n3\ntrue\nfalse\n11\n11\ntrue\ntrue\n3\n15\n5\ntrue\n"
    );
}

#[test]
fn a_dictionary_maps_values_filters_and_walks_its_entries_with_closures() {
    assert_eq!(
        main_printing(
            "let d = [\"a\": 1, \"b\": 2, \"c\": 3]\nlet doubled = d.mapValues { $0 * 2 }\nlet labels = d.mapValues { \"#\" + String($0) }\nlet odd = d.filter { k, v in v % 2 == 1 }\nprint(doubled[\"c\"] ?? 0)\nprint(labels[\"b\"] ?? \"\")\nprint(odd.count)\nprint(odd[\"b\"] == nil)\nvar total = 0\nvar keys = \"\"\nd.forEach { k, v in\n  total += v\n  keys += k\n}\nprint(total)\nprint(keys)\nprint(d.contains { $0 == \"b\" && $1 == 2 })\nprint(d.allSatisfy { $1 > 0 })\nprint(d.keys.sorted().joined())\nprint(d.values.reduce(0) { $0 + $1 })\nprint(doubled == [\"a\": 2, \"b\": 4, \"c\": 6])"
        ),
        "6\n#2\n2\ntrue\n6\nabc\ntrue\ntrue\nabc\n6\ntrue\n"
    );
}

#[test]
fn a_dictionary_groups_an_array_by_a_closure() {
    assert_eq!(
        main_printing(
            "let words = [\"apple\", \"fig\", \"kiwi\", \"pear\", \"plum\", \"date\"]\nlet byLength = Dictionary(grouping: words, by: { $0.count })\nprint(byLength.count)\nprint(byLength[3]?.count ?? 0)\nprint(byLength[4]?.joined(separator: \",\") ?? \"\")\nprint((byLength[5] ?? [])[0])\nlet parity = Dictionary(grouping: [1, 2, 3, 4, 5], by: { $0 % 2 == 0 })\nprint(parity[true]?.count ?? 0)\nprint(parity[false]?.count ?? 0)\nlet empty = Dictionary(grouping: [Int](), by: { $0 })\nprint(empty.isEmpty)"
        ),
        "3\n1\nkiwi,pear,plum,date\napple\n2\n3\ntrue\n"
    );
}

#[test]
fn the_collection_closures_report_a_wrong_use() {
    for (body, message) in [
        (
            "let d = [1: 2]\n  print(d.mapValues { }.count)",
            "mapValues needs a closure that returns a value",
        ),
        (
            "let d = [1: 2]\n  print(d.filter { $0 }.count)",
            "expected Bool",
        ),
        (
            "let d = [1: 2]\n  print(d.filter { a in true }.count)",
            "takes 1 parameter(s), but 2 are expected",
        ),
        (
            "let s: Set<Int> = [1]\n  print(s.map { }.count)",
            "map needs a closure that returns a value",
        ),
        (
            "let s: Set<Int> = [1]\n  print(s.sorted(by: 3).count)",
            "expected",
        ),
        (
            "let d = Dictionary(grouping: 5, by: { $0 })",
            "cannot group",
        ),
        (
            "let d = Dictionary(grouping: [1], by: { $0 }, 3)",
            "Dictionary takes",
        ),
        (
            "let d = [1: 2]\n  print(d.map { $0 }.count)",
            "no method 'map'",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn compact_map_keeps_the_present_values_and_flat_map_joins_arrays() {
    assert_eq!(
        main_printing(
            "let xs = [1, 2, 3, 4]\nlet halves = xs.compactMap { (x: Int) -> Int? in\n  if x % 2 == 0 { return nil }\n  return x * 10\n}\nprint(halves.count)\nprint(halves[1])\nlet words = [\"a\", \"\", \"bc\"]\nlet firsts = words.compactMap { $0.first }\nprint(firsts.count)\nlet flat = [[1, 2], [], [3]].flatMap { $0 }\nprint(flat.count)\nprint(flat[2])\nlet pairs = xs.flatMap { [$0, $0 * 100] }\nprint(pairs.count)\nprint(pairs[7])\nlet letters = [[1, 2], [3]].flatMap { row in row.map { v in v * 2 } }\nprint(letters.count)"
        ),
        "2\n30\n2\n3\n3\n8\n400\n3\n"
    );
}

#[test]
fn min_max_and_count_search_with_orderings_and_predicates() {
    assert_eq!(
        main_printing(
            "let xs = [4, 9, 2, 7]\nprint(xs.min() ?? -1)\nprint(xs.max() ?? -1)\nprint(xs.min(by: { $0 > $1 }) ?? -1)\nprint(xs.max { $0 > $1 } ?? -1)\nlet e: [Int] = []\nprint(e.min() == nil)\nprint(e.max(by: { $0 < $1 }) == nil)\nprint(xs.count(where: { $0 > 3 }))\nprint(xs.count { $0 > 100 })\nprint([\"pear\", \"fig\", \"apple\"].min() ?? \"\")\nprint([\"pear\", \"fig\", \"apple\"].max(by: { $0.count < $1.count }) ?? \"\")"
        ),
        "2\n9\n9\n2\ntrue\ntrue\n3\n0\napple\napple\n"
    );
}

#[test]
fn sort_orders_an_array_in_place_and_leaves_a_copy_alone() {
    assert_eq!(
        main_printing(
            "var xs = [3, 1, 2]\nlet before = xs\nxs.sort()\nprint(xs[0] * 100 + xs[1] * 10 + xs[2])\nprint(before[0])\nxs.sort { $0 > $1 }\nprint(xs[0])\nxs.sort(by: { $0 < $1 })\nprint(xs[0])\nvar names = [\"b\", \"c\", \"a\"]\nnames.sort()\nprint(names.joined())"
        ),
        "123\n3\n3\n1\nabc\n"
    );
}

#[test]
fn reduce_into_changes_its_accumulator_in_the_closure() {
    assert_eq!(
        main_printing(
            "let xs = [1, 2, 3, 4]\nlet evens = xs.reduce(into: [Int]()) { acc, x in\n  if x % 2 == 0 { acc.append(x) }\n}\nprint(evens.count)\nprint(evens[1])\nlet counts = [\"a\", \"b\", \"a\"].reduce(into: [String: Int]()) { acc, w in\n  acc[w, default: 0] += 1\n}\nprint(counts[\"a\"] ?? 0)\nlet total = xs.reduce(into: 0) { $0 += $1 }\nprint(total)\nlet text = xs.reduce(into: \"\") { s, x in s += String(x) }\nprint(text)"
        ),
        "2\n4\n2\n10\n1234\n"
    );
}

#[test]
fn a_set_offers_the_new_closure_members() {
    assert_eq!(
        main_printing(
            "let s: Set<Int> = [5, 2, 8]\nprint(s.min() ?? 0)\nprint(s.max { $0 < $1 } ?? 0)\nprint(s.count(where: { $0 > 3 }))\nprint(s.compactMap { (x: Int) -> Int? in\n  if x > 2 { return x }\n  return nil\n}.count)\nprint(s.flatMap { [$0, $0] }.count)\nlet grouped = s.reduce(into: [Int]()) { acc, x in acc.append(x) }\nprint(grouped.count)"
        ),
        "2\n8\n2\n2\n6\n3\n"
    );
}

#[test]
fn the_new_closure_members_check_their_arguments() {
    for (body, message) in [
        (
            "let xs = [1]\n  print(xs.compactMap { $0 }.count)",
            "compactMap needs a closure that returns an optional",
        ),
        (
            "let xs = [1]\n  print(xs.flatMap { $0 }.count)",
            "flatMap needs a closure that returns an array",
        ),
        (
            "let xs = [[1]]\n  print(xs.min())",
            "needs elements that can be ordered",
        ),
        (
            "var xs = [[1]]\n  xs.sort()",
            "needs elements that can be ordered",
        ),
        (
            "let xs = [1]\n  print(xs.reduce(into: 0, 5))",
            "reduce(into:) takes a closure",
        ),
        (
            "let xs = [1]\n  print(xs.reduce(into: 0) { a in a })",
            "takes a closure with two parameters",
        ),
        (
            "let xs = [1]\n  print(xs.count(of: 1))",
            "no method 'count'",
        ),
        ("let xs = [1]\n  print(xs.max(by: 5))", "expected"),
        ("let xs = [1]\n  let c = xs.sort()", "no method 'sort'"),
        ("var xs = [1]\n  xs.sort(1, 2)", "sort takes"),
        ("let xs = [1]\n  xs.sort()", "constant"),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn an_operator_can_be_given_where_a_function_is_expected() {
    assert_eq!(
        run(
            "func fold(_ xs: [Int], _ start: Int, _ f: (Int, Int) -> Int) -> Int {\n  var acc = start\n  for x in xs { acc = f(acc, x) }\n  return acc\n}\nfunc test(_ a: Int, _ b: Int, _ p: (Int, Int) -> Bool) -> Bool { return p(a, b) }\nfunc main() {\n  let xs = [3, 1, 4, 1, 5]\n  print(xs.reduce(0, +))\n  print(xs.reduce(1, *))\n  print(fold(xs, 100, -))\n  print(xs.sorted(by: <)[0])\n  print(xs.sorted(by: >)[0])\n  print(xs.min(by: <) ?? -1)\n  print(xs.max(by: >) ?? -1)\n  print([\"a\", \"b\"].reduce(\"\", +))\n  print(test(2, 2, ==))\n  print(test(2, 3, !=))\n  print(test(1, 2, <=))\n  print(test(3, 2, >=))\n  print(fold([7, 2], 0, %))\n  print(fold([8, 2], 16, /))\n  print([true, false].reduce(true, &&))\n  print([true, false].reduce(false, ||))\n}"
        ),
        "14\n60\n86\n1\n5\n1\n1\nab\ntrue\ntrue\ntrue\ntrue\n0\n1\nfalse\ntrue\n"
    );
}

#[test]
fn an_operator_function_checks_the_types_it_is_given() {
    for (body, message) in [
        ("print([1].reduce(0, &&))", "expected Bool"),
        ("print([\"a\"].reduce(0, +))", "expected"),
        ("print([1].map(+))", "cannot find '$1'"),
        ("let f = +\n  print(f)", "expected an expression"),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_function_can_return_a_closure_that_keeps_its_variables() {
    assert_eq!(
        run(
            "func makeCounter() -> () -> Int {\n  var n = 0\n  return {\n    n += 1\n    return n\n  }\n}\nfunc adder(_ k: Int) -> (Int) -> Int {\n  return { $0 + k }\n}\nfunc main() {\n  let a = makeCounter()\n  let b = makeCounter()\n  print(a())\n  print(a())\n  print(b())\n  let add5 = adder(5)\n  print(add5(1))\n  print(add5(10))\n}"
        ),
        "1\n2\n1\n6\n15\n"
    );
}

#[test]
fn closures_compose_and_a_generic_closure_keeps_its_value() {
    assert_eq!(
        run(
            "func compose(_ f: (Int) -> Int, _ g: (Int) -> Int) -> (Int) -> Int {\n  return { g(f($0)) }\n}\nfunc constant<T>(_ x: T) -> () -> T {\n  return { x }\n}\nfunc main() {\n  let plus = { (x: Int) -> Int in x + 1 }\n  let times = { (x: Int) -> Int in x * 10 }\n  let both = compose(plus, times)\n  print(both(4))\n  let five = constant(5)\n  let word = constant(\"hi\")\n  print(five() + 1)\n  print(word())\n}"
        ),
        "50\n6\nhi\n"
    );
}

#[test]
fn closures_are_stored_in_fields_arrays_optionals_and_dictionaries() {
    assert_eq!(
        run(
            "struct Button {\n  var title: String\n  var action: (Int) -> Int\n}\nclass Holder {\n  var callback: (() -> Void)?\n  init() { self.callback = nil }\n}\nfunc main() {\n  let b = Button(title: \"go\", action: { $0 * 3 })\n  print(b.action(4))\n  var steps: [(Int) -> Int] = []\n  steps.append({ $0 + 1 })\n  steps.append({ $0 * 2 })\n  var value = 5\n  for step in steps { value = step(value) }\n  print(value)\n  var handlers: [String: (Int) -> Int] = [:]\n  handlers[\"double\"] = { $0 * 2 }\n  if let h = handlers[\"double\"] { print(h(21)) }\n  let holder = Holder()\n  var ran = 0\n  holder.callback = { ran += 1 }\n  if let c = holder.callback { c() }\n  if let c = holder.callback { c() }\n  print(ran)\n  var maybe: ((Int) -> Int)? = nil\n  print(maybe == nil)\n}"
        ),
        "12\n12\n42\n2\ntrue\n"
    );
}

#[test]
fn closures_that_share_a_variable_see_each_others_changes_after_escaping() {
    assert_eq!(
        run(
            "struct Counter {\n  var next: () -> Int\n  var reset: () -> Void\n}\nfunc makeCounter() -> Counter {\n  var n = 0\n  return Counter(next: { n += 1\n return n }, reset: { n = 0 })\n}\nfunc main() {\n  let c = makeCounter()\n  print(c.next())\n  print(c.next())\n  c.reset()\n  print(c.next())\n  let d = makeCounter()\n  print(d.next())\n}"
        ),
        "1\n2\n1\n1\n"
    );
}

#[test]
fn a_function_value_can_be_called_where_it_is_produced() {
    assert_eq!(
        run(
            "func adder(_ k: Int) -> (Int) -> Int { return { $0 + k } }\nfunc main() {\n  print(adder(1)(2))\n  let steps: [(Int) -> Int] = [adder(10), adder(20)]\n  print(steps[1](1))\n  var total = 0\n  for s in steps { total += s(0) }\n  print(total)\n}"
        ),
        "3\n21\n30\n"
    );
}

#[test]
fn an_escaped_closure_keeps_what_it_captured_alive_until_it_is_dropped() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(\"free\") }\n}\nfunc make() -> () -> Int {\n  let b = Box(n: 7)\n  return { b.n }\n}\nfunc main() {\n  var f: (() -> Int)? = make()\n  print(\"made\")\n  if let g = f { print(g()) }\n  f = nil\n  print(\"dropped\")\n}"
        ),
        "made\n7\nfree\ndropped\n"
    );
}

#[test]
fn creating_and_dropping_many_closures_keeps_their_results() {
    let source = "func adder(_ k: Int) -> (Int) -> Int {\n  var step = k\n  step += 1\n  return { $0 + step }\n}\nfunc main() {\n  var total = 0\n  var i = 0\n  while i < 100000 {\n    let f = adder(i)\n    total += f(1)\n    let g = [\"a\", \"bb\"].map { $0 + String(i) }\n    total += g.count\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "5000350000\n");
}

#[test]
fn a_closure_that_returns_a_closure_works_and_a_local_function_can_escape() {
    assert_eq!(
        run(
            "func curry(_ a: Int) -> (Int) -> (Int) -> Int {\n  return { b in { c in a * 100 + b * 10 + c } }\n}\nfunc maker() -> (Int) -> Int {\n  var calls = 0\n  func twice(_ x: Int) -> Int {\n    calls += 1\n    return x * 2 + calls\n  }\n  return twice\n}\nfunc main() {\n  let f = curry(1)\n  let g = f(2)\n  print(g(3))\n  let t = maker()\n  print(t(5))\n  print(t(5))\n}"
        ),
        "123\n11\n12\n"
    );
}

#[test]
fn the_mutating_set_operations_change_the_set_in_place() {
    assert_eq!(
        main_printing(
            "var a: Set<Int> = [1, 2, 3]\nlet b: Set<Int> = [3, 4]\nlet copy = a\na.formUnion(b)\nprint(a.count)\nprint(copy.count)\na.formIntersection([2, 3, 4, 9])\nprint(a.count)\nprint(a.contains(2))\nprint(a.contains(1))\na.subtract([3])\nprint(a.count)\nprint(a.contains(3))\na.formSymmetricDifference([2, 7])\nprint(a.count)\nprint(a.contains(2))\nprint(a.contains(7))\nvar names: Set<String> = [\"x\"]\nnames.formUnion([\"y\", \"x\"])\nprint(names.count)"
        ),
        "4\n3\n3\ntrue\nfalse\n2\nfalse\n2\nfalse\ntrue\n2\n"
    );
}

#[test]
fn strict_subset_and_superset_require_a_smaller_or_larger_set() {
    assert_eq!(
        main_printing(
            "let a: Set<Int> = [1, 2]\nlet b: Set<Int> = [1, 2, 3]\nprint(a.isStrictSubset(of: b))\nprint(b.isStrictSubset(of: a))\nprint(a.isStrictSubset(of: a))\nprint(b.isStrictSuperset(of: a))\nprint(a.isStrictSuperset(of: b))\nprint(a.isStrictSuperset(of: a))\nlet e: Set<Int> = []\nprint(e.isStrictSubset(of: a))\nprint(e.isStrictSubset(of: e))"
        ),
        "true\nfalse\nfalse\ntrue\nfalse\nfalse\ntrue\nfalse\n"
    );
}

#[test]
fn the_mutating_set_operations_work_on_members_and_check_their_use() {
    assert_eq!(
        run(
            "class Group {\n  var members: Set<Int>\n  init() { self.members = [1] }\n  func join(_ others: Set<Int>) { members.formUnion(others) }\n}\nstruct Pair {\n  var left: Set<Int>\n}\nfunc main() {\n  let g = Group()\n  g.join([2, 3])\n  print(g.members.count)\n  var p = Pair(left: [1, 2])\n  p.left.subtract([1])\n  print(p.left.count)\n}"
        ),
        "3\n1\n"
    );
    for (body, message) in [
        ("let s: Set<Int> = [1]\n  s.formUnion([2])", "constant"),
        ("var s: Set<Int> = [1]\n  s.formUnion()", "formUnion"),
        ("var s: Set<Int> = [1]\n  s.formUnion([\"x\"])", "expected"),
        (
            "var s: Set<Int> = [1]\n  let t = s.subtract([1])",
            "statement",
        ),
        ("var a = [1]\n  a.formUnion([2])", "not a set"),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_weak_capture_breaks_a_cycle_between_an_object_and_its_closure() {
    assert_eq!(
        run(
            "class Node {\n  var name: String\n  var onDone: (() -> Void)?\n  deinit { print(\"free \" + name) }\n  func setup() {\n    onDone = { [weak self] in\n      print(self?.name ?? \"gone\")\n    }\n  }\n}\nfunc main() {\n  let n = Node(name: \"a\", onDone: nil)\n  n.setup()\n  if let f = n.onDone { f() }\n  print(\"end\")\n}"
        ),
        "a\nend\nfree a\n"
    );
}

#[test]
fn a_weak_capture_becomes_nil_after_the_object_is_released() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(\"free\") }\n}\nfunc watch(_ b: Box) -> () -> Int {\n  return { [weak b] in\n    if let live = b { return live.n }\n    return -1\n  }\n}\nfunc main() {\n  var box: Box? = Box(n: 5)\n  var probe: (() -> Int)? = nil\n  if let b = box { probe = watch(b) }\n  if let p = probe { print(p()) }\n  box = nil\n  if let p = probe { print(p()) }\n  print(\"done\")\n}"
        ),
        "5\nfree\n-1\ndone\n"
    );
}

#[test]
fn an_unowned_capture_reads_the_object_without_keeping_it_alive() {
    assert_eq!(
        run(
            "class Owner {\n  var tag: Int\n  var action: (() -> Int)?\n  deinit { print(\"free\") }\n  func arm() {\n    action = { [unowned self] in self.tag * 2 }\n  }\n}\nfunc main() {\n  let o = Owner(tag: 21, action: nil)\n  o.arm()\n  if let a = o.action { print(a()) }\n  print(\"end\")\n}"
        ),
        "42\nend\nfree\n"
    );
}

#[test]
fn a_nested_closure_keeps_the_weak_reference_of_its_parent() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(\"free\") }\n}\nfunc twice(_ f: () -> Int) -> Int { return f() + f() }\nfunc main() {\n  var box: Box? = Box(n: 4)\n  if let b = box {\n    let sum = twice { [weak b] in\n      twice { b?.n ?? 0 }\n    }\n    print(sum)\n  }\n  box = nil\n  print(\"done\")\n}"
        ),
        "16\nfree\ndone\n"
    );
}

#[test]
fn creating_closures_with_weak_captures_in_a_loop_does_not_leak() {
    let source = "class Box {\n  var n: Int\n}\nfunc main() {\n  var total = 0\n  var i = 0\n  while i < 200000 {\n    let b = Box(n: i)\n    let f = { [weak b] in b?.n ?? 0 }\n    let g = { [unowned b] in b.n }\n    total += f() + g()\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "39999800000\n");
}

#[test]
fn a_capture_list_is_checked() {
    let class = "class C {\n  var v: Int\n}\n";
    for (prelude, body, message) in [
        (
            "",
            "var n = 1\n  let f = { [weak n] in n }",
            "cannot be captured weakly or unowned",
        ),
        (
            "",
            "let f = { [weak ghost] in 1 }",
            "cannot find 'ghost' in scope",
        ),
        (
            class,
            "let c = C(v: 1)\n  let f: () -> Void = { [weak c] in\n    c = nil\n  }",
            "constant",
        ),
        (
            class,
            "let c = C(v: 1)\n  let f = { [weak c] in c.v }",
            "no members",
        ),
    ] {
        let source = format!("{prelude}func main() {{\n  {body}\n}}");
        let error = build_error(&source);
        assert!(error.contains(message), "{body}: {error}");
    }
}

#[test]
fn a_capture_list_entry_copies_the_value_at_the_moment_the_closure_is_made() {
    assert_eq!(
        main_printing(
            "var n = 1\nlet byReference = { n }\nlet byCopy = { [n] in n }\nn = 5\nprint(byReference())\nprint(byCopy())\nvar a = [1]\nlet size = { [a] in a.count }\na.append(2)\nprint(size())\nprint(a.count)\nvar s = \"x\"\nlet text = { [s] in s + \"!\" }\ns += \"y\"\nprint(text())"
        ),
        "5\n1\n1\n2\nx!\n"
    );
}

#[test]
fn a_capture_list_entry_may_compute_its_value_and_a_struct_is_copied() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nclass Box {\n  var n: Int\n}\nfunc main() {\n  var p = P(x: 1)\n  let snapshot = { [p] in p.x }\n  p.x = 9\n  print(snapshot())\n  let base = 10\n  let doubled = { [twice = base * 2] in twice + 1 }\n  print(doubled())\n  let box = Box(n: 1)\n  let same = { [box] in box.n }\n  box.n = 7\n  print(same())\n  var fs: [() -> Int] = []\n  for i in 0..<3 {\n    fs.append({ [i] in i * 10 })\n  }\n  var total = 0\n  for f in fs { total += f() }\n  print(total)\n}"
        ),
        "1\n21\n7\n30\n"
    );
}

#[test]
fn a_copied_capture_is_a_constant_and_may_be_given_to_a_nested_closure() {
    assert_eq!(
        run(
            "func twice(_ f: () -> Int) -> Int { return f() + f() }\nfunc main() {\n  var n = 3\n  let r = twice { [n] in twice { n } }\n  n = 100\n  print(r)\n}"
        ),
        "12\n"
    );
    assert!(
        build_error("func main() {\n  var n = 1\n  let f: () -> Void = { [n] in n += 1 }\n}")
            .contains("constant")
    );
    assert!(
        build_error("func main() {\n  let f = { [x = nope] in x }\n}")
            .contains("cannot find 'nope'")
    );
    assert!(
        build_error("func main() {\n  let f = { [weak x = 5] in x }\n}")
            .contains("cannot be captured weakly or unowned")
    );
}

#[test]
fn a_weak_capture_may_name_the_value_it_holds() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n}\nfunc main() {\n  var box: Box? = Box(n: 6)\n  if let b = box {\n    let f = { [weak held = b] in held?.n ?? -1 }\n    print(f())\n    box = nil\n    print(f())\n  }\n}"
        ),
        "6\n6\n"
    );
}

#[test]
fn local_functions_may_call_each_other_before_the_later_one_is_declared() {
    assert_eq!(
        main_printing(
            "var calls = 0\nfunc isEven(_ n: Int) -> Bool {\n  calls += 1\n  if n == 0 { return true }\n  return isOdd(n - 1)\n}\nfunc isOdd(_ n: Int) -> Bool {\n  if n == 0 { return false }\n  return isEven(n - 1)\n}\nprint(isEven(10))\nprint(isOdd(7))\nprint(isEven(7))\nprint(calls)"
        ),
        "true\ntrue\nfalse\n14\n"
    );
}

#[test]
fn a_local_function_called_before_a_function_it_needs_is_declared_is_rejected() {
    let source = "func main() {\n  func a() -> Int { return b() }\n  print(a())\n  func b() -> Int { return 1 }\n}";
    assert!(build_error(source).contains("before"));
}

#[test]
fn a_local_function_may_have_type_parameters_inferred_at_each_call() {
    assert_eq!(
        main_printing(
            "var calls = 0\nfunc twice<T>(_ x: T, _ f: (T) -> T) -> T {\n  calls += 1\n  return f(f(x))\n}\nfunc pick<A, B>(_ a: A, _ b: B) -> B { return b }\nprint(twice(3) { $0 + 1 })\nprint(twice(\"a\") { $0 + \"b\" })\nprint(pick(1, \"two\"))\nprint(pick(true, [1, 2]).count)\nprint(calls)"
        ),
        "5\nabb\ntwo\n2\n2\n"
    );
}

#[test]
fn a_generic_local_function_may_recurse_use_bounds_and_be_called_from_a_closure() {
    assert_eq!(
        main_printing(
            "let base = 10\nfunc largest<T: Comparable>(_ xs: [T]) -> T {\n  var best = xs[0]\n  for x in xs { if x > best { best = x } }\n  return best\n}\nfunc depth<T>(_ x: T, _ n: Int) -> Int {\n  if n == 0 { return base }\n  return depth(x, n - 1) + 1\n}\nlet viaClosure = { (n: Int) -> Int in largest([n, base, 3]) }\nprint(largest([3, 9, 2]))\nprint(largest([\"b\", \"z\", \"a\"]))\nprint(depth(\"x\", 3))\nprint(viaClosure(42))"
        ),
        "9\nz\n13\n42\n"
    );
}

#[test]
fn a_generic_local_function_is_checked_against_its_bounds_and_type_parameters() {
    for (body, message) in [
        (
            "func big<T: Comparable>(_ a: T) -> T { return a }\n  let r = big([1])",
            "does not conform",
        ),
        (
            "func none<T>() -> T? { return nil }\n  let v = none()",
            "cannot infer the type parameter",
        ),
    ] {
        let source = format!("func main() {{\n  {body}\n}}");
        assert!(build_error(&source).contains(message), "{body}");
    }
}

#[test]
fn a_generic_local_function_works_inside_a_generic_function_and_with_explicit_arguments() {
    assert_eq!(
        run(
            "func wrap<T>(_ x: T) -> [T] {\n  func pair<U>(_ a: T, _ b: U) -> [T] { return [a] }\n  func noop() { }\n  func empty<U>() -> [U] { return [] }\n  noop()\n  let e: [Int] = empty<Int>()\n  return pair(x, e.count) + pair(x, \"s\")\n}\nfunc main() {\n  print(wrap(7).count)\n  print(wrap(\"a\")[1])\n}"
        ),
        "2\na\n"
    );
}

#[test]
fn generic_local_functions_may_call_each_other_through_a_closure() {
    assert_eq!(
        main_printing(
            "var seed = 5\nfunc inner<T>(_ x: T) -> Int { return seed }\nfunc outer<T>(_ x: T) -> Int { return inner(x) + 1 }\nlet f = { outer(\"s\") }\nseed = 7\nprint(f())"
        ),
        "8\n"
    );
}

#[test]
fn a_generic_local_function_checks_the_number_of_arguments() {
    let error =
        build_error("func main() {\n  func f<T>(_ a: T) -> T { return a }\n  let x = f(1, 2)\n}");
    assert!(error.contains("takes 1 argument(s), but 2 were given"));
}

#[test]
fn an_autoclosure_parameter_takes_an_expression_that_runs_only_when_called() {
    assert_eq!(
        run(
            "func noisy(_ n: Int) -> Int { print(\"eval\", n)\n  return n }\nfunc both(_ a: Bool, _ b: @autoclosure () -> Bool) -> Bool {\n  if a { return b() }\n  return false\n}\nfunc twice(_ v: @autoclosure () -> Int) -> Int { return v() + v() }\nprint(both(false, noisy(1) == 1))\nprint(both(true, noisy(2) == 2))\nprint(twice(noisy(3)))"
        ),
        "false\neval 2\ntrue\neval 3\neval 3\n6\n"
    );
}

#[test]
fn a_custom_operator_may_take_an_autoclosure_operand() {
    assert_eq!(
        run(
            "infix operator &&&\nfunc &&&(x: Bool, y: @autoclosure () -> Bool) -> Bool {\n  return x ? y() : false\n}\nfunc run(_ f: @autoclosure @escaping () -> Int) -> Int { return f() }\nprint(true &&& false)\nprint(false &&& (1 / 0 == 0))\nprint(run(5))"
        ),
        "false\nfalse\n5\n"
    );
}

#[test]
fn a_closure_literal_can_be_called_where_it_is_written() {
    assert_eq!(
        run(
            "let a: Int = { print(\"once\")\n  return 4 }()\nlet b = { (x: Int) -> Int in x * 2 }(5)\nprint(a + b)"
        ),
        "once\n14\n"
    );
}

#[test]
fn a_computed_property_of_a_function_type_is_called_through_its_name() {
    assert_eq!(
        run(
            "struct S {\n  var base: Int\n  var adder: (Int) -> Int { return { $0 + self.base } }\n}\nlet s = S(base: 3)\nprint(s.adder(4))"
        ),
        "7\n"
    );
}

#[test]
fn a_member_of_a_captured_struct_variable_can_be_assigned() {
    assert_eq!(
        run(
            "struct S {\n  var a: Int\n  var b: Int\n}\nfunc f() -> Int {\n  var s = S(a: 1, b: 1)\n  s.a = 2\n  s.b += 5\n  let g = { s.a + s.b }\n  s.a = 10\n  return g()\n}\nprint(f())"
        ),
        "16\n"
    );
}

#[test]
fn a_struct_initializer_may_declare_a_closure() {
    assert_eq!(
        run(
            "struct S {\n  var a: Int\n  var b: Int\n  init() {\n    let inc = { (x: Int) in x + 1 }\n    a = inc(1)\n    b = [1, 2].map { $0 * 2 }[1]\n  }\n}\nlet s = S()\nprint(s.a, s.b)"
        ),
        "2 4\n"
    );
}

#[test]
fn an_overload_with_a_result_of_void_is_preferred_for_a_closure_that_returns_nothing() {
    let source = "func map<T>(_ fn: (T) -> ()) { print(\"void\") }\nfunc map<T, U>(_ fn: (T) -> U) { print(\"value\") }\nfunc main() {\n  map({ (x: Int) -> Int in x })\n  map({ (x: Int) in print(x) })\n  map({ (x: Int) -> () in })\n  map({ () })\n}";
    assert_eq!(run(source), "value\nvoid\nvoid\nvoid\n");
}

#[test]
fn a_closure_that_names_no_parameter_ignores_the_ones_it_is_given() {
    let source = "func run<T>(_ fn: (T) -> ()) { print(\"ran\") }\nfunc main() {\n  run({ () })\n}";
    assert_eq!(run(source), "ran\n");
}

#[test]
fn a_closure_literal_may_be_called_where_it_is_written() {
    let source = "func main() {\n  ({ print(\"a\") })()\n  let r = ({ () -> Int in return 5 })()\n  ({ (x: Int) in print(x + r) })(3)\n}";
    assert_eq!(run(source), "a\n8\n");
}

#[test]
fn a_closure_with_several_statements_and_no_result_returns_void() {
    let source = "func main() {\n  let f = {\n    let a = 1\n    print(a)\n  }\n  f()\n}";
    assert_eq!(run(source), "1\n");
}

#[test]
fn a_closure_with_several_statements_that_returns_a_value_needs_its_type() {
    let source = "func main() {\n  let f = {\n    let a = 1\n    return a\n  }\n}";
    assert!(build_error(source).contains("cannot infer the result"));
}

#[test]
fn a_closure_may_ignore_several_parameters_with_underscores() {
    let source = "func main() {\n  let f: (Int, Int, Int) -> Int = { _, _, _ in 21 }\n  print(f(1, 2, 3))\n}";
    assert_eq!(run(source), "21\n");
}

#[test]
fn a_function_value_prints_as_function_inside_an_array() {
    let source = "func main() {\n  let f: (Int) -> Int = { $0 }\n  print(\"fs: \\([f, f])\")\n}";
    assert_eq!(run(source), "fs: [(Function), (Function)]\n");
}

#[test]
fn a_closure_with_an_inout_parameter_changes_the_variable_it_is_called_with() {
    let source = "func main() {\n  let f: (inout Int) -> () = { (x: inout Int) in x = 3 }\n  var i = 0\n  f(&i)\n  print(i)\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn an_inout_closure_parameter_takes_its_type_from_the_expected_function_type() {
    let source = "func main() {\n  let f: (inout Int, Int) -> () = { $0 += $1 }\n  var i = 1\n  f(&i, 5)\n  f(&i, 5)\n  print(i)\n}";
    assert_eq!(run(source), "11\n");
}

#[test]
fn a_function_can_take_and_call_an_inout_function_parameter() {
    let source = "func twice(_ f: (inout Int) -> (), _ x: inout Int) {\n  f(&x)\n  f(&x)\n}\nfunc main() {\n  var n = 1\n  twice({ (v: inout Int) in v *= 3 }, &n)\n  print(n)\n}";
    assert_eq!(run(source), "9\n");
}

#[test]
fn a_struct_member_may_hold_an_inout_function() {
    let source = "struct HasInOut<T> {\n  var f: (inout T) -> ()\n}\nfunc main() {\n  let h = HasInOut(f: { (x: inout Int) in x = 30 })\n  var i = 0\n  h.f(&i)\n  print(i)\n}";
    assert_eq!(run(source), "30\n");
}

#[test]
fn a_protocol_alias_may_name_an_inout_function_type() {
    let source = "protocol P {\n  associatedtype Input\n  typealias Mutator = (inout Input) -> ()\n  var f: Mutator { get }\n}\nstruct S: P {\n  typealias Input = Int\n  let f: (inout Input) -> ()\n}\nfunc main() {\n  let s = S(f: { (x: inout Int) in x = 40 })\n  var i = 0\n  s.f(&i)\n  print(i)\n}";
    assert_eq!(run(source), "40\n");
}

#[test]
fn an_inout_function_is_called_with_an_ampersand_argument() {
    let source = "func main() {\n  let f: (inout Int) -> () = { (x: inout Int) in x = 3 }\n  var i = 0\n  f(i)\n}";
    assert!(build_error(source).contains("'&'"));
}

#[test]
fn a_key_path_with_an_implicit_root_is_a_function_of_its_context() {
    let source = "struct P {\n  var x: Int\n}\nfunc read(_ p: P, _ f: (P) -> Int) -> Int { return f(p) }\nfunc main() {\n  print(read(P(x: 7), \\.x))\n}";
    assert_eq!(run(source), "7\n");
}

#[test]
fn a_key_path_with_a_named_root_follows_a_chain_of_members() {
    let source = "struct Inner {\n  var n: Int\n}\nstruct Outer {\n  var inner: Inner\n}\nfunc main() {\n  let f = \\Outer.inner.n\n  print(f(Outer(inner: Inner(n: 4))))\n}";
    assert_eq!(run(source), "4\n");
}

#[test]
fn a_member_of_the_type_key_path_is_stored_as_a_function() {
    let source = "struct P {\n  var x: Int\n}\nstruct Holder {\n  var path: KeyPath<P, Int>\n}\nfunc main() {\n  let h = Holder(path: \\.x)\n  print(h.path(P(x: 9)))\n}";
    assert_eq!(run(source), "9\n");
}

#[test]
fn a_closure_that_only_returns_a_value_gives_the_result_of_a_generic_call() {
    let source = "func h<T>(_ f: (Int) -> T) -> T { return f(1) }\nfunc main() {\n  print(h { return \"a\" })\n}";
    assert_eq!(run(source), "a\n");
}

#[test]
fn a_trailing_closure_gives_the_last_member_of_a_generic_memberwise_initializer() {
    let source = "struct C<B, V> {\n  var base: B\n  var f: (B) -> V\n}\nfunc main() {\n  let c = C(base: 20) {\n    return $0 + 1\n  }\n  print(c.f(c.base))\n}";
    assert_eq!(run(source), "21\n");
}

#[test]
fn a_collection_bound_names_the_element_of_a_struct_member() {
    let source = "struct Box<B> where B: Collection {\n  var base: B\n  var read: (B.Element) -> Int\n}\nfunc main() {\n  let b = Box(base: 1...3, read: { $0 * 2 })\n  print(b.read(4))\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn a_closure_reads_the_value_of_the_range_loop_variable_it_captures() {
    assert_eq!(
        run("for i in 0..<3 {\n  let f = { print(i) }\n  f()\n}"),
        "0\n1\n2\n"
    );
}
