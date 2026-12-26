struct Hasher {
  var state = 17
  mutating func combine<T: Hashable>(_ value: T) {
    state = _combineHash(state, value)
  }
  func finalize() -> Int {
    return state
  }
}
