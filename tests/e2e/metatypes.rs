use super::*;

#[test]
fn a_metatype_prints_the_name_of_its_type() {
    assert_eq!(
        run(
            "struct Box<T> {\n  var v: T\n}\nenum Color {\n  case red\n}\nprint(Int.self)\nprint(Box<Int>.self)\nprint(Color.self)\nprint([Int].self)\nprint([String: Int].self)\nprint((Int, String).self)\nprint(\"\\(String.self) and \\(Bool.self)\")"
        ),
        "Int\nBox<Int>\nColor\nArray<Int>\nDictionary<String, Int>\n(Int, String)\nString and Bool\n"
    );
}

#[test]
fn a_generic_function_infers_its_type_parameter_from_a_metatype() {
    assert_eq!(
        run(
            "func name<T>(_ t: T.Type) -> String {\n  return \"\\(t)\"\n}\nfunc twice<T>(_ t: T.Type, _ x: T) -> [T] {\n  return [x, x]\n}\nprint(name(Int.self))\nprint(name([String].self))\nprint(twice(Int.self, 4).count)"
        ),
        "Int\nArray<String>\n2\n"
    );
}

#[test]
fn an_initializer_is_called_through_a_metatype_of_a_constrained_type_parameter() {
    assert_eq!(
        run(
            "protocol Maker {\n  init()\n  var tag: Int { get }\n}\nstruct A: Maker {\n  init() {}\n  var tag: Int { return 1 }\n}\nclass B: Maker {\n  required init() {}\n  var tag: Int { return 2 }\n}\nfunc make<T: Maker>(_ t: T.Type) -> Int {\n  return t.init().tag\n}\nprint(make(A.self) + make(B.self) * 10)"
        ),
        "21\n"
    );
}

#[test]
fn type_of_gives_the_static_type_of_a_value() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nlet p = P(x: 1)\nlet t = type(of: p)\nprint(t)\nprint(type(of: 3))\nprint(type(of: \"s\"))\nprint(type(of: [1, 2]))\nprint(type(of: (1, true)))"
        ),
        "P\nInt\nString\nArray<Int>\n(Int, Bool)\n"
    );
}

#[test]
fn a_metatype_is_stored_in_a_variable_a_member_and_a_parameter_of_its_own_type() {
    assert_eq!(
        run(
            "struct Holder {\n  var kind: Int.Type\n}\nlet h = Holder(kind: Int.self)\nlet m: Int.Type = h.kind\nfunc show(_ t: Int.Type) {\n  print(t)\n}\nshow(m)\nshow(Int.self)"
        ),
        "Int\nInt\n"
    );
}

#[test]
fn a_metatype_of_one_type_is_not_a_metatype_of_another() {
    let message = build_error("func main() {\n  let m: String.Type = Int.self\n}");
    assert!(message.contains("Type"), "{message}");
}

#[test]
fn a_name_that_is_a_variable_keeps_its_value_under_dot_self() {
    assert_eq!(run("let n = 5\nprint(n.self + 1)"), "6\n");
}

#[test]
fn init_called_on_a_value_that_is_not_a_metatype_is_rejected() {
    let message = build_error("struct S {\n}\nfunc main() {\n  let s = S()\n  let t = s.init()\n}");
    assert!(message.contains("init"), "{message}");
}

#[test]
fn any_type_holds_the_metatype_of_any_type() {
    assert_eq!(
        run(
            "struct P {\n  var x: Int\n}\nlet t: Any.Type = Int.self\nvar u: Any.Type = String.self\nu = P.self\nfunc show(_ t: Any.Type) {\n  print(t)\n}\nfunc erase<T>(_ t: T.Type) -> Any.Type {\n  return t\n}\nprint(t)\nprint(u)\nshow(Bool.self)\nshow([Int].self)\nshow(erase(Character.self))"
        ),
        "Int\nP\nBool\nArray<Int>\nCharacter\n"
    );
}

#[test]
fn type_of_an_existential_gives_the_type_it_holds() {
    assert_eq!(
        run(
            "class Animal {\n}\nclass Dog: Animal {\n}\nstruct P {\n  var x: Int\n}\nlet a: Any = 5\nlet b: Any = Dog()\nlet c: Any = P(x: 1)\nlet d: Animal = Dog()\nprint(type(of: a))\nprint(type(of: b))\nprint(type(of: c))\nprint(type(of: d))"
        ),
        "Int\nDog\nP\nDog\n"
    );
}

#[test]
fn metatypes_are_compared_by_the_type_they_name() {
    assert_eq!(
        run(
            "class Animal {\n}\nclass Dog: Animal {\n}\nlet a: Any = 5\nlet b: Any = Dog()\nprint(type(of: a) == Int.self)\nprint(type(of: a) != String.self)\nprint(type(of: b) == Dog.self)\nprint(type(of: b) == Animal.self)\nlet x: Any.Type = Int.self\nprint(x == type(of: a))"
        ),
        "true\ntrue\ntrue\nfalse\ntrue\n"
    );
}

#[test]
fn an_initializer_is_called_through_the_metatype_of_a_protocol() {
    assert_eq!(
        run(
            "protocol Shape {\n  init(side: Int)\n  func area() -> Int\n}\nstruct Square: Shape {\n  var side: Int\n  init(side: Int) { self.side = side }\n  func area() -> Int { return side * side }\n}\nstruct Tri: Shape {\n  var side: Int\n  init(side: Int) { self.side = side }\n  func area() -> Int { return side * side / 2 }\n}\nclass Circle: Shape {\n  var r: Int\n  required init(side: Int) { r = side }\n  func area() -> Int { return 3 * r * r }\n}\nfunc build(_ kinds: [Shape.Type], _ n: Int) {\n  for k in kinds {\n    print(k)\n    print(k.init(side: n).area())\n  }\n}\nbuild([Square.self, Tri.self, Circle.self], 4)"
        ),
        "Square\n16\nTri\n8\nCircle\n48\n"
    );
}

#[test]
fn any_class_holds_the_metatype_of_a_class() {
    assert_eq!(
        run(
            "class Animal {\n}\nclass Dog: Animal {\n}\nlet a: AnyObject = Dog()\nlet k: AnyClass = Dog.self\nvar j: AnyClass = Animal.self\nprint(type(of: a))\nprint(k)\nprint(j == k)\nj = type(of: a)\nprint(j == k)"
        ),
        "Dog\nDog\nfalse\ntrue\n"
    );
}

#[test]
fn a_value_type_is_not_an_any_object_and_its_metatype_is_not_an_any_class() {
    let value = build_error("func main() {\n  let a: AnyObject = 5\n}");
    assert!(value.contains("AnyObject"), "{value}");
    let meta = build_error("func main() {\n  let k: AnyClass = Int.self\n}");
    assert!(meta.contains("Type"), "{meta}");
}

#[test]
fn the_metatype_of_a_protocol_without_a_matching_initializer_cannot_build_a_value() {
    let message = build_error(
        "protocol Shape {\n  func area() -> Int\n}\nstruct S: Shape {\n  func area() -> Int { return 1 }\n}\nfunc make(_ t: Shape.Type) {\n  let s = t.init()\n}\nfunc main() { }",
    );
    assert!(message.contains("initializer"), "{message}");
}

#[test]
fn a_plain_as_gives_an_expression_the_named_type() {
    assert_eq!(
        run(
            "protocol Shape {\n  func area() -> Int\n}\nstruct Sq: Shape {\n  func area() -> Int { return 4 }\n}\nclass Base {\n}\nclass Derived: Base {\n}\nlet a = 3 as Int\nlet o = 5 as Int?\nlet s = Sq() as Shape\nlet b = Derived() as Base\nlet t = X.self as X.Type\nlet n = (1, 2) as (Int, Int)\nprint(a)\nprint(o!)\nprint(s.area())\nprint(b is Derived)\nprint(t)\nprint(n.1)\nstruct X {\n}"
        ),
        "3\n5\n4\ntrue\nX\n2\n"
    );
}

#[test]
fn a_plain_as_rejects_a_type_the_expression_does_not_convert_to() {
    let message = build_error("func main() {\n  let s = 1 as String\n}");
    assert!(message.contains("String"), "{message}");
}

#[test]
fn a_plain_as_lets_a_literal_take_the_named_type() {
    assert_eq!(
        run("let xs = [] as [Int]\nprint(xs.count)\nprint(nil as Int? == nil)"),
        "0\ntrue\n"
    );
}

#[test]
fn a_function_held_in_any_is_cast_back_to_its_function_type() {
    let source = "func main() {\n  let a: Any = { (x: Int) -> Int in x + 1 }\n  let f = a as! (Int) -> Int\n  print(f(4))\n}";
    assert_eq!(run(source), "5\n");
}

#[test]
fn a_function_held_in_any_does_not_cast_to_another_function_type() {
    let source = "func main() {\n  let a: Any = { (x: Int) -> Int in x + 1 }\n  print((a as? (String) -> Int) == nil)\n  print((a as? (Int) -> Int) == nil)\n}";
    assert_eq!(run(source), "true\nfalse\n");
}

#[test]
fn a_tuple_type_in_parentheses_is_a_cast_target() {
    let source = "func main() {\n  let a: Any = { (x: (Int, Int)) -> Int in x.0 + x.1 }\n  let f = a as! ((Int, Int)) -> Int\n  print(f((1, 2)))\n}";
    assert_eq!(run(source), "3\n");
}

#[test]
fn an_unsafe_bit_cast_to_a_type_parameter_keeps_the_value() {
    let source = "func make<T>(_ t: T.Type) -> T {\n  return unsafeBitCast((8, 9), to: T.self)\n}\nfunc main() {\n  print(make((Int, Int).self))\n}";
    assert_eq!(run(source), "(8, 9)\n");
}

#[test]
fn an_unsafe_bit_cast_between_unrelated_types_is_rejected() {
    let source = "func main() {\n  print(unsafeBitCast(1, to: String.self))\n}";
    assert!(build_error(source).contains("unsafeBitCast cannot change"));
}
