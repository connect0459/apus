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
