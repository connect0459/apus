func _intText(_ n: Int, radix: Int, uppercase: Bool) -> String {
  if radix < 2 || radix > 36 { fatalError("the radix must be between 2 and 36") }
  if n == 0 { return "0" }
  var digits: [Character] = []
  var rest = n
  let negative = n < 0
  while rest != 0 {
    var d = rest % radix
    if d < 0 { d = -d }
    var code = 48 + d
    if d >= 10 { code = (uppercase ? 55 : 87) + d }
    digits.append(Character(UnicodeScalar(code)!))
    rest = rest / radix
  }
  var out = negative ? "-" : ""
  var i = digits.count - 1
  while i >= 0 {
    out += String(digits[i])
    i -= 1
  }
  return out
}
