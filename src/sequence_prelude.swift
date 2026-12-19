protocol IteratorProtocol {
  associatedtype Element
  mutating func next() -> Element?
}
class AnyIterator {
  func next() -> Any? {
    return nil
  }
}
final class ErasedIterator<I: IteratorProtocol>: AnyIterator {
  var it: I
  init(_ it: I) {
    self.it = it
  }
  override func next() -> Any? {
    var local = it
    let x = local.next()
    it = local
    if let y = x { return y }
    return nil
  }
}
protocol Sequence {
  associatedtype Iterator: IteratorProtocol
  func makeIterator() -> Iterator
  func _anyIterator() -> AnyIterator
}
extension Sequence {
  func _anyIterator() -> AnyIterator {
    return ErasedIterator(makeIterator())
  }
}
protocol Collection: Sequence {}
struct IndexingIterator<Element>: IteratorProtocol {
  var items: [Element]
  var index: Int
  mutating func next() -> Element? {
    if index >= items.count { return nil }
    index += 1
    return items[index - 1]
  }
}
extension Array: Collection {
  typealias Iterator = IndexingIterator<Element>
  func makeIterator() -> IndexingIterator<Element> {
    return IndexingIterator(items: self, index: 0)
  }
}
extension Set: Collection {
  typealias Iterator = IndexingIterator<Element>
  func makeIterator() -> IndexingIterator<Element> {
    var items = [Element]()
    for x in self { items.append(x) }
    return IndexingIterator(items: items, index: 0)
  }
}
extension Dictionary: Collection {
  typealias Iterator = IndexingIterator<(Key, Value)>
  func makeIterator() -> IndexingIterator<(Key, Value)> {
    var items = [(Key, Value)]()
    for (k, v) in self { items.append((k, v)) }
    return IndexingIterator(items: items, index: 0)
  }
}
struct RangeIterator: IteratorProtocol {
  var current: Int
  var end: Int
  mutating func next() -> Int? {
    if current >= end { return nil }
    current += 1
    return current - 1
  }
}
struct Range: Collection {
  var lowerBound: Int
  var upperBound: Int
  func makeIterator() -> RangeIterator {
    return RangeIterator(current: lowerBound, end: upperBound)
  }
}
struct ClosedRange: Collection {
  var lowerBound: Int
  var upperBound: Int
  func makeIterator() -> RangeIterator {
    return RangeIterator(current: lowerBound, end: upperBound + 1)
  }
}
extension String: Collection {
  typealias Iterator = IndexingIterator<Character>
  func makeIterator() -> IndexingIterator<Character> {
    var items = [Character]()
    for c in self { items.append(c) }
    return IndexingIterator(items: items, index: 0)
  }
}
extension Sequence {
  func map<T>(_ transform: (Element) -> T) -> [T] {
    var result = [T]()
    for x in self { result.append(transform(x)) }
    return result
  }
  func filter(_ isIncluded: (Element) -> Bool) -> [Element] {
    var result = [Element]()
    for x in self {
      if isIncluded(x) { result.append(x) }
    }
    return result
  }
  func compactMap<T>(_ transform: (Element) -> T?) -> [T] {
    var result = [T]()
    for x in self {
      if let y = transform(x) { result.append(y) }
    }
    return result
  }
  func reduce<T>(_ initial: T, _ combine: (T, Element) -> T) -> T {
    var total = initial
    for x in self { total = combine(total, x) }
    return total
  }
  func forEach(_ body: (Element) -> Void) {
    for x in self { body(x) }
  }
  func allSatisfy(_ predicate: (Element) -> Bool) -> Bool {
    for x in self {
      if !predicate(x) { return false }
    }
    return true
  }
  func contains(where predicate: (Element) -> Bool) -> Bool {
    for x in self {
      if predicate(x) { return true }
    }
    return false
  }
  func first(where predicate: (Element) -> Bool) -> Element? {
    for x in self {
      if predicate(x) { return x }
    }
    return nil
  }
}
