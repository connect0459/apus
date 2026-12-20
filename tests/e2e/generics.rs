use super::*;

#[test]
fn a_generic_class_may_extend_a_generic_class() {
    let source = format!(
        "{GENERIC_BASE}class Derived<T>: Base<T> {{\n  var extra: Int\n  func describe() -> Int {{ return extra * 10 }}\n}}\nfunc main() {{\n  let d = Derived<Int>(value: 3, extra: 4)\n  print(d.get())\n  print(d.value)\n  print(d.describe())\n  d.set(9)\n  print(d.get())\n  let s = Derived<String>(value: \"s\", extra: 1)\n  print(s.get())\n}}"
    );
    assert_eq!(run(&source), "3\n3\n40\n9\ns\n");
}

#[test]
fn a_plain_class_may_extend_an_instance_of_a_generic_class() {
    let source = format!(
        "{GENERIC_BASE}class IntBox: Base<Int> {{\n  func doubled() -> Int {{ return get() * 2 }}\n}}\nfunc main() {{\n  let b = IntBox(value: 21)\n  print(b.doubled())\n  b.set(4)\n  print(b.doubled())\n  print(b.value + 1)\n}}"
    );
    assert_eq!(run(&source), "42\n8\n5\n");
}

#[test]
fn a_subclass_may_add_type_parameters_or_fix_those_of_its_superclass() {
    let source = format!(
        "{GENERIC_BASE}class Pair<A, B>: Base<A> {{\n  var second: B\n  func other() -> B {{ return second }}\n}}\nclass Tagged<T>: Base<Int> {{\n  var tag: T\n}}\nfunc main() {{\n  let p = Pair<Int, String>(value: 1, second: \"two\")\n  print(p.get())\n  print(p.other())\n  let t = Tagged<Bool>(value: 5, tag: true)\n  print(t.get())\n  print(t.tag)\n}}"
    );
    assert_eq!(run(&source), "1\ntwo\n5\ntrue\n");
}

#[test]
fn an_instance_of_a_generic_subclass_is_usable_as_its_superclass() {
    let source = format!(
        "{GENERIC_BASE}class Derived<T>: Base<T> {{\n  var extra: Int\n}}\nfunc first<T>(_ b: Base<T>) -> T {{ return b.get() }}\nfunc read(_ b: Base<Int>) -> Int {{ return b.get() + b.value }}\nfunc main() {{\n  let d = Derived<Int>(value: 3, extra: 0)\n  let up: Base<Int> = d\n  print(up.get())\n  print(read(d))\n  print(first(d))\n  let s = Derived<String>(value: \"x\", extra: 0)\n  print(first(s))\n}}"
    );
    assert_eq!(run(&source), "3\n6\n3\nx\n");
}

#[test]
fn a_generic_subclass_initializer_calls_the_superclass_initializer() {
    let source = "class Base<T> {\n  var value: T\n  init(value: T) { self.value = value }\n  func get() -> T { return value }\n}\nclass Derived<T>: Base<T> {\n  var extra: Int\n  init(v: T, extra: Int) {\n    self.extra = extra\n    super.init(value: v)\n  }\n  func both() -> T { return super.get() }\n}\nclass Fixed: Base<Int> {\n  init() { super.init(value: 7) }\n}\nfunc main() {\n  let d = Derived(v: \"q\", extra: 2)\n  print(d.both())\n  print(d.extra)\n  print(Fixed().get())\n}";
    assert_eq!(run(source), "q\n2\n7\n");
}

#[test]
fn members_of_a_generic_hierarchy_are_counted_and_released() {
    let source = format!(
        "{TRACKED}class Base<T> {{\n  var item: T\n}}\nclass Holder<T>: Base<T> {{\n  var extra: Tracked\n}}\nfunc main() {{\n  let h = Holder<Tracked>(item: Tracked(id: 1), extra: Tracked(id: 2))\n  print(h.item.id + h.extra.id)\n}}"
    );
    assert_eq!(run(&source), "3\n-1\n-2\n");
}

#[test]
fn a_generic_class_cannot_inherit_from_a_struct_from_itself_or_with_the_wrong_arguments() {
    let from_struct = "struct S<T> { var x: T }\nclass C<T>: S<T> { var y: T }\nfunc main() { }";
    assert!(build_error(from_struct).contains("not a class"));
    let itself = "class A<T>: A<T> { var x: T }\nfunc main() { }";
    assert!(build_error(itself).contains("itself"));
    let arity = "class A<T> { var x: T }\nclass B: A<Int, Bool> { var y: Int }\nfunc main() { }";
    assert!(build_error(arity).contains("expects 1 type argument"));
    let bare = "class A<T> { var x: T }\nclass B: A { var y: Int }\nfunc main() { }";
    assert!(!build_error(bare).is_empty());
}

pub(super) const GENERIC_CHAIN: &str = "class Base<T> {\n  var value: T\n  func describe() -> Int { return 1 }\n  func get() -> T { return value }\n  func twice() -> Int { return describe() * 2 }\n}\n";

#[test]
fn a_plain_subclass_may_override_a_method_of_a_generic_superclass() {
    let source = format!(
        "{GENERIC_CHAIN}class IntBox: Base<Int> {{\n  override func describe() -> Int {{ return 2 }}\n}}\nfunc show(_ b: Base<Int>) {{\n  print(b.describe())\n  print(b.twice())\n}}\nfunc main() {{\n  show(Base<Int>(value: 0))\n  show(IntBox(value: 0))\n}}"
    );
    assert_eq!(run(&source), "1\n2\n2\n4\n");
}

#[test]
fn a_generic_subclass_may_override_a_method_and_the_override_sees_its_type_parameter() {
    let source = format!(
        "{GENERIC_CHAIN}class Derived<T>: Base<T> {{\n  var fallback: T\n  override func get() -> T {{ return fallback }}\n  override func describe() -> Int {{ return super.describe() + 10 }}\n}}\nfunc read<T>(_ b: Base<T>) -> T {{ return b.get() }}\nfunc main() {{\n  let a: Base<String> = Derived<String>(value: \"v\", fallback: \"f\")\n  let b: Base<Int> = Derived<Int>(value: 1, fallback: 2)\n  let c: Base<Int> = Base<Int>(value: 3)\n  print(read(a))\n  print(read(b))\n  print(read(c))\n  print(a.describe())\n  print(b.twice())\n}}"
    );
    assert_eq!(run(&source), "f\n2\n3\n11\n22\n");
}

#[test]
fn dispatch_through_a_generic_class_uses_the_class_of_the_object_whoever_created_it() {
    let source = format!(
        "{GENERIC_CHAIN}class A: Base<Int> {{\n  override func describe() -> Int {{ return 7 }}\n}}\nclass B<T>: Base<T> {{\n  override func describe() -> Int {{ return 8 }}\n}}\nfunc makeA() -> Base<Int> {{ return A(value: 0) }}\nfunc makeB() -> Base<Int> {{ return B<Int>(value: 0) }}\nfunc makeBase() -> Base<Int> {{ return Base<Int>(value: 0) }}\nfunc use(_ b: Base<Int>) -> Int {{ return b.describe() }}\nfunc main() {{\n  print(use(makeA()))\n  print(use(makeB()))\n  print(use(makeBase()))\n}}"
    );
    assert_eq!(run(&source), "7\n8\n1\n");
}

#[test]
fn a_generic_hierarchy_of_several_levels_keeps_its_methods_in_one_table() {
    let source = "class A<T> {\n  var v: T\n  func f() -> Int { return 1 }\n  func g() -> Int { return 10 }\n}\nclass B<T>: A<T> {\n  func h() -> Int { return 100 }\n  override func g() -> Int { return 20 }\n}\nclass C<T>: B<T> {\n  override func f() -> Int { return 2 }\n  override func h() -> Int { return 200 }\n  func k() -> Int { return 1000 }\n}\nfunc total(_ a: A<Int>) -> Int { return a.f() * 1 + a.g() }\nfunc more(_ b: B<Int>) -> Int { return b.h() + b.f() }\nfunc main() {\n  let c = C<Int>(v: 0)\n  let b = B<Int>(v: 0)\n  print(total(c))\n  print(total(b))\n  print(more(c))\n  print(more(b))\n  print(c.k())\n}";
    assert_eq!(run(source), "22\n21\n202\n101\n1000\n");
}

#[test]
fn a_protocol_requirement_is_dispatched_dynamically_on_a_generic_class_hierarchy() {
    let source = format!(
        "protocol Named {{\n  func describe() -> Int\n}}\n{GENERIC_CHAIN}class IntBox: Base<Int>, Named {{\n  override func describe() -> Int {{ return 5 }}\n}}\nfunc show<N: Named>(_ n: N) -> Int {{ return n.describe() }}\nfunc main() {{\n  print(show(IntBox(value: 0)))\n}}"
    );
    assert_eq!(run(&source), "5\n");
}

#[test]
fn casts_work_on_a_hierarchy_that_includes_generic_classes() {
    let source = format!(
        "{GENERIC_CHAIN}class IntBox: Base<Int> {{ }}\nclass Wide<T>: Base<T> {{\n  var more: Int\n}}\nfunc main() {{\n  let a: Base<Int> = IntBox(value: 1)\n  let b: Base<Int> = Wide<Int>(value: 2, more: 9)\n  let c: Base<Int> = Base<Int>(value: 3)\n  print(a is IntBox)\n  print(b is IntBox)\n  print(b is Wide<Int>)\n  print(c is Wide<Int>)\n  print(a is Base<Int>)\n  if let w = b as? Wide<Int> {{ print(w.more) }}\n  if let w = a as? Wide<Int> {{ print(w.more) }} else {{ print(0) }}\n  let forced = b as! Wide<Int>\n  print(forced.more + 1)\n}}"
    );
    assert_eq!(run(&source), "true\nfalse\ntrue\nfalse\ntrue\n9\n0\n10\n");
}

#[test]
fn an_instance_of_a_subclass_that_overrides_is_released_through_its_own_class() {
    let source = format!(
        "{TRACKED}class Base<T> {{\n  var item: T\n  func tag() -> Int {{ return 1 }}\n}}\nclass Sub: Base<Tracked> {{\n  var own: Tracked\n  override func tag() -> Int {{ return 2 }}\n}}\nfunc main() {{\n  let b: Base<Tracked> = Sub(item: Tracked(id: 1), own: Tracked(id: 2))\n  print(b.tag())\n}}"
    );
    assert_eq!(run(&source), "2\n-1\n-2\n");
}

#[test]
fn an_override_must_keep_the_signature_with_the_type_arguments_of_the_superclass() {
    let source = format!(
        "{GENERIC_CHAIN}class IntBox: Base<Int> {{\n  override func get() -> Bool {{ return true }}\n}}\nfunc main() {{ }}"
    );
    assert!(build_error(&source).contains("signature"));
}

#[test]
fn a_method_with_type_parameters_of_its_own_cannot_be_overridden() {
    let source = "class Base {\n  func pick<U>(_ x: U) -> U { return x }\n}\nclass Sub: Base {\n  override func pick<U>(_ x: U) -> U { return x }\n}\nfunc main() { }";
    assert!(build_error(source).contains("type parameters of its own"));
}

#[test]
fn a_generic_class_may_declare_a_deinit() {
    let source = "class Counted<T> {\n  var item: T\n  var id: Int\n  deinit { print(0 - id) }\n}\nfunc main() {\n  let a = Counted<Int>(item: 5, id: 1)\n  let b = Counted<String>(item: \"s\", id: 2)\n  print(a.item)\n  print(b.item)\n}";
    assert_eq!(run(source), "5\ns\n-2\n-1\n");
}

#[test]
fn each_instance_of_a_generic_class_runs_its_deinit_when_the_last_reference_goes() {
    let source = "class Counted<T> {\n  var item: T\n  var id: Int\n  deinit { print(0 - id) }\n}\nfunc main() {\n  var c = Counted<Int>(item: 1, id: 1)\n  print(10)\n  c = Counted<Int>(item: 2, id: 2)\n  print(20)\n}";
    assert_eq!(run(source), "10\n-1\n20\n-2\n");
}

#[test]
fn a_deinit_of_a_generic_class_runs_before_that_of_its_superclass_and_before_its_members_go() {
    let source = format!(
        "{TRACKED}class Base<T> {{\n  var item: T\n  deinit {{ print(1) }}\n}}\nclass Derived<T>: Base<T> {{\n  var own: Tracked\n  deinit {{ print(2) }}\n}}\nfunc main() {{\n  let d = Derived<Int>(item: 0, own: Tracked(id: 7))\n  print(d.item)\n}}"
    );
    assert_eq!(run(&source), "0\n2\n1\n-7\n");
}

#[test]
fn a_plain_subclass_of_a_generic_class_runs_both_deinits_and_one_that_adds_none_inherits_the_base_one()
 {
    let source = "class Base<T> {\n  var item: T\n  deinit { print(1) }\n}\nclass Sub: Base<Int> {\n  deinit { print(2) }\n}\nclass Quiet: Base<Bool> { }\nfunc main() {\n  let s = Sub(item: 0)\n  let q = Quiet(item: true)\n  print(s.item)\n}";
    assert_eq!(run(source), "0\n1\n2\n1\n");
}

#[test]
fn a_deinit_of_a_generic_class_may_use_the_constraint_of_its_parameter() {
    let source = "protocol Shape {\n  func area() -> Int\n}\nstruct Square: Shape {\n  var side: Int\n  func area() -> Int { return side * side }\n}\nclass Holder<T: Shape> {\n  var item: T\n  deinit { print(item.area()) }\n}\nfunc main() {\n  let h = Holder(item: Square(side: 3))\n  print(0)\n}";
    assert_eq!(run(source), "0\n9\n");
}

#[test]
fn a_generic_class_created_inside_a_generic_function_runs_its_deinit() {
    let source = "class Counted<T> {\n  var item: T\n  deinit { print(7) }\n}\nfunc make<U>(_ x: U) -> Counted<U> { return Counted<U>(item: x) }\nfunc use<U>(_ x: U) {\n  let c = make(x)\n  print(1)\n}\nfunc main() {\n  use(5)\n  use(true)\n}";
    assert_eq!(run(source), "1\n7\n1\n7\n");
}

#[test]
fn a_deinit_of_a_generic_class_may_not_return_a_value_or_take_parameters() {
    let source = "class C<T> {\n  var item: T\n  deinit() { }\n}\nfunc main() { }";
    assert!(!build_error(source).is_empty());
}

const CLASS_BOUND: &str = "class C {\n  func bar() { print(\"bar\") }\n  var tag: Int\n  init() { tag = 1 }\n}\nclass D: C {\n  func foo() { print(\"foo\") }\n}\n";

#[test]
fn a_type_parameter_bounded_by_a_class_takes_its_subclasses() {
    let source = format!(
        "{CLASS_BOUND}func up<T: C>(_ x: T) -> C {{\n  return x\n}}\nfunc down<T: C>(_ x: C, _: T.Type) -> T {{\n  return x as! T\n}}\nfunc isa<T: C>(_ x: C, _: T.Type) -> Bool {{\n  return x is T\n}}\nfunc main() {{\n  up(D()).bar()\n  down(D(), D.self).foo()\n  print(isa(D(), D.self))\n  print(isa(C(), D.self))\n}}"
    );
    assert_eq!(run(&source), "bar\nfoo\ntrue\nfalse\n");
}

#[test]
fn a_value_of_a_class_bounded_type_parameter_offers_the_members_of_the_class() {
    let source = format!(
        "{CLASS_BOUND}func call<T: C>(_ x: T) -> Int {{\n  x.bar()\n  return x.tag\n}}\nfunc main() {{\n  print(call(D()))\n}}"
    );
    assert_eq!(run(&source), "bar\n1\n");
}

#[test]
fn a_class_bounded_type_parameter_rejects_an_unrelated_type() {
    let source = format!(
        "{CLASS_BOUND}func call<T: C>(_ x: T) {{ x.bar() }}\nfunc main() {{\n  call(3)\n}}"
    );
    assert!(build_error(&source).contains("does not conform"));
}

#[test]
fn a_class_bound_may_come_with_a_protocol() {
    let source = format!(
        "{CLASS_BOUND}protocol Named {{\n  func name() -> String\n}}\nextension D: Named {{\n  func name() -> String {{ return \"d\" }}\n}}\nfunc both<T: C & Named>(_ x: T) -> String {{\n  x.bar()\n  return x.name()\n}}\nfunc main() {{\n  print(both(D()))\n}}"
    );
    assert_eq!(run(&source), "bar\nd\n");
}

#[test]
fn the_expected_result_type_does_not_override_what_the_arguments_determine() {
    assert_eq!(
        main_printing(
            "func typeof<T>(_ x: T) -> T.Type { return T.self }\nfunc f<U>(_ u: U) -> Any.Type { return typeof(u) }\nprint(f(3))"
        ),
        "Int\n"
    );
}

#[test]
fn a_generic_type_may_bound_its_parameter_by_a_class_and_a_protocol() {
    let source = format!(
        "{CLASS_BOUND}protocol Named {{\n  func name() -> String\n}}\nextension D: Named {{\n  func name() -> String {{ return \"d\" }}\n}}\nclass Holder<T> where T: C & Named {{\n  var item: T\n  init(_ item: T) {{ self.item = item }}\n  func show() -> String {{\n    item.bar()\n    return item.name()\n  }}\n}}\nfunc main() {{\n  print(Holder(D()).show())\n}}"
    );
    assert_eq!(run(&source), "bar\nd\n");
}

#[test]
fn a_same_type_requirement_fixes_a_type_parameter_of_the_function_itself() {
    let source = "protocol Bag {\n  associatedtype Item\n  func first() -> Item\n}\nstruct Ints: Bag {\n  func first() -> Int { return 5 }\n}\nfunc seen<T: Bag, V>(_ bag: T) -> Int where V == T.Item { return 1 }\nfunc next<T>(_ x: T) -> T where T == Int { return x + 1 }\nfunc main() {\n  print(seen(Ints()), next(2))\n}";
    assert_eq!(run(source), "1 3\n");
}

#[test]
fn a_type_with_a_same_type_requirement_on_its_parameter_sees_the_parameter_as_that_type() {
    let source = "struct Outer<T: Equatable> {\n  struct OnlyText where T == String {\n    func text() -> T { return \"text\" }\n  }\n}\nfunc main() {\n  print(Outer<String>.OnlyText().text())\n}";
    assert_eq!(run(source), "text\n");
}

#[test]
fn naming_a_type_with_an_argument_that_breaks_its_same_type_requirement_is_rejected() {
    let source = "struct Outer<T: Equatable> {\n  struct OnlyText where T == String {\n    var n: Int\n  }\n}\nfunc main() {\n  let x = Outer<Int>.OnlyText(n: 1)\n  print(x.n)\n}";
    assert!(build_error(source).contains("same type"));
}

#[test]
fn a_string_literal_becomes_a_character_where_a_type_argument_is_character() {
    let source = "class Box<T> {\n  var shown: String\n  init(_ x: T) { shown = \"made\" }\n}\ntypealias CharBox = Box<UnicodeScalar>\nfunc main() {\n  let a = CharBox(\"2\")\n  let b = Box<Character>(\"x\")\n  print(a.shown, b.shown)\n}";
    assert_eq!(run(source), "made made\n");
}

#[test]
fn a_string_literal_of_two_characters_is_not_a_character() {
    let source =
        "class Box<T> {\n  init(_ x: T) { }\n}\nfunc main() {\n  let a = Box<Character>(\"xy\")\n}";
    assert!(!build_error(source).is_empty());
}

#[test]
fn methods_that_differ_only_by_their_where_clauses_coexist() {
    let source = "struct Box<T> {\n  var v: Int\n  func tag() -> String { return \"plain\" }\n  func tag() -> String where T: Equatable { return \"equatable\" }\n  func tag() -> String where T == Int { return \"int\" }\n  func add(_ x: Int) -> Int { return x }\n  func add(_ x: Int) -> Int where T == String { return x + 100 }\n  func add(_ x: String) -> Int { return 7 }\n}\nstruct Plain { }\nfunc main() {\n  print(Box<Int>(v: 1).tag(), Box<String>(v: 1).tag(), Box<Plain>(v: 1).tag())\n  print(Box<Int>(v: 1).add(1), Box<String>(v: 1).add(1), Box<String>(v: 1).add(\"s\"))\n}";
    assert_eq!(run(source), "int equatable plain\n1 101 7\n");
}

#[test]
fn methods_of_constrained_extensions_with_one_name_are_chosen_by_the_type_arguments() {
    let source = "struct Box<T> {\n  var v: Int\n}\nextension Box where T == Bool {\n  func extra() -> String { return \"bool\" }\n}\nextension Box {\n  func extra() -> String { return \"other\" }\n}\nfunc main() {\n  print(Box<Bool>(v: 1).extra(), Box<Int>(v: 1).extra())\n}";
    assert_eq!(run(source), "bool other\n");
}

#[test]
fn a_method_declared_twice_with_the_same_where_clause_is_still_a_duplicate() {
    let source = "struct Box<T> {\n  func f() where T == Int { }\n  func f() where T == Int { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

#[test]
fn a_type_parameter_bounded_by_a_class_is_built_with_a_required_initializer_of_that_class() {
    assert_eq!(
        run(
            "class Base {\n  var v = 0\n  required init() {}\n  init(start: Int) {\n    v = start\n  }\n  func map() {\n    v = 1\n  }\n}\nclass D1: Base {\n  required init() {\n    super.init()\n  }\n  override func map() {\n    v = 2\n  }\n}\nfunc parse<T: Base>() -> T {\n  let inst = T()\n  inst.map()\n  return inst\n}\nfunc parseFrom<T: Base>(_ n: Int) -> T {\n  return T(start: n)\n}\nlet a: D1 = parse()\nlet b: Base = parse()\nprint(a.v)\nprint(b.v)\nlet c: Base = parseFrom(7)\nprint(c.v)"
        ),
        "2\n1\n7\n"
    );
}

const INITABLE: &str =
    "protocol Initable { init() }\nclass Leaf: Initable {\n  var n = 7\n  required init() {}\n}\n";

#[test]
fn a_default_value_of_a_generic_class_member_may_construct_a_type_parameter() {
    let source = format!(
        "{INITABLE}class Holder<T: Initable> {{\n  var item = T()\n  var tag = 3\n}}\nfunc main() {{\n  let h = Holder<Leaf>()\n  print(h.item.n)\n  print(h.tag)\n}}"
    );
    assert_eq!(run(&source), "7\n3\n");
}

#[test]
fn a_default_value_that_names_a_type_parameter_ignores_the_name_at_the_call_site() {
    let source = format!(
        "{INITABLE}class Holder<T: Initable> {{\n  var item = T()\n}}\nfunc make<T: Initable>(_ x: T) -> Int {{\n  let h = Holder<Leaf>()\n  return h.item.n\n}}\nfunc main() {{\n  print(make(Leaf()))\n}}"
    );
    assert_eq!(run(&source), "7\n");
}

#[test]
fn a_value_of_an_unconstrained_type_parameter_can_be_printed() {
    let source = "class Klass {}\nfunc show<T>(_ t: T) {\n  print(t)\n}\nfunc main() {\n  show(7)\n  show(\"x\")\n  show(true)\n}";
    assert_eq!(run(source), "7\nx\ntrue\n");
}

#[test]
fn an_owned_or_shared_parameter_is_an_ordinary_parameter() {
    let source = "func take<T>(_ t: __owned T) -> Int { return 1 }\nfunc keep(_ x: __shared Int) -> Int { return x + 1 }\nfunc main() {\n  print(take(5), keep(2))\n}";
    assert_eq!(run(source), "1 3\n");
}
