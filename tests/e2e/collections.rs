use super::*;

#[test]
fn a_dictionary_literal_is_read_by_key_and_counted() {
    assert_eq!(
        main_printing(
            "let d = [\"a\": 1, \"b\": 2, \"c\": 3]\nprint(d.count)\nprint(d[\"b\"] ?? -1)\nprint(d[\"z\"] ?? -1)\nprint(d[\"z\"] == nil)\nprint(d[\"z\", default: 9])\nprint(d[\"a\", default: 9])\nprint(d.isEmpty)\nlet e: [Int: String] = [:]\nprint(e.isEmpty)\nprint(e.count)"
        ),
        "3\n2\n-1\ntrue\n9\n1\nfalse\ntrue\n0\n"
    );
}

#[test]
fn assigning_to_a_key_inserts_replaces_and_nil_removes() {
    assert_eq!(
        main_printing(
            "var d: [String: Int] = [:]\nd[\"x\"] = 1\nd[\"y\"] = 2\nd[\"x\"] = 10\nprint(d.count)\nprint(d[\"x\"] ?? 0)\nd[\"y\"] = nil\nprint(d.count)\nprint(d[\"y\"] == nil)\nd[\"missing\"] = nil\nprint(d.count)\nd[\"n\", default: 0] += 5\nd[\"n\", default: 0] += 5\nprint(d[\"n\"] ?? 0)"
        ),
        "2\n10\n1\ntrue\n1\n10\n"
    );
}

#[test]
fn a_dictionary_iterates_in_insertion_order() {
    assert_eq!(
        main_printing(
            "var d: [Int: String] = [:]\nd[30] = \"c\"\nd[10] = \"a\"\nd[20] = \"b\"\nd[10] = \"A\"\nd[30] = nil\nd[40] = \"d\"\nfor (k, v) in d {\n  print(\"\\(k)=\\(v)\")\n}\nprint(d.keys.count)\nprint(d.values[0] + d.values[2])"
        ),
        "10=A\n20=b\n40=d\n3\nAd\n"
    );
}

#[test]
fn a_dictionary_copy_is_independent_of_the_original() {
    assert_eq!(
        main_printing(
            "var a = [1: 1, 2: 2]\nlet b = a\na[3] = 3\na[1] = 100\na[2] = nil\nprint(a.count)\nprint(b.count)\nprint(a[1] ?? 0)\nprint(b[1] ?? 0)\nprint(b[2] ?? 0)\nvar c = b\nc.removeAll()\nprint(c.count)\nprint(b.count)"
        ),
        "2\n2\n100\n1\n2\n0\n2\n"
    );
}

#[test]
fn a_dictionary_grows_and_survives_many_removals() {
    assert_eq!(
        main_printing(
            "var d: [Int: Int] = [:]\nvar i = 0\nwhile i < 2000 {\n  d[i] = i * 2\n  i += 1\n}\ni = 0\nwhile i < 2000 {\n  if i % 3 != 0 { d[i] = nil }\n  i += 1\n}\nvar total = 0\nfor (k, v) in d { total += k + v }\nprint(d.count)\nprint(total)\nprint(d[3] ?? -1)\nprint(d[4] ?? -1)\nd[4] = 8\nprint(d[4] ?? -1)"
        ),
        "667\n1998999\n6\n-1\n8\n"
    );
}

#[test]
fn removing_and_updating_values_return_the_old_one() {
    assert_eq!(
        main_printing(
            "var d = [\"a\": 1, \"b\": 2]\nprint(d.removeValue(forKey: \"a\") ?? -1)\nprint(d.removeValue(forKey: \"a\") ?? -1)\nprint(d.updateValue(5, forKey: \"b\") ?? -1)\nprint(d.updateValue(6, forKey: \"c\") ?? -1)\nprint(d.count)\nprint(d[\"b\"] ?? 0)\nd.removeValue(forKey: \"b\")\nprint(d.count)"
        ),
        "1\n-1\n2\n-1\n2\n5\n1\n"
    );
}

#[test]
fn dictionaries_hold_class_instances_and_release_them() {
    assert_eq!(
        run(
            "class Box {\n  var n: Int\n  deinit { print(n) }\n}\nfunc main() {\n  var d = [\"a\": Box(n: 1), \"b\": Box(n: 2)]\n  d[\"a\"] = Box(n: 3)\n  print(0)\n  d[\"b\"] = nil\n  print(9)\n}"
        ),
        "1\n0\n2\n9\n3\n"
    );
}

#[test]
fn a_dictionary_key_can_be_a_character_a_bool_an_enum_a_struct_an_array_or_an_optional() {
    assert_eq!(
        run(
            "enum Color {\n  case red\n  case green\n}\nstruct P {\n  var x: Int\n  var name: String\n}\nfunc main() {\n  var c: [Character: Int] = [\"a\": 1]\n  c[\"b\"] = 2\n  print(c[\"b\"] ?? 0)\n  var b = [true: \"yes\", false: \"no\"]\n  print(b[false] ?? \"\")\n  var e = [Color.red: 1, Color.green: 2]\n  e[.red] = 10\n  print(e[.red] ?? 0)\n  var s: [P: Int] = [P(x: 1, name: \"a\"): 5]\n  s[P(x: 1, name: \"a\")] = 6\n  s[P(x: 2, name: \"a\")] = 7\n  print(s.count)\n  print(s[P(x: 1, name: \"a\")] ?? 0)\n  var a: [[Int]: String] = [[1, 2]: \"p\"]\n  a[[1, 2]] = \"q\"\n  a[[2, 1]] = \"r\"\n  print(a.count)\n  print(a[[1, 2]] ?? \"\")\n  var o: [Int?: Int] = [nil: 1, 5: 2]\n  o[nil] = 3\n  print(o[nil] ?? 0)\n  print(o[5] ?? 0)\n  print(o.count)\n}"
        ),
        "2\nno\n10\n2\n6\n2\nq\n3\n2\n2\n"
    );
}

#[test]
fn dictionary_values_can_be_structs_arrays_and_dictionaries() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var y: Int\n}\nfunc main() {\n  var ps: [String: P] = [\"a\": P(x: 1, y: 2)]\n  ps[\"b\"] = P(x: 3, y: 4)\n  print((ps[\"b\"] ?? P(x: 0, y: 0)).y)\n  var arrays = [\"k\": [1, 2]]\n  arrays[\"k\"] = (arrays[\"k\"] ?? []) + [3]\n  print(arrays[\"k\"]?.count ?? 0)\n  var nested: [Int: [String: Int]] = [1: [\"a\": 1]]\n  nested[1] = [\"b\": 2]\n  print((nested[1] ?? [:])[\"b\"] ?? 0)\n  var total = 0\n  for (_k, p) in ps { total += p.x + p.y }\n  print(total)\n}"
        ),
        "4\n3\n2\n10\n"
    );
}

#[test]
fn struct_and_class_members_hold_dictionaries_that_can_change() {
    assert_eq!(
        run(
            "struct Index {\n  var counts: [String: Int]\n}\nclass Cache {\n  var store: [Int: String]\n  init() { self.store = [:] }\n  func put(_ k: Int, _ v: String) { store[k] = v }\n  func size() -> Int { return store.count }\n}\nfunc main() {\n  var i = Index(counts: [:])\n  i.counts[\"a\", default: 0] += 1\n  i.counts[\"a\", default: 0] += 1\n  let copy = i\n  i.counts[\"b\"] = 1\n  print(i.counts[\"a\"] ?? 0)\n  print(i.counts.count)\n  print(copy.counts.count)\n  let c = Cache()\n  c.put(1, \"x\")\n  c.put(2, \"y\")\n  c.put(1, \"z\")\n  print(c.size())\n  print(c.store[1] ?? \"\")\n}"
        ),
        "2\n2\n1\n2\nz\n"
    );
}

#[test]
fn a_generic_function_can_use_a_dictionary_of_its_type_parameters() {
    assert_eq!(
        run(
            "func get<K, V>(_ d: [K: V], _ k: K) -> V? { return d[k] }\nfunc names<K, V>(_ d: [K: V]) -> [K] { return d.keys }\nfunc put<K, V>(_ d: [K: V], _ k: K, _ v: V) -> [K: V] {\n  var copy = d\n  copy[k] = v\n  return copy\n}\nstruct P {\n  var x: Int\n}\nfunc main() {\n  print(get([\"a\": 4], \"a\") ?? -1)\n  print(get([1: \"x\"], 2) ?? \"none\")\n  print(get([P(x: 1): 7], P(x: 1)) ?? -1)\n  print(names([3: 1, 4: 2]).count)\n  let d = put([\"a\": 1], \"b\", 2)\n  print(d.count)\n  print(d[\"b\"] ?? 0)\n}"
        ),
        "4\nnone\n7\n2\n2\n2\n"
    );
}

#[test]
fn dictionaries_built_and_dropped_in_a_loop_keep_their_contents() {
    let source = "func main() {\n  var total = 0\n  var i = 0\n  while i < 20000 {\n    var d: [String: [Int]] = [:]\n    d[String(i)] = [i]\n    d[\"k\"] = [1, 2]\n    let e = d\n    d[String(i)] = nil\n    total += e.count + d.count + (e[String(i)] ?? [0])[0] % 2\n    i += 1\n  }\n  print(total)\n}";
    assert_eq!(run(source), "70000\n");
}

#[test]
fn a_set_keeps_each_member_once_in_insertion_order() {
    assert_eq!(
        main_printing(
            "var s: Set<Int> = [3, 1, 3, 2]\nprint(s.count)\nprint(s.contains(1))\nprint(s.contains(9))\ns.insert(9)\ns.insert(1)\ns.remove(3)\nprint(s.count)\nvar order = 0\nfor x in s { order = order * 10 + x }\nprint(order)\nlet e: Set<String> = []\nprint(e.isEmpty)\nvar t: Set<String> = [\"a\"]\nlet u = t\nt.insert(\"b\")\nprint(t.count)\nprint(u.count)\nt.removeAll()\nprint(t.isEmpty)\nprint(u.contains(\"a\"))"
        ),
        "3\ntrue\nfalse\n3\n129\ntrue\n2\n1\ntrue\ntrue\n"
    );
}

#[test]
fn a_set_holds_structs_arrays_and_characters() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nfunc main() {\n  var ps: Set<P> = [P(x: 1)]\n  ps.insert(P(x: 1))\n  ps.insert(P(x: 2))\n  print(ps.count)\n  print(ps.contains(P(x: 2)))\n  var arrays: Set<[Int]> = [[1], [1], [2, 3]]\n  print(arrays.count)\n  var cs: Set<Character> = []\n  for c in \"hello\" { cs.insert(c) }\n  print(cs.count)\n  print(cs.contains(\"l\"))\n}"
        ),
        "2\ntrue\n2\n4\ntrue\n"
    );
}

#[test]
fn the_dictionary_and_set_forms_reject_misuse() {
    assert!(
        build_error("func main() { let d = [:]\n print(d.count) }").contains("empty dictionary")
    );
    assert!(
        build_error("class C {}\nfunc main() { let d: [C: Int] = [:] }")
            .contains("cannot be a key")
    );
    assert!(
        build_error("func main() { let d = [\"a\": 1]\n print(d[1]) }").contains("expected String")
    );
    assert!(build_error("func main() { let d = [\"a\": 1]\n d[\"b\"] = 2 }").contains("constant"));
    assert!(build_error("func main() { var d = [\"a\": 1]\n d[\"a\"] += 1 }").contains("default"));
    assert!(
        build_error("func main() { var d = [\"a\": 1]\n d[\"a\"] = \"x\" }")
            .contains("expected Int")
    );
    assert!(
        build_error("func main() { let d = [\"a\": 1]\n for x in d { } }").contains("(key, value)")
    );
    assert!(
        build_error("func main() { let a = [1]\n for (k, v) in a { } }").contains("dictionary")
    );
    assert!(
        build_error("func main() { var s: Set<Int> = [1]\n let x = s.insert(2) }")
            .contains("statement")
    );
    assert!(
        build_error("func main() { let d = [\"a\": 1]\n print(d.sorted()) }").contains("no method")
    );
    assert!(
        build_error("func main() { let s: Set<Int> = [1]\n print(s.keys) }").contains("member")
    );
    assert!(
        build_error("func main() { var d = [\"a\": 1]\n d.removeValue(\"a\") }")
            .contains("removeValue")
    );
    assert!(
        build_error("func main() { var d = [\"a\": 1]\n d.updateValue(1) }")
            .contains("updateValue")
    );
    assert!(
        build_error("func main() { let a = [1]\n print(a[0, default: 1]) }").contains("default")
    );
}

#[test]
fn appending_through_a_default_creates_and_extends_the_entry_in_place() {
    assert_eq!(
        main_printing(
            "var groups: [String: [Int]] = [:]\ngroups[\"a\", default: []].append(1)\ngroups[\"b\", default: []].append(2)\ngroups[\"a\", default: []].append(3)\nprint(groups.count)\nprint(groups[\"a\"]?.count ?? 0)\nprint((groups[\"a\"] ?? [])[1])\nprint((groups[\"b\"] ?? [])[0])\nvar words: [Int: [String]] = [:]\nfor w in [\"x\", \"yy\", \"z\", \"ww\", \"v\"] {\n  words[w.count, default: []].append(w)\n}\nprint(words[1]?.joined(separator: \",\") ?? \"\")\nprint(words[2]?.joined(separator: \",\") ?? \"\")"
        ),
        "2\n2\n3\n2\nx,z,v\nyy,ww\n"
    );
}

#[test]
fn changing_through_a_default_does_not_touch_a_copy() {
    assert_eq!(
        main_printing(
            "var a: [String: [Int]] = [\"k\": [1]]\nlet b = a\na[\"k\", default: []].append(2)\na[\"n\", default: []].append(9)\nprint(a[\"k\"]?.count ?? 0)\nprint(b[\"k\"]?.count ?? 0)\nprint(a.count)\nprint(b.count)\nlet row = a[\"k\"] ?? []\na[\"k\", default: []].append(3)\nprint(row.count)"
        ),
        "2\n1\n2\n1\n2\n"
    );
}

#[test]
fn other_updates_work_through_a_default_and_on_members() {
    assert_eq!(
        run(
            "class Board {\n  var rows: [Int: [Int]]\n  init() { self.rows = [:] }\n  func add(_ r: Int, _ v: Int) { rows[r, default: []].append(v) }\n}\nstruct Index {\n  var lists: [String: [String]]\n}\nfunc main() {\n  var d: [String: [Int]] = [:]\n  d[\"a\", default: [0, 0]][1] = 5\n  d[\"a\", default: []].insert(7, at: 0)\n  d[\"a\", default: []].removeLast()\n  print(d[\"a\"]?.count ?? 0)\n  print((d[\"a\"] ?? [])[0])\n  d[\"a\", default: []].removeAll()\n  print(d[\"a\"]?.count ?? -1)\n  var i = Index(lists: [:])\n  i.lists[\"x\", default: []].append(\"p\")\n  i.lists[\"x\", default: []].append(\"q\")\n  print(i.lists[\"x\"]?.count ?? 0)\n  let b = Board()\n  b.add(1, 10)\n  b.add(1, 20)\n  print(b.rows[1]?.count ?? 0)\n  var nested: [Int: [String: [Int]]] = [:]\n  nested[1, default: [:]][\"k\", default: []].append(4)\n  print((nested[1] ?? [:])[\"k\"]?.count ?? 0)\n}"
        ),
        "2\n7\n0\n2\n2\n1\n"
    );
}

#[test]
fn appending_through_a_default_does_not_copy_the_entry_each_time() {
    let source = "func main() {\n  var d: [Int: [Int]] = [:]\n  var i = 0\n  while i < 100000 {\n    d[i % 3, default: []].append(i)\n    i += 1\n  }\n  print(d[0]?.count ?? 0)\n  print(d.count)\n}";
    assert_eq!(run(source), "33334\n3\n");
}

#[test]
fn a_default_update_checks_its_dictionary_and_constants() {
    assert!(
        build_error("func main() { let d: [Int: [Int]] = [:]\n d[1, default: []].append(2) }")
            .contains("constant")
    );
    assert!(
        build_error("func main() { var d: [Int: [Int]] = [:]\n d[1, default: [\"x\"]].append(2) }")
            .contains("expected Int")
    );
    assert!(
        build_error("func main() { var d: [Int: [Int]] = [:]\n d[1, default: []].append(\"x\") }")
            .contains("expected Int")
    );
    assert!(
        build_error("func main() { var a = [[1]]\n a[0, default: []].append(2) }")
            .contains("default")
    );
}

#[test]
fn dictionaries_are_equal_when_they_hold_the_same_entries_in_any_order() {
    assert_eq!(
        main_printing(
            "var a = [\"x\": 1, \"y\": 2]\nvar b: [String: Int] = [:]\nb[\"y\"] = 2\nb[\"x\"] = 1\nprint(a == b)\nprint(a != b)\nb[\"x\"] = 5\nprint(a == b)\nb[\"x\"] = 1\nb[\"z\"] = 0\nprint(a == b)\nb[\"z\"] = nil\nprint(a == b)\nlet e: [String: Int] = [:]\nprint(e == [:])\nprint(a == [:])\na[\"y\"] = nil\nb[\"y\"] = nil\nprint(a == b)\nprint([1: [1, 2]] == [1: [1, 2]])\nprint([1: [1, 2]] == [1: [2, 1]])\nprint([1: \"a\"] == [2: \"a\"])"
        ),
        "true\nfalse\nfalse\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\nfalse\nfalse\n"
    );
}

#[test]
fn sets_are_equal_when_they_hold_the_same_members_in_any_order() {
    assert_eq!(
        main_printing(
            "var a: Set<Int> = [1, 2, 3]\nvar b: Set<Int> = [3, 2, 1]\nprint(a == b)\nb.remove(2)\nprint(a == b)\nprint(a != b)\nb.insert(2)\nb.insert(2)\nprint(a == b)\nlet e: Set<String> = []\nprint(e == [])\nprint(a == [1, 2, 3, 3])\nlet s: Set<[Int]> = [[1], [2]]\nprint(s == [[2], [1]])"
        ),
        "true\nfalse\ntrue\ntrue\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn dictionaries_and_sets_with_struct_keys_and_values_compare_by_value() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n  var s: String\n}\nfunc main() {\n  let a = [P(x: 1, s: \"a\"): P(x: 2, s: \"b\")]\n  var b: [P: P] = [:]\n  b[P(x: 1, s: \"a\")] = P(x: 2, s: \"b\")\n  print(a == b)\n  b[P(x: 1, s: \"a\")] = P(x: 3, s: \"b\")\n  print(a == b)\n  let s1: Set<P> = [P(x: 1, s: \"a\")]\n  var s2: Set<P> = []\n  s2.insert(P(x: 1, s: \"a\"))\n  print(s1 == s2)\n}"
        ),
        "true\nfalse\ntrue\n"
    );
}

#[test]
fn dictionary_equality_works_in_generic_code_and_nested_collections() {
    assert_eq!(
        run(
            "func same<T: Equatable>(_ a: T, _ b: T) -> Bool { return a == b }\nfunc main() {\n  print(same([1: 2], [1: 2]))\n  print(same([1: 2], [1: 3]))\n  let nested: [[String: Int]] = [[\"a\": 1], [:]]\n  print(nested == [[\"a\": 1], [:]])\n  print(nested == [[:], [\"a\": 1]])\n  print(same([1, 2], [1, 2]))\n}"
        ),
        "true\nfalse\ntrue\nfalse\ntrue\n"
    );
}

#[test]
fn comparing_collections_without_equatable_values_is_rejected() {
    assert!(
        build_error("class C {}\nfunc main() {\n  let a: [Int: C] = [:]\n  print(a == a)\n}")
            .contains("equality")
    );
    assert!(build_error("func main() { print([1: 2] == [\"a\": 2]) }").contains("expected"));
    assert!(
        build_error("func main() { let s: Set<Int> = [1]\n let d = [1: 2]\n print(s == d) }")
            .contains("expected")
    );
}

#[test]
fn union_intersection_subtracting_and_symmetric_difference_build_new_sets() {
    let output = main_printing(
        "let a: Set<Int> = [1, 2, 3]\nlet b: Set<Int> = [3, 4]\nlet u = a.union(b)\nlet i = a.intersection(b)\nlet s = a.subtracting(b)\nlet x = a.symmetricDifference(b)\nprint(u.count)\nprint(i.count)\nprint(s.count)\nprint(x.count)\nvar order = 0\nfor m in u { order = order * 10 + m }\nprint(order)\nprint(i.contains(3))\nprint(s.contains(1))\nprint(x.contains(4))\nprint(x.contains(3))\nprint(a.count)\nprint(b.count)\nprint(a.union([9]).count)",
    );
    assert_eq!(
        output,
        "4\n1\n2\n3\n1234\ntrue\ntrue\ntrue\nfalse\n3\n2\n4\n"
    );
}

#[test]
fn subset_superset_and_disjoint_compare_members() {
    assert_eq!(
        main_printing(
            "let a: Set<Int> = [1, 2]\nlet b: Set<Int> = [1, 2, 3]\nlet c: Set<Int> = [7]\nlet e: Set<Int> = []\nprint(a.isSubset(of: b))\nprint(b.isSubset(of: a))\nprint(b.isSuperset(of: a))\nprint(a.isSuperset(of: b))\nprint(a.isSubset(of: a))\nprint(e.isSubset(of: a))\nprint(a.isDisjoint(with: c))\nprint(a.isDisjoint(with: b))\nprint(e.isDisjoint(with: e))\nprint(a.isSubset(of: [1, 2, 5]))"
        ),
        "true\nfalse\ntrue\nfalse\ntrue\ntrue\ntrue\nfalse\ntrue\ntrue\n"
    );
}

#[test]
fn set_operations_work_for_strings_structs_and_in_generic_code() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nfunc both<T>(_ a: Set<T>, _ b: Set<T>) -> Int { return a.intersection(b).count }\nfunc main() {\n  let s: Set<String> = [\"a\", \"b\"]\n  let t: Set<String> = [\"b\", \"c\"]\n  print(s.union(t).count)\n  print(s.subtracting(t).contains(\"a\"))\n  let p: Set<P> = [P(x: 1), P(x: 2)]\n  let q: Set<P> = [P(x: 2)]\n  print(p.intersection(q).contains(P(x: 2)))\n  print(q.isSubset(of: p))\n  let s1: Set<Int> = [1, 2, 3]\n  let s2: Set<Int> = [2, 3]\n  print(both(s1, s2))\n}"
        ),
        "3\ntrue\ntrue\ntrue\n2\n"
    );
}

#[test]
fn set_operations_check_their_arguments() {
    let head = "func main() {\n  let a: Set<Int> = [1]\n  let d = [1: 2]\n";
    for (call, message) in [
        ("a.union()", "union"),
        ("a.union(of: a)", "union"),
        ("a.isSubset(a)", "isSubset"),
        ("a.isSuperset(with: a)", "isSuperset"),
        ("a.isDisjoint(of: a)", "isDisjoint"),
        ("a.union([\"x\"])", "expected"),
        ("a.intersection(d)", "expected"),
        ("a.subtracting(1)", "expected"),
    ] {
        let source = format!("{head}  print({call})\n}}");
        assert!(build_error(&source).contains(message), "{call}");
    }
    assert!(
        build_error("func main() { let d = [1: 2]\n print(d.union(d)) }").contains("no method")
    );
}

#[test]
fn empty_collections_are_made_with_their_type_names() {
    assert_eq!(
        main_printing(
            "var a = [Int]()\na.append(1)\nvar d = [String: Int]()\nd[\"k\"] = 2\nvar s = Set<Int>()\ns.insert(3)\nvar n = Array<String>()\nn.append(\"x\")\nvar m = Dictionary<Int, Int>()\nm[1] = 1\nvar g = [[Int]]()\ng.append([1])\nvar t: Set<String> = Set()\nt.insert(\"q\")\nvar e: [Int: [Int]] = Dictionary()\ne[1, default: []].append(4)\nprint(a.count + d.count + s.count + n.count + m.count + g.count + t.count + e.count)\nprint(d[\"k\"] ?? 0)\nprint(e[1]?.count ?? 0)"
        ),
        "8\n2\n1\n"
    );
}

#[test]
fn a_set_is_built_from_an_array_a_literal_or_another_set() {
    assert_eq!(
        main_printing(
            "let xs = [3, 1, 3, 2, 1]\nlet s = Set(xs)\nprint(s.count)\nprint(s.contains(2))\nlet t = Set([\"a\", \"b\", \"a\"])\nprint(t.count)\nlet u = Set<Int>([1, 1, 2])\nprint(u.count)\nlet v: Set<Int> = Set(xs)\nprint(v == s)\nlet w = Set(s)\nprint(w == s)\nvar order = 0\nfor m in s { order = order * 10 + m }\nprint(order)\nprint(Set([[1], [1], [2]]).count)\nprint(Set(\"hello world\".split(separator: \" \")).count)"
        ),
        "3\ntrue\n2\n2\ntrue\ntrue\n312\n2\n2\n"
    );
}

#[test]
fn an_array_is_built_by_repeating_a_value_or_from_a_set_or_array() {
    assert_eq!(
        main_printing(
            "var zeros = [Int](repeating: 0, count: 4)\nzeros[2] = 7\nprint(zeros.count)\nprint(zeros[2] + zeros[0])\nlet names = Array(repeating: \"x\", count: 3)\nprint(names.joined())\nlet none = [Int](repeating: 1, count: 0)\nprint(none.isEmpty)\nlet grid = [[Int]](repeating: [0, 0], count: 2)\nprint(grid.count)\nlet s: Set<Int> = [5, 6]\nlet fromSet = Array(s)\nprint(fromSet.count)\nprint(fromSet[0] + fromSet[1])\nlet copy = Array(fromSet)\nprint(copy == fromSet)\nlet sized: [Int?] = []\nprint(sized.count)"
        ),
        "4\n7\nxxx\ntrue\n2\n2\n11\ntrue\n0\n"
    );
}

#[test]
fn a_repeated_array_does_not_share_its_elements() {
    assert_eq!(
        main_printing(
            "var grid = [[Int]](repeating: [0, 0], count: 2)\ngrid[0][1] = 5\nprint(grid[0][1])\nprint(grid[1][1])\nvar objects = [String](repeating: \"a\", count: 2)\nobjects[0] += \"b\"\nprint(objects[0])\nprint(objects[1])"
        ),
        "5\n0\nab\na\n"
    );
}

#[test]
fn a_negative_repeat_count_traps() {
    run_expecting_a_crash(
        "func main() {\n  var n = 0\n  n -= 1\n  let a = [Int](repeating: 0, count: n)\n  print(a.count)\n}",
    );
}

#[test]
fn collection_initializers_check_their_arguments() {
    assert!(build_error("func main() { let a = [Int](1) }").contains("Array cannot be built"));
    assert!(build_error("func main() { let a = Array() }").contains("element type"));
    assert!(build_error("func main() { let d = Dictionary() }").contains("key and value"));
    assert!(build_error("func main() { let s = Set() }").contains("element type"));
    assert!(build_error("func main() { let d = [Int: Int](1) }").contains("no arguments"));
    assert!(build_error("func main() { let s = Set(1) }").contains("Set cannot be built"));
    assert!(build_error("func main() { let s = Set([1], [2]) }").contains("Set takes"));
    assert!(build_error("func main() { let a = Array(5) }").contains("Array cannot be built"));
    assert!(
        build_error("func main() { let a = [Int](repeating: \"x\", count: 1) }")
            .contains("expected Int")
    );
    assert!(
        build_error("func main() { let a = [Int](repeating: 0, size: 1) }").contains("Array takes")
    );
    assert!(
        build_error("class C {}\nfunc main() { let s = Set<C>() }").contains("cannot be a key")
    );
    assert!(build_error("func main() { let a = [1, 2]()\n }").contains("collection type"));
}

#[test]
fn an_empty_literal_takes_its_type_through_an_optional() {
    assert_eq!(
        run(
            "struct S { var m: [String: Int]?\n  var a: [Int]? }\nfunc f(_ d: [String: Int]?) -> Int { return d?.count ?? -1 }\nfunc g() -> [Int]? { return [] }\nvar t: [String: Int]? = [:]\nt![\"a\"] = 1\nprint(t!)\nvar a: [Int]? = []\na!.append(2)\nprint(a!)\nlet s: Set<Int>? = [3]\nprint(s!)\nprint(f([:]))\nprint(g()!.count)\nlet v = S(m: [:], a: [])\nprint(v.m!.count + v.a!.count)"
        ),
        "[\"a\": 1]\n[2]\n[3]\n0\n0\n0\n"
    );
}

const KEY_BY_ID: &str = "struct Key: Hashable {\n  var id: Int\n  var note: Int\n  static func == (a: Key, b: Key) -> Bool { return a.id == b.id }\n  func hash(into hasher: inout Hasher) { hasher.combine(id) }\n}\n";

#[test]
fn a_table_key_is_identified_by_its_own_equality_and_hash() {
    assert_eq!(
        run(&format!(
            "{KEY_BY_ID}var d: [Key: Int] = [:]\nd[Key(id: 1, note: 1)] = 10\nd[Key(id: 1, note: 2)] = 20\nprint(d.count, d[Key(id: 1, note: 3)]!)\nvar s: Set<Key> = []\ns.insert(Key(id: 2, note: 1))\nprint(s.contains(Key(id: 2, note: 9)), s.count)"
        )),
        "1 20\ntrue 1\n"
    );
}

#[test]
fn a_struct_member_and_an_array_element_use_their_own_equality_and_hash() {
    assert_eq!(
        run(&format!(
            "{KEY_BY_ID}struct Pair: Hashable {{ var k: Key; var n: Int }}\nvar s: Set<Pair> = []\ns.insert(Pair(k: Key(id: 1, note: 1), n: 0))\ns.insert(Pair(k: Key(id: 1, note: 2), n: 0))\nprint(s.count)\nprint([Key(id: 1, note: 1)] == [Key(id: 1, note: 2)])"
        )),
        "1\ntrue\n"
    );
}

#[test]
fn a_class_with_its_own_equality_and_hash_can_be_a_table_key() {
    assert_eq!(
        run(
            "class C: Hashable {\n  let id: Int\n  init(_ id: Int) { self.id = id }\n  static func == (a: C, b: C) -> Bool { return a.id == b.id }\n  func hash(into hasher: inout Hasher) { hasher.combine(id) }\n}\nvar d: [C: String] = [C(1): \"a\"]\nd[C(1)] = \"b\"\nprint(d.count, d[C(1)]!)"
        ),
        "1 b\n"
    );
}

#[test]
fn equal_values_have_equal_hash_values() {
    assert_eq!(
        run(&format!(
            "{KEY_BY_ID}print(Key(id: 1, note: 1).hashValue == Key(id: 1, note: 2).hashValue)\nprint(\"a\".hashValue == \"a\".hashValue, 3.hashValue == 4.hashValue)\nfunc digest<T: Hashable>(_ v: T) -> Int {{\n  var h = Hasher()\n  h.combine(v)\n  return h.finalize()\n}}\nprint(digest(1) == digest(2), digest(\"x\") == digest(\"x\"))"
        )),
        "true\ntrue false\nfalse true\n"
    );
}

#[test]
fn a_generic_struct_whose_parameters_are_hashable_can_be_hashable() {
    assert_eq!(
        run(
            "struct Pair<T: Hashable, U: Hashable>: Hashable {\n  let a: T\n  let b: U\n}\nlet p = Pair(a: \"x\", b: 1)\nprint(p == Pair(a: \"x\", b: 1), p != Pair(a: \"x\", b: 2))\nvar s: Set<Pair<String, Int>> = []\ns.insert(p)\ns.insert(p)\nprint(s.count, p.hashValue == Pair(a: \"x\", b: 1).hashValue)"
        ),
        "true true\n1 true\n"
    );
}

#[test]
fn a_generic_struct_needs_bounded_parameters_to_be_equatable() {
    let message = build_error("struct Box<T>: Equatable { let v: T }\nprint(1)");
    assert!(message.contains("'T' is not Equatable"), "{message}");
}

#[test]
fn combining_a_value_with_its_own_hash_feeds_the_same_hasher() {
    assert_eq!(
        run(&format!(
            "{KEY_BY_ID}var a = Hasher()\na.combine(Key(id: 7, note: 1))\nvar b = Hasher()\nb.combine(7)\nprint(a.finalize() == b.finalize())"
        )),
        "true\n"
    );
}
