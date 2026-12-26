use super::*;

#[test]
fn a_subclass_inherits_the_members_of_its_superclass() {
    let source = format!(
        "{SHAPES}func main() {{\n  let s = Square(sides: 4, length: 3)\n  print(s.sides)\n  print(s.length)\n  s.sides = 5\n  print(s.sides)\n}}"
    );
    assert_eq!(run(&source), "4\n3\n5\n");
}

#[test]
fn a_subclass_instance_can_be_used_where_its_superclass_is_expected() {
    let source = format!(
        "{SHAPES}func sidesOf(_ s: Shape) -> Int {{ return s.sides }}\nfunc make() -> Shape {{ return Square(sides: 4, length: 1) }}\n\
         func main() {{\n  let a: Shape = Square(sides: 4, length: 3)\n  print(sidesOf(a))\n  print(sidesOf(Square(sides: 7, length: 1)))\n  print(make().sides)\n}}"
    );
    assert_eq!(run(&source), "4\n7\n4\n");
}

#[test]
fn a_superclass_instance_cannot_be_used_where_a_subclass_is_expected() {
    let source = format!("{SHAPES}func main() {{\n  let s: Square = Shape(sides: 4)\n}}");
    assert!(build_error(&source).contains("expected Square"));
}

#[test]
fn identity_compares_an_instance_with_its_superclass_reference() {
    let source = format!(
        "{SHAPES}func main() {{\n  let s = Square(sides: 4, length: 3)\n  let a: Shape = s\n  print(a === s)\n  print(s === a)\n  print(a !== Shape(sides: 4))\n}}"
    );
    assert_eq!(run(&source), "true\ntrue\ntrue\n");
}

#[test]
fn a_class_with_several_levels_of_inheritance_inherits_every_member() {
    let source = format!(
        "{SHAPES}class Cube: Square {{\n  var depth: Int\n}}\n\
         func sidesOf(_ s: Shape) -> Int {{ return s.sides }}\n\
         func main() {{\n  let c = Cube(sides: 4, length: 2, depth: 9)\n  print(c.depth)\n  print(c.length)\n  print(sidesOf(c))\n}}"
    );
    assert_eq!(run(&source), "9\n2\n4\n");
}

#[test]
fn unrelated_classes_are_not_interchangeable() {
    let source = format!(
        "{SHAPES}class Other {{ var n: Int }}\nfunc main() {{\n  let s: Shape = Other(n: 1)\n}}"
    );
    assert!(build_error(&source).contains("expected Shape"));
}

#[test]
fn a_superclass_must_exist() {
    let source = "class B: Missing { var y: Int }\nfunc main() { }";
    assert!(build_error(source).contains("Missing"));
}

#[test]
fn a_superclass_must_be_a_class() {
    let source = "struct S { var x: Int }\nclass B: S { var y: Int }\nfunc main() { }";
    assert!(build_error(source).contains("not a class"));
}

#[test]
fn a_class_cannot_inherit_from_itself_directly_or_not() {
    let direct = "class A: A { var x: Int }\nfunc main() { }";
    assert!(build_error(direct).contains("inherit"));
    let indirect = "class A: B { var x: Int }\nclass B: A { var y: Int }\nfunc main() { }";
    assert!(build_error(indirect).contains("inherit"));
}

#[test]
fn a_subclass_cannot_redeclare_an_inherited_member() {
    let source = "class A { var x: Int }\nclass B: A { var x: Int }\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

pub(super) const ANIMALS: &str = "class Animal {\n  var legs: Int\n  func sound() -> Int { return 1 }\n  func describe() -> Int { return self.sound() * 100 + legs }\n}\n\
class Dog: Animal {\n  override func sound() -> Int { return 2 }\n}\n\
class Puppy: Dog {\n  override func sound() -> Int { return super.sound() + 10 }\n}\n\
class Fish: Animal {\n  var fins: Int\n}\n";

#[test]
fn a_subclass_inherits_the_methods_of_its_superclass() {
    let source = format!(
        "{ANIMALS}func main() {{\n  let f = Fish(legs: 0, fins: 3)\n  print(f.sound())\n  print(f.describe())\n}}"
    );
    assert_eq!(run(&source), "1\n100\n");
}

#[test]
fn an_override_replaces_the_method_for_instances_of_the_subclass() {
    let source = format!("{ANIMALS}func main() {{\n  let d = Dog(legs: 4)\n  print(d.sound())\n}}");
    assert_eq!(run(&source), "2\n");
}

#[test]
fn a_call_through_the_superclass_type_runs_the_override_of_the_actual_class() {
    let source = format!(
        "{ANIMALS}func sound(of a: Animal) -> Int {{ return a.sound() }}\n\
         func main() {{\n  print(sound(of: Animal(legs: 4)))\n  print(sound(of: Dog(legs: 4)))\n  print(sound(of: Puppy(legs: 4)))\n  print(sound(of: Fish(legs: 0, fins: 1)))\n}}"
    );
    assert_eq!(run(&source), "1\n2\n12\n1\n");
}

#[test]
fn an_inherited_method_dispatches_on_self_to_the_override() {
    let source = format!(
        "{ANIMALS}func main() {{\n  print(Animal(legs: 4).describe())\n  print(Dog(legs: 4).describe())\n  print(Puppy(legs: 3).describe())\n}}"
    );
    assert_eq!(run(&source), "104\n204\n1203\n");
}

#[test]
fn super_calls_the_method_of_the_superclass_without_dispatching() {
    let source = format!("{ANIMALS}func main() {{\n  print(Puppy(legs: 4).sound())\n}}");
    assert_eq!(run(&source), "12\n");
}

#[test]
fn an_override_may_take_arguments_and_return_a_bool() {
    let source = "class A {\n  func fits(_ n: Int, limit: Int) -> Bool { return n < limit }\n}\n\
         class B: A {\n  override func fits(_ n: Int, limit: Int) -> Bool { return n <= limit }\n}\n\
         func check(_ a: A) -> Bool { return a.fits(5, limit: 5) }\n\
         func main() {\n  print(check(A()))\n  print(check(B()))\n}";
    assert_eq!(run(source), "false\ntrue\n");
}

#[test]
fn an_override_that_returns_nothing_runs_for_its_side_effects() {
    let source = "class Counter {\n  var n: Int\n  func bump() { self.n += 1 }\n}\n\
         class Double: Counter {\n  override func bump() { self.n += 2 }\n}\n\
         func twice(_ c: Counter) {\n  c.bump()\n  c.bump()\n}\n\
         func main() {\n  let a = Counter(n: 0)\n  let b = Double(n: 0)\n  twice(a)\n  twice(b)\n  print(a.n)\n  print(b.n)\n}";
    assert_eq!(run(source), "2\n4\n");
}

#[test]
fn an_override_without_an_overridden_method_is_rejected() {
    let source =
        "class A { var x: Int }\nclass B: A {\n  override func f() { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("override"));
}

#[test]
fn a_method_that_hides_an_inherited_one_must_say_override() {
    let source = "class A {\n  func f() { }\n}\nclass B: A {\n  func f() { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("override"));
}

#[test]
fn an_override_must_keep_the_signature() {
    let source = "class A {\n  func f() -> Int { return 1 }\n}\nclass B: A {\n  override func f() -> Bool { return true }\n}\nfunc main() { }";
    assert!(build_error(source).contains("signature"));
}

#[test]
fn override_is_rejected_outside_a_class() {
    let source = "struct S {\n  var x: Int\n  override func f() { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("class"));
}

#[test]
fn super_is_rejected_in_a_class_without_a_superclass() {
    let source = "class A {\n  func f() { super.f() }\n}\nfunc main() { }";
    assert!(build_error(source).contains("super"));
}

#[test]
fn super_must_name_a_method_of_the_superclass() {
    let source = "class A {\n  func f() { }\n}\nclass B: A {\n  override func f() { super.g() }\n}\nfunc main() { }";
    assert!(build_error(source).contains("g"));
}

#[test]
fn super_is_rejected_outside_a_method() {
    let source = "class A {\n  func f() { }\n}\nfunc g() { super.f() }\nfunc main() { }";
    assert!(build_error(source).contains("super"));
}

#[test]
fn an_override_may_return_a_struct() {
    let source = "struct P { var x: Int\n var y: Int }\n\
         class A {\n  func at() -> P { return P(x: 1, y: 2) }\n}\n\
         class B: A {\n  override func at() -> P { return P(x: 3, y: 4) }\n}\n\
         func sum(_ a: A) -> Int {\n  let p = a.at()\n  return p.x + p.y\n}\n\
         func main() {\n  print(sum(A()))\n  print(sum(B()))\n}";
    assert_eq!(run(source), "3\n7\n");
}

pub(super) const VEHICLES: &str = "class Vehicle {\n  var wheels: Int\n  var name: Int\n  init(wheels: Int) {\n    self.wheels = wheels\n    self.name = wheels * 10\n  }\n  func kind() -> Int { return 1 }\n}\n\
class Car: Vehicle {\n  var doors: Int\n  init(doors: Int) {\n    self.doors = doors\n    super.init(wheels: 4)\n  }\n  override func kind() -> Int { return 2 }\n}\n";

#[test]
fn a_subclass_initializer_sets_its_members_then_calls_super_init() {
    let source = format!(
        "{VEHICLES}func main() {{\n  let c = Car(doors: 3)\n  print(c.doors)\n  print(c.wheels)\n  print(c.name)\n}}"
    );
    assert_eq!(run(&source), "3\n4\n40\n");
}

#[test]
fn an_instance_built_by_a_subclass_initializer_dispatches_as_the_subclass() {
    let source = format!(
        "{VEHICLES}func kind(of v: Vehicle) -> Int {{ return v.kind() }}\n\
         func main() {{\n  print(kind(of: Car(doors: 3)))\n  print(kind(of: Vehicle(wheels: 2)))\n}}"
    );
    assert_eq!(run(&source), "2\n1\n");
}

#[test]
fn super_init_may_use_the_memberwise_initializer_of_the_superclass() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  var y: Int\n  init(y: Int) {\n    self.y = y\n    super.init(x: y + 1)\n  }\n}\n\
         func main() {\n  let b = B(y: 1)\n  print(b.x)\n  print(b.y)\n}";
    assert_eq!(run(source), "2\n1\n");
}

#[test]
fn a_subclass_that_adds_no_members_may_start_with_super_init() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  init() { super.init(x: 9) }\n}\n\
         func main() {\n  print(B().x)\n}";
    assert_eq!(run(source), "9\n");
}

#[test]
fn a_subclass_initializer_may_use_self_after_super_init() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  var y: Int\n  init(y: Int) {\n    self.y = y\n    super.init(x: 1)\n    self.x += self.y\n    print(self.x)\n  }\n}\n\
         func main() {\n  let b = B(y: 5)\n  print(b.x)\n}";
    assert_eq!(run(source), "6\n6\n");
}

#[test]
fn a_subclass_initializer_must_call_super_init() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  var y: Int\n  init(y: Int) { self.y = y }\n}\nfunc main() { }";
    assert!(build_error(source).contains("super.init"));
}

#[test]
fn super_init_cannot_come_before_the_members_are_set() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  var y: Int\n  init(y: Int) {\n    super.init(x: 1)\n    self.y = y\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("super.init"));
}

#[test]
fn self_cannot_be_used_before_super_init() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  var y: Int\n  init(y: Int) {\n    self.y = y\n    print(self.y)\n    super.init(x: 1)\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("super.init"));
}

#[test]
fn an_inherited_member_cannot_be_set_before_super_init() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  var y: Int\n  init(y: Int) {\n    self.y = y\n    self.x = 1\n    super.init(x: 2)\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("self"));
}

#[test]
fn an_initializer_cannot_return_before_super_init() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  init() {\n    return\n    super.init(x: 1)\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("super.init"));
}

#[test]
fn super_init_cannot_be_called_twice() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  init() {\n    super.init(x: 1)\n    super.init(x: 2)\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("twice"));
}

#[test]
fn super_init_is_rejected_outside_an_initializer() {
    let source = "class A {\n  var x: Int\n}\nclass B: A {\n  func f() { super.init(x: 1) }\n}\nfunc main() { }";
    assert!(build_error(source).contains("initializer"));
}

#[test]
fn super_init_is_rejected_in_a_class_without_a_superclass() {
    let source = "class A {\n  var x: Int\n  init() {\n    self.x = 1\n    super.init()\n  }\n}\nfunc main() { }";
    assert!(build_error(source).contains("super"));
}

#[test]
fn a_subclass_of_a_class_with_an_initializer_must_declare_its_own() {
    let source = format!(
        "{VEHICLES}class Truck: Vehicle {{\n  var load: Int\n}}\nfunc main() {{\n  let t = Truck(wheels: 6, name: 1, load: 2)\n}}"
    );
    assert!(build_error(&source).contains("initializer"));
}

#[test]
fn a_class_may_declare_a_deinitializer() {
    let source =
        "class Node {\n  var v: Int\n  deinit { print(self.v) }\n}\nfunc main() { print(1) }";
    assert_eq!(run(source), "1\n");
}

#[test]
fn a_deinitializer_may_use_members_without_writing_self() {
    let source = "class Node {\n  var v: Int\n  deinit { print(v) }\n}\nfunc main() { }";
    assert_eq!(run(source), "");
}

#[test]
fn a_struct_cannot_declare_a_deinitializer() {
    let source = "struct S {\n  var v: Int\n  deinit { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("class"));
}

#[test]
fn an_enum_cannot_declare_a_deinitializer() {
    let source = "enum E {\n  case a\n  deinit { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("class"));
}

#[test]
fn a_class_cannot_declare_two_deinitializers() {
    let source = "class A {\n  var v: Int\n  deinit { }\n  deinit { }\n}\nfunc main() { }";
    assert!(build_error(source).contains("duplicate"));
}

#[test]
fn a_subclass_deinitializer_is_not_an_override() {
    let source =
        "class A {\n  var v: Int\n  deinit { }\n}\nclass B: A {\n  deinit { }\n}\nfunc main() { }";
    assert_eq!(run(source), "");
}

#[test]
fn deinit_outside_a_type_is_rejected_at_the_top_level() {
    assert!(build_error("deinit { }\nfunc main() { }").contains("top level"));
}

#[test]
fn an_initializer_may_override_one_of_the_superclass() {
    assert_eq!(
        run(
            "class A {\n  var x: Int\n  init() {\n    self.x = 1\n  }\n  init(x: Int) {\n    self.x = x\n  }\n}\nclass B: A {\n  var y: Int\n  override init() {\n    self.y = 2\n    super.init()\n  }\n  override init(x: Int) {\n    self.y = x + 10\n    super.init(x: x)\n  }\n}\nlet a = B()\nlet b = B(x: 5)\nprint(a.x)\nprint(a.y)\nprint(b.x)\nprint(b.y)"
        ),
        "1\n2\n5\n15\n"
    );
}

#[test]
fn an_initializer_may_override_the_one_a_superclass_without_initializers_has() {
    assert_eq!(
        run(
            "class A {\n  var x = 7\n}\nclass B: A {\n  var y: Int\n  override init() {\n    self.y = 2\n    super.init()\n  }\n}\nclass C: B {\n  override init() {\n    super.init()\n  }\n}\nlet c = C()\nprint(c.x + c.y)"
        ),
        "9\n"
    );
}

#[test]
fn an_overriding_initializer_that_matches_no_initializer_of_the_superclass_is_rejected() {
    for (source, message) in [
        (
            "class A {\n  var x: Int\n  init(x: Int) {\n    self.x = x\n  }\n}\nclass B: A {\n  override init(y: Int) {\n    super.init(x: y)\n  }\n}\nfunc main() {\n}",
            "no initializer",
        ),
        (
            "class A {\n  var x: Int\n  init(x: Int) {\n    self.x = x\n  }\n}\nclass B: A {\n  override init(x: String) {\n    super.init(x: 1)\n  }\n}\nfunc main() {\n}",
            "no initializer",
        ),
        (
            "class A {\n  var x = 1\n}\nclass B: A {\n  override init(x: Int) {\n    super.init()\n  }\n}\nfunc main() {\n}",
            "no initializer",
        ),
        (
            "class A {\n  var x: Int\n  override init() {\n    self.x = 1\n  }\n}\nfunc main() {\n}",
            "no superclass",
        ),
        (
            "struct S {\n  var x: Int\n  override init() {\n    self.x = 1\n  }\n}\nfunc main() {\n}",
            "applies only to",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_generic_function_builds_a_value_through_an_initializer_requirement() {
    assert_eq!(
        run(
            "protocol Make {\n  init()\n  init(n: Int)\n  func value() -> Int\n}\nstruct S: Make {\n  var x: Int\n  init() {\n    x = 5\n  }\n  init(n: Int) {\n    x = n\n  }\n  func value() -> Int {\n    return x\n  }\n}\nclass C: Make {\n  var v: Int\n  init() {\n    v = 6\n  }\n  init(n: Int) {\n    v = n * 2\n  }\n  func value() -> Int {\n    return v\n  }\n}\nenum E: Make {\n  case a\n  init() {\n    self = .a\n  }\n  init(n: Int) {\n    self = .a\n  }\n  func value() -> Int {\n    return 7\n  }\n}\nfunc fresh<T: Make>(_ t: T) -> Int {\n  return T().value()\n}\nfunc sized<T: Make>(_ t: T) -> Int {\n  let made = T(n: 4)\n  return made.value()\n}\nprint(fresh(S()))\nprint(fresh(C()))\nprint(fresh(E.a))\nprint(sized(S()))\nprint(sized(C()))\nprint(sized(E.a))"
        ),
        "5\n6\n7\n4\n8\n7\n"
    );
}

#[test]
fn an_initializer_requirement_is_met_through_protocol_inheritance_and_a_generic_type() {
    assert_eq!(
        run(
            "protocol Make {\n  init()\n}\nprotocol Named: Make {\n  func name() -> String\n}\nstruct Box<T>: Make {\n  var count = 0\n  init() {\n    count = 3\n  }\n}\nstruct N: Named {\n  init() {\n  }\n  func name() -> String {\n    return \"n\"\n  }\n}\nfunc build<T: Named>(_ t: T) -> String {\n  return T().name()\n}\nfunc count<T: Make>(_ t: T) -> Bool {\n  let x = T()\n  return true\n}\nprint(build(N()))\nprint(count(Box<Int>()))\nprint(Box<String>().count)"
        ),
        "n\ntrue\n3\n"
    );
}

#[test]
fn an_initializer_requirement_that_a_conforming_type_lacks_is_rejected() {
    for (source, message) in [
        (
            "protocol P {\n  init()\n}\nstruct S: P {\n  var x = 1\n  init(n: Int) {\n    x = n\n  }\n}\nfunc main() {\n}",
            "does not implement the requirement",
        ),
        (
            "protocol P {\n  init(n: Int)\n}\nstruct S: P {\n  var x = 1\n  init(n: String) {\n  }\n}\nfunc main() {\n}",
            "does not implement the requirement",
        ),
        (
            "protocol P {\n  init()\n}\nclass C: P {\n  var x = 1\n}\nfunc main() {\n}",
            "does not implement the requirement",
        ),
    ] {
        assert!(build_error(source).contains(message), "{source}");
    }
}

#[test]
fn a_type_parameter_without_a_matching_initializer_requirement_cannot_be_built() {
    for source in [
        "func make<T>(_ t: T) -> T {\n  return T()\n}\nfunc main() {\n}",
        "protocol P {\n  init(n: Int)\n}\nfunc make<T: P>(_ t: T) -> T {\n  return T()\n}\nfunc main() {\n}",
        "protocol P {\n  init(n: Int)\n}\nfunc make<T: P>(_ t: T) -> T {\n  return T(m: 1)\n}\nfunc main() {\n}",
        "protocol P {\n  init(n: Int)\n}\nfunc make<T: P>(_ t: T) -> T {\n  return T(n: true)\n}\nfunc main() {\n}",
    ] {
        let message = build_error(source);
        assert!(
            message.contains("initializer requirement") || message.contains("expected"),
            "{source}: {message}"
        );
    }
}

#[test]
fn an_initializer_calls_super_init_by_itself_when_the_superclass_has_one_without_arguments() {
    assert_eq!(
        run(
            "class A {\n  var x: Int\n  init() { x = 7\n    print(\"A\") }\n}\nclass B: A {\n  var y: Int\n  init(y: Int) { self.y = y\n    print(\"B\") }\n}\nlet b = B(y: 2)\nprint(b.x + b.y)"
        ),
        "B\nA\n9\n"
    );
}

#[test]
fn an_empty_initializer_of_a_subclass_of_a_class_without_members_needs_no_super_init() {
    assert_eq!(
        run(
            "class A {}\nclass B: A {\n  override init() { }\n}\nclass C: B {\n  var n: Int\n  override init() { n = 3 }\n}\nprint(C().n)"
        ),
        "3\n"
    );
}

#[test]
fn an_explicit_super_init_is_not_repeated() {
    assert_eq!(
        run(
            "class A {\n  init() { print(\"A\") }\n}\nclass B: A {\n  var y: Int\n  init(y: Int) { self.y = y\n    super.init()\n    print(\"B\") }\n}\nlet b = B(y: 1)"
        ),
        "A\nB\n"
    );
}

#[test]
fn a_superclass_initializer_with_arguments_is_not_called_by_itself() {
    assert!(
        build_error("class A {\n  var x: Int\n  init(x: Int) { self.x = x }\n}\nclass B: A {\n  var y: Int\n  init() { y = 1 }\n}\nprint(1)")
            .contains("super.init")
    );
}

#[test]
fn a_subclass_without_an_initializer_uses_the_defaults_of_inherited_members() {
    assert_eq!(
        run(
            "class Base {\n  var a: Int = 1\n  var b = 2\n}\nclass D: Base {\n  var c = 3\n}\nlet d = D()\nprint(d.a, d.b, d.c)\nlet e = D(b: 20, c: 30)\nprint(e.a, e.b, e.c)"
        ),
        "1 2 3\n1 20 30\n"
    );
}

#[test]
fn the_memberwise_initializer_of_a_subclass_asks_for_inherited_members_without_a_default() {
    assert_eq!(
        run(
            "class Base {\n  var a: Int = 1\n  var z: Int\n}\nclass D: Base {\n  var c = 3\n}\nlet d = D(z: 4)\nprint(d.a, d.z, d.c)"
        ),
        "1 4 3\n"
    );
    let message = build_error(
        "class Base {\n  var a: Int = 1\n  var z: Int\n}\nclass D: Base {\n  var c = 3\n}\nlet d = D()",
    );
    assert!(message.contains("'z'"), "{message}");
}

#[test]
fn a_generic_subclass_of_a_concrete_base_uses_the_inherited_defaults() {
    assert_eq!(
        run(
            "class Base<T> {\n  var value: String = \"\"\n}\nclass Derived<T>: Base<String> {\n  override var value: String {\n    didSet(val) {\n      print(\"reached me \" + val)\n    }\n  }\n}\nlet d = Derived<Int>()\nd.value = \"foo\"\nprint(d.value)"
        ),
        "reached me \nfoo\n"
    );
}

#[test]
fn a_class_method_is_inherited_and_may_be_overridden_in_either_modifier_order() {
    assert_eq!(
        run(
            "class B {\n  class func name() -> String { return \"B\" }\n  class var rank: Int { return 1 }\n}\nclass C: B {}\nclass D: B {\n  override class func name() -> String { return \"D\" }\n  class override var rank: Int { return 2 }\n}\nprint(B.name(), C.name(), D.name())\nprint(B.rank, C.rank, D.rank)"
        ),
        "B B D\n1 1 2\n"
    );
}
