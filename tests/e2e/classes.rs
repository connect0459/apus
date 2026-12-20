use super::*;

#[test]
fn a_class_instance_exposes_the_members_it_was_created_with() {
    let source = with_counter(
        "func main() {\n  let c = Counter(count: 3, label: \"hits\")\n  print(c.count)\n  print(c.label)\n}",
    );
    assert_eq!(run(&source), "3\nhits\n");
}

#[test]
fn copying_a_class_reference_shares_the_instance() {
    let source = with_counter(
        "func main() {\n  let a = Counter(count: 1, label: \"a\")\n  let b = a\n  b.count = 5\n  print(a.count)\n}",
    );
    assert_eq!(run(&source), "5\n");
}

#[test]
fn a_function_can_mutate_the_instance_behind_its_parameter() {
    let source = with_counter(
        "func bump(_ c: Counter) { c.count += 1 }\n\
         func main() {\n  let c = Counter(count: 1, label: \"c\")\n  bump(c)\n  bump(c)\n  print(c.count)\n}",
    );
    assert_eq!(run(&source), "3\n");
}

#[test]
fn a_function_can_return_a_new_class_instance() {
    let source = with_counter(
        "func make(_ n: Int) -> Counter { return Counter(count: n, label: \"made\") }\n\
         func main() {\n  let c = make(7)\n  print(c.count)\n}",
    );
    assert_eq!(run(&source), "7\n");
}

#[test]
fn a_reassigned_class_variable_points_at_the_new_instance() {
    let source = with_counter(
        "func main() {\n  let a = Counter(count: 1, label: \"a\")\n  var b = a\n  b = Counter(count: 2, label: \"b\")\n  b.count += 10\n  print(a.count)\n  print(b.count)\n}",
    );
    assert_eq!(run(&source), "1\n12\n");
}

#[test]
fn a_class_may_hold_another_class_and_be_held_by_a_struct() {
    let source = format!(
        "{COUNTER}class Pair {{ let first: Counter; let second: Counter }}\n\
         struct Holder {{ var counter: Counter }}\n\
         func main() {{\n  let c = Counter(count: 1, label: \"c\")\n  let p = Pair(first: c, second: c)\n  let f = p.first\n  f.count = 4\n  let h = Holder(counter: p.second)\n  print(h.counter.count)\n}}"
    );
    assert_eq!(run(&source), "4\n");
}

#[test]
fn a_generic_struct_can_hold_a_class_instance() {
    let source = format!(
        "{COUNTER}struct Box<T> {{ var value: T }}\n\
         func main() {{\n  let b = Box(value: Counter(count: 9, label: \"b\"))\n  print(b.value.count)\n}}"
    );
    assert_eq!(run(&source), "9\n");
}

#[test]
fn a_generic_class_is_instantiated_per_type_argument() {
    let source = "class Cell<T> { var value: T }\n\
         func main() {\n  let a = Cell(value: 1)\n  let b = Cell(value: true)\n  a.value += 1\n  print(a.value)\n  print(b.value)\n}";
    assert_eq!(run(source), "2\ntrue\n");
}

#[test]
fn a_constant_member_of_a_class_cannot_be_assigned() {
    let source = with_counter(
        "func main() {\n  let c = Counter(count: 1, label: \"c\")\n  c.label = \"d\"\n}",
    );
    assert!(build_error(&source).contains("constant"));
}

#[test]
fn a_class_instance_cannot_be_compared() {
    let compare = with_counter(
        "func main() {\n  let a = Counter(count: 1, label: \"a\")\n  print(a == a)\n}",
    );
    assert!(build_error(&compare).contains("equality"));
}

pub(super) const GAUGE: &str = "class Gauge {\n  var level: Int\n  func raise(by amount: Int) { self.level += amount }\n  func read() -> Int { return self.level }\n}\n";

#[test]
fn a_class_method_changes_the_instance_it_is_called_on() {
    let source = format!(
        "{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  g.raise(by: 4)\n  g.raise(by: 5)\n  print(g.read())\n}}"
    );
    assert_eq!(run(&source), "10\n");
}

#[test]
fn a_method_can_call_another_method_through_self() {
    let source = "class Gauge {\n  var level: Int\n  func read() -> Int { return self.level }\n  func double() -> Int { return self.read() * 2 }\n}\n\
         func main() { print(Gauge(level: 21).double()) }";
    assert_eq!(run(source), "42\n");
}

pub(super) const VECTOR: &str = "struct V {\n  var x: Int\n  var y: Int\n  func sum() -> Int { return self.x + self.y }\n  func scaled(by k: Int) -> V { return V(x: self.x * k, y: self.y * k) }\n  mutating func shift(dx: Int, dy: Int) {\n    self.x += dx\n    self.y += dy\n  }\n}\n";

#[test]
fn a_struct_method_reads_the_value_it_is_called_on() {
    let source = format!(
        "{VECTOR}func main() {{\n  let v = V(x: 3, y: 4)\n  print(v.sum())\n  print(v.scaled(by: 2).sum())\n}}"
    );
    assert_eq!(run(&source), "7\n14\n");
}

#[test]
fn a_mutating_method_changes_the_variable_it_is_called_on() {
    let source = format!(
        "{VECTOR}func main() {{\n  var v = V(x: 1, y: 1)\n  v.shift(dx: 2, dy: 3)\n  v.shift(dx: 10, dy: 10)\n  print(v.x)\n  print(v.y)\n}}"
    );
    assert_eq!(run(&source), "13\n14\n");
}

#[test]
fn a_mutating_method_does_not_change_a_copy_made_before_the_call() {
    let source = format!(
        "{VECTOR}func main() {{\n  var v = V(x: 1, y: 1)\n  let before = v\n  v.shift(dx: 5, dy: 5)\n  print(before.x)\n  print(v.x)\n}}"
    );
    assert_eq!(run(&source), "1\n6\n");
}

#[test]
fn a_mutating_method_may_call_another_mutating_method_on_self() {
    let source = "struct C {\n  var n: Int\n  mutating func inc() { self.n += 1 }\n  mutating func twice() {\n    self.inc()\n    self.inc()\n  }\n}\n\
         func main() {\n  var c = C(n: 0)\n  c.twice()\n  print(c.n)\n}";
    assert_eq!(run(source), "2\n");
}

#[test]
fn a_mutating_method_can_replace_self_wholesale() {
    let source = "struct C {\n  var n: Int\n  mutating func reset() { self = C(n: 0) }\n}\n\
         func main() {\n  var c = C(n: 9)\n  c.reset()\n  print(c.n)\n}";
    assert_eq!(run(source), "0\n");
}

#[test]
fn an_enum_method_switches_on_self() {
    let source = "enum Light {\n  case red, green\n  func next() -> Light {\n    switch self {\n    case .red: return Light.green\n    case .green: return Light.red\n    }\n  }\n}\n\
         func main() {\n  let l = Light.red\n  print(l.next() == Light.green)\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn a_mutating_method_of_an_enum_with_payloads_replaces_self() {
    let source = "enum Shape {\n  case empty\n  case circle(Int)\n  mutating func grow() {\n    switch self {\n    case .empty: self = Shape.circle(1)\n    case .circle(let r): self = Shape.circle(r + 1)\n    }\n  }\n  func size() -> Int {\n    switch self {\n    case .empty: return 0\n    case .circle(let r): return r\n    }\n  }\n}\n\
         func main() {\n  var s = Shape.empty\n  s.grow()\n  s.grow()\n  print(s.size())\n}";
    assert_eq!(run(source), "2\n");
}

#[test]
fn a_method_can_take_and_return_class_instances() {
    let source = "class Box {\n  var v: Int\n  func with(other: Box) -> Box { return Box(v: self.v + other.v) }\n}\n\
         func main() {\n  let a = Box(v: 1)\n  let b = Box(v: 2)\n  print(a.with(other: b).v)\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn methods_of_different_types_may_share_a_name() {
    let source = "struct A { var x: Int\n  func get() -> Int { return self.x } }\n\
         struct B { var x: Int\n  func get() -> Int { return self.x + 100 } }\n\
         func main() { print(A(x: 1).get())\n print(B(x: 1).get()) }";
    assert_eq!(run(source), "1\n101\n");
}

#[test]
fn a_non_mutating_method_cannot_assign_to_self() {
    let source = "struct C { var n: Int\n  func bad() { self.n = 1 } }\nfunc main() { }";
    assert!(build_error(source).contains("constant"));
}

#[test]
fn a_mutating_method_cannot_be_called_on_a_constant() {
    let source =
        format!("{VECTOR}func main() {{\n  let v = V(x: 1, y: 1)\n  v.shift(dx: 1, dy: 1)\n}}");
    assert!(build_error(&source).contains("mutating"));
}

#[test]
fn a_mutating_method_cannot_be_called_on_a_temporary() {
    let source = format!("{VECTOR}func main() {{\n  V(x: 1, y: 1).shift(dx: 1, dy: 1)\n}}");
    assert!(build_error(&source).contains("mutating"));
}

#[test]
fn a_class_method_cannot_be_mutating() {
    let source = "class C { var n: Int\n  mutating func bad() { } }\nfunc main() { }";
    assert!(build_error(source).contains("class"));
}

#[test]
fn a_mutating_method_of_an_enum_without_payloads_replaces_the_variable() {
    let source = format!(
        "{LIGHT}func main() {{\n  var l = Light.red\n  l.next()\n  print(l == Light.green)\n  l.next()\n  l.next()\n  print(l == Light.red)\n}}"
    );
    assert_eq!(run(&source), "true\ntrue\n");
}

#[test]
fn a_mutating_enum_method_does_not_change_a_copy_made_before_the_call() {
    let source = format!(
        "{LIGHT}func main() {{\n  var l = Light.red\n  let before = l\n  l.next()\n  print(before == Light.red)\n}}"
    );
    assert_eq!(run(&source), "true\n");
}

#[test]
fn a_mutating_enum_method_may_call_another_on_self() {
    let source = "enum Light {\n  case red, green, blue\n  mutating func next() {\n    switch self {\n    case .red: self = Light.green\n    case .green: self = Light.blue\n    case .blue: self = Light.red\n    }\n  }\n  mutating func skip() {\n    self.next()\n    next()\n  }\n}\n\
         func main() {\n  var l = Light.red\n  l.skip()\n  print(l == Light.blue)\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn a_mutating_enum_method_writes_back_when_it_returns_early() {
    let source = "enum Flag {\n  case off, on\n  mutating func turnOn(force: Bool) {\n    self = Flag.on\n    if force { return }\n    self = Flag.off\n  }\n}\n\
         func main() {\n  var f = Flag.off\n  f.turnOn(force: true)\n  print(f == Flag.on)\n  f.turnOn(force: false)\n  print(f == Flag.on)\n}";
    assert_eq!(run(source), "true\nfalse\n");
}

#[test]
fn a_mutating_enum_method_may_take_arguments_and_leave_a_result_unused() {
    let source = "enum Flag {\n  case off, on\n  mutating func set(to value: Bool) -> Int {\n    if value { self = Flag.on } else { self = Flag.off }\n    return 7\n  }\n}\n\
         func main() {\n  var f = Flag.off\n  f.set(to: true)\n  print(f == Flag.on)\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn a_mutating_enum_method_works_on_a_variable_in_a_nested_block() {
    let source = format!(
        "{LIGHT}func main() {{\n  var l = Light.red\n  var i = 0\n  while i < 3 {{\n    l.next()\n    i += 1\n  }}\n  print(l == Light.red)\n}}"
    );
    assert_eq!(run(&source), "true\n");
}

#[test]
fn a_mutating_enum_method_without_a_result_cannot_return_a_value() {
    let source =
        "enum Flag {\n  case off, on\n  mutating func f() { return 1 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("does not return a value"));
}

#[test]
fn a_mutating_enum_method_with_a_result_cannot_return_nothing() {
    let source =
        "enum Flag {\n  case off, on\n  mutating func f() -> Int { return }\n}\nfunc main() { }";
    assert!(build_error(source).contains("must return a value"));
}

#[test]
fn a_mutating_enum_method_cannot_be_called_on_a_constant() {
    let source = format!("{LIGHT}func main() {{\n  let l = Light.red\n  l.next()\n}}");
    assert!(build_error(&source).contains("mutating"));
}

#[test]
fn the_result_of_a_mutating_enum_method_cannot_be_used_in_an_expression() {
    let source = "enum Flag {\n  case off, on\n  mutating func flip() -> Int {\n    self = Flag.on\n    return 1\n  }\n}\n\
         func main() {\n  var f = Flag.off\n  let n = f.flip()\n  print(n)\n}";
    assert!(build_error(source).contains("statement"));
}

#[test]
fn calling_an_unknown_method_names_the_type_and_the_method() {
    let source = format!("{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  g.lower()\n}}");
    let message = build_error(&source);
    assert!(
        message.contains("Gauge") && message.contains("lower"),
        "{message}"
    );
}

#[test]
fn method_arguments_are_checked_like_function_arguments() {
    let label = format!("{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  g.raise(4)\n}}");
    assert!(build_error(&label).contains("label"));
    let count =
        format!("{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  g.raise(by: 1, by: 2)\n}}");
    assert!(build_error(&count).contains("argument"));
    let ty = format!("{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  g.raise(by: true)\n}}");
    assert!(build_error(&ty).contains("expected Int"));
}

#[test]
fn a_method_with_a_result_cannot_be_used_as_a_statement_value_of_the_wrong_type() {
    let source =
        format!("{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  let x: Bool = g.read()\n}}");
    assert!(build_error(&source).contains("expected Bool"));
}

#[test]
fn a_method_that_returns_nothing_gives_a_value_of_the_empty_tuple_type() {
    let source = format!(
        "{GAUGE}func main() {{\n  let g = Gauge(level: 1)\n  let x = g.raise(by: 1)\n  let y: Int = x\n}}"
    );
    assert!(build_error(&source).contains("expected Int"));
}

#[test]
fn a_method_cannot_be_declared_twice() {
    let source = "struct C { var n: Int\n  func f() { }\n  func f() { } }\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

#[test]
fn a_method_may_declare_type_parameters_of_its_own() {
    let source = "struct C { var n: Int\n  func id<T>(_ x: T) -> T { return x } }\n\
         func main() {\n  let c = C(n: 1)\n  print(c.id(5))\n  print(c.id(true))\n  print(c.id(\"s\"))\n}";
    assert_eq!(run(source), "5\ntrue\ns\n");
}

#[test]
fn a_method_of_a_class_may_declare_type_parameters_of_its_own() {
    let source = "class C { var n: Int\n  func pick<T>(_ a: T, _ b: T, _ first: Bool) -> T { if first { return a } return b } }\n\
         func main() {\n  let c = C(n: 1)\n  print(c.pick(3, 4, false))\n}";
    assert_eq!(run(source), "4\n");
}

#[test]
fn a_generic_method_may_use_the_members_of_self() {
    let source = "struct C { var n: Int\n  func first<T>(_ x: T) -> Int { return n } }\n\
         func main() {\n  let c = C(n: 8)\n  print(c.first(true))\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn a_method_type_parameter_cannot_repeat_a_type_parameter_of_its_owner() {
    let source = "struct Box<T> {\n  var value: T\n  func map<T>(_ x: T) -> T { return x }\n}\nfunc main() { }";
    assert!(build_error(source).contains("already"));
}

#[test]
fn a_method_type_parameter_that_no_argument_fixes_cannot_be_inferred() {
    let source = "struct C { var n: Int\n  func mk<T>() -> Int { return self.n } }\n\
         func main() {\n  let c = C(n: 1)\n  print(c.mk())\n}";
    assert!(build_error(source).contains("cannot infer"));
}

#[test]
fn a_mutating_func_outside_a_type_is_rejected_at_the_top_level() {
    assert!(build_error("mutating func f() { }\nfunc main() { }").contains("top level"));
}

pub(super) const ACCOUNT: &str = "class Account {\n  let owner: String\n  var balance: Int\n  init(owner: String, deposit: Int) {\n    self.owner = owner\n    self.balance = deposit * 2\n  }\n  func report() -> Int { return self.balance }\n}\n";

#[test]
fn a_class_initializer_computes_its_members_from_its_parameters() {
    let source = format!(
        "{ACCOUNT}func main() {{\n  let a = Account(owner: \"ann\", deposit: 5)\n  print(a.owner)\n  print(a.report())\n}}"
    );
    assert_eq!(run(&source), "ann\n10\n");
}

#[test]
fn a_struct_initializer_builds_a_value() {
    let source = "struct P {\n  var x: Int\n  var y: Int\n  init(side: Int) {\n    self.x = side\n    self.y = side\n  }\n  func area() -> Int { return self.x * self.y }\n}\n\
         func main() {\n  var p = P(side: 4)\n  p.x = 5\n  print(p.area())\n}";
    assert_eq!(run(source), "20\n");
}

#[test]
fn an_initializer_may_use_self_once_every_member_is_set() {
    let source = "class C {\n  var a: Int\n  var b: Int\n  init(a: Int) {\n    self.a = a\n    self.b = 0\n    self.b = self.a + 1\n  }\n}\n\
         func main() { print(C(a: 1).b) }";
    assert_eq!(run(source), "2\n");
}

#[test]
fn an_initializer_may_return_early_after_setting_every_member() {
    let source = "struct S {\n  var n: Int\n  init(n: Int) {\n    self.n = n\n    if n > 5 { return }\n    self.n = 0\n  }\n}\n\
         func main() {\n  print(S(n: 9).n)\n  print(S(n: 3).n)\n}";
    assert_eq!(run(source), "9\n0\n");
}

#[test]
fn an_initializer_may_run_other_statements_before_assigning() {
    let source = "struct S {\n  var n: Int\n  init(n: Int) {\n    var doubled = n\n    doubled += n\n    self.n = doubled\n  }\n}\n\
         func main() { print(S(n: 4).n) }";
    assert_eq!(run(source), "8\n");
}

#[test]
fn an_initializer_may_set_a_member_that_holds_a_class_instance() {
    let source = "class Inner { var v: Int }\nclass Outer {\n  var inner: Inner\n  init(v: Int) { self.inner = Inner(v: v) }\n}\n\
         func main() { print(Outer(v: 7).inner.v) }";
    assert_eq!(run(source), "7\n");
}

#[test]
fn a_custom_initializer_replaces_the_memberwise_one() {
    let source = "struct P {\n  var x: Int\n  init(side: Int) { self.x = side }\n}\nfunc main() { let p = P(x: 1) }";
    assert!(build_error(source).contains("label"));
}

#[test]
fn an_initializer_must_set_every_member() {
    let source =
        "struct P {\n  var x: Int\n  var y: Int\n  init() { self.x = 1 }\n}\nfunc main() { }";
    let message = build_error(source);
    assert!(
        message.contains("'y'") && message.contains("initialize"),
        "{message}"
    );
}

#[test]
fn assignments_inside_a_branch_do_not_count_as_initialization() {
    let source = "struct P {\n  var x: Int\n  init(flag: Bool) {\n    if flag { self.x = 1 } else { self.x = 2 }\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("initialize"));
}

#[test]
fn self_cannot_be_read_before_every_member_is_set() {
    let source = "struct P {\n  var x: Int\n  var y: Int\n  init() {\n    self.x = 1\n    self.y = self.x\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("before"));
}

#[test]
fn an_initializer_cannot_return_before_every_member_is_set() {
    let source = "struct P {\n  var x: Int\n  init(flag: Bool) {\n    if flag { return }\n    self.x = 1\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("before"));
}

#[test]
fn an_initializer_cannot_return_a_value() {
    let source = "struct P {\n  var x: Int\n  init() {\n    self.x = 1\n    return 1\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("initializer"));
}

#[test]
fn a_constant_member_is_assignable_in_an_initializer_but_not_in_a_method() {
    let source = "class C {\n  let n: Int\n  init() { self.n = 1 }\n  func bad() { self.n = 2 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("constant"));
}

#[test]
fn a_type_cannot_have_two_initializers_with_the_same_signature() {
    let source = "struct P {\n  var x: Int\n  init() { self.x = 1 }\n  init() { self.x = 2 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

pub(super) const SWITCH: &str = "enum Switch {\n  case off, on\n  init(enabled: Bool) {\n    if enabled { self = Switch.on } else { self = Switch.off }\n  }\n}\n";

#[test]
fn an_initializer_of_an_enum_without_payloads_chooses_a_case() {
    let source = format!(
        "{SWITCH}func main() {{\n  print(Switch(enabled: true) == Switch.on)\n  print(Switch(enabled: false) == Switch.on)\n}}"
    );
    assert_eq!(run(&source), "true\nfalse\n");
}

#[test]
fn an_initializer_of_an_enum_with_payloads_builds_a_case() {
    let source = "enum Shape {\n  case empty\n  case circle(Int)\n  init(radius: Int) { self = Shape.circle(radius) }\n  func size() -> Int {\n    switch self {\n    case .empty: return 0\n    case .circle(let r): return r\n    }\n  }\n}\n\
         func main() {\n  print(Shape(radius: 7).size())\n}";
    assert_eq!(run(source), "7\n");
}

#[test]
fn an_initializer_of_a_generic_enum_infers_the_type_arguments() {
    let source = "enum Opt<T> {\n  case none\n  case some(T)\n  init(_ v: T) { self = Opt<T>.some(v) }\n  func orElse(_ d: T) -> T {\n    switch self {\n    case .none: return d\n    case .some(let v): return v\n    }\n  }\n}\n\
         func main() {\n  let o = Opt(5)\n  print(o.orElse(0))\n}";
    assert_eq!(run(source), "5\n");
}

#[test]
fn an_enum_initializer_may_use_self_once_it_is_set() {
    let source = "enum Light {\n  case red, green\n  init() {\n    self = Light.green\n    if self == Light.green { print(1) }\n  }\n}\n\
         func main() { let l = Light()\n print(l == Light.green) }";
    assert_eq!(run(source), "1\ntrue\n");
}

#[test]
fn an_enum_initializer_must_assign_self() {
    let source = "enum E {\n  case a\n  init() { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("self"));
}

#[test]
fn an_enum_initializer_cannot_use_self_before_assigning_it() {
    let source = "enum E {\n  case a, b\n  init() {\n    if self == E.a { print(1) }\n    self = E.b\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("self"));
}

#[test]
fn an_enum_initializer_cannot_assign_self_only_in_a_branch() {
    let source = "enum E {\n  case a, b\n  init(flag: Bool) {\n    if flag { self = E.a }\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("self"));
}

#[test]
fn init_outside_a_type_is_rejected_at_the_top_level() {
    assert!(build_error("init() { }\nfunc main() { }").contains("top level"));
}

pub(super) const BOX: &str = "struct Box<T> {\n  var value: T\n  func get() -> T { return self.value }\n  mutating func set(_ v: T) { self.value = v }\n}\n";

#[test]
fn a_method_of_a_generic_struct_returns_the_type_argument() {
    let source = format!("{BOX}func main() {{\n  let b = Box(value: 5)\n  print(b.get())\n}}");
    assert_eq!(run(&source), "5\n");
}

#[test]
fn each_instantiation_of_a_generic_type_gets_its_own_method_instance() {
    let source = format!(
        "{BOX}func main() {{\n  let a = Box(value: 5)\n  let b = Box(value: true)\n  let c = Box(value: \"s\")\n  print(a.get())\n  print(b.get())\n  print(c.get())\n}}"
    );
    assert_eq!(run(&source), "5\ntrue\ns\n");
}

#[test]
fn a_mutating_method_of_a_generic_struct_writes_through_the_variable() {
    let source =
        format!("{BOX}func main() {{\n  var b = Box(value: 1)\n  b.set(9)\n  print(b.get())\n}}");
    assert_eq!(run(&source), "9\n");
}

#[test]
fn a_method_of_a_generic_class_changes_the_shared_instance() {
    let source = "class Cell<T> {\n  var value: T\n  func put(_ v: T) { self.value = v }\n  func take() -> T { return self.value }\n}\n\
         func main() {\n  let c = Cell(value: 1)\n  let d = c\n  d.put(7)\n  print(c.take())\n}";
    assert_eq!(run(source), "7\n");
}

#[test]
fn a_method_of_a_generic_type_can_call_another_method_through_self() {
    let source = "struct Box<T> {\n  var value: T\n  func get() -> T { return self.value }\n  func again() -> T { return self.get() }\n}\n\
         func main() { print(Box(value: 3).again()) }";
    assert_eq!(run(source), "3\n");
}

#[test]
fn a_generic_function_can_call_a_method_on_a_value_of_a_generic_type() {
    let source = format!(
        "{BOX}func read<T>(_ b: Box<T>) -> T {{ return b.get() }}\n\
         func main() {{\n  print(read(Box(value: 4)))\n  print(read(Box(value: false)))\n}}"
    );
    assert_eq!(run(&source), "4\nfalse\n");
}

#[test]
fn a_method_of_a_generic_enum_switches_on_self() {
    let source = "enum Opt<T> {\n  case none\n  case some(T)\n  func orElse(_ d: T) -> T {\n    switch self {\n    case .none: return d\n    case .some(let v): return v\n    }\n  }\n}\n\
         func main() {\n  let a = Opt<Int>.some(4)\n  let b = Opt<Int>.none\n  print(a.orElse(0))\n  print(b.orElse(8))\n}";
    assert_eq!(run(source), "4\n8\n");
}

#[test]
fn a_mutating_method_of_a_generic_enum_replaces_self() {
    let source = "enum Opt<T> {\n  case none\n  case some(T)\n  mutating func fill(_ v: T) { self = Opt<T>.some(v) }\n  func isSome() -> Bool {\n    switch self {\n    case .none: return false\n    case .some(_): return true\n    }\n  }\n}\n\
         func main() {\n  var o = Opt<Int>.none\n  o.fill(2)\n  print(o.isSome())\n}";
    assert_eq!(run(source), "true\n");
}

#[test]
fn an_initializer_of_a_generic_type_infers_the_type_arguments() {
    let source = "struct Pair<A, B> {\n  var first: A\n  var second: B\n  init(a: A, b: B) {\n    self.first = a\n    self.second = b\n  }\n  func swapped() -> Pair<B, A> { return Pair(a: self.second, b: self.first) }\n}\n\
         func main() {\n  let p = Pair(a: 1, b: true)\n  let q = p.swapped()\n  print(q.first)\n  print(q.second)\n}";
    assert_eq!(run(source), "true\n1\n");
}

#[test]
fn an_initializer_of_a_generic_class_may_take_explicit_type_arguments() {
    let source = "class Cell<T> {\n  var value: T\n  init(start: T) { self.value = start }\n}\n\
         func main() {\n  let c = Cell<Int>(start: 6)\n  print(c.value)\n}";
    assert_eq!(run(source), "6\n");
}

#[test]
fn explicit_type_arguments_are_checked_against_an_initializer() {
    let source = "class Cell<T> {\n  var value: T\n  init(start: T) { self.value = start }\n}\n\
         func main() { let c = Cell<Int>(start: true) }";
    assert!(build_error(source).contains("expected Int"));
}

#[test]
fn a_method_argument_of_the_wrong_type_is_rejected_for_a_generic_receiver() {
    let source = format!("{BOX}func main() {{\n  var b = Box(value: 1)\n  b.set(true)\n}}");
    assert!(build_error(&source).contains("expected Int"));
}

#[test]
fn a_method_body_of_a_generic_type_is_checked_even_when_unused() {
    let source = "struct Box<T> {\n  var value: T\n  func bad() -> Int { return self.value }\n}\nfunc main() { }";
    assert!(build_error(source).contains("expected Int"));
}

#[test]
fn a_method_of_a_generic_type_cannot_use_an_operator_on_the_type_parameter() {
    let source = "struct Box<T> {\n  var value: T\n  func twice() -> T { return self.value + self.value }\n}\nfunc main() { }";
    assert!(build_error(source).contains("needs the constraint 'Numeric'"));
}

#[test]
fn a_generic_method_of_a_generic_type_infers_both_groups_of_type_arguments() {
    let source = String::from(
        "struct Pair<T> {\n  var a: T\n  func with<U>(_ b: U) -> U { return b }\n  func keep<U>(_ b: U) -> T { return self.a }\n}\n\
         func main() {\n  let p = Pair(a: 1)\n  print(p.with(true))\n  print(p.keep(\"s\"))\n}",
    );
    assert_eq!(run(&source), "true\n1\n");
}

#[test]
fn a_generic_method_of_a_generic_type_checks_its_body_once() {
    let source = "struct Box<T> {\n  var value: T\n  func map<U>(_ x: U) -> U { return x + x }\n}\nfunc main() { }";
    assert!(build_error(source).contains("needs the constraint 'Numeric'"));
}

#[test]
fn a_method_reads_and_assigns_members_without_writing_self() {
    let source = "class Gauge {\n  var level: Int\n  func raise(by amount: Int) { level += amount }\n  func read() -> Int { return level * 2 }\n}\n\
         func main() {\n  let g = Gauge(level: 1)\n  g.raise(by: 4)\n  print(g.read())\n}";
    assert_eq!(run(source), "10\n");
}

#[test]
fn a_mutating_method_assigns_members_without_writing_self() {
    let source = "struct V {\n  var x: Int\n  var y: Int\n  mutating func shift(dx: Int) {\n    x += dx\n    y = y + dx\n  }\n}\n\
         func main() {\n  var v = V(x: 1, y: 2)\n  v.shift(dx: 10)\n  print(v.x)\n  print(v.y)\n}";
    assert_eq!(run(source), "11\n12\n");
}

#[test]
fn a_method_calls_another_method_without_writing_self() {
    let source = "struct C {\n  var n: Int\n  func read() -> Int { return n }\n  func double() -> Int { return read() * 2 }\n  mutating func inc() { n += 1 }\n  mutating func twice() {\n    inc()\n    inc()\n  }\n}\n\
         func main() {\n  var c = C(n: 20)\n  c.twice()\n  print(c.double())\n}";
    assert_eq!(run(source), "44\n");
}

#[test]
fn a_local_variable_shadows_a_member() {
    let source = "class C {\n  var n: Int\n  func f() -> Int {\n    let n = 100\n    return n\n  }\n  func g() -> Int { return n }\n}\n\
         func main() {\n  let c = C(n: 1)\n  print(c.f())\n  print(c.g())\n}";
    assert_eq!(run(source), "100\n1\n");
}

#[test]
fn a_parameter_shadows_a_member_and_self_reaches_the_member() {
    let source = "class C {\n  var n: Int\n  func set(n: Int) { self.n = n }\n}\n\
         func main() {\n  let c = C(n: 1)\n  c.set(n: 8)\n  print(c.n)\n}";
    assert_eq!(run(source), "8\n");
}

#[test]
fn a_method_of_a_generic_type_reads_its_members_without_writing_self() {
    let source = "struct Box<T> {\n  var value: T\n  func get() -> T { return value }\n  func again() -> T { return get() }\n}\n\
         func main() { print(Box(value: 5).again()) }";
    assert_eq!(run(source), "5\n");
}

#[test]
fn a_method_of_an_enum_calls_another_method_without_writing_self() {
    let source = "enum Light {\n  case red, green\n  func isRed() -> Bool {\n    switch self {\n    case .red: return true\n    case .green: return false\n    }\n  }\n  func isGreen() -> Bool { return !isRed() }\n}\n\
         func main() { print(Light.green.isGreen()) }";
    assert_eq!(run(source), "true\n");
}

#[test]
fn a_method_is_preferred_over_a_function_of_the_same_name() {
    let source = "func value() -> Int { return 1 }\nstruct C {\n  var n: Int\n  func value() -> Int { return n }\n  func f() -> Int { return value() }\n}\n\
         func main() {\n  print(C(n: 7).f())\n  print(value())\n}";
    assert_eq!(run(source), "7\n1\n");
}

#[test]
fn an_initializer_assigns_members_without_writing_self() {
    let source = "class C {\n  var a: Int\n  var b: Int\n  init(start: Int) {\n    a = start\n    b = start * 2\n  }\n}\n\
         func main() {\n  let c = C(start: 3)\n  print(c.a)\n  print(c.b)\n}";
    assert_eq!(run(source), "3\n6\n");
}

#[test]
fn an_initializer_may_use_members_and_methods_once_every_member_is_set() {
    let source = "class C {\n  var a: Int\n  var b: Int\n  func twice() -> Int { return a * 2 }\n  init(start: Int) {\n    a = start\n    b = 0\n    b = twice() + a\n  }\n}\n\
         func main() { print(C(start: 3).b) }";
    assert_eq!(run(source), "9\n");
}

#[test]
fn a_local_declared_in_an_initializer_shadows_a_member() {
    let source = "struct S {\n  var n: Int\n  init(start: Int) {\n    var m = start\n    m += 1\n    n = m\n  }\n}\n\
         func main() { print(S(start: 4).n) }";
    assert_eq!(run(source), "5\n");
}

#[test]
fn an_initializer_cannot_read_a_member_before_every_member_is_set() {
    let source = "struct P {\n  var x: Int\n  var y: Int\n  init() {\n    x = 1\n    y = x\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("before"));
}

#[test]
fn an_initializer_cannot_call_a_method_before_every_member_is_set() {
    let source = "struct P {\n  var x: Int\n  func f() -> Int { return 1 }\n  init() {\n    x = f()\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("before"));
}

#[test]
fn a_non_mutating_method_cannot_assign_a_member_implicitly() {
    let source = "struct C {\n  var n: Int\n  func bad() { n = 1 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("constant"));
}

#[test]
fn a_non_mutating_method_cannot_call_a_mutating_method_implicitly() {
    let source = "struct C {\n  var n: Int\n  mutating func inc() { n += 1 }\n  func bad() { inc() }\n}\nfunc main() { }";
    assert!(build_error(source).contains("mutating"));
}

#[test]
fn an_unknown_name_in_a_method_is_still_not_found() {
    let source =
        "struct C {\n  var n: Int\n  func f() -> Int { return missing }\n}\nfunc main() { }";
    assert!(build_error(source).contains("cannot find 'missing'"));
}

#[test]
fn a_member_name_is_not_visible_outside_the_type() {
    let source = "struct C { var n: Int }\nfunc f() -> Int { return n }\nfunc main() { }";
    assert!(build_error(source).contains("cannot find 'n'"));
}

#[test]
fn a_constant_member_cannot_be_assigned_implicitly_in_a_method() {
    let source =
        "class C {\n  let n: Int\n  init() { n = 1 }\n  func bad() { n = 2 }\n}\nfunc main() { }";
    assert!(build_error(source).contains("constant"));
}

pub(super) const NODE: &str = "class Node {\n  var v: Int\n}\n";

#[test]
fn identity_distinguishes_two_instances_with_equal_members() {
    let source = format!(
        "{NODE}func main() {{\n  let a = Node(v: 1)\n  let b = Node(v: 1)\n  print(a === a)\n  print(a === b)\n  print(a !== b)\n}}"
    );
    assert_eq!(run(&source), "true\nfalse\ntrue\n");
}

#[test]
fn identity_follows_a_reference_copied_into_another_variable() {
    let source = format!(
        "{NODE}func main() {{\n  let a = Node(v: 1)\n  let b = a\n  b.v = 5\n  print(a === b)\n  print(a.v)\n}}"
    );
    assert_eq!(run(&source), "true\n5\n");
}

#[test]
fn identity_is_rejected_for_values_that_are_not_class_instances() {
    let source = "func main() { print(1 === 1) }";
    assert!(build_error(source).contains("class"));
}

#[test]
fn is_known_uniquely_referenced_tells_whether_a_class_instance_has_one_owner() {
    assert_eq!(
        run(
            "class Node {\n  var n = 0\n}\nstruct Holder {\n  var node: Node\n  func unique() -> Bool {\n    return isKnownUniquelyReferenced(&node)\n  }\n}\nvar a = Node()\nprint(isKnownUniquelyReferenced(&a))\nvar b = a\nprint(isKnownUniquelyReferenced(&a))\nb.n = 1\nlet h = Holder(node: Node())\nprint(h.unique())\nlet c = h\nprint(h.unique())\nprint(c.unique())"
        ),
        "true\nfalse\ntrue\nfalse\nfalse\n"
    );
}

#[test]
fn is_known_uniquely_referenced_needs_one_class_instance() {
    for source in [
        "var n = 1\nprint(isKnownUniquelyReferenced(&n))",
        "class A {\n}\nlet a = A()\nprint(isKnownUniquelyReferenced(a, a))",
    ] {
        assert!(
            build_error(source).contains("isKnownUniquelyReferenced"),
            "{source}"
        );
    }
}

#[test]
fn a_managed_buffer_pointer_reports_whether_its_buffer_has_one_owner() {
    assert_eq!(
        run(
            "struct Store<T> {\n  typealias Storage = ManagedBuffer<Int, T>\n  var buffer: ManagedBufferPointer<Int, T>\n  init() {\n    buffer = ManagedBufferPointer(bufferClass: Storage.self, minimumCapacity: 4) { _, capacity in capacity * 10 }\n  }\n}\nvar s = Store<String>()\nprint(s.buffer.isUniqueReference())\nprint(s.buffer.header)\nprint(s.buffer.capacity)\ns.buffer.header = 7\nprint(s.buffer.header)\nlet copy = s\nprint(s.buffer.isUniqueReference())\nprint(copy.buffer.isUniqueReference())"
        ),
        "true\n40\n4\n7\nfalse\nfalse\n"
    );
}

#[test]
fn a_trailing_closure_fills_the_last_parameter_whatever_its_label() {
    assert_eq!(
        run(
            "func run(base: Int, using f: (Int) -> Int) -> Int {\n  return f(base)\n}\nstruct S {\n  var v: Int\n  init(start: Int, making f: (Int) -> Int) {\n    v = f(start)\n  }\n  func apply(_ n: Int, with f: (Int) -> Int) -> Int {\n    return f(n)\n  }\n}\nprint(run(base: 1) { $0 + 1 })\nprint(S(start: 2) { $0 * 3 }.v)\nprint(S(start: 1) { $0 }.apply(5) { $0 - 1 })"
        ),
        "2\n6\n4\n"
    );
}

#[test]
fn a_static_property_can_be_read_inside_a_string_interpolation() {
    let source = "final class Counter {\n  static var n = 3\n}\nfunc main() {\n  Counter.n += 1\n  print(\"n=\\(Counter.n)\")\n}";
    assert_eq!(run(source), "n=4\n");
}
