use super::*;

#[test]
fn a_subclass_overrides_a_computed_property_and_a_base_reference_reads_the_override() {
    assert_eq!(
        run(
            "class A {\n  var base = 10\n  var x: Int {\n    get { return base }\n    set { base = newValue }\n  }\n  var y: Int { return 1 }\n}\nclass B: A {\n  override init() {\n    super.init()\n  }\n  override var x: Int {\n    get { return base * 2 }\n    set { base = newValue + 1 }\n  }\n  override var y: Int { return 2 }\n}\nclass C: A {\n  override init() {\n    super.init()\n  }\n  override var x: Int { return 99 }\n}\nlet a: A = B()\nprint(a.x)\nprint(a.y)\na.x = 5\nprint(a.base)\nprint(a.x)\nlet c = C()\nprint(c.x)\nc.x = 7\nprint(c.base)\nprint(A().x)"
        ),
        "20\n2\n6\n12\n99\n7\n10\n"
    );
}

#[test]
fn an_overriding_property_may_add_a_setter_to_a_read_only_one() {
    assert_eq!(
        run(
            "class A {\n  var raw = 1\n  var v: Int { return raw }\n}\nclass B: A {\n  override init() {\n    super.init()\n  }\n  override var v: Int {\n    get { return raw + 1 }\n    set { raw = newValue }\n  }\n}\nlet b = B()\nb.v = 4\nprint(b.v)"
        ),
        "5\n"
    );
}

#[test]
fn an_overriding_property_is_checked_against_the_superclass() {
    for (source, message) in [
        (
            "class A {\n  var x: Int { return 1 }\n}\nclass B: A {\n  override var y: Int { return 2 }\n}\nfunc main() {\n}",
            "override",
        ),
        (
            "class A {\n  var x: Int { return 1 }\n}\nclass B: A {\n  override var x: String { return \"a\" }\n}\nfunc main() {\n}",
            "signature",
        ),
        (
            "struct S {\n  override var x: Int { return 1 }\n}\nfunc main() {\n}",
            "override",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn an_observer_on_an_inherited_computed_property_wraps_the_inherited_setter() {
    assert_eq!(
        run(
            "class Base {\n  var log = \"\"\n  var y: String {\n    get { return \"base\" }\n    set { log += \"[set \" + newValue + \"]\" }\n  }\n}\nclass Observed: Base {\n  override init() {\n    super.init()\n  }\n  override var y: String {\n    willSet { log += \"[will \" + y + \" to \" + newValue + \"]\" }\n    didSet { log += \"[did \" + oldValue + \" to \" + y + \"]\" }\n  }\n}\nlet o = Observed()\no.y = \"new\"\nprint(o.log)\nlet b: Base = Observed()\nb.y = \"via base\"\nprint(b.log)"
        ),
        "[will base to new][set new][did base to base]\n[will base to via base][set via base][did base to base]\n"
    );
}

#[test]
fn an_observer_on_an_inherited_stored_property_runs_when_it_is_assigned_through_the_base() {
    assert_eq!(
        run(
            "class Base {\n  var log = \"\"\n  var n = 0\n}\nclass Sub: Base {\n  override init() {\n    super.init()\n  }\n  override var n: Int {\n    willSet { log += \"w\" }\n    didSet { log += \"d\" }\n  }\n}\nlet s = Sub()\ns.n = 3\nlet b: Base = s\nb.n = 4\nb.n += 1\nprint(s.log)\nprint(b.n == 5)\nprint(Base().log == \"\")"
        ),
        "wdwdwd\ntrue\ntrue\n"
    );
}

#[test]
fn observers_of_a_subclass_wrap_those_of_the_base_property() {
    assert_eq!(
        run(
            "class Base {\n  var log = \"\"\n  var n = 0 {\n    willSet { log += \"bw\" }\n    didSet { log += \"bd\" }\n  }\n}\nclass Sub: Base {\n  override init() {\n    super.init()\n  }\n  override var n: Int {\n    willSet { log += \"sw\" }\n    didSet { log += \"sd\" }\n  }\n}\nlet s = Sub()\ns.n = 1\nprint(s.log)\nlet b = Base()\nb.n = 2\nprint(b.log)"
        ),
        "swbwbdsd\nbwbd\n"
    );
}

#[test]
fn a_subclass_overrides_a_stored_property_with_a_computed_one_that_uses_super() {
    assert_eq!(
        run(
            "class Base {\n  var x = 1\n}\nclass Sub: Base {\n  override init() {\n    super.init()\n  }\n  override var x: Int {\n    get { return super.x + 10 }\n    set { super.x = newValue * 2 }\n  }\n}\nlet s = Sub()\nprint(s.x)\ns.x = 5\nprint(s.x)\nlet b: Base = s\nprint(b.x)\nb.x = 1\nprint(b.x)\nprint(Base().x)"
        ),
        "11\n20\n20\n12\n1\n"
    );
}

#[test]
fn a_base_initializer_stores_into_the_overridden_property_without_calling_the_override() {
    assert_eq!(
        run(
            "class Base {\n  var log = \"\"\n  var n: Int\n  init(n: Int) {\n    self.n = n\n  }\n}\nclass Sub: Base {\n  override init(n: Int) {\n    super.init(n: n)\n    self.n = n + 1\n  }\n  override var n: Int {\n    didSet { log += \"d\" }\n  }\n}\nlet s = Sub(n: 1)\nprint(s.n)\nprint(s.log)"
        ),
        "2\nd\n"
    );
}

#[test]
fn an_observer_with_nothing_to_override_is_rejected() {
    for source in [
        "class A {\n  var x = 1\n}\nclass B: A {\n  override var y: Int {\n    didSet { }\n  }\n}\nfunc main() {\n}",
        "class A {\n  var x: Int { return 1 }\n}\nclass B: A {\n  override var x: Int {\n    didSet { }\n  }\n}\nfunc main() {\n}",
    ] {
        let message = build_error(source);
        assert!(
            message.contains("override") || message.contains("set"),
            "{source}: {message}"
        );
    }
}

#[test]
fn an_accessor_may_be_marked_mutating_or_nonmutating() {
    assert_eq!(
        run(
            "class Store {\n  var value = 0\n}\nstruct Handle {\n  var store: Store\n  var number: Int {\n    get { return store.value }\n    nonmutating set { store.value = newValue }\n  }\n}\nstruct Counter {\n  var n = 0\n  var next: Int {\n    mutating get {\n      n += 1\n      return n\n    }\n  }\n  var total: Int {\n    get { return n }\n    mutating\n    set { n = newValue }\n  }\n}\nlet h = Handle(store: Store())\nh.number = 7\nh.number += 1\nprint(h.number)\nvar c = Counter()\nprint(c.next)\nprint(c.next)\nc.total = 10\nprint(c.total)"
        ),
        "8\n1\n2\n10\n"
    );
}

#[test]
fn a_mutating_setter_cannot_assign_through_a_constant() {
    let message = build_error(
        "struct C {\n  var n = 0\n  var total: Int {\n    get { return n }\n    mutating set { n = newValue }\n  }\n}\nfunc main() {\n  let c = C()\n  c.total = 1\n}",
    );
    assert!(message.contains("constant"), "{message}");
}

#[test]
fn a_computed_property_is_read_changed_and_written_back_when_a_part_of_it_is_assigned() {
    assert_eq!(
        run(
            "struct Foo {\n  var _x: (Int, String, Int)\n  var x: (Int, String, Int) {\n    get { return _x }\n    set { _x = newValue }\n  }\n}\nstruct Bar {\n  var _foo: Foo\n  var foo: Foo {\n    get { return _foo }\n    set { _foo = newValue }\n  }\n}\nvar bar = Bar(_foo: Foo(_x: (1, \"two\", 3)))\nbar.foo.x.0 = 7\nbar.foo.x.1 = \"eight\"\nbar.foo.x.2 += 6\nprint(bar.foo.x.0)\nprint(bar.foo.x.1)\nprint(bar.foo.x.2)"
        ),
        "7\neight\n9\n"
    );
}

#[test]
fn a_computed_property_of_an_array_is_changed_in_place_through_its_setter() {
    assert_eq!(
        run(
            "struct Box {\n  var store: [Int] = []\n  var items: [Int] {\n    get { return store }\n    set {\n      store = newValue\n      writes += 1\n    }\n  }\n  var writes = 0\n}\nvar b = Box()\nb.items.append(4)\nb.items.append(5)\nb.items[0] = 9\nb.items[1] += 1\nprint(b.store.count)\nprint(b.store[0] + b.store[1])\nprint(b.writes)"
        ),
        "2\n15\n4\n"
    );
}

#[test]
fn a_mutating_method_runs_on_a_computed_property_and_its_result_is_written_back() {
    assert_eq!(
        run(
            "struct Counter {\n  var n = 0\n  mutating func bump() {\n    n += 1\n  }\n}\nstruct Holder {\n  var raw: Counter = Counter()\n  var counter: Counter {\n    get { return raw }\n    set { raw = newValue }\n  }\n}\nvar h = Holder()\nh.counter.bump()\nh.counter.bump()\nprint(h.raw.n)"
        ),
        "2\n"
    );
}

#[test]
fn a_computed_property_of_a_class_is_not_written_back() {
    assert_eq!(
        run(
            "class Node {\n  var n = 0\n}\nstruct Holder {\n  var node: Node = Node()\n  var view: Node {\n    return node\n  }\n}\nlet h = Holder()\nh.view.n = 5\nh.view.n += 1\nprint(h.node.n)"
        ),
        "6\n"
    );
}

#[test]
fn a_part_of_a_get_only_property_cannot_be_assigned() {
    let message = build_error(
        "struct S {\n  var t: (Int, Int) {\n    return (1, 2)\n  }\n}\nfunc main() {\n  var s = S()\n  s.t.0 = 3\n}",
    );
    assert!(message.contains("get-only"), "{message}");
}

#[test]
fn a_read_accessor_yields_the_value_and_runs_its_remaining_code() {
    assert_eq!(
        run(
            "class Log {\n  var text = \"\"\n  var backing = 0\n  var x: Int {\n    _read {\n      text += \"r\"\n      yield backing\n      backing += 1\n    }\n  }\n}\nlet l = Log()\nprint(l.x)\nprint(l.x)\nprint(l.x)\nprint(l.text)"
        ),
        "0\n1\n2\nrrr\n"
    );
}

#[test]
fn a_modify_accessor_runs_its_code_around_the_change() {
    assert_eq!(
        run(
            "class Cell {\n  var log = \"\"\n  var backing = 0\n  var x: Int {\n    get { return backing }\n    _modify {\n      var temp = backing\n      log += \"[current \" + String(temp) + \"]\"\n      yield &temp\n      log += \"[incoming \" + String(temp) + \"]\"\n      if temp >= backing {\n        backing = temp\n      } else {\n        log += \"[rejected]\"\n      }\n    }\n  }\n}\nlet c = Cell()\nc.x += 5\nc.x -= 10\nc.x = 9\nprint(c.x)\nprint(c.log)"
        ),
        "9\n[current 0][incoming 5][current 5][incoming -5][rejected][current 5][incoming 9]\n"
    );
}

#[test]
fn a_computed_variable_at_the_top_level_is_read_and_assigned_like_a_variable() {
    assert_eq!(
        run(
            "var base = 10\nvar twice: Int {\n  get { return base * 2 }\n  set { base = newValue / 2 }\n}\nvar three: Int { return 3 }\nfunc show() {\n  print(twice + three)\n}\nprint(twice)\ntwice = 40\nprint(base)\ntwice += 2\nprint(twice)\nshow()"
        ),
        "20\n20\n42\n45\n"
    );
}

#[test]
fn a_computed_variable_at_the_top_level_may_use_read_and_modify() {
    assert_eq!(
        run(
            "private var backing = 0\nvar x: Int {\n  _read {\n    print(\"read: yielding \" + String(backing))\n    yield backing\n    backing += 1\n  }\n  _modify {\n    var temp = backing\n    print(\"modify: current \" + String(temp))\n    yield &temp\n    print(\"modify: incoming \" + String(temp))\n    if temp >= backing {\n      backing = temp\n    }\n  }\n}\nprint(x)\nprint(x)\nx -= 10\nx += 10\nprint(x)"
        ),
        "read: yielding 0\n0\nread: yielding 1\n1\nmodify: current 2\nmodify: incoming -8\nmodify: current 2\nmodify: incoming 12\nread: yielding 12\n12\n"
    );
}

#[test]
fn a_get_only_computed_variable_cannot_be_assigned() {
    let message = build_error("var three: Int { return 3 }\nthree = 4");
    assert!(message.contains("get-only"), "{message}");
}

#[test]
fn a_member_default_that_is_not_a_literal_needs_a_type_and_labels_stay_in_order() {
    for (source, message) in [
        (
            "struct S {\n  var a = [1]\n}\nfunc main() {\n}",
            "give the member 'a' a type",
        ),
        (
            "struct S {\n  var a = 1\n  var b: Int\n}\nfunc main() {\n  let s = S(b: 1, a: 2)\n}",
            "in the order",
        ),
        (
            "struct S {\n  var a = 1\n  var b: Int\n}\nfunc main() {\n  let s = S()\n}",
            "'b'",
        ),
        (
            "struct S {\n  var a, b = 1\n}\nfunc main() {\n}",
            "one name",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_computed_property_is_read_like_a_member() {
    assert_eq!(
        run(
            "struct Rect {\n  var w: Int\n  var h: Int\n  var area: Int {\n    return w * h\n  }\n  var label: String {\n    get {\n      return \"r\" + String(area)\n    }\n  }\n  func twice() -> Int {\n    return area * 2\n  }\n}\nlet r = Rect(w: 2, h: 3)\nprint(r.area)\nprint(r.label)\nprint(r.twice())"
        ),
        "6\nr6\n12\n"
    );
}

#[test]
fn a_computed_property_with_a_setter_is_assigned_like_a_member() {
    assert_eq!(
        run(
            "struct Temp {\n  var celsius: Int\n  var fahrenheit: Int {\n    get {\n      return celsius * 9 / 5 + 32\n    }\n    set {\n      celsius = (newValue - 32) * 5 / 9\n    }\n  }\n}\nclass Counter {\n  var n: Int = 0\n  var doubled: Int {\n    get { return n * 2 }\n    set(v) { n = v / 2 }\n  }\n  func bump() {\n    doubled += 2\n  }\n}\nvar t = Temp(celsius: 100)\nprint(t.fahrenheit)\nt.fahrenheit = 32\nprint(t.celsius)\nt.fahrenheit += 18\nprint(t.celsius)\nlet c = Counter()\nc.doubled = 10\nc.bump()\nprint(c.n)"
        ),
        "212\n0\n10\n6\n"
    );
}

#[test]
fn a_get_only_property_and_a_constant_owner_reject_assignment() {
    for (source, message) in [
        (
            "struct S {\n  var a: Int\n  var b: Int {\n    return a\n  }\n}\nvar s = S(a: 1)\ns.b = 2",
            "get-only",
        ),
        (
            "struct S {\n  var a: Int\n  var b: Int {\n    get { return a }\n    set { a = newValue }\n  }\n}\nlet s = S(a: 1)\ns.b = 2",
            "constant",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_computed_property_may_belong_to_an_extension_an_enum_or_a_generic_type() {
    assert_eq!(
        run(
            "enum Dir {\n  case up\n  case down\n  var sign: Int {\n    switch self {\n    case .up: return 1\n    case .down: return -1\n    }\n  }\n}\nstruct Box<T> {\n  var v: T\n  var again: [T] {\n    return [v, v]\n  }\n}\nextension Int {\n  var doubled: Int {\n    return self * 2\n  }\n}\nprint(Dir.down.sign)\nprint(Box(v: \"a\").again.count)\nprint(21.doubled)"
        ),
        "-1\n2\n42\n"
    );
}

#[test]
fn a_protocol_requires_a_property_that_a_stored_or_computed_property_satisfies() {
    assert_eq!(
        run(
            "protocol Sized {\n  var size: Int { get }\n  var scale: Int { get set }\n}\nstruct A: Sized {\n  var size: Int\n  var scale: Int\n}\nstruct B: Sized {\n  var n: Int\n  var size: Int {\n    return n * 2\n  }\n  var scale: Int {\n    get { return n }\n    set { n = newValue }\n  }\n}\nclass C: Sized {\n  var size: Int = 7\n  var scale: Int = 1\n}\nfunc grow<T: Sized>(_ t: T) -> Int {\n  var copy = t\n  copy.scale = copy.scale + 10\n  return copy.size + copy.scale\n}\nprint(grow(A(size: 1, scale: 2)))\nprint(grow(B(n: 1)))\nprint(grow(C()))"
        ),
        "13\n33\n18\n"
    );
}

#[test]
fn a_property_requirement_is_read_through_a_protocol_value() {
    assert_eq!(
        run(
            "protocol Sized {\n  var size: Int { get }\n}\nstruct A: Sized {\n  var size: Int\n}\nstruct B: Sized {\n  var size: Int {\n    return 5\n  }\n}\nextension Sized {\n  var twice: Int {\n    return size * 2\n  }\n}\nlet items: [Sized] = [A(size: 3), B()]\nfor i in items {\n  print(i.size)\n}\nprint(A(size: 4).twice)"
        ),
        "3\n5\n8\n"
    );
}

#[test]
fn a_property_requirement_is_checked() {
    for (source, message) in [
        (
            "protocol P {\n  var x: Int { get }\n}\nstruct S: P {\n  var x: String\n}\nfunc main() {\n}",
            "type of the property differs",
        ),
        (
            "protocol P {\n  var x: Int { get set }\n}\nstruct S: P {\n  let x: Int\n}\nfunc main() {\n}",
            "settable",
        ),
        (
            "protocol P {\n  var x: Int { get }\n}\nstruct S: P {\n}\nfunc main() {\n}",
            "missing",
        ),
        (
            "protocol P {\n  var x: Int { get }\n}\nfunc f<T: P>(_ t: T) {\n  var u = t\n  u.x = 1\n}\nfunc main() {\n}",
            "get-only",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn property_observers_run_around_an_assignment() {
    assert_eq!(
        run(
            "struct Meter {\n  var level: Int = 0 {\n    willSet {\n      print(\"will \" + String(level) + \" -> \" + String(newValue))\n    }\n    didSet {\n      print(\"did \" + String(oldValue) + \" -> \" + String(level))\n    }\n  }\n  var log: [Int] = []\n  mutating func bump() {\n    level += 5\n  }\n}\nvar m = Meter()\nm.level = 3\nm.bump()\nprint(m.level)"
        ),
        "will 0 -> 3\ndid 0 -> 3\nwill 3 -> 8\ndid 3 -> 8\n8\n"
    );
}

#[test]
fn an_observer_does_not_run_in_an_initializer_or_for_an_assignment_to_its_own_property() {
    assert_eq!(
        run(
            "class Gauge {\n  var value: Int {\n    didSet(previous) {\n      if value > 10 {\n        value = 10\n      }\n      print(\"was \" + String(previous))\n    }\n  }\n  var changes: Int = 0\n  init(start: Int) {\n    self.value = start\n  }\n}\nlet g = Gauge(start: 4)\ng.value = 50\nprint(g.value)\nprint(g.changes)"
        ),
        "was 4\n10\n0\n"
    );
}

#[test]
fn a_static_computed_property_is_read_and_assigned_through_the_type() {
    assert_eq!(
        run(
            "var store = 5\nstruct Config {\n  static var limit: Int {\n    return store * 2\n  }\n  static var level: Int {\n    get { return store }\n    set { store = newValue }\n  }\n}\nenum Mode {\n  case a\n  static var count: Int {\n    return 1\n  }\n}\nprint(Config.limit)\nConfig.level = 7\nConfig.level += 1\nprint(Config.level)\nprint(Config.limit + Mode.count)\nprint(Mode.a == Mode.a)"
        ),
        "10\n8\n17\ntrue\n"
    );
}

#[test]
fn a_static_computed_property_rejects_assignment_without_a_setter() {
    assert!(
        build_error(
            "struct S {\n  static var n: Int {\n    return 1\n  }\n}\nfunc main() {\n  S.n = 2\n}"
        )
        .contains("get-only")
    );
}

#[test]
fn a_static_stored_property_is_one_variable_shared_by_every_use_of_the_type() {
    assert_eq!(
        run(
            "struct Counter {\n  static var total: Int = 0\n  static let step = 2\n  var id: Int\n  init() {\n    Counter.total += Counter.step\n    id = Counter.total\n  }\n}\nextension Counter {\n  static var names: [String] = []\n  func remember() {\n    Counter.names.append(\"c\" + String(id))\n  }\n}\nlet a = Counter()\nlet b = Counter()\nb.remember()\nprint(a.id)\nprint(b.id)\nprint(Counter.total)\nprint(Counter.names.count)\nCounter.total = 100\nprint(Counter.total)"
        ),
        "2\n4\n4\n1\n100\n"
    );
}

#[test]
fn a_static_stored_property_works_in_a_program_with_only_a_main_function() {
    assert_eq!(
        run(
            "class Registry {\n  static var count = 10\n  static let label = \"reg\"\n}\nenum Level {\n  static var base = 3\n  case low\n}\nfunc main() {\n  Registry.count += 1\n  print(Registry.label + String(Registry.count))\n  print(Level.base)\n}"
        ),
        "reg11\n3\n"
    );
}

#[test]
fn a_static_stored_property_of_a_generic_type_is_rejected() {
    assert!(
        build_error("struct Box<T> {\n  static var n: Int = 0\n  var v: T\n}\nfunc main() {\n}")
            .contains("generic")
    );
}

#[test]
fn a_lazy_property_is_computed_on_first_use_and_kept() {
    assert_eq!(
        run(
            "class C {\n  var base = 2\n  lazy var big: Int = {\n    print(\"computing\")\n    return base * 100\n  }()\n}\nlet c = C()\nprint(\"made\")\nprint(c.big)\nc.base = 5\nprint(c.big)"
        ),
        "made\ncomputing\n200\n200\n"
    );
}

#[test]
fn a_lazy_property_may_be_assigned_before_it_is_read() {
    assert_eq!(
        run(
            "class C {\n  lazy var n: Int = { print(\"never\")\n    return 1 }()\n}\nlet c = C()\nc.n = 9\nprint(c.n)\nc.n += 1\nprint(c.n)"
        ),
        "9\n10\n"
    );
}

#[test]
fn a_lazy_optional_property_stays_nil_once_it_is_set_to_nil() {
    assert_eq!(
        run(
            "class C {\n  lazy var x: Int? = 42\n}\nlet c = C()\nprint(c.x == 42)\nc.x = nil\nprint(c.x == nil)\nlet d = C()\nd.x = nil\nprint(d.x == nil)"
        ),
        "true\ntrue\ntrue\n"
    );
}

#[test]
fn a_lazy_closure_property_can_capture_self_without_a_cycle() {
    assert_eq!(
        run(
            "class C {\n  let name: String\n  init(name: String) { self.name = name }\n  lazy var describe: () -> String = { [unowned self] in return self.name }\n  deinit { print(\"deinit\") }\n}\nvar c: C? = C(name: \"I am a C\")\nprint(c!.describe())\nc = nil"
        ),
        "I am a C\ndeinit\n"
    );
}

#[test]
fn a_lazy_property_of_a_struct_is_read_through_a_variable() {
    assert_eq!(
        run(
            "struct S {\n  var k: Int\n  lazy var twice: Int = k * 2\n}\nvar s = S(k: 4)\nprint(s.twice)\ns.k = 10\nprint(s.twice)"
        ),
        "8\n8\n"
    );
}

#[test]
fn a_lazy_property_needs_a_type_and_an_initial_value() {
    assert!(build_error("class C {\n  lazy var x = 1\n}\nprint(1)").contains("lazy"));
    assert!(build_error("class C {\n  lazy var x: Int\n}\nprint(1)").contains("lazy"));
}

#[test]
fn a_member_default_that_constructs_a_type_takes_that_type() {
    assert_eq!(
        run(
            "class Foo {}\nclass Bar {\n  var foo = Foo()\n}\nstruct Box<T> {\n  var value: T\n}\nstruct Holder {\n  var box = Box<Int>(value: 4)\n}\nlet bar = Bar()\nprint(bar.foo === bar.foo)\nlet h = Holder()\nprint(h.box.value)"
        ),
        "true\n4\n"
    );
}

#[test]
fn a_class_nested_in_a_generic_type_may_have_a_constructed_member() {
    assert_eq!(
        run(
            "class Foo {}\nstruct W<T> {\n  class Bar {\n    var foo = Foo()\n  }\n}\nlet b = W<Int>.Bar()\nprint(b.foo === b.foo)"
        ),
        "true\n"
    );
}

#[test]
fn a_class_property_is_read_and_assigned_on_the_class_like_a_static_one() {
    assert_eq!(
        run(
            "var store = 0\nclass Settings {\n  class var level: Int {\n    get { return store }\n    set { store = newValue }\n  }\n  class var doubled: Int {\n    return store * 2\n  }\n  class var calls = 0\n}\nSettings.level += 10\nSettings.calls += 1\nprint(Settings.level)\nprint(Settings.doubled)\nprint(Settings.calls)"
        ),
        "10\n20\n1\n"
    );
}

#[test]
fn a_top_level_variable_runs_its_observers_on_assignment() {
    assert_eq!(
        run(
            "var log = \"\"\nvar level: Int = 1 {\n  willSet { log += \"w\" + String(newValue) }\n  didSet { log += \"d\" + String(oldValue) }\n}\nvar flag = false\nvar maybe: String? {\n  didSet { flag = true }\n}\nfunc bump() {\n  level += 5\n}\nlevel = 2\nbump()\nprint(log)\nprint(level)\nprint(flag)\nmaybe = \"x\"\nprint(flag)\nprint(maybe!)"
        ),
        "w2d1w7d2\n7\nfalse\ntrue\nx\n"
    );
}

#[test]
fn an_observer_of_a_top_level_variable_may_assign_it_without_running_itself_again() {
    assert_eq!(
        run("var n = 0 {\n  didSet {\n    if n > 3 { n = 3 }\n  }\n}\nn = 10\nprint(n)"),
        "3\n"
    );
}

#[test]
fn a_stored_property_of_a_generic_class_can_be_overridden_with_observers() {
    assert_eq!(
        run(
            "class Base<T> {\n  var value: String = \"\"\n  var item: T\n  init(item: T) {\n    self.item = item\n  }\n}\nclass Derived<T>: Base<String> {\n  override var value: String {\n    didSet(val) {\n      print(\"reached me \" + val + \" \" + value)\n    }\n  }\n}\nlet d = Derived<Int>(item: \"i\")\nd.value = \"foo\"\nlet b: Base<String> = d\nb.value = \"bar\"\nprint(b.value)\nprint(d.item)"
        ),
        "reached me  foo\nreached me foo bar\nbar\ni\n"
    );
}

#[test]
fn a_generic_base_may_override_its_own_property_through_a_generic_subclass() {
    assert_eq!(
        run(
            "class Base<T> {\n  var item: T\n  init(item: T) {\n    self.item = item\n  }\n}\nclass Derived<T>: Base<T> {\n  override var item: T {\n    didSet { print(\"changed\") }\n  }\n}\nlet d = Derived<Int>(item: 1)\nd.item = 2\nprint(d.item)"
        ),
        "changed\n2\n"
    );
}

#[test]
fn a_static_stored_property_is_reached_through_a_subclass() {
    assert_eq!(
        run(
            "class A {}\nclass Holder {\n  static var a = A()\n  static var i = 1010\n  static let j = 2020\n}\nclass Mid: Holder {}\nclass Leaf: Mid {}\nprint(Holder.a === Leaf.a)\nprint(Mid.i == Leaf.i)\nHolder.i = 5\nprint(Leaf.i)\nLeaf.i += 1\nprint(Holder.i)\nprint(Mid.j)"
        ),
        "true\ntrue\n5\n6\n2020\n"
    );
}

#[test]
fn a_generic_subclass_reaches_a_static_property_of_its_superclass() {
    assert_eq!(
        run(
            "class Holder {\n  static var count = 1\n}\nclass Sub<T>: Holder {}\nSub<Int>.count += 4\nprint(Holder.count)"
        ),
        "5\n"
    );
}

#[test]
fn a_static_computed_property_is_reached_through_a_subclass() {
    assert_eq!(
        run(
            "var store = 1\nclass Holder {\n  static var twice: Int {\n    return store * 2\n  }\n  static var level: Int {\n    get { return store }\n    set { store = newValue }\n  }\n}\nclass Sub: Holder {}\nprint(Sub.twice)\nSub.level = 7\nprint(Holder.twice)"
        ),
        "2\n14\n"
    );
}

#[test]
fn a_member_of_the_enclosing_type_shadows_a_top_level_constant_of_the_same_name() {
    assert_eq!(
        run(
            "struct S {\n  var x: Int\n  init() {\n    x = 1\n  }\n  mutating func bump() {\n    x += 2\n  }\n  func read() -> Int {\n    return x\n  }\n}\nlet x = 100\nvar s = S()\ns.bump()\nprint(s.read())\nprint(x)"
        ),
        "3\n100\n"
    );
}

#[test]
fn an_inout_argument_that_is_an_observed_property_runs_its_observers_on_write_back() {
    assert_eq!(
        run(
            "func bump(_ x: inout Int) {\n  x += 1\n}\nstruct S {\n  var x: Int = 0 {\n    willSet { print(\"from \" + String(x) + \" to \" + String(newValue)) }\n    didSet { print(\"got \" + String(x)) }\n  }\n}\nclass C {\n  var x: Int = 0 {\n    didSet { print(\"c \" + String(oldValue) + \" \" + String(x)) }\n  }\n}\nvar s = S()\nbump(&s.x)\nlet c = C()\nbump(&c.x)\nvar total = 0 {\n  didSet { print(\"total \" + String(total)) }\n}\nbump(&total)\nprint(s.x + c.x + total)"
        ),
        "from 0 to 1\ngot 1\nc 0 1\ntotal 1\n3\n"
    );
}

#[test]
fn a_computed_property_of_a_protocol_extension_is_assigned_and_changed_through_a_part() {
    assert_eq!(
        run(
            "protocol Owner {\n}\nstruct Pair {\n  var x: Int\n  var y: Int\n}\nclass Box: Owner {\n  deinit {\n    print(\"gone\")\n  }\n}\nextension Owner {\n  var pair: Pair {\n    nonmutating set {\n      print(\"set \" + String(newValue.x))\n    }\n    get {\n      print(\"get\")\n      return Pair(x: 1, y: 2)\n    }\n  }\n}\nfunc run() {\n  let b = Box()\n  b.pair = Pair(x: 3, y: 4)\n  b.pair.x = 32\n  print(b.pair.y)\n}\nrun()"
        ),
        "set 3\nget\nset 32\nget\n2\ngone\n"
    );
}
