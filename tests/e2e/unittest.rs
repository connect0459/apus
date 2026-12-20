use super::*;

#[test]
fn a_suite_runs_its_tests_in_order_and_reports_each_one() {
    let source = "import StdlibUnittest\nvar Tests = TestSuite(\"Math\")\nTests.test(\"add\") {\n  expectEqual(3, 1 + 2)\n}\nTests.test(\"flags\") {\n  expectTrue(1 < 2)\n  expectFalse(2 < 1)\n}\nrunAllTests()";
    assert_eq!(
        run(source),
        "[ RUN      ] Math.add\n[       OK ] Math.add\n[ RUN      ] Math.flags\n[       OK ] Math.flags\n"
    );
}

#[test]
fn a_failed_expectation_is_reported_and_stops_the_program_with_an_error() {
    let source = "import StdlibUnittest\nvar Tests = TestSuite(\"Math\")\nTests.test(\"add\") {\n  expectEqual(4, 1 + 2)\n}\nrunAllTests()";
    let (stdout, stderr) = traps::run_failing(source);
    assert!(stdout.contains("check failed: expected 4, actual 3"));
    assert!(stdout.contains("[     FAIL ] Math.add"));
    assert!(stderr.contains("tests failed"));
}

#[test]
fn expectations_compare_optionals_and_check_for_nil() {
    let source = "import StdlibUnittest\nvar Tests = TestSuite(\"Opt\")\nTests.test(\"nil\") {\n  let a: Int? = nil\n  let b: Int? = 5\n  expectNil(a)\n  expectNotNil(b)\n  expectEqual(5, b)\n  expectNotEqual(6, 5)\n}\nrunAllTests()";
    assert_eq!(run(source), "[ RUN      ] Opt.nil\n[       OK ] Opt.nil\n");
}

#[test]
fn a_tracked_instance_that_outlives_its_test_is_a_leak() {
    let source = "import StdlibUnittest\nvar keep: [LifetimeTracked] = []\nvar Tests = TestSuite(\"Leak\")\nTests.test(\"kept\") {\n  keep.append(LifetimeTracked(1))\n}\nrunAllTests()";
    let (stdout, _) = traps::run_failing(source);
    assert!(stdout.contains("1 tracked instance(s) leaked"));
}

#[test]
fn tracked_instances_are_counted_until_they_are_released() {
    let source = "import StdlibUnittest\nvar Tests = TestSuite(\"Count\")\nTests.test(\"scope\") {\n  expectEqual(0, LifetimeTracked.instances)\n  do {\n    let a = LifetimeTracked(7)\n    expectEqual(1, LifetimeTracked.instances)\n    expectEqual(7, a.value)\n  }\n  expectEqual(0, LifetimeTracked.instances)\n}\nrunAllTests()";
    assert_eq!(
        run(source),
        "[ RUN      ] Count.scope\n[       OK ] Count.scope\n"
    );
}
