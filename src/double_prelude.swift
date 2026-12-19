func _digitValue(_ c: Character) -> Int {
  var value = 0
  for d in "0123456789" {
    if d == c { return value }
    value += 1
  }
  return 0
}

func _zeros(_ count: Int) -> String {
  var out = ""
  var i = 0
  while i < count {
    out += "0"
    i += 1
  }
  return out
}

func _doubleText(_ d: Double) -> String {
  if d != d { return "nan" }
  let infinity = 1.0 / 0.0
  if d == infinity { return "inf" }
  if d == -infinity { return "-inf" }
  if d == 0.0 {
    if 1.0 / d < 0.0 { return "-0.0" }
    return "0.0"
  }
  var negative = false
  var a = d
  if d < 0.0 {
    negative = true
    a = -d
  }
  var precision = 0
  var text = _doubleExp(a, 0)
  while precision < 16 && _doubleParse(text) != a {
    precision += 1
    text = _doubleExp(a, precision)
  }
  var digits = ""
  var exponent = 0
  var exponentNegative = false
  var inExponent = false
  for c in text {
    if inExponent {
      if c == "-" {
        exponentNegative = true
      } else if c != "+" {
        exponent = exponent * 10 + _digitValue(c)
      }
    } else if c == "e" {
      inExponent = true
    } else if c != "." {
      digits += String(c)
    }
  }
  if exponentNegative { exponent = -exponent }
  let count = digits.count
  var out = negative ? "-" : ""
  if exponent < -4 || exponent >= 16 {
    out += digits.prefix(1)
    if count > 1 {
      out += "." + digits.dropFirst(1)
    }
    out += "e"
    var magnitude = exponent
    if exponent < 0 {
      out += "-"
      magnitude = -exponent
    } else {
      out += "+"
    }
    if magnitude < 10 { out += "0" }
    out += String(magnitude)
  } else if exponent >= 0 {
    let whole = exponent + 1
    if count <= whole {
      out += digits + _zeros(whole - count) + ".0"
    } else {
      out += digits.prefix(whole) + "." + digits.dropFirst(whole)
    }
  } else {
    out += "0." + _zeros(-exponent - 1) + digits
  }
  return out
}
