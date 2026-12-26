final class _TestState {
  static var failures = 0
  static var suites: [TestSuite]? = nil
  static var instances = 0
}

final class TestSuite {
  var name: String
  var names: [String]
  var bodies: [() -> Void]
  init(_ name: String) {
    self.name = name
    self.names = []
    self.bodies = []
    if _TestState.suites == nil { _TestState.suites = [] }
    _TestState.suites!.append(self)
  }
  func test(_ name: String, _ body: () -> Void) {
    names.append(name)
    bodies.append(body)
  }
}

final class LifetimeTracked: Equatable {
  var value: Int
  var identity: Int
  init(_ value: Int, identity: Int = 0) {
    self.value = value
    self.identity = identity
    _TestState.instances += 1
  }
  deinit {
    _TestState.instances -= 1
  }
  static var instances: Int {
    return _TestState.instances
  }
}

func ==(a: LifetimeTracked, b: LifetimeTracked) -> Bool {
  return a.value == b.value
}

func _testFail(_ text: String) {
  _TestState.failures += 1
  print("check failed: " + text)
}

func expectEqual<T: Equatable>(_ expected: T, _ actual: T, _ message: String = "") {
  if !(expected == actual) {
    _testFail("expected \(expected), actual \(actual) \(message)")
  }
}

func expectEqual<T: Equatable>(_ expected: T, _ actual: T?, _ message: String = "") {
  if actual == nil || !(expected == actual!) {
    _testFail("expected \(expected), actual \(String(describing: actual)) \(message)")
  }
}

func expectNotEqual<T: Equatable>(_ unexpected: T, _ actual: T, _ message: String = "") {
  if unexpected == actual {
    _testFail("unexpected \(actual) \(message)")
  }
}

func checkHashable<T: Hashable>(_ instances: [T], equalityOracle: (Int, Int) -> Bool) {
  var i = 0
  while i < instances.count {
    var j = 0
    while j < instances.count {
      checkHashable(expectedEqual: equalityOracle(i, j), instances[i], instances[j])
      j += 1
    }
    i += 1
  }
}

func checkHashable<T: Hashable>(expectedEqual: Bool, _ first: T, _ second: T) {
  if (first == second) != expectedEqual {
    _testFail("expected equality \(expectedEqual)")
  }
  if expectedEqual && first.hashValue != second.hashValue {
    _testFail("equal values have different hash values")
  }
}

func expectTrue(_ condition: Bool, _ message: String = "") {
  if !condition { _testFail("expected true \(message)") }
}

func expectFalse(_ condition: Bool, _ message: String = "") {
  if condition { _testFail("expected false \(message)") }
}

func expectNil<T>(_ value: T?, _ message: String = "") {
  if let _ = value { _testFail("expected nil \(message)") }
}

func expectNotNil<T>(_ value: T?, _ message: String = "") {
  if value == nil { _testFail("expected a value \(message)") }
}

func expectUnreachable(_ message: String = "") {
  _testFail("reached unreachable code \(message)")
}

func runAllTests() {
  for suite in _TestState.suites ?? [] {
    var i = 0
    while i < suite.names.count {
      let label = suite.name + "." + suite.names[i]
      print("[ RUN      ] " + label)
      let before = _TestState.failures
      let body = suite.bodies[i]
      body()
      if _TestState.instances != 0 {
        _testFail("\(_TestState.instances) tracked instance(s) leaked")
        _TestState.instances = 0
      }
      if before == _TestState.failures {
        print("[       OK ] " + label)
      } else {
        print("[     FAIL ] " + label)
      }
      i += 1
    }
  }
  if _TestState.failures > 0 {
    print("\(_TestState.failures) check(s) failed")
    fatalError("tests failed")
  }
}
