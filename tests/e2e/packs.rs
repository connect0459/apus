use super::*;

#[test]
fn a_loop_over_a_parameter_pack_visits_every_argument_with_its_own_type() {
    assert_eq!(
        run(
            "func show<each T>(_ values: repeat each T) {\n  for value in repeat each values {\n    print(value)\n  }\n}\nshow(1, \"two\", true)\nshow()\nshow(4)"
        ),
        "1\ntwo\ntrue\n4\n"
    );
}

#[test]
fn continue_and_break_work_in_a_loop_over_a_pack() {
    assert_eq!(
        run(
            "func pick<each T: Equatable>(_ values: repeat each T, skip: Int) {\n  var seen = 0\n  for value in repeat each values {\n    seen += 1\n    if seen == skip { continue }\n    if seen > skip + 1 { break }\n    print(value)\n  }\n}\npick(1, \"b\", 3, 4, skip: 2)"
        ),
        "1\n3\n"
    );
}

#[test]
fn every_value_of_a_pack_must_conform_to_the_bound_of_the_pack() {
    let message =
        build_error("func f<each T: Equatable>(_ v: repeat each T) {}\nstruct S {}\nf(1, S())");
    assert!(message.contains("does not conform"), "{message}");
}

#[test]
fn a_loop_over_values_that_are_not_a_pack_is_rejected() {
    let message = build_error("func f(_ v: Int) { for x in repeat each v {} }\nf(1)");
    assert!(message.contains("parameter pack"), "{message}");
}

#[test]
fn a_pack_holds_a_limited_number_of_values() {
    let message =
        build_error("func f<each T>(_ v: repeat each T) {}\nf(1, 2, 3, 4, 5, 6, 7, 8, 9)");
    assert!(message.contains("at most"), "{message}");
}

#[test]
fn a_type_cannot_declare_a_parameter_pack_yet() {
    let message = build_error("struct S<each T> {}\nprint(1)");
    assert!(message.contains("only supported on functions"), "{message}");
}

#[test]
fn a_loop_over_a_pack_works_with_classes_and_nested_loops() {
    assert_eq!(
        run(
            "class C {\n  let n: Int\n  init(_ n: Int) { self.n = n }\n  deinit { print(\"drop\", n) }\n}\nfunc f<each T, each U>(_ a: repeat each T, with b: repeat each U) {\n  for x in repeat each a {\n    for y in repeat each b {\n      print(x, y)\n    }\n  }\n}\nfunc g() {\n  f(1, \"a\", with: true, 2)\n}\nfunc h<each T>(_ v: repeat each T) {\n  for x in repeat each v { let held = x\n    print(\"seen\") }\n}\ng()\nh(C(1), C(2))"
        ),
        "1 true\n1 2\na true\na 2\nseen\nseen\ndrop 1\ndrop 2\n"
    );
}

#[test]
fn a_closure_can_capture_the_value_and_the_locals_of_a_loop_over_a_pack() {
    assert_eq!(
        run(
            "func f<each T>(_ v: repeat each T) {\n  var seen = 0\n  for x in repeat each v {\n    seen += 1\n    let held = x\n    let show = { print(seen, x, held) }\n    show()\n  }\n}\nf(1, \"a\", true)"
        ),
        "1 1 1\n2 a a\n3 true true\n"
    );
}
