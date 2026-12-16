class ManagedBuffer<Header, Element> {
  var stored: Header?
  var capacity: Int
  var elements: [Element]

  init(capacity: Int) {
    self.capacity = capacity
    self.elements = []
    self.stored = nil
  }

  var header: Header {
    get {
      return stored!
    }
    set {
      stored = newValue
    }
  }
}

struct ManagedBufferPointer<Header, Element> {
  var buffer: ManagedBuffer<Header, Element>

  init(bufferClass: ManagedBuffer<Header, Element>.Type, minimumCapacity: Int, makingHeaderWith factory: (ManagedBuffer<Header, Element>, Int) -> Header) {
    let made = ManagedBuffer<Header, Element>(capacity: minimumCapacity)
    made.header = factory(made, minimumCapacity)
    buffer = made
  }

  var header: Header {
    get {
      return buffer.header
    }
    set {
      buffer.header = newValue
    }
  }

  var capacity: Int {
    return buffer.capacity
  }

  func isUniqueReference() -> Bool {
    return isKnownUniquelyReferenced(&buffer)
  }
}
