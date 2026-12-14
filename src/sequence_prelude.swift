protocol IteratorProtocol {
  associatedtype Element
  mutating func next() -> Element?
}
protocol Sequence {
  associatedtype Iterator: IteratorProtocol
  func makeIterator() -> Iterator
}
struct IndexingIterator<Element>: IteratorProtocol {
  var items: [Element]
  var index: Int
  mutating func next() -> Element? {
    if index >= items.count { return nil }
    index += 1
    return items[index - 1]
  }
}
extension Array: Sequence {
  typealias Iterator = IndexingIterator<Element>
  func makeIterator() -> IndexingIterator<Element> {
    return IndexingIterator(items: self, index: 0)
  }
}
extension Set: Sequence {
  typealias Iterator = IndexingIterator<Element>
  func makeIterator() -> IndexingIterator<Element> {
    var items = [Element]()
    for x in self { items.append(x) }
    return IndexingIterator(items: items, index: 0)
  }
}
extension Dictionary: Sequence {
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
struct Range: Sequence {
  var lowerBound: Int
  var upperBound: Int
  func makeIterator() -> RangeIterator {
    return RangeIterator(current: lowerBound, end: upperBound)
  }
}
struct ClosedRange: Sequence {
  var lowerBound: Int
  var upperBound: Int
  func makeIterator() -> RangeIterator {
    return RangeIterator(current: lowerBound, end: upperBound + 1)
  }
}
extension String: Sequence {
  typealias Iterator = IndexingIterator<Character>
  func makeIterator() -> IndexingIterator<Character> {
    var items = [Character]()
    for c in self { items.append(c) }
    return IndexingIterator(items: items, index: 0)
  }
}
