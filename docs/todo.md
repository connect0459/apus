# Todo

## Milestones

- [x] M0: benchmark generator (`bench/gen.py`) and baseline against `swiftc -Onone`
- [x] M1: front end
  - [x] Lexer
  - [x] Item splitting and hashing
  - [x] Parser (func, struct, Int/Bool/String literals, if/while/for, calls, member access)
- [x] M2: type checking, Cranelift aarch64 object output, link with the system linker, run
  - [x] Type checker with typed IR (Int, Bool, String, structs, labels, mutability, return paths)
  - [x] Cranelift code generation with overflow and division traps
  - [x] `apus build` command line
  - [x] Benchmark against `swiftc -Onone` (`bench/vs_swiftc.py`)
- [x] M3: per-function cache; editing one function recompiles only that function
  - [x] `compile_function` / `assemble` split, with relocations stored by symbol name
  - [x] Cache key from the typed IR, entry serialization, pack file keeping only the latest build
  - [x] No-op build skip, link skip when the object is unchanged
  - [x] `ld` called directly with the SDK location cached, falling back to `cc`
  - [x] Parallel compilation of the functions that missed the cache
  - [x] Skip parsing and checking of unchanged items, keyed by a signature digest and an item memo
- [x] M4: enum, generics (monomorphization), simple class
  - [x] Enum without payloads: `enum`, `Enum.case`, `==`/`!=`, enum struct fields, exhaustive `switch`
  - [x] Enum with payloads: `Shape.circle(5)`, `case .circle(let r)`, `_` to skip a value
  - [x] Generics by monomorphization: generic functions, structs and enums, inferred type arguments
  - [x] Simple class: reference semantics, memberwise init, mutable members, generic classes
  - [x] Reference counting for classes, with `deinit` and `unowned` members (see the reference counting decision)
  - [x] Optionals (`T?`, `nil`, `== nil`, `!`, `??`, `if let`, `?.`), structs as members of structs and classes, and `weak` class members (see the optional decision)
  - [x] Optional chaining that continues past the first `?.` (`a?.b.c`, `a?.b.m()`, `a?.b!`): the rest of the postfix chain short-circuits and the result is wrapped once
  - [x] `if var`, `while let`, `while var`, `guard let`, `guard var` and `guard` (the binding stays in scope after the `guard`; the `else` body must end every path with `return`)
  - [x] Patterns on optionals in `switch` (`case .some(let v)`, `case .none`), through the enum machinery
  - [x] Downcasts: `as?`, `as!` and `is` on class references, by comparing the class tag with the target class and its subclasses
  - [x] Methods and `mutating` methods on structs, classes and enums; `init` on structs and classes with definite initialization
  - [x] Methods and initializers in generic types
  - [x] Implicit `self` for member reads, member assignments and method calls
  - [x] Generic methods: a method may declare type parameters of its own
  - [x] `mutating` on enums without payloads, `init` on enums
  - [x] Inheritance (single, with `override`, `super` and dynamic dispatch) and `===`/`!==`
- [x] M5: language gaps
  - [x] `break`, `continue` and labels on loops and switches; `guard` may leave with `break` or `continue`
  - [x] Equality on `String` and structs: strings by content, structs member by member (Int, Bool, String, enums without payloads and nested structs only)
  - [x] `switch` on `Int`, `Bool` and `String`: literal cases, `Int` ranges, `default` required except for a `Bool` that covers `true` and `false`
- [x] M6: protocols and type constraints
  - [x] M6a: protocols with method requirements, conformance declared on `struct`, `class` and `enum`, constraints `<T: P & Q>` on functions, methods and types, built-in `Equatable` and `Comparable`
  - [x] M6b: associated types: `associatedtype`, `typealias` bindings in struct, class and enum bodies, `T.Item` in signatures, annotations and members of generic types
  - [x] M6c: protocols as types: `let x: P`, parameters, results and members, optionals of them, requirement calls through a tag comparison chain, `is` and `as?` to a class conformer

- [x] M7: `fatalError()` and `fatalError("message")` as a statement that ends the path
- [x] M8: deep input: a nesting limit as an error, and a large stack for every pass
- [ ] M9: known gaps
  - [x] `Int.min % -1` traps like the division; an enum without payloads prints the name of its case
  - [x] explicit type arguments on function and method calls (`f<Int>(x)`, `box.map<String>(x)`)
  - [x] assignment to a member of a member (`c.a.b = 1`, `s.inner.n += 1`)
  - [x] several initializers per type, chosen by labels and argument types, and delegation with `self.init(...)`
  - [x] generic classes in inheritance: `class D<T>: B<T>`, `class C: B<Int>`, with override, `super` and the casts `is`, `as?`, `as!`, through class descriptors
  - [x] `Character` (a Unicode scalar) and character operations on `String`: `for c in s`, `first`, `last`, `reversed`, `uppercased`, `lowercased`, `prefix`, `suffix`, `dropFirst`, `dropLast`, `replacingOccurrences`, `trimmed`, `firstIndex(of:)`
  - [x] `==` and `!=` on optionals, `Optional` as `Equatable`, and optional members in an `Equatable` struct
  - [x] `deinit` in a generic class
  - [x] several patterns in one `case` that bind the same names (`case .circle(let r), .square(let r):`)
  - [x] labels on payload values (`case rect(width: Int, height: Int)`), required where a case is built and optional in a pattern
  - [x] enum cases without the type name (`.red`, `.circle(5)`, `.some(4)`) where the expected type is known
  - [x] `String` operations: reference counting, `+` and `+=`, `count`, `isEmpty`, ordering and `Comparable`, `String(x)`, `hasPrefix`, `hasSuffix`, `contains` and interpolation
- [ ] M10: collections
  - [x] `Array<T>` / `[T]` with value semantics (copy on write): literals, `count`, `isEmpty`, subscript reads (a bad index traps), `append`, element assignment (`a[i] = x`, `a[i] += x`), `for x in a`, arrays as parameters, results, members and elements of arrays, and generic element types (see the array decision)
  - [x] `removeLast()`, `insert(_:at:)`, `contains`, `first`, `last`, `+`, `+=`, `==` and `!=` (see the array operations decision)
  - [x] `remove(at:)`, a statement like `removeLast()`: it traps outside `0..<count`, releases the removed element and moves the tail down with `memmove`
  - [x] `removeLast()` and `remove(at:)` whose result is used, `popLast()` and `removeAll()` (see the decision on expressions that change an array)
  - [x] elements that are structs, optionals or enums with payloads, stored inline with a stride of their slot count (see the array element decision)
  - [x] assignment to, and changing members of, an element of an element (`g[0][1] = x`, `g[0].append(x)`, `bag.rows[i][j] += s`), at any depth (see the nested element decision)
  - [x] assignment to a member of a struct element (`ps[0].x = 1`, `ps[0].inner.v += 1`, `ps[0].items.append(x)`, `g[1][0].x = 2`), see the element member decision
  - [x] `String.split(separator:)`, `[String].joined(separator:)` and `String` subscripts by scalar offset and range (see the string collection decision)
  - [x] `Dictionary<K, V>` (`[K: V]`) and `Set<E>` with insertion order and copy on write: literals, subscript reads and writes (`d[k] = v`, `d[k] = nil`, `d[k, default: x] += 1`), `count`, `isEmpty`, `keys`, `values`, `removeValue(forKey:)`, `updateValue(_:forKey:)`, `removeAll()`, `for (k, v) in d`, `Set` `insert`, `remove`, `contains` and `for x in s`; keys may be `Int`, `Bool`, `Character`, `String`, enums without payloads, structs of such members, optionals and arrays of keys (see the table decision)
  - [x] changes through a default entry: `d[k, default: []].append(x)`, `insert`, `remove(at:)`, `removeLast`, `removeAll`, element assignment (`d[k, default: [0]][i] = x`) and nested dictionaries (`d[a, default: [:]][b, default: []].append(x)`), see the default entry decision
  - [x] `==` and `!=` on dictionaries and sets, independent of order, and `Equatable` for them when their values are (see the table equality decision)
  - [x] set algebra on `Set`: `union`, `intersection`, `subtracting`, `symmetricDifference`, `isSubset(of:)`, `isSuperset(of:)`, `isDisjoint(with:)` (see the set algebra decision)
  - [x] the mutating set operations `formUnion`, `formIntersection`, `subtract`, `formSymmetricDifference` and `isStrictSubset(of:)`, `isStrictSuperset(of:)` (see the mutating set operations decision)
  - [x] tuples of two to four elements (`(Int, String)`, `(1, "a")`, `t.0`, `let (a, b) = t`, `for (a, b) in pairs`), `zip`, `enumerated()` and `Dictionary(uniqueKeysWithValues:)` (see the tuple decision)
  - [x] tuple labels (`(x: Int, y: Int)`, `t.x`, `(x: 1, y: 2)`) with conversion between labeled and unlabeled tuples where the labels agree, `enumerated()` yielding `(offset:, element:)`, destructuring assignment (`(a, b) = (b, a)`, `(p.x, p.y) = (p.y, p.x)`), tuple patterns in `switch` (`case (0, _)`, `case (let a, let b)`, ranges and strings, several alternatives), and printing and `String(...)` of a tuple (see the tuple labels decision)
  - [x] `if case` with an enum, tuple, value or range pattern, `else` and `else if case` (see the if case decision)
  - [x] condition lists in `if`, `while` and `guard`: Bool expressions, `let`/`var` bindings of optionals and `case` patterns, mixed and separated by commas, so `guard case`, `while case` and several conditions in one `if case` work (see the condition list decision)
  - [x] the `case let .circle(r)` form in `switch`, `if case`, `guard case` and `while case` (see the shared let decision)
  - [x] `where` clauses on the cases of a `switch` (see the where clause decision)
  - [x] `zip` of a `String`, `Set`, `Dictionary`, a range literal or an array, in any combination (see the zip sequence decision)
  - [x] tuple patterns nested in tuple patterns (`case ((0, let y), _)`) and enum patterns inside them (`case (.circle(let r), let n)`), in `switch` and `if case` (see the nested pattern decision)
  - [x] `where` on `for` and after the pattern of `if case`, `guard case` and `while case` (see the where desugaring decision)
  - [x] a tuple of five elements, and parentheses around one name (`let (a) = 4`, `(Int)`) as plain grouping, since there is no one-element tuple (see the tuple size decision)
  - [x] a member of a struct or class value through a default entry: `d[k, default: P()].x = 1`, `.x += 1`, `.inner.x = 3`, `.tags.append("t")` (see the default entry member decision)
  - [x] optional-chain assignment and mutation: `d[k]?.member = x`, `d[k]?.a.b += 1`, `d[k]?.items.append(x)`, `d[k]?.append(x)`, the same on an optional variable or member (`maybe?.x = 5`, `holder.p?.x += 10`), and the optional subscript `d[k]?[i]` (see the optional chain update decision)
- [ ] M11: closures
  - [x] function types `(A, B) -> R`, closure expressions `{ a, b in ... }`, `{ $0 + $1 }` and `{ (a: Int) -> Int in ... }`, trailing closures, and local functions, all non-escaping (superseded: see the escaping closure decision), with variables captured by reference (see the closure decision)
  - [x] closures as arguments of generic functions and methods, with the parameter types taken from the other arguments and the result type inferred from the body
  - [x] `Array`: `map`, `filter`, `reduce`, `forEach`, `contains(where:)`, `first(where:)`, `firstIndex(where:)`, `allSatisfy`, `sorted()` and `sorted(by:)` (a stable merge sort); `Set`: the same members through the keys; `Dictionary`: `mapValues`, `filter`, `forEach`, `contains(where:)`, `allSatisfy` with a `(key, value)` closure, and `Dictionary(grouping:by:)`
  - [x] `compactMap`, `flatMap`, `min()`, `max()`, `min(by:)`, `max(by:)`, `count(where:)`, `sort()` and `sort(by:)` in place, and `reduce(into:)` on arrays (and the non-mutating ones on sets), see the closure members decision
  - [x] an operator as a function value where a closure is expected: `reduce(0, +)`, `sorted(by: <)`, `min(by: <)`, `apply(1, 2, ==)`; the thirteen binary operators `+ - * / % < > <= >= == != && ||` (see the operator function decision)
  - [x] `zip`, `enumerated` and `sort` on a member, an element, an optional chain or a default entry already worked and are covered by tests
  - [x] `prefix(_:)`, `suffix(_:)`, `dropFirst(_:)`, `dropLast(_:)`, `reversed()`, `prefix(while:)` and `drop(while:)` on arrays (new arrays), `prefix(while:)` and `drop(while:)` on `String` (see the library source decision)
  - [x] `lazy` on an array, a `String`, a `Set`, a `Dictionary` or a range, with `map`, `filter`, `compactMap`, `prefix`, `prefix(while:)`, `dropFirst`, `drop(while:)`, `enumerated`, `first`, `first(where:)`, `contains(where:)`, `allSatisfy`, `reduce`, `forEach`, `count`, `isEmpty`, `for ... in` and `Array(...)` / `Set(...)` (see the lazy sequence decision)
  - [x] closures that escape: returned, stored in a field, an array, an optional or a dictionary, passed as a generic argument, and called where they are produced (`adder(1)(2)`, `steps[0](3)`, `button.action(4)`), see the escaping closure decision
  - [x] breaking a reference cycle through a closure with a capture list: `{ [weak self] in ... }`, `{ [unowned obj] in ... }`, several entries and `[self]` (see the weak capture decision)
  - [x] a capture list entry that copies a value: `[x]`, `[x = expr]`, `[weak held = b]` (see the copied capture decision)
  - [x] `weak`/`unowned` on a value that is not a class instance (rejected with a message)
  - [x] generic local functions (`func twice<T>(_ x: T, _ f: (T) -> T) -> T` inside a function, with bounds and explicit arguments) and local functions that call a local function declared after them (see the local function decisions)
- [ ] M12: upstream Swift tests as a specification suite (see the plan below)
  - [x] M12a: a harness that runs the run-pass tests of swiftlang/swift `test/Interpreter` and reports pass rates (`just swift-tests`, see the harness decision)
  - [x] M12b: top-level statements as the program body (an implicit `main`) and top-level variables that every function can use (see the top-level decision)
  - [ ] M12c: work through the failure categories, most frequent first, with a baseline list that must not regress
    - [x] the cheap items of the survey: `Void` as a result type, `\u{...}` and the other escapes, integer literals in other bases, `_: T` parameters, access modifiers and attributes with no meaning here, several names in one declaration, default values of stored properties (see the cheap items decision), and `print` with several items, `separator:` and `terminator:` (see the print decision)
    - [x] `inout` parameters (see the inout decision)
    - [x] protocol inheritance and `where` clauses of conformance requirements (see the protocol inheritance decision)
    - [x] `extension` of a struct, class, enum, `Int`, `Bool`, `String` or `Character`: methods, initializers, conformances and type aliases (see the extension decision)
    - [x] the items behind `expected ','`: a ternary that starts its lines with `?`, `_` in function types, `any P`, default values of parameters and variadic parameters (see the parameter decision)
    - [x] extensions and members with a `where` clause: protocol and same-type requirements, conditional conformances, and extensions of `Array`, `Dictionary` and `Set` (see the constrained extension decision)
    - [x] extensions of protocols: methods and defaults for requirements (see the protocol extension decision)
    - [x] computed properties, protocol property requirements, `willSet`/`didSet` and static properties (see the property decision)
    - [x] operator functions: `func +(a: T, b: T)`, `prefix func -`, `static func ==` in a type or an extension, custom `infix operator` and `prefix operator`, `inout` operands and compound assignment operators (see the operator function decision)
    - [x] `any P`, protocol composition `P & Q` and `Any`, with `as?`, `as!` and `is` from an existential to the type it holds (see the composition decision)
    - [x] `throws`, `throw`, `try`, `try?`, `try!`, `do`/`catch` and `defer` (see the throws decision)
    - [x] requirements on associated types: `associatedtype Item: P & Q`, nested `T.Inner.Item`, and `where T.Item == X` and `where T.Item: P` on functions (see the associated type requirement decision)
    - [x] generic operator functions: `func +<T>(a: Box<T>, b: Box<T>)`, `func <+><T: P>(...)`, prefix and compound assignment forms (see the generic operator decision)
    - [x] `postfix` operators and `precedencegroup`: `postfix func ++(x: inout T)`, groups with associativity and `higherThan`/`lowerThan` that may sit between the standard groups, and `infix operator <+>: Group` (see the precedence decision)
    - [x] nested types, also in an extension, and types declared in a function (see the nested type decision)
    - [x] `()` as the Void type and the unit value, in every position (see the empty tuple decision)
    - [x] `typealias` at the top level, in a function and with type parameters (see the type alias decision)
    - [x] `assert` and `precondition` (see the assertion decision)
    - [x] `case is T`, `case let x as T` and `var` in payload patterns (see the type pattern decision)
    - [x] the nil default of an optional `var` member (see the optional member decision)
    - [x] the bitwise operators `&`, `|`, `^`, `~`, `<<`, `>>` and their assignment forms (see the bitwise decision)
    - [x] `override init` (see the override initializer decision)
    - [x] `init(...)` requirements in a protocol, and `T(...)` on a constrained type parameter (see the initializer requirement decision)
    - [x] `override var`: computed over computed, observers on an inherited property, and a computed property over a stored one (see the override property decision)
    - [x] accessor forms: `mutating`/`nonmutating` on accessors, changing a part of a computed property (`foo.x.0 = 4`, `items.append(x)`), `_read` and `_modify` (see the accessor forms decision)
    - [x] computed variables at the top level (see the top-level computed variable decision)
    - [x] top-level functions overloaded by their labels or parameter types (see the function overload decision)
    - [x] a function name as a value (`var f: (Int) -> Int = double`), also an overloaded or generic one, chosen by the expected type (see the function value decision)
    - [x] methods overloaded by their labels or parameter types, also through `override`, protocol requirements, bounds and existentials (see the method overload decision)
    - [x] `subscript` declarations in structs, classes, enums and extensions: getter and setter, read-only body, several and labeled parameters, overloads, generic owners, write back through a part (see the subscript decision)
    - [x] variadic, static and parameterless subscripts (`Foo[]`, `Type[i]`, `Type[i] = x`), see the subscript decision
    - [x] subscript requirements in protocols (`subscript(i: Int) -> T { get set }`), through type parameters and protocol values, also overloaded, and subscripts in protocol extensions
    - [x] generic subscripts (`subscript<T: P>(x: T) -> T where ...`), with inference from the arguments
    - [x] static metatypes: `T.Type`, `X.self`, `X<Int>.self`, `[Int].self`, `(Int, String).self`, `type(of:)`, printing a type, and `t.init(...)` (see the metatype decision)
    - [x] dynamic metatypes: `Any.Type`, `AnyObject` and `AnyClass`, `P.Type` with `t.init(...)`, `type(of:)` of an existential or a class, `==` and `!=` on metatypes (see the dynamic metatype decision)
    - [x] a plain `as` coercion (`3 as Int?`, `Sq() as Shape`, `X.self as X.Type`) and a generic type named without arguments inside its own body (see the plain as decision)
    - [x] inference of an associated type from the signature of a method that satisfies a requirement (see the associated type inference decision)
    - [x] a value of a generic type, such as `X<Int>.self`, stored in `Any` (see the generic Any decision)
    - [x] `catch .case(let x) as T where cond`, `where` on `catch let e as T` and `catch is T`, trailing commas in array and dictionary literals, and `try` at the top level (see the catch where decision)
    - [x] `String.Index`: `startIndex`, `endIndex`, `index(after:)`, `index(before:)`, `index(_:offsetBy:)`, `distance(from:to:)`, comparison, subscripts and slices by index, and `firstIndex(of:)` returning an index (see the string index decision)
    - [x] printing an array, also inside a tuple, among several `print` items and as a variadic parameter (see the array text decision)
    - [x] generic types as protocol values and the cast of a class reference to a protocol, through a witness table in the class descriptor; same-type requirements built from other parameters (`Value == (Key) -> Bool`); extensions of nested types by path; types nested in an extension with same-type requirements (see the witness table decision)
    - [x] `protocol P<T>` with primary associated types, `any P<Int>`, compositions with arguments and `AnyObject & P`, and `is`, `as?` and `as!` to any protocol, also on a value of a type parameter (see the protocol cast decision)
    - [ ] the next round, from the survey of the first errors: `expected '{'` (done: `class var` is a static member, see its decision; the `where` clause on a protocol was done earlier and `issue-53332` passes), `unknown type '_'` (done for `UnicodeScalar`, see its decision; `Numeric` and `ManagedBufferPointer` remain); key paths are desugared to functions (see the key path decision; `external_key_path_ref` passes)
    - [x] printing a protocol value, alone or in a tuple or an array (see the show decision)
    - [ ] the survey of 2026-12-14 (37 of 62 pass; 24 build errors and 1 crash), first error of each test, to pick from:
      - `#function` (`defer`, and behind it `where_clause_contextually_generic_decl`; both pass, see the `#function` and Hashable decisions), `Hashable` (the same test), `UnicodeScalar(...)` as a function (`simple`, done: see its decision), `Numeric` (`issue-85020`, done: see the Numeric decision; 46 of 62), `ManagedBufferPointer` (`generic_ref_counts`, done: see the managed buffer decision; 47 of 62)
      - overloads: `foo1(_:T)` declared twice with different bounds (`generics`: the overloads are done, see the bound overload decision, and then the associated type `SubSequence` and `T()` on a class bound, both done: see the member type decision; 49 of 62), `foo` ambiguous between variadic forms (`multiple_varargs`, done; 48 of 62)
      - declarations: a method of `Bool` that mutates (`closures`: `extension Bool { mutating func ... }`), `unowned` on a struct member (done, see its decision), `x` assigned although it is a constant (`properties`; done: a member of `self` now shadows a top-level variable and local functions take `inout` and variadic parameters, see the local function parameter decision; a protocol that no type conforms to is a value whose requirement calls trap, see the unconformed protocol decision; an `inout` argument that is an observed property runs its observers on write-back, see the inout observer decision; `properties` passes, 45 of 62), a member of a class missing (`lifetime_nonmutating_address_only`, done: see the extension accessor decision; 50 of 62)
      - syntax: `expected ','` (`nested_optional_multi_payload_enum_extra_inhabitant`, done: see the Codable markers decision), `expected an expression` (`opt_unowned`, done: see the optional local decision; `external_key_path_ref`), `expected 'func'` (`function_metatypes`: inout function types are done, see their decision; it needs `as!` from `Any` to a function type and `unsafeBitCast`), `expected a name` (`statements`: the `guard` part works now, see the preconditionFailure decision; the rest needs `Double` and `Collection`), `expected '(' after the name of an operator function` (`subscripting`, already passing and in the baseline: a function named `` `subscript` `` is an ordinary function), `expected a newline or ';'` (`optional`, done: see the optional cast decision; 57 of 62)
      - types: a custom operator on tuples (`tuples`, done: see the tuple label operator decision), `Error` as a type that conforms to `Error` (`error_self_conformance`, done: see the type parameter conversion decision), `AnyObject` from a generic heap buffer (`rdar15674812`, done: see the AnyObject decision), a generic class with an empty field (`generic_class_empty_field`, done: see the member default decision)
      - out of reach for now: `@_silgen_name` (`rdar149782365`), key paths, and the stack overflow of `deinit_recursive_no_overflow`, which needs deinit to free a long chain without recursion
  - [ ] M12d: diagnostics tests (`-verify`, `expected-error`), after a `check` command exists

### Plan for M12

**Why.** The Swift repository holds the closest thing the language has to an executable specification. Running it shows which parts of the dialect are missing or wrong, and a list of passing tests keeps them from regressing. The approach follows the one that zust uses on the UI tests of rustc: pin a commit, classify every test from its directives, count only the tests the compiler can be asked to handle, require an exact expectation to pass, and compare against a committed list of passing tests.

**Scope of the first step.** `test/Interpreter` (about 435 files). A test is applicable when all of these hold, and every other test is counted as "not applicable" with its reason, never as a failure:

- Its `RUN:` lines are the plain forms `%target-run-simple-swift` and `%target-build-swift` followed by `%target-run`, optionally piped into `%FileCheck`.
- Its `REQUIRES:` and `UNSUPPORTED:` lines do not exclude macOS arm64 or an executable test, and name no feature the compiler lacks (Objective-C interop, concurrency, sanitizers, resilience, optimization levels).
- It imports no module other than `Swift` (no `Foundation`, `Dispatch`, `StdlibUnittest`).
- It does not use what the dialect cannot express yet: `Double` and the sized integer types, `async`, actors, noncopyable types, macros, `#if`, `@available`, unsafe pointers. These reasons are listed separately so that they read as the backlog of the language.

A rough count with these rules on the pinned commit is 53 of 435 files. About 50 of them rely on top-level statements, so M12b comes before most of the work.

**What counts as passing.** The harness builds the test with apus, runs it, and checks that it exits with 0 and that its standard output satisfies the `CHECK` directives of the file. The checker is a subset of FileCheck: `CHECK`, `CHECK-NEXT`, `CHECK-NOT`, `CHECK-LABEL` and `CHECK-SAME`, with plain text and `{{regex}}` parts, and without variable captures. A test that uses another directive (`CHECK-DAG`, `CHECK-COUNT`, `[[var:...]]`, `--check-prefix`) is not applicable, with that reason. A build error, a crash of the compiler, a timeout and a wrong output are different results, so a crash can be listed first.

**Pinned source.** The harness takes the checkout of swiftlang/swift from an option or an environment variable, refuses to run when it is not at the pinned commit, and never writes a local path into the repository. The commit is recorded in the baseline file.

**Regression list.** `bench/swift_tests_passing.txt` lists the passing tests (one path per line). `--check` fails when a listed test stops passing or when the compiler crashes on any test, and `--write-baseline` rewrites the list. A test that passes without testing what it names, for example because it only prints something trivial, goes to an exclusion list next to it, as zust does.

**Working loop.** After the harness exists, the first error of every failing applicable test is grouped into categories. One category at a time is fixed, each change is kept only if no test in the baseline regresses and `just verify` still passes. Language divergences that this exposes are recorded as decisions here: a dialect feature that Swift does not have stays documented as an extension, and a leniency that Swift rejects is decided case by case (it is a false pass for the diagnostics tests of M12d).

**Not in this plan.** Diagnostics tests (2440 files with `expected-error`) need a `check` command that stops after type checking, errors that carry a column, and a way to match messages; the line of the error alone gives many accidental passes. They are M12d. `StdlibUnittest` tests, tests of the standard library outside the subset, and anything that needs Foundation are out of scope until those exist.

**Open questions.**

- Top-level statements: decided, see the top-level decision (an implicit entry function; the variables are real globals; a `func main()` next to them is an ordinary function).
- Whether the harness lives in `bench/` as a Python script (like `bench/gen.py`) or as a Rust test binary. A script is simpler and mirrors zust; the baseline check can still run in CI.

## Open decisions

- Rebuild timings were last measured on 2026-11-27 with `just bench-vs-swiftc` (10 cores; the load average was 6.6 because of the endpoint security daemons of the machine, so the figures are indicative; best of 5 runs for apus and 3 for `swiftc -Onone`; wall ms):

  | | gen1000 apus | gen1000 swiftc | gen5000 apus | gen5000 swiftc |
  | :--- | ---: | ---: | ---: | ---: |
  | cold build | 83 | 2390 | 257 | 11566 |
  | edit 1 function | 84 | 2461 | 201 | 11539 |
  | edit a comment | 42 | | 151 | |
  | no change | 4 | | 7 | |

  The question that the 2026-11-20 table raised (editing one function costs almost as much as a cold build) is answered in the decision "A rebuild is bounded by the linker and the first read of a new file". Remaining costs of a one-function edit on gen1000, in order: `ld` about 30 ms with the minimal library stub (45 ms before), the first read of the freshly written source about 21 ms (the operating system, not apus), lexing and splitting about 7 ms, loading the memo and the pack about 4 ms, and the change itself (parse, check, compile) under 3 ms. Candidates that are not done: write the Mach-O executable without `ld` (removes the 30 ms floor, but needs chained fixups and an ad-hoc code signature), a faster lexer, loading the pack lazily.
- Statements end at a newline, `;` or `}`; a binary operator must stay on the same line as its left operand.
- Wrapping operators (`&+`, `&-`, `&*`) are not provided; `+`, `-`, `*` trap on overflow, while the bitwise shifts and `~` never trap.
- Entry point: a program is either top-level statements (see the top-level decision), whose function is the entry, or a `func main()`; a `func main()` next to top-level statements is an ordinary function, as in Swift.
- Linking cost with the system linker on macOS: measured on 2026-11-27, see the decision "A rebuild is bounded by the linker and the first read of a new file".
- Coverage gate stays at 80% line / 90% function; branch coverage is not gated because the stable toolchain cannot measure it. Baseline on 2026-11-20 (`cargo llvm-cov`): 95.9% lines and 93.6% functions. The weakest files are `link.rs` (50% of functions: the fallback and error paths of the system linker) and `codegen.rs` (75% of functions: the error conversions). Compare against these numbers when a change lowers coverage.
- Known gaps in the M2 language: `String` has no `split(maxSplits:)`, no `omittingEmptySubsequences:` and no open-ended range subscript, `append`, `insert` and `removeAll` are statements of their own and produce no value, an array has no slicing, a struct with an array member cannot be `Equatable`, a closure that captures strongly the variable that holds it is a reference cycle that leaks, an operator is not a function, its `count` is the number of UTF-8 bytes while its character operations count scalars, a `Character` is a Unicode scalar and not a grapheme cluster, its tests and case changes know only ASCII, a value of a struct, a class or an optional cannot be converted to `String`, an enum with payloads cannot be printed, `switch` works only on enums, `Int`, `Bool` and `String` and a case value must be a literal, generic arguments cannot be structs or enums with payloads where they end up as a struct field or a payload, a value of a type parameter without a constraint can only be copied, passed, returned and stored, an expected type reaches only the top expression of a `let` initializer or a `return`, payloads at the same position of different cases must have one type when it is a class or a struct, an initializer cannot be overridden or inherited so a subclass of a class with an `init` must declare its own, `super.init` builds a separate superclass instance and copies its members so a method called from a superclass initializer dispatches on the superclass, `super` is accepted only as `super.method(...)` and `super.init(...)`, implicit `self` applies to a name only inside a method or an initializer and not to a member of another value, an initializer cannot have type parameters, a mutating method of an enum without payloads must be called as a statement of its own, once per statement, on a variable, an initializer counts only top-level `self.member = value` statements whose value does not mention `self`, a member path that crosses an `unowned` or `weak` member cannot be assigned through, `unowned` applies only to a class member and not to a local, a parameter or a struct member, `weak` applies only to a `var` class member of an optional class type, a cycle of strong references leaks, a variable is released at the end of its scope and not after its last use, an argument is borrowed for the call so a callee that drops the last other reference to it is undefined behavior, and a `case` may repeat a pattern without a warning.

## Decisions
### A cast that a generic type can pass reads the descriptor of the value (2026-12-26)

**Problem.** `is` and `as?` to `Error`, to `AnyObject` or to a composition compared the class tag of the value with the conformers that the calling function knew. A generic instance made only inside a generic function, or only by a function that an incremental build reused, was not on the list, and a tag is the order in which a build instantiated a type, so a listed instance could still be missed. The same held for a protocol that a generic class inherits from its superclass.

**Options.** Make the tags stable and the list complete, which needs every instance of the program before any caller is compiled; or answer from the descriptor of the value, as for a single protocol of a generic type. The second was chosen with the user.

**Decision.** The witness layout lists `Error`, `AnyObject` when the program declares a generic class, and every protocol that a generic type conforms to, itself or through a superclass. A cast to a composition is one test per member joined by `&&`: the witness slot of a protocol that has one, the descriptor of a class member, and otherwise the list, whose members are then all types that a declaration names.

**Consequences.** The casts answer the same in a clean and an incremental build. A program with a generic class now gives every class descriptor a witness table. The list and its tags remain for protocols that no generic type conforms to and for method calls on protocol values without a slot; their conformers are instantiated from the declarations alone.

### A protocol value is shown through the descriptor of what it holds (2026-12-26)

**Problem.** Printing an `Any` or another protocol value compared its class tag with a list of types that the calling function was compiled with. The list had no arrays, tables or tuples, so `[1, 2]` in `Any` printed as nothing or as another value. An incremental build also reused the callers, so a type that first appeared after an edit printed differently from a clean build.

**Options.** Add the missing types to the list, which keeps the stale result and spreads it to collections; reject such values in `Any` at compile time; or let every object name its own text functions. The third was chosen with the user.

**Decision.** A descriptor has two more slots, `DESC_SHOW` and `DESC_SHOW_ELEMENT`, before the method slots. `mono::describe` fills them for a declared class, a box, an array, a dictionary and a set with the text functions of that type (the same function twice unless the box holds a `String` or a `Character`), and `$show` on a protocol value is a `VCall` of `SHOW_CALL`. A synthesized text function never fails: a value of a type without a text is shown as the name of its type, because every instance now has these functions whether or not the program prints it.

**Consequences.** A value in a protocol value prints as it does with its own type, in any build order. A closure in `Any` prints as `(Function)`, while `print` of a closure that has its static type is still an error. Every program compiles the text functions of its classes and collections, also one that never prints them: a generated program of 200 classes and their arrays builds cold in about 0.12 s instead of 0.09 s and grows from 293 KB to 556 KB, and the `bench/gen.py` program, which has structs only, does not change. Emitting them only where a protocol value can reach is not done: it needs a whole-program fact that every cached function agrees on. Casts that compared against a list of conformers are covered by the next decision, made the same day.

### A value of a type parameter is shown by its concrete type (2026-12-26)

**Problem.** A value of a type parameter was converted to text by boxing it into `Any` and dispatching at run time. The dispatch lists declared types only, so `[2]` printed as `Optional(1)` and a tuple as an address, without an error. A `String` inside an optional in generic code also lost its quotes.

**Options.** Add arrays, tables and tuples to the conformers of `Any`; or decide the text when the generic function is instantiated, where the type is known. The first depends on which instances exist when the chain is built. The second was chosen.

**Decision.** The checker emits a call of `$genericText<T>` (`$genericElementText<T>` inside another value, which quotes a `String` and a `Character`), and monomorphization synthesizes it for the concrete type: the text of that type, except for an instance of a declared class, which may be of a subclass and is still shown by its descriptor.

**Consequences.** Interpolation, `String(x)` and `print` of a value of a type parameter agree with the concrete type. A value already held in `Any` is covered by the next decision, made the same day. A tuple that holds a value of a type parameter is still rejected.

### A parameter pack is a type argument that monomorphization expands (2026-12-26)

**Problem.** `each T` is the most frequent first error of the upstream tests (five of them).

**Options.** Treat a declaration with a pack as a template that every call expands in the syntax tree and checks again, as generic local functions are; or add packs to the type system and check the body once. The first is smaller and leaves the types alone, but a type error in the body appears only at a use, and editing the template invalidates its callers. The second was chosen with the user.

**Decision.** A function declares `<each T>` and takes `_ values: repeat each T`. The arguments of that parameter are gathered into a builtin struct `$Pack<n>` (up to 8 values), which is the type argument of `T`, so inference and mangling need nothing new. Each pack has a hidden type parameter for one element, which carries the bounds of the pack; the caller checks every value against them. `for x in repeat each values` is checked once with `x` of the element parameter and stays a `ForPack` node in the typed IR. Monomorphization replaces it, before substituting the type arguments, by a range loop over the positions whose body is a chain of one copy per element with its own locals, so `break` and `continue` keep their meaning.

**Consequences.** The five tests still fail: they need what is not done yet, in this order: expansions in expressions and types (`(repeat (each x).f())`, `-> (repeat (each T).A)`), packs in generic types (`struct Foo<each T>`) and tuples of zero, one or more than five elements from an expansion, and then `(each T).Element` and `repeat each T: P` in a `where` clause. `pack_iteration` also needs `AnyHashable`. A pack cannot be declared by a type, a local function or a closure, and a pack cannot be iterated inside a loop over itself.

### A struct initializer may delegate or replace self more than once (2026-12-26)

**Problem.** `structs.swift` calls `self.init(...)` twice, and after `self = InitStruct(...)`, in one initializer of a struct. The check that a delegation happens exactly once applied to every type.

**Decision.** An initializer of a struct that delegates more than once is checked as one that assigns the whole value: every path must assign `self`, as for an enum. A class keeps the single delegation, as in Swift.

**Consequences.** `structs.swift` passes (72 of 102). A repeated delegation does not check that `self` is unused before the first one, which an initializer that delegates once does.

### Hasher, hash(into:) and the user's == identify the keys of a table (2026-12-26)

**Problem.** A `Set` and a `Dictionary` hashed and compared a key member by member, so a type with its own `==` and `hash(into:)` behaved differently from Swift, and `Hasher` and `hashValue` did not exist.

**Options.** Offer `Hasher` only as a library type and keep the member-wise identity of keys; or make the synthesized `$hash<T>` and `$equal<T>` call what the type declares. The second was chosen with the user.

**Decision.** `Hasher` is prelude source added when a program names it. `combine` lowers to the synthesized `$combine<T>(state, value)`: a type with `hash(into:)` receives a hasher that continues from the same state, and any other value is mixed with `$hash<T>`. `$hash<T>` calls `hash(into:)` when the type declares it, `equality_of` calls a user `==` first, and the leaves of a member-wise hash or comparison stop at a member that has either. A struct or a class with both `==` and `hash(into:)` is hashable, and `hashValue` is the hash of a hashable value unless the type declares one. A generic struct may conform to `Equatable` and `Hashable` when every parameter that a stored property uses is bounded by `Equatable`.

**Consequences.** `struct_equatable_hashable_correctness` passes. An enum without payloads is still hashed and compared inline in a table, so its own `==` or `hash(into:)` is not called there. A generic enum and a generic class still cannot conform to `Equatable`. `AnyHashable` does not exist.

### Class members are inherited, and override may precede or follow class (2026-12-26)

**Problem.** `class override var` was "expected '{'", `override class func` was "expected 'func' after a modifier", `D.name()` did not find a `class func` of the superclass, and `@_marker` was an error.

**Decision.** `without_modifiers` turns `class`, `override class`, `class override` and `override static` before a member into `static`, a static method is looked up through the superclasses, and `@_marker` is one of the attributes without a meaning here.

**Consequences.** A call names the class that the program writes, so an override is used when the subclass is named. A call through a metatype value (`b.name()` with `b: B.Type`) is still not provided, which `typeof` and `dynamic_self` need.

### A case or a catch may list several patterns that bind names (2026-12-20)

**Problem.** `case let .left(a, b), let .right(a, b)`, `case (.a(let xml), _), (_, .a(let xml)) where ok(xml)` and `catch Foo.a(let obj) where c(obj), Foo.b(let obj) where c(obj)` were errors, and `switch.swift`, `switch_where_clause.swift` and `errors.swift` use them.

**Decision.**

- After a comma, each pattern of a `case` may start with its own `let` or `var`. `case let (x, 0)` puts `let` before a tuple pattern: every plain name in it binds (`tuple_pattern_binding`), and a name that is followed by `.`, `(` or a range operator, and `true`, `false` and `nil`, stay values.
- The alternatives of a tuple case bind the same set of names, or the case is an error ("must bind the same names"); a name twice in one alternative is an error. The alternatives share one local per name (the same rule as for enum patterns) and each alternative has its own test and its own binding prelude, so the body is repeated in one branch per alternative (`tuple_case` returns a branch for each). A case whose patterns bind nothing keeps its single branch with the tests joined by `||`. A `where` clause belongs to the last alternative, as in Swift, and runs after its names are bound through the match flag of the switch.
- `catch` takes a comma-separated list. Each pattern with its own `where` becomes one `Catch` with a copy of the body, so the lowering that chains the catches is unchanged. `catch let A.left(a, b)` and `catch var ...` bind with a case pattern; `catch let e` and `catch let e as T` are as before.
- `throw x` of an enum value with a payload inside a `do` block converted to `Error?` through the box class and failed; the box is now retagged as the `Error` existential.

**Consequences.** `switch_where_clause` passes (70 of 102). `switch` and `errors` stop at the next forms (`case let (_, y as AnyObject)` and a `var` that is mutated in a catch pattern is accepted but a tuple `var` binds immutably). The tests that said that several tuple patterns cannot bind names now say that they must bind the same names.

### A protocol extension may declare initializers (2026-12-20)

**Problem.** `init` in an `extension` of a protocol was rejected ("cannot be mutating, an initializer or a deinit yet"). `protocol_initializers` and `protocol_initializers_class` declare many of them, each delegating to a requirement with `self.init(...)`, and throw or fail before or after the delegation.

**Decision.**

- An initializer of a protocol extension is registered like a method of the extension (a generic function over `Self` bounded by the protocol), without a receiver, and its result is `Self` (inside `$Result` or an optional when it throws or fails). It is stored under the name of the protocol in the initializer table.
- Its body is checked as a whole-value initializer, like an enum's: `self` is a zero value of `Self`, and `self.init(...)` is a call of the requirement through a witness (`param_init`) that is unwrapped (`try`, `init?`) and assigned to `self`. What follows the delegation may throw or return `nil`; `self` is released at the exit by the reference counting after instantiation, whatever `Self` is.
- A call `S(...)` of a concrete type that has no initializer for these arguments looks at the extension initializers of the protocols that `S` conforms to (`extension_initializers`) and calls the one that fits with `S` as the type argument. A type whose single own initializer does not fit no longer stops at the label error when a protocol extension could take the call. Types with type parameters are not covered.
- A throwing closure whose result type must be inferred (a generic parameter `() throws -> T`) is checked twice (`throwing_closure_inferred`): the first pass learns the type of the body, the second lowers it with that type. Before, a failure inside the body was typed with a placeholder result, so `{ try mk() }` with a class result built a failure of the wrong layout and the second call crashed.

**Consequences.** `protocol_initializers` and `protocol_initializers_class` pass (69 of 102). A protocol extension initializer cannot be `mutating`, cannot delegate to another extension initializer through `self.init` (only to requirements), and a generic type does not find it. `_ = try! f()` still holds its value until the end of the scope, so a count of live instances in the same scope sees it; this is the known rule about the release of variables.

### Initializers may fail with init? (2026-12-20)

**Problem.** `init?` was a parse error. `protocol_initializers`, `protocol_initializers_class` and `throwing_initializers` use it next to `throws`.

**Decision.**

- `init?` is a flag of the declaration (`FuncDecl::is_failable`). The signature result is the optional of the type (`T?`), and `T?` goes inside the `$Result` when the initializer also throws. The checks of the initializer see `T` (`init_ty` unwraps the optional), so the member-by-member rules and the memberwise defaults are unchanged.
- The end of the body returns `self` converted to the optional; `return nil` returns the empty optional, and `self` is released as on a `throw`. The initialization check (`init_check`) does not count `return nil` as a return before the members are initialized.
- `self.init(...)` and `super.init(...)` to a failable initializer (`failable_built`) store the optional in a hidden local, return `nil` when it is empty, and adopt the members of the unwrapped instance as in the throwing case. This is allowed only in a failable initializer of the same type; a plain initializer that delegates to a failable one is an error ("can only be delegated to from an initializer that can fail").
- A requirement `init?(...)` of a protocol has the result `Self?`; a call `T(...)` through a type parameter takes its result type from the requirement by substituting `Self` (`subst_with`), which also covers `throws`.

**Consequences.** `init!` is not supported. A failable initializer that also throws cannot delegate to a failable initializer (the nil would have to go into the `$Result`). The three tests above stop at the next missing feature: initializers declared in a protocol extension (`protocol_initializers`, `protocol_initializers_class`) and inherited convenience initializers (`throwing_initializers`), so the suite stays at 67 of 102.

### Initializers may throw (2026-12-20)

**Problem.** `init(...) throws` was a parse error ("a throwing initializer is not supported yet"). The tests that use it (`throwing_initializers`, `protocol_initializers`, `protocol_initializers_class`) also count the instances that an initializer builds and drops when it fails.

**Decision.**

- A throwing initializer is a throwing function whose result is its own type: the signature result is `$Result<T>` and `FuncSig::throws` holds `T`. The initializer checks (`init_prelude`, member defaults, implicit `super.init()`) see `T` and not the enum, so the member-by-member rules still apply. The end of the body is `success(self)`, `throw` is `failure`, and `self` is released when the function returns, which frees a half-built instance through its drop function (the members that were not assigned are zero and release nothing).
- `try self.init(...)` and `try super.init(...)` are statements of their own (`delegation_with_try`): the call is unwrapped with `unwrap_thrown` and the members of the built instance are adopted. The built instance is also held by the hidden locals of the unwrapping, so the members are copied (not moved) into `self`, the instance's own members are set to zero, and the instance is released normally instead of being freed.
- A requirement `init(...) throws` of a protocol has the result `$Result<Self>`; `T(...)` through a type parameter produces a witness call with the result `$Result<T>` and needs `try`. The checks of the initializer (`check_initialization`) see through `try` in front of `self.init` and `super.init`.

**Consequences.** `deinit` of a class runs when a half-built instance is released after a failure, where Swift does not run it before every member is initialized. A bare `return` in a throwing initializer is rejected. A failable initializer (`init?`) is still not supported, which is what `protocol_initializers`, `protocol_initializers_class` and `throwing_initializers` stop at next, so the suite stays at 67 of 102.

### Function types and closures may throw (2026-12-20)

**Problem.** `() throws -> T` was a parse error, and a closure could not throw. Three tests of `StdlibUnittest` (`protocol_initializers`, `protocol_initializers_class`, `withoutActuallyEscaping`) declare a parameter of that type.

**Options.** A function type that carries a flag next to its parameters and result; the same type as a function that returns `$Result<T>`. Chosen with the user: the second, because a throwing function already is that.

**Decision.**

- The parser reads `(A) throws -> B` as the type reference `->throws`, and `resolve_type` makes it the function type `(A) -> $Result<B>`. A call through a value of this type is a call that produces a `$Result`, so `unwrap_thrown` asks for `try` and rethrows as for any throwing call.
- A closure is throwing when it says `throws` (`{ () throws -> Int in ... }`) or when its expected result is a `$Result`. `throwing_closure` checks it with `thrown` and the function handler set, so `return` and `throw` become `success` and `failure`, a last expression becomes the result, and a closure without a result ends with an implicit success. A generic parameter such as `f: () throws -> T` gets the closure with the result pattern `$Result<T>` unresolved; the payload is then inferred from a single-expression body, or is `Void`.
- `$Result` keeps `Void` as `Bool`, so a payload of `Bool` is ambiguous: the closure is tried as `Void` first, then as `Bool` (the other way round for a single expression), and the first one that checks is used.
- A name of a function, or a variable of a plain function type, passed where a throwing function type is wanted is wrapped in a closure (`throwing_adapter`), and a function name that is stored with that type calls `try f(...)` inside its wrapper.

**Consequences.** `rethrows`, a throwing function type as a protocol requirement, and a throwing closure in a generic position that no argument fixes are still not supported (throwing initializers: see their decision); a `() throws -> ()` and a `() throws -> Bool` are the same type. The wrapper of a plain function evaluates the function name at each call. The three tests above now stop at the next missing feature (throwing initializers, `_isDebugAssertConfiguration`, `withoutActuallyEscaping`), so the suite stays at 67 of 102.

### A subset of StdlibUnittest is a prelude (2026-12-20)

**Problem.** 33 tests of `test/Interpreter` import `StdlibUnittest`, a test library that the dialect did not have. Almost all of them have no `CHECK` lines: they pass when the program exits with 0, and most of them are leak checks over `LifetimeTracked`.

**Decision.**

- The word `StdlibUnittest` adds `unittest_prelude.swift` (the import line is ignored as every import is). It declares `TestSuite(_:)` with `test(_:_:)`, `runAllTests()`, `expectEqual` (also with an optional actual value), `expectNotEqual`, `expectTrue`, `expectFalse`, `expectNil`, `expectNotNil`, `expectUnreachable`, and `LifetimeTracked` (a class that counts its live instances, `Equatable` by `value`, with `LifetimeTracked.instances`). `runAllTests` prints `[ RUN      ] Suite.name` and `[       OK ]` or `[     FAIL ]` for each test, counts a `LifetimeTracked` that is still alive after a test as a failure, and stops with `fatalError` when any check failed, so the exit status is not 0.
- The state of the library is a class with static stored properties. A static stored property is a hoisted global (see the static decision) and the prelude is appended after the program, so the initial values of these globals are assigned after the program's own statements; the state is therefore only used where a zero value is valid (`Int`, and an optional array that is created on first use).
- The hoisting of static properties now rewrites `Type.member` inside string interpolations too; before, `"\(Counter.n)"` failed with "cannot find 'Counter' in scope".
- The harness accepts `import StdlibUnittest`.

**Consequences.** 102 tests are applicable and 67 pass; the other 35 stop at a language feature of their own. The cheapest of them: `throws` in a function type (`() throws -> T`, three tests), several patterns after `catch` or `case` with their own `let` (`case let .left(a, b), let .right(a, b)`, `catch Foo.a(let obj) where c(obj),`), `lazy var x = f()` without a type, the attribute `@_marker`, `class override var` (the modifiers in that order), `Hasher` and `hash(into:)`, and a generic superclass named with its own subclass (`class N: G<N>`). Larger: parameter packs (`each T`, five tests), throwing initializers, `self.init` on two paths, and a `switch` over a protocol value. The library has no `checkHashable`, `expectCrashLater`, `.skip` or `.xfail`, and no per-suite setup.

### A wider scope for the Swift tests, and what the new tests still lack (2026-12-20)

**Problem.** All 62 applicable tests passed, but 209 tests were left out for their compile flags and 95 for other `RUN` lines.

**Decision.**

- The harness accepts flags that only change optimization or verification (`-O`, `-Onone`, `-Osize`, `-g`, `-Xfrontend -sil-verify-all`, `-Xfrontend -disable-availability-checking`, `-Xfrontend -enable-sil-opaque-values`, `-swift-version N` and `-target %target-swift-N-abi-triple`), `Double`, the requirements `asserts` and `swift_test_mode_optimize_none`, and `CHECK-DAG` (a group of consecutive `CHECK-DAG` lines matches in any order, each on its own text). Flags that change the language (`-parse-as-library`, `-enable-experimental-feature`) still exclude a test. The applicable tests grow from 62 to 77.
- The other 95 `RUN` lines are Objective-C and C interop (`%clang`, `split-file`, `-x c`) and stay out. Noncopyable types (24), `StdlibUnittest` (33), `Float` and the sized integers (18) and `async` are the next largest groups.
- A switch over nested optionals is exhaustive when the nested patterns cover every case of the payload (`.some(.some(let b))`, `.some(.none)`, `.none`), by recursion over the payload enum; a pattern without a nested part covers its case.
- A value of a type parameter can be printed, interpolated and converted with `String(x)`: it is converted to `Any` and shown through the dispatch chain, as Swift's `print` takes `Any`. `ContiguousArray` is read as `Array` by the lexer. `__owned` and `__shared` on a parameter and `__consuming` before a member are ignored.

**Consequences.** 66 of the 77 pass. The 11 that fail each need a feature of their own: parameter packs (`element_archetype_captures`, `issue-78598`), value generics (`value_generics`), property wrappers, init accessors, `Self` as a result and `override` of a class function dispatched through a metatype (`dynamic_self`, `typeof`), casts of arrays and sets to arrays of protocols (`collection_casts`), a protocol existential whose requirement mentions `Self` covariantly (`closure_zero_size_allocation`), a mutating requirement called through a protocol value (`mandatory_destroy_hoisting_exclusivity`) and `Klass() as! T` to a type parameter (`apply_partial_apply_consuming_elim`). Printing a type parameter value is now allowed, so the old rule that rejected it is gone from the checker tests.

### _silgen_name names a symbol, which a program written in one language does not need (2026-12-20)

**Problem.** `rdar149782365` stopped at `cannot find function '@_silgen_name'`. The attribute gives a function that has a body another symbol name, so that C code can call it; the test only calls the functions by their Swift names and checks that `C()` as a statement releases the instance at once.

**Decision.** `_silgen_name` and its string argument are dropped with the other attributes that have no meaning here, before the declaration is hashed (the item hash does not change when the attribute is added). The function keeps its Swift name as its symbol. A declaration without a body, which would import a C symbol, is still an error.

**Consequences.** All 62 applicable tests of `test/Interpreter` pass, so the first goal of M12c (the applicable tests of the first scope) is met. The harness counts 209 more tests as not applicable because of compile flags, 95 for other `RUN` lines and 22 for `StdlibUnittest`; the next step of M12 is to widen the scope (see the plan above) or to build the `check` command for M12d.

### Double, Optional(_) and for loops over any Collection (2026-12-20)

**Problem.** `statements` ended with `testAnyCollection([1, 2.0, "Hello"])` where `func testAnyCollection(_ c: any Collection)` loops over `c`. It needs `Double`, `Optional(42)` (the `guard let` block), a literal of mixed elements as `any Collection`, and a loop over an existential whose `Element` is unknown. Chosen with the user: `Double` with `Numeric`/`Comparable` conformance, and a dispatch-based iterator for the existential.

**Options.** For `Double`: a new slot type for `f64` (every struct, parameter and result would change); the bit pattern in the existing integer slot. For text: a runtime function that formats in Rust or Cranelift; a prelude function over two intrinsics. For the loop: copy the elements into `[Any]` first; call a hidden requirement of `Sequence` that every conformer answers.

**Decision.**

- `Ty::Double` is a 64-bit pattern in an `I64` slot, so layouts, calls and reference counting are unchanged. `TExpr::Double` holds a literal; arithmetic is `BinOp::FAdd`, `FSub`, `FMul` and `FDiv` (the checker maps `+ - * /` on two doubles, so the type of a chain of them is known without walking it), and the comparisons keep their operators and choose `fcmp` from the operand type. `UnaryOp::ToDouble` and `ToInt` convert by name: `Double(i)` and `Int(d)`; `Int(d)` truncates and traps on `NaN` and on a value out of range. An integer literal becomes a double where a double is wanted (`let x: Double = 3`, `d * 2`, `x += 1`), and a variable of the other type is rejected.
- The lexer reads `digits . digits` and an exponent as one literal, unless the previous token is `.` or `$` (`t.0.1` and `$0.1` keep their integers).
- A double prints through `_doubleText` in a prelude that a float literal or the word `Double` adds. It tries `%.{p}e` for growing `p` until `strtod` reads the text back to the same value (the intrinsics `_doubleExp` and `_doubleParse`, two `StrOp`s over `snprintf` and `strtod`), then lays the digits out as Swift does: positional from `1e-4` up to below `1e16`, `1e-05` and `1.5e+20` outside, `inf`, `-inf`, `nan`, `-0.0`. `Double` conforms to `Numeric`, `Comparable` and `Equatable` and is boxed in `Any`.
- `Collection` is declared with `Sequence`'s prelude; `Sequence` gains the requirement `_anyIterator()` with a default that returns an `ErasedIterator<I>`, a subclass of the class `AnyIterator` whose `next()` returns `Any?`. A `for` over a value of type `any Sequence` or `any Collection` calls `_anyIterator()` where it would call `makeIterator()`. A literal checked against these existentials is an array of `Any`. `Optional(x)` wraps `x` in an optional of its type.
- The driver checks every dirty function before it resolves any of them. A dispatch chain over an existential lists the generic instances that exist when it is built; resolving each function right after its check made the chain of `show` miss `Array<Any>`, which `main` created later, and the call went to the wrong function.

**Consequences.** `statements` passes (61 of 62); only `rdar149782365` (`@_silgen_name`) remains. A `Double` is not `Hashable`, so it cannot be a dictionary key, and a struct with a `Double` member cannot be `Equatable`; there are no `%`, `sqrt`, `Float` or sized integers, and `Double("1.5")` does not exist. The printer allocates several strings per number. A chain of 7500 operators in a debug build is close to the 256 MB stack: the frame of `expr_kind` is 34 KB and the test fails when it grows by about 1 KB, so a change to the checker of expressions should keep its additions out of that function (`double_literals` and `operator_for` are separate for this reason). The functions of `Sequence` and `Collection` conformers are still compiled for every program that names `Collection`.

### Casts to function types and unsafeBitCast (2026-12-19)

**Problem.** `function_metatypes` stopped at `f as! ((Int, Int)) -> Int` (a cast target that starts with a parenthesis) and then at `unsafeBitCast((8080, 9090), to: T.self)`.

**Decision.**

- A cast target that starts with `(` or `[` is read as a full type, so function types, tuples and collections are targets of `as`, `as?`, `as!` and `is`. A function held in `Any` is cast back by the same path as any other value; a cast to another function type fails (`as?` is nil).
- `unsafeBitCast(value, to: T.self)` is a `Retag` of the value to `T`: no code runs. The checker rejects it when both types are known and differ; when either side mentions a type parameter the check is left to the caller, so a generic function may cast to `T` and is correct only for the instances whose layout matches.

**Consequences.** `function_metatypes` passes (60 of 62). `unsafeBitCast` between different known types is rejected even when their layouts would match, and an instance whose layout differs is not detected. The remaining failures are `rdar149782365` (`@_silgen_name`) and `statements` (`Double`).

### Key paths are functions, and Collection, Int.bitWidth and String(_:radix:) exist (2026-12-19)

**Problem.** `external_key_path_ref` needs `KeyPath<Base.Element, Value>`, `\.bitWidth`, `Collection`, a range as a `Collection`, `Int.bitWidth`, `String($0, radix: 2)`, a trailing closure that fills the last member of a generic memberwise initializer, and a closure whose body is only `return expr` in a generic call.

**Options.** For key paths: a builtin generic value type with a getter (room for writable paths and `subscript(keyPath:)`, but a new concept in the checker, monomorphization and reference counting); a type that is only checked; a desugaring to functions. Chosen with the user: the desugaring.

**Decision.**

- The parser turns `\.a.b` into the closure `{ $0.a.b }` and `\T.a.b` into a closure with one parameter of type `T`, and reads the type `KeyPath<R, V>` as the function type `(R) -> V`. A key path is therefore usable wherever a function is, and its root comes from the context as for any closure.
- `Collection` is a protocol that inherits `Sequence` in the sequence prelude, and `Array`, `Set`, `Dictionary`, `String`, `Range` and `ClosedRange` conform. The word `Collection` adds the prelude. `T.Element` is now also an alias of `T.Iterator.Element` in the member types of a generic struct or enum (`type_scope`), not only in functions.
- An initializer of a generic type that is inferred checks a closure argument after the other arguments: the type arguments bound so far give the parameter types of the closure, and each checked closure binds more (the result of one closure types the next). A trailing closure fills the last member.
- A closure that only has `return expr` and no declared result takes the type of `expr`, as `{ expr }` does.
- `x.bitWidth` of an `Int` is 64. `String(n, radix:)` and `String(n, radix:, uppercase:)` call `_intText` of a prelude that the word `radix` adds.

**Consequences.** `external_key_path_ref` passes (59 of 62). Key paths cannot be compared or hashed, cannot be written through (`WritableKeyPath`), and have no subscript, optional-chaining or `[0]` components; `\T.a` accepts only a root that starts with an upper-case letter. `Collection` has no members of its own (`count`, `startIndex`, subscripts). `Int.bitWidth` as a static member and the sized integer types are not provided. The remaining failures are `function_metatypes`, `rdar149782365` and `statements`.

### Destroying a very long chain defers the drops beyond a depth limit (2026-12-19)

**Problem.** `deinit_recursive_no_overflow` frees a list of three million nodes. Each last release called the drop function, which released the next node, so the stack overflowed.

**Options.** Loop inside the drop function over the one member of its own class (handles lists only, and needs a subclass check); give every object a link slot for a worklist (32 to 40 bytes of header, and every layout constant moves); queue only the drops that exceed a depth limit.

**Decision.** The destroy path of a release calls `apus_$destroy`, a function that the backend assembles into every program. It counts the nesting depth in a global. Below 4096 it calls the drop function as before, so the order of `deinit` calls of ordinary programs is unchanged. At the limit it pushes the object on a list of malloc'd nodes (the object keeps its count of 1) and returns. When the outermost call returns, it pops the list and drops each object at depth 1 until the list is empty.

**Consequences.** `deinit_recursive_no_overflow` passes (58 of 62). Beyond 4096 nested levels the order of `deinit` calls differs from Swift. The globals are not thread-safe, as the rest of the runtime. A tree that is deeper than the limit on one side is handled by the same path.

### Casts to optional types, nested patterns, and classes as Equatable (2026-12-19)

**Problem.** `optional` stopped at `as? B?`, then at `case nil` and `case .some(nil)` on an `Int??`, at `class Foo: Equatable` with a top-level `==`, at `test(_:_:)` overloaded by the result of a closure that reads `$0`, at `as? B` on an `A????` and at passing a `B?` where an `A?` is wanted.

**Options.** For patterns: let a payload position hold only `nil`; or let it hold any case pattern (`.some(.some(let v))`) and leave literals out. For `Equatable` on a class: derive `==` from identity; or require the program's own `==` and call it.

**Decision.**

- A cast target may end in `?`. A glued `??` lexes as two `?` (a `??` with a space before it stays the nil-coalescing operator), so `a as? B?? c` is a cast to `B??`. The checker peels the optional layers of the target (`layers`) and of the source (`depth`): it unwraps `depth - layers` layers of the source (a nil there is a failed cast), then casts the remaining `layers`-deep value, keeping a nil at any inner layer as that nil of the target (`.some(.some(.some(.none))) as? B?` is `.some(.none)`). An `as?` to a class from a source that is optional more than once uses the same path, which also serves `is` and `as!`. Only a class is cast this way.
- `Pattern` has a `nested` part next to its bindings: `NestedPattern::Nil` or `NestedPattern::Case`. `case nil` is `.none`. `pattern_test` lowers a pattern against a place expression (the temporary of the subject, or a field of it) and `nested_test` recurses, so a payload that is an enum is tested through its tag and bound through its fields, and the test is a short-circuit `&&` ahead of the bindings. A pattern with a nested part does not mark its case as covered, so a switch that is exhaustive only through nested patterns still needs a `default`. Literal payloads (`.some(5)`) are not read yet.
- A class may declare `Equatable`. `equality_of` calls the operator function `==` for two operands of the class, so `a == b` of optionals of a class goes through it. A class that declares `Equatable` without an `==` is rejected where the comparison is written, not at the declaration.
- An optional of a subclass converts to an optional of its superclass (`Retag`, as the layout is the same), through any number of layers.
- When every overload agrees on the parameter types of a closure parameter and none mentions a type parameter, a closure without a parameter list takes those types; otherwise it still takes `Void`.

**Consequences.** `optional` passes (57 of 62). The remaining failures are `external_key_path_ref` (key paths), `function_metatypes` (`as!` from `Any` to a function type, `unsafeBitCast`), `rdar149782365` (`@_silgen_name`; done, see its decision) and `statements` (`Double`, `Collection`; done, see the Double decision), plus the crash of `deinit_recursive_no_overflow` (fixed since, see the depth limit decision). A generic body with an `Equatable` bound still cannot compare class instances through the program's `==`.

### An instance of a generic class is an AnyObject (2026-12-17)

**Problem.** `hexAddr(XBuffer(...)._storage)` with a `HeapBuf<()>` argument and an `AnyObject` parameter failed with "expected AnyObject, but found HeapBuf<Void>" (`rdar15674812`). `is_subclass` accepted an instance of a generic class as a protocol value only for `Any` or for a protocol with a witness table.

**Decision.** `AnyObject` has no requirements, so it joins `Any` in that list: every class instance, generic or not, converts to it by retagging. A struct or an enum still does not.

**Consequences.** `rdar15674812` passes (56 of 62). Printing an `AnyObject` that holds a generic class instance keeps the known limit of the `AnyObject` printing decision.

### Codable markers, raw types as syntax, payload enums that compare and hash, and optionals in Any (2026-12-17)

**Problem.** `nested_optional_multi_payload_enum_extra_inhabitant` stops at `unknown protocol 'Codable'` and, behind it, needs `enum C: String, Codable`, `enum B: Hashable` with payloads, a struct that holds such an enum and is `Hashable`, a generic function over `T: Codable` with `inout T?`, and `print(data as Any)` for an optional.

**Decision.**
- `Encodable`, `Decodable`, `Codable` (inherits both) and `CaseIterable` are standard protocols without requirements, like `Error`; they cannot be declared again. No `encode`, `init(from:)` or `allCases` exists, so a program that calls them fails to build.
- The first name in the inheritance list of an enum, when it is `Int` or `String`, is a raw type and is dropped by the parser. `rawValue` and `init(rawValue:)` do not exist (the build fails where they are used): the raw values are not modeled yet.
- An enum with payloads can be `Equatable` and `Hashable` when each payload is. `equality_function` compares tags and then the payloads of the case; `hash_function` mixes the tag and the payloads of the case; `==` and a struct member of such an enum use them as leaves. Declaring `Equatable` stays required for `==`, as for a struct member.
- An `Optional` instance and an enum with payloads are conformers of `Any`, so `x as Any` and `[Any]` print `nil`, `Optional(3)` and `circle(2)` as Swift does.

**Consequences.** The harness is at 55 of 62. The test does not check the extra inhabitants that it was written for, since this compiler does not lay enums out that way; it passes because printing and comparing `nil` through `Any` work.

### A type parameter value converts and casts to a protocol when the generic function is instantiated (2026-12-17)

**Problem.** `error_self_conformance` needs six things that were missing: `Error` as a type argument that requires `Error`; printing an enum with payloads; a class in a composition (`Error & C`); a value of a type parameter as a protocol value (`let e: P = x` with `T: P`); `x as? P`, `x as! P` and `x is P` on a value of an unconstrained `T` whose argument is a struct, an enum or a conditional conformer; and the bounds that a signature such as `BoxedError<T>` implies.

**Options.** Decide the conversion in the checker (impossible: the argument is unknown); box every value of a type parameter in generic code (a class argument would be boxed twice and would not match the dispatch chains, which list a class itself and a box only for a value); or emit a node that the instantiation resolves.

**Decision.** The third. `TExpr::ToExistential(value, target)` and `TExpr::CastParam` are created in generic code only. `Rewriter` resolves them in the substitution pass of `instance_for` through a new `convert` closure, once `T` is concrete: a class (or an existential) is retagged; any other value is boxed as `$Box<S>`; `x as? P` is answered by `Signatures::conforms` on the concrete type (conditional conformances included, `Carrier<Error>` conforms through the self conformance of `Error`) and the value is evaluated for its effects; a class argument keeps the runtime test (`runtime`, the old expression), since a class instance can hold anything. Passes that only rename locals (`rewrite_locals`) return `None` and keep the node. `Error` conforms to itself, and only `Error` (not `ErrorRefinement` nor `Error & Other`). A composition may name a class. `existential_conformers` lists the generic instances that conform to the protocol, so a value of `Carrier<MyError>` in a protocol value is printed and dispatched. `Rewriter::conversion` is its own non-inlined function because a larger `expr` frame overflowed the stack on the long operator chain test in a debug build.

**Also.** An enum with payloads prints as Swift does (`reallyImportant("hello")`, `labeled(width: 2, name: "w")`), alone, inside an array, an optional or a tuple and in an interpolation. A generic struct built where the expected type names an existential (`BoxedError(contents: error)` returned as `BoxedError<Error>`) takes its type arguments from the expected type. A function parameter whose type passes `T` directly as an argument of a struct with bounds adds those bounds to `T`, as Swift's requirement inference does (`func f<T>(_ b: BoxedError<T>)` means `T: Error`); only direct arguments of structs are inferred.

**Consequences.** `error_self_conformance` passes (54 of 62). The messages "'is' and 'as' cast class references" stay for a value that is neither a class nor a type parameter. Tests that expected an enum with payloads to be unprintable use an unconstrained type parameter instead. Not done: a value of a type parameter in `switch` with a protocol pattern, requirement inference through nested type arguments and through protocols.

### A default value of a member is checked with the type arguments of the type (2026-12-17)

**Problem.** `class GFoo<T: Initable> { var bas = T() }` failed with "cannot find function 'T'" when `GFoo<Outer>()` was built: `struct_init` checks the default expression of a member at the construction site, where `T` is not in scope.

**Decision.** For a construction with explicit type arguments, a default is checked with the scope replaced by the generic names of the type bound to those arguments, so the caller's own `T` cannot leak in. A call `T(...)` whose name is bound in the scope to a type that is not a type parameter builds that type through `meta_init_of`, as `X.init(...)` does.

**Consequences.** `generic_class_empty_field` passes (53 of 62). A construction that infers the arguments (`Box(value: 1)`) still rejects a default value in a generic type, as before. `T(...)` for a concrete type bound to a name works for a type without type arguments only.

### An inout parameter of a function type is a cell parameter (2026-12-17)

**Problem.** `(inout Int) -> ()` could not be written in a function type, a struct member or a protocol alias, and a closure could not declare `(x: inout Int) in`. The local function decision kept the `inout` flag beside the binding because a function type could not carry it. `function_metatypes` starts with these types.

**Options.** Add an `inout` flag to every function type (unification, keys and code generation change); or write the parameter in the type as the cell that an inout parameter already is in a lifted closure (`cell_of(T)`).

**Decision.** The second, chosen by the user. The parser reads `inout T` in a function type and in the annotation of a closure parameter as the type name `inout` with one argument; `resolve_type` turns it into `cell_of(T)`. `closure_value` declares such a parameter with the plain type and marks it as an inout parameter (also when an unannotated parameter or `$0` meets a cell in the expected function type), so `lift` and `capture::lower` treat it as for a local function. `apply_value` takes an argument as inout (`&x`, with copy-in and write-back) when the declared parameters say so or, for a plain function value, when the parameter type is a cell; a program cannot name `$Cell`, so the two cannot be confused.

**Consequences.** The types of a struct member, a generic member (`var f: (inout T) -> ()`), a protocol alias and a function parameter work, and a closure literal is converted to them. `function_metatypes` still fails, now at `f as! ((Int, Int)) -> Int`: a cast from `Any` to a function type needs a runtime description of function types, and `unsafeBitCast` does not exist; neither is planned. A named function with an `inout` parameter is still not usable as a value.

### preconditionFailure is a fatalError, and statements stops at Double (2026-12-17)

**Problem.** `guard let v = Optional(42) else { preconditionFailure() }` in `statements` was rejected because the else body did not visibly leave the scope.

**Decision.** `preconditionFailure()` and `preconditionFailure("message")` are statements that behave as `fatalError` (same text on standard error, a trap, and a path that ends), unless the program declares a function of that name. `always_returns` matches the name without looking at the declarations, so a user function of that name would also end a path for the `guard` check.

**Consequences.** `statements` is not reachable yet: its last block passes `[1, 2.0, "Hello"]` to `any Collection`, which needs `Double`, `Any` elements and a `Collection` protocol with an unconstrained `Element`. It stays at 52 of 62. `assertionFailure` is still not provided.

### Operator lookup converts tuple labels, and a tuple with the labels in another order is reordered (2026-12-17)

**Problem.** `(1, 2) <+> (3, 4)` with `func <+>(a: Interval, b: Interval)` and `typealias Interval = (lo: Int, hi: Int)` failed with "no operator": the labels are part of the tuple type, and operator lookup compared types exactly although `coerce` already converts between labeled and unlabeled tuples. `(hi: 2, lo: 1) <+> (lo: 3, hi: 4)` needs more: Swift permutes the elements by label.

**Decision.** `Signatures::tuple_converts` holds the rule that `coerce` used inline (same elements, each pair of labels equal or one side unlabeled), and `operand_fits` uses it. `Signatures::tuple_shuffle` finds the permutation when both tuples are fully labeled with the same set of labels and the element types agree by label; `coerce` builds the target tuple from the fields of the bound source, evaluating the source once. `coerce`, `finish_call` and `operator_call` take `&mut self` because the shuffle needs a temporary local.

**Consequences.** `tuples` passes (52 of 62). Swift warns about a shuffle of a tuple that is not a literal; this dialect accepts it silently.

### An optional local var starts as nil, and an unowned local may be optional (2026-12-17)

**Problem.** `unowned var w: C?` followed by uses of `w` (`opt_unowned`) was rejected: a local `var` with no value was an error, and an unowned local had to be a plain class.

**Decision.** The parser gives a mutable local that has an optional type (also `T!`) and no value the value `nil`, as it already did for a member; a `let` still needs a value. An unowned local may have the type `C` or `C?` (and `C!`, `P?` for a class-bound protocol). It keeps the lowering of the unowned local decision: the cell is `$UnownedCell<C?>`, whose member counts the payload as unowned, as an optional unowned member of a struct does.

**Consequences.** `opt_unowned` passes (51 of 62 in the harness; the baseline list has it). `weak` locals and `weak` on a struct member are still rejected.

### Protocol requirements with type parameters (2026-12-15)

**Problem.** `func apply<U: Show>(_ u: U)`, `static func make<U: Show>(_ u: U)` and `subscript<T: Y>(_: T) -> Int { get set }` in a protocol were "a protocol requirement cannot declare type parameters yet", the next gap of `subscripting` behind the static requirements.

**Decision.**

- A `Requirement` carries the names and the bounds of its own type parameters. They are `Param(1)`, `Param(2)`, ... after `Self`, which stays `Param(0)`, as the type parameters of a method follow those of its owner.
- A call through a type parameter (`requirement_arguments`, shared by `witness_call` and `static_witness_call`) checks the arguments, infers the parameters of the requirement from them with `Self` preset, checks their bounds like a generic call, and stores them in `TExpr::Witness::method_args`. The rewriter substitutes `method_args` with the enclosing generic function's arguments, the key encodes them, and `resolve_witness` appends them to the type arguments of the member it picks, so `Q.$get_subscript<Idx>` or the conditional default `Protocol.f[...]<Self, U>` is instantiated like any generic call.
- A conformer's member must declare as many type parameters as the requirement; its labels and types are compared after the requirement's parameters are mapped onto its own. A bound that the conformer asks for must be implied by the bound of the requirement (`U: Show` satisfies `U: Named` when `Named` inherits `Show`), and one that needs more is "needs more than the requirement gives".

**Consequences.** `subscripting` passes (42 of 62). A protocol with a generic requirement is not usable as a protocol value, as before for any requirement that mentions `Self` or a type parameter. An initializer requirement with type parameters is rejected with its own message. A `where` clause on a requirement is not read, and a requirement cannot be called with explicit type arguments.

### Static requirements in a protocol (2026-12-15)

**Problem.** `static func make() -> Self` and `static subscript(_: T) -> Int { get set }` in a protocol were "expected 'func'", and `T.make()` or `t[Idx()]` on a `T.Type` had no meaning: the earlier protocol decisions listed "no static requirement" as a gap, and `subscripting` needs it.

**Decision.** `protocol_decl` reads `static` before `func` and `subscript` and names the requirement as the members of a type are named (`$sfn_make`, `$sget_subscript`, `$sset_subscript`). A call whose base is a type parameter (`T.make()`, `T[i]`) or a local of type `T.Type` (`t.make()`, `t[i] += 1`) is a `TExpr::Witness` with no receiver (`static_witness_call`). `resolve_witness` turns it, once `T` is concrete, into a call of `Owner.$sfn_make` (or the static accessor) with the type arguments of the owner. A conformer must declare a static member of that name with the labels and types of the requirement, after `Self` is replaced by the conformer; a static subscript requirement without `set` rejects an assignment.

**Consequences.** Only requirements of functions and subscripts are static; a `static var` requirement and a default implementation of a static requirement in a protocol extension are not supported, and a requirement with type parameters is still rejected. The bare name of a static member inside its own type is still not in scope, so an implementation writes `QS.store`. `subscripting` now stops at the generic subscript requirement (`subscript<T : Y>(_: T) -> Int { get set }`); the suite stays at 41 of 62.

### Names in backticks (2026-12-15)

**Problem.** `func `subscript`()` in `subscripting` was "expected '(' after the name of an operator function": the lexer read the backtick as an operator character.

**Decision.** The lexer reads `` `name` `` (letters, digits and `_` between the backticks) as the identifier `name`, so a backticked name and the plain name are the same name, and the function `subscript` lives next to a `subscript` declaration (the parser reads each by its position). `subscript_requirement` of a protocol reads the type parameter list, so `subscript<T: Y>(_: T)` reaches the existing message that a protocol requirement cannot declare type parameters yet.

**Consequences.** A backticked reserved word that the parser treats as a keyword (`class`, `let`, `in`) is still read as that keyword, so it cannot be used as a name yet. `subscripting` now needs two features before it can pass: a protocol requirement with type parameters (`subscript<T: Y>(_: T) -> Int { get set }` called through a type parameter) and static requirements in a protocol (`static subscript<T: Y>`, called on `T.Type`); the suite stays at 41 of 62.

### for case loops and the optional pattern (2026-12-15)

**Problem.** `for case let i? in OptionalArr` and `for case let i? in OptionalArr where i != 3` were "expected a name", the first error of `statements`.

**Decision.** The parser reads `for case <pattern> in <sequence> [where <condition>]` as `for $case in <sequence> { if case <pattern> = $case { <body> } }`, with the `where` condition as an `if` inside the match, so `break` and `continue` keep meaning the loop. A pattern after `let` or `var` that is a name followed by `?` is the pattern `.some(name)`, in `for case`, `if case`, `guard case`, `while case` and `switch`.

**Consequences.** `statements` now stops at `unknown type 'Collection'` (`any Collection` over `[1, 2.0, "Hello"]`, which also needs `Double`), so the suite stays at 41 of 62. A bare `case x?` without `let`, `x?` inside a tuple pattern and a nested optional pattern are not supported.

### A typealias in a protocol body is substituted where the protocol is parsed (2026-12-15)

**Problem.** `typealias Mutator = (inout Input) -> ()` in a protocol body was "expected 'func'", the first error of `function_metatypes`.

**Decision.** `protocol_decl` reads `typealias` and keeps the alias in the parser for the rest of the body; `type_ref` replaces a use of the name, at any depth of a type (`[Pair]`, `(Input) -> Pair`), by its target, so the requirements are stored with the written-out type. The aliases are dropped at the end of the protocol.

**Consequences.** The alias exists only inside the protocol body: `T.Pair` from outside, an alias that depends on another declared later, and a protocol alias in a conformer are not supported. `function_metatypes` now stops at the next line, `(inout Input) -> ()`: a function type with an `inout` parameter is not supported (a function value cannot take an inout argument), and the test also needs `unsafeBitCast`, so it stays out of reach. The suite stays at 41 of 62.

### UnicodeScalar(...) is a call of its own (2026-12-15)

**Problem.** `UnicodeScalar` was only another name of `Character` as a type, so `UnicodeScalar(65)!` in `simple` was "cannot find function 'UnicodeScalar'".

**Decision.** `UnicodeScalar(x)` checks `x`: an `Int` gives an optional character that is `nil` when the value is negative, above U+10FFFF or a surrogate (`0xD800...0xDFFF`), and the character otherwise, built with one `Select` over a bound temporary; any other argument takes the rules of `Character(...)` (a character stays, a string must hold one character, and it is not optional).

**Consequences.** `simple` passes (41 of 62). `Character(65)` still traps on an invalid value instead of returning an optional, as before. There is no `UInt8` or `UInt32` argument form, so the non-failable `UnicodeScalar(UInt8)` of Swift does not exist.

### An overload is chosen by the result of a closure, and the closure forms behind it (2026-12-15)

**Problem.** `closures` calls `map({()})` and `map({(x: Int) -> Int in x})` with `func map<T>(_ fn: (T) -> ())` and `func map<T,U>(_ fn: (T) -> U)` in scope, and expects the Void overload for the first. It also applies closure literals where they are written, ignores parameters with `_, _, _, _`, and prints an array of functions.

**Decision.**

- `candidate_score` gives one more point to a candidate whose function-typed parameter has a result that mentions no type parameter, so `(T) -> ()` outranks `(T) -> U` when both unify; a closure that returns a value still reaches only `(T) -> U`.
- A closure with no parameter list takes as many parameters as the function type wants and ignores them. A parameter type that nothing fixes is `Void` (`check_values`), and with several overloads of one arity `best_candidate` checks such a closure as taking `Void` parameters.
- A closure body of several statements with no value to return has the result `Void`; one that returns a value still needs `-> Type`. A single expression that is a call with no value (`print(x)`) or `()` is a valid body, and `()` is a valid statement.
- `(closure)(args)` is a statement, and `_` may name several parameters of one closure (each is a hidden `$unusedN`).
- A function value is shown as `(Function)` in `String(describing:)`, an interpolation and inside an array.

**Consequences.** `closures` passes (40 of 62). The tie-break counts, like the where-clause choice, and does not follow Swift's ranking; two overloads that differ in another way stay ambiguous. A parameter fixed to `Void` only because a closure had no list can make `T` a `Void` where Swift would report that `T` cannot be inferred.

### Mutating methods and initializers of a basic type (2026-12-15)

**Problem.** `extension Bool: Initializable { init() { self = true } }` and `extension Int { mutating func ... }` were rejected ("a method of 'Bool' cannot be mutating, an initializer or a deinit"). The first form is what `closures` needs; the second was refused on purpose, since a basic value has no storage to write through.

**Decision.** The receiver of a `mutating` method of `Int`, `Bool`, `String` or `Character` is an `inout` parameter (`ParamSig::as_inout`): the body declares `self` as a mutable inout parameter, like any `inout` argument, and the caller passes it through `inout_argument` on a synthesized `&base`, so the new value is written back to a variable, a member or an element, through the ordinary update path. A constant is rejected as for other mutating methods. An initializer of a basic type is checked like an enum initializer: `self` starts as the zero value and must be assigned on every path. `Bool(...)`, `Int(...)`, `String(...)` and `Character(...)` call a declared initializer when its labels fit the call, and the builtin conversion otherwise. A protocol `init()` requirement is met by it, so `T()` works in a generic function.

**Consequences.** As for enums, a statement like `let n = x.bump()` that uses the call as a value is limited to what `inout` arguments allow in expressions. `deinit` and `override` stay errors. The test behind `closures` now stops at `no overload of 'map'`: `func map<T>(_ fn: (T) -> ())` and `func map<T,U>(_ fn: (T) -> U)` are told apart by a closure that returns nothing, which the overload choice does not do yet.

### .zero for Int and implicit members in generic parameters (2026-12-15)

**Problem.** `isLessThan(lhs: .zero, rhs: .zero)` on a `Foo<Int>.Inner3<Bool>` stopped at "'.zero' needs an enum type from its context, but found Int", for two reasons: `Int` had no `zero`, and the parameter type `T` of a generic method gave no expected type to its argument.

**Decision.** `implicit_member_value` returns `0` for `.zero` when the context is `Int`. In `check_values` an argument that is an implicit member and whose parameter mentions a type parameter is checked with the closures that wait for the others: the other arguments and the receiver are unified, and the parameter type that results (after the rewrites of the same-type requirements) is the expected type of the member.

**Consequences.** `where_clause_contextually_generic_decl` passes (39 of 62), with the conditional initializers, the where clauses on nested types and the conditional defaults of the earlier decisions. Only `zero` is added to `Int`; `Int.max`, `Int.min` and the explicit `Int.zero` are not, and nothing else is `.zero` yet (no `Double`). An implicit member whose parameter type no other argument fixes fails as before.

### Defaults of a protocol extension are chosen by the associated types of the conformer (2026-12-15)

**Problem.** Three `func overload()` in `extension RefinedProtocol`, with `where Assoc == Bssoc`, `where Assoc == Self` and `where Assoc: Sequence, Bssoc == Assoc.Element`, stopped at "'Assoc' is not a type parameter of this declaration", and once accepted would have been ambiguous: which one runs depends on the conformer.

**Decision.**

- In a protocol extension every requirement of the `where` clause except those on `Self` itself is read as a requirement on a projection of `Self`: `register_func` turns a same-type requirement into a rewrite (`Assoc == Self` included, which is allowed there) and a conformance into a projected bound, and a conformance to `Sequence` adds the paths below it (`Assoc.Element`) to the scope for the next requirement.
- The members get the shape and `where` names of the earlier decisions (`overload()[Assoc==Bssoc]`). For a receiver that is a type parameter, an associated type or a protocol value, `method_candidates` drops a conditional name whose plain name is a requirement, so the call stays a witness call.
- `extension_method` (used by `resolve_witness` in `mono`, where `Self` is concrete) takes the candidates `Protocol.name[...]` for which `unsatisfied_bound` and `unsatisfied_projection` find nothing wrong and keeps the heaviest (same-type requirements count twice, then conformances); on an unknown type it returns the first name, which is enough for the conformance check.
- `assoc_binding` resolves an alias with the other aliases of the same type in scope (`typealias Assoc = Array<Bssoc>`).

**Consequences.** `where_clause_contextually_generic_decl` now stops at `'.zero' needs an enum type from its context, but found Int`: `Int.zero` as an implicit member, and the parameter types of a method of `Foo<Int>` as the expected type of its arguments. `Self.self` and `Assoc.self` in a string interpolation are not tried yet. The choice is by the sum of weights, as for initializers; two defaults with unrelated requirements of equal weight pick the first in name order without an error. A requirement that is not a requirement of the protocol, only an extension method with conditional versions, still has no way to be called through a type parameter.

### Methods that differ only by their where clauses coexist (2026-12-15)

**Problem.** Two methods with one name and one parameter list, in a type or in extensions with different `where` clauses, were "duplicate function".

**Decision.** `disambiguate_overloads` counts members by name and parameter shape; a repeated one is named by shape (as an overloaded method is) and then by the text of its `where` clause, so every candidate keeps the `base(` prefix that method lookup uses. `method_member` narrows the candidates of one parameter list by the type arguments of the receiver with the same code as an initializer (`narrow_same_shape`): the requirements that hold, then the most specific, where a same-type requirement outweighs a conformance; the receiver parameter is left out of the comparison because a fixed parameter changes its type.

**Consequences.** A receiver that is a type parameter, an associated type or a protocol value keeps the earlier behavior: two such candidates are ambiguous. A protocol extension cannot yet hold methods that differ only by their `where` clauses on associated types (`Assoc == Bssoc`): the choice has to wait for monomorphization, when the associated types are known. `where_clause_contextually_generic_decl` stops there (`'Assoc' is not a type parameter of this declaration`).

### Initializers that differ only by their where clauses coexist (2026-12-15)

**Problem.** `init()` and `init() where U == T` in one type were "duplicate initializer", because the name of an initializer is made of its labels and parameter types only.

**Decision.** `disambiguate_overloads` appends the text of the `where` clause to the name of every initializer whose name is shared (`Box.init(_:Int)[T==Int]`), so each one has its own signature, with the requirements already turned into fixed parameters and bounds. `init_call` then narrows candidates of the same parameter list before the usual overload choice: with type arguments known (written, `Foo<Bool>.Inner<Bool>()`, or taken from the expected type) it keeps those whose same-type requirements and bounds hold and, among them, the most specific, where a same-type requirement counts twice as much as a conformance; with no type arguments it takes the least constrained. Two initializers with the same `where` clause stay a duplicate.

**Consequences.** `let b: Box<Int> = Box(1)` still cannot choose, because a generic type without arguments is rejected earlier. Specificity is a count, not Swift's partial order, so two unrelated requirements of the same weight are ambiguous. Methods with the same shape and different `where` clauses are not covered: they need the same naming and a choice by the type of the receiver, and a protocol extension also needs a choice on associated types. `where_clause_contextually_generic_decl` now stops at `'Assoc' is not a type parameter of this declaration`, the overloaded methods of a protocol extension.

### Hashable is a standard protocol that inherits Equatable (2026-12-14)

**Problem.** `where_clause_contextually_generic_decl` stopped at `unknown protocol 'Hashable'`. Keys of a `Set` and a `Dictionary` were already checked structurally (`Signatures::hashable`), but nothing could name the property in a bound.

**Decision.** `Hashable` is declared next to `Equatable` and `Comparable` in `standard_protocols`, inherits `Equatable` and has no requirements, and cannot be declared again or used as a protocol value. A type conforms when it is declared `Hashable` and every member can be hashed (a conformance of a type with a member that cannot, such as a class, is an error), and a basic type, an enum without payloads, a tuple or an array of such conforms without a declaration. A parameter bounded by `Hashable` has `==` and can be a key or an element of a `Set<T>` or `[K: V]` in the generic body.

**Consequences.** `hash(into:)` and `hashValue` do not exist, so a type cannot hash by only some of its members: the hash always uses all members and the equality is the member-wise one. The test behind it now stops at `duplicate initializer 'Foo$Inner3.init()'`, two initializers that differ only by their `where` clauses.

### #function is a string literal read by the parser (2026-12-14)

**Problem.** `defer` compares `#function` with itself, and `where_clause_contextually_generic_decl` prints it; the identifier was not in scope.

**Decision.** The parser keeps the display name of the declaration whose body it reads and turns `#function` into a string literal of it. The name is `name(label:_:)` for a function, a method or a static method, `init(label:)` for an initializer, the name of the property for an accessor (`$get_x` and the other accessor forms), and `main` at the top level. A closure, a nested block and a string interpolation see the name of the enclosing declaration; a local function sees its own. The literal is part of the item text, so editing a function changes only its own hash.

**Consequences.** `defer` passes (38 of 62). The name of a local function and of a closure inside an accessor follow the enclosing declaration as described, not what Swift prints in every case; `#file`, `#line` and the other literals are not supported. `where_clause_contextually_generic_decl` now stops at `Hashable`.

### Sequence gets extension methods and an Element (2026-12-14)

**Problem.** A `Sequence` had no `map` or `filter`, a protocol extension could name an associated type only as `Self.Item`, and `S.Element` did not exist. A builtin collection never looked at protocol extensions, so a method of an extension of `Sequence` could not be called on an `Array`, a `String` or a range.

**Decision.**

- The sequence prelude declares `extension Sequence` with `map`, `filter`, `compactMap`, `reduce`, `forEach`, `allSatisfy`, `contains(where:)` and `first(where:)`, all returning arrays or values and written with `for`.
- `member_scope` adds the bare name of every `Self.` projection for the members of a protocol, so `Item` and `Iterator.Element` work in a protocol extension. `scope_for` adds `S.Element` as another name of `S.Iterator.Element` for a parameter bounded by `Sequence`, in a signature, a `where` clause and a body. It is not an associated type: a conformer cannot bind it.
- A method call on a `Character`, a `String`, an array or a table first runs the builtin method; when that fails with "has no method" and a protocol extension has the name, the call goes the general way. A builtin method therefore wins over an extension method of the same name.
- The parameter types of a closure argument are rewritten by the same-type requirements of the caller (`S.Element == Int` makes `$0` an `Int`).

**Consequences.** `map` and `filter` of a `Sequence` return arrays, as Swift's do, but they are eager and take non-throwing closures. A conformer cannot define `Element` to differ from `Iterator.Element`. `Sequence` has no `min`, `max`, `sorted`, `enumerated`, `zip`, `prefix`, `joined` or `count`; the builtin collections keep theirs. `LazySequence` still has its own methods and is not a `Sequence`. The failed builtin attempt may leave unused temporaries in the function being checked.

### String and ranges conform to Sequence (2026-12-14)

**Problem.** A `String` or a range could not be passed to a function bounded by `Sequence`, because the conformance of the builtin collections had been given only to `Array`, `Set` and `Dictionary`, and a range is not a value.

**Decision.** The sequence prelude adds `extension String: Sequence` (elements are `Character`, through `IndexingIterator`), and the structs `Range` and `ClosedRange` with `lowerBound` and `upperBound`, both over `Int`, which yield through `RangeIterator`. An extension of `String` or another primitive may declare type aliases (kept in `builtin_aliases`, read by `assoc_binding` for `String`). A range written as an expression, outside a `for`, a `switch` case, a subscript or `zip`, is checked as `Range(lowerBound:upperBound:)` or `ClosedRange(...)`; without the prelude it is still an error that says so. `for i in a..<b` is unchanged and still a plain counting loop.

**Consequences.** `Range` and `ClosedRange` are not generic, so `Range<Int>` cannot be written as a type, and they have no `contains`, `count` or other members. A range of `Character` is not a value. The range code lives in a function of its own because a bigger `expr` made the deep-expression test overflow the stack in debug builds. The prelude grew, so a program that names `Sequence` now carries the iterators of four more types.

### A string literal is a Character where a type argument says so (2026-12-14)

**Problem.** `typealias BChar = B<UnicodeScalar>` and `BChar("2")` failed with "expected Character, but found String": the argument of a generic initializer is checked before its parameter type is known, so the literal stayed a `String`, and inference then refused to unify it with the preset `Character`.

**Decision.** `infer_with` skips an argument that is a one-character string literal when the parameter is already `Character`, and `coerce` turns a string literal into a character literal when the expected type is `Character`. The check that the literal holds exactly one character stays in `character_literal`.

**Consequences.** `constructor` passes (37 of 62). A literal still needs a known `Character` at the call: `Box("2")` with the type argument inferred from the literal is a `String`, as in Swift. A string constant held in a variable is not converted.

### Sequence and IteratorProtocol come from a prelude, and a for loop over them is lowered (2026-12-14)

**Problem.** `algorithms` stopped at `unknown protocol 'Sequence'`, and it needs a generic function over `Seq.Iterator.Element`, `for` over a value of a type parameter, `append(contentsOf:)` and `lazy.reversed()`. Chosen with the user: define the protocols in Swift source and lower the loop, instead of building the conformance of the builtin collections into the checker.

**Decision.**

- `sequence_prelude.swift` declares `IteratorProtocol` (`Element`, `mutating next()`) and `Sequence` (`Iterator`, `makeIterator()`), and conforms `Array`, `Set` and `Dictionary` to it through an `IndexingIterator<Element>` struct. It is read only when a program names `Sequence` or `IteratorProtocol`, like the other preludes. `Sequence` has no `Element` of its own; write `S.Iterator.Element`.
- An extension of `Array`, `Set` or `Dictionary` may declare type aliases: they are kept in `builtin_aliases` and read by `assoc_binding`.
- `for x in e` over a type that is not a range, an array, a set, a lazy sequence or a string, and that conforms to `Sequence` (a type, a parameter bounded by it, or an associated type with that bound), becomes `var $iterator = e.makeIterator(); while let x = $iterator.next() { ... }` and is checked as a block, so `break`, `continue` and `defer` keep working.
- Inference of a type parameter that no argument names runs over the rewrites of the signature in both directions until nothing changes, so `Seq.Iterator.Element == Inner, Inner.Iterator.Element == Element` binds `Inner` and then `Element`.
- `a.append(contentsOf: s)` as a statement is `for e in s { a.append(e) }`, and `LazySequence` has `reversed()`, which reads the whole sequence on the first element.

**Consequences.** `algorithms` passes (36 of 62). A `for` over a dictionary through `Sequence` gives tuples without labels. `String`, ranges and `LazySequence` do not conform to `Sequence`, so they cannot be passed to a function bounded by it. `Sequence` has no `map`, `filter` or other extension methods, no `Element` alias and no `underestimatedCount`. `append(contentsOf:)` is only a statement and not an expression. A program that declares its own `Sequence` gets the prelude as well, as with the other preludes. `where_clause_contextually_generic_decl` still needs `Hashable`, `#function` and methods overloaded by their `where` clauses.

### Same-type requirements on the type parameters of a declaration (2026-12-14)

**Problem.** `where V == T.Iterator.Element` on a function and `struct Inner2 where T == String` on a type nested in a generic type were rejected as unsupported by the parser.

**Decision.** The parser keeps a same-type requirement on an own parameter as part of the context. For a function, `register_func` treats it like a requirement on a projection: it becomes a rewrite of the parameter, and `infer_with` binds a parameter that no argument names from the rewrite when its target resolves to a concrete type. For a struct or class, `StructDecl` carries the requirements; `instantiate_struct` rejects an argument that differs from the required type (skipped while an argument still holds a parameter), and `register_func` adds them to the context of every member, which reuses the fixed-parameter path of constrained extensions. The user chose to enforce it as a constraint of the type, not only on its members.

**Consequences.** A requirement between two parameters of the declaration (`where T == U`) is still rejected. `where_clause_contextually_generic_decl` stays out of reach: it also needs `Hashable`, `#function`, `Sequence` and methods overloaded by their `where` clauses. `algorithms` now stops at `unknown protocol 'Sequence'`. Enums do not take a where clause with a same-type requirement yet.

### An initializer of a plain type may declare type parameters (2026-12-14)

**Problem.** `init<T>(_ x: Int, _ y: T)` in a non-generic type failed with "an initializer can declare type parameters only in a generic type". The check hid the real cause: `has_type_parameters` looked for `<` after a name token, and an initializer has none, so such an initializer was never an item marked generic and the driver could not find it as a generic function.

**Decision.** `has_type_parameters` looks for `<` right after `init`; the restriction in `register_func` is removed. Bounds on the initializer's own parameters work as for any generic method.

**Consequences.** `constructor.swift` is expected to get further (it now stops at `expected Character, but found String`). The test that asserted the restriction is replaced by one that runs a struct and a class.

### A static member is reached through a subclass (2026-12-14)

**Problem.** `class Derives: Holder {}` with `static var i` in `Holder` made `Derives.i` fail with "cannot find 'Derives' in scope", for a stored static (hoisted to a global named after the declaring type) and for a computed one (`Holder.$sget_i`).

**Decision.** `hoist_static_properties` records the superclass of every class (`class Name<...>: Parent`) and rewrites `Type.member` to the global of the nearest ancestor that declares the static, also when the type is written with arguments (`Sub<Int>.count`). The checker's `static_getter` walks the superclass chain by name (`Signatures::superclass_name`) for a computed static, so a read and an assignment (`Sub.level = 7`) reach the accessors of the ancestor.

**Consequences.** A static member is still one variable shared by the whole hierarchy, and a subclass cannot redeclare it. `Self.x` and a bare static name inside the type remain unsupported. `properties.swift` now stops at an initializer that assigns a property with observers (`init() { x = 0 }` reports "cannot assign to 'x': it is a constant"), the next gap there.

### The memberwise initializer of a subclass applies the defaults of inherited members (2026-12-14)

**Problem.** `class Base { var a: Int = 1 }` and `class D: Base { var c = 3 }` made `D()` fail with "expected the label 'a' here": the memberwise initializer lists the inherited members first, and looked for a default only in the declaration of `D`.

**Decision.** `Signatures::inherited_default` walks the superclass chain for the default of a member, and `struct_init` takes the default of a member from its own class or, failing that, from an ancestor. The default is checked where the initializer is called, as for an own member. `defaults` (whether the member list may be shortened) and the generic-type rule read the same function. A written initializer needed nothing: it calls `super.init`, which already applied the defaults of its own class.

**Consequences.** `properties.swift` gets past `Derived<Int>()` and now stops at `DerivesHasStaticVar.a`: a static member is reached through a subclass (`Sub.x` for a static `x` of the superclass), which `hoist_static_properties` does not rewrite because it only knows the declaring type.

### A stored property of a generic class can be overridden (2026-12-14)

**Problem.** `class Derived<T>: Base<String> { override var value: String { didSet { } } }` failed with "'$set_value' is marked 'override', but no superclass has it". `stored_accessor_items` found the superclass through `superclass_name`, which read the name only when `:` follows the class name directly, so a subclass with type parameters had no superclass, and a generic base was rejected on purpose ("cannot be overridden yet").

**Decision.** `superclass_name` skips the balanced `<...>` of the class's own parameters. The accessor items `Base.$get_x` and `Base.$set_x` of a generic base are made with the generic flag, like any member of a generic type: they are generic functions over the parameters of `Base`, so the type of the property may mention them.

**Consequences.** Reads and writes through `Base<String>` dispatch to the override, and the observers of the subclass wrap the store, as for a class without parameters. `properties.swift` now stops at `Derived<Int>()`, which needs the default value of an inherited member (`var value: String = ""` in the base): the memberwise initializer of a subclass still asks for every inherited member, the gap that was already recorded for default values.

### A top-level variable may have willSet and didSet (2026-12-14)

**Problem.** `var flag: T? { didSet { ... } }` at the top level was a parse error, because `hoist_global_properties` cut out only computed variables and left a variable with observers in place.

**Decision.** `hoist_global_properties` keeps the declaration (`var x: T = v`, with `= nil` added for an optional type without a value, as for members) and emits the observers as the functions `$gwillSet_x(_ newValue: T)` and `$gdidSet_x(_ oldValue: T)`, next to the `$gget_`, `$gset_` and `$gmodify_` functions of a computed variable. `global_observed_assign` runs first among the assignment forms: when one of the two functions exists, `x = v` and `x op= v` evaluate the new value once into a hidden local, call `willSet`, read the old value when there is a `didSet`, store with `raw_assign` set, and call `didSet`. The functions are ordinary ones, so every function sees the variable and an edit of an observer leaves the rest alone.

**Consequences.** Assignments inside the observers of the variable itself store without observing (the current function is checked by name). As for members, an in-place change such as `append` does not run the observers, and neither does an `inout` argument. A local variable that shadows an observed global would be treated as the global when it is assigned; this is not checked.

### class var, class let, class func and class subscript are static members (2026-12-14)

**Problem.** `class var x: Int { get set }` in a class body was a parse error (`expected '{'`), the only `expected '{'` left in the survey.

**Decision.** `without_modifiers` in `items` reads `class` before `var`, `let`, `func` or `subscript` as `static`, so the member is the receiver-less function or the hoisted global of the static decision, read and assigned as `Type.x`.

**Consequences.** A class member is not dispatched dynamically and a subclass cannot override it; Swift allows both. `properties.swift` now gets past the items stage and stops at `var x: T? { didSet { ... } }` at the top level (observers on a global variable without a value), which is the next gap there.

### Only an initializer in the body of a type replaces the memberwise initializer (2026-12-14)

**Problem.** `struct S { var a = 1; var b: Int }` with `extension S { init(q: String) { ... } }` lost `S(a: 5, b: 6)`: any initializer made the type's memberwise initializer unavailable, and the call was checked against the extension's initializer only. In Swift only an initializer declared in the body has that effect.

**Decision.** `items` marks the members it takes out of an extension (`Item::is_in_extension`, mixed into the signature hash so moving an initializer between the body and an extension changes the digest) and the driver passes the mark on as `FuncDecl::in_extension`. `Signatures` records the owners that have an initializer written in a body. A call of a type uses its initializers when the owner has one in the body, when it is an enum, or when the labels of the call fit an initializer (`declares_init_for`, which the collection initializers use as well); otherwise a struct falls back to the memberwise initializer. A struct initializer whose body assigns `self` as a whole (at its top level or in an `if`) is checked like an enum initializer, and the default values of its members are not prepended to it (they were the reason `self = S(a: 2, b: 3)` was rejected).

**Consequences.** A class gets the same fallback, although a Swift class has no memberwise initializer at all; that is the dialect's own rule and is unchanged for classes that declare an initializer in the body. An extension initializer whose labels equal those of the memberwise initializer shadows it, where Swift reports a redeclaration. `class_in_constrained_extension` already passed; the three gaps found behind it are now all closed.

### A reference to a cell is not lowered again (2026-12-14)

**Problem.** Assigning a member of a struct variable that a closure captures (`var s = S(a: 1); let g = { s.a }; s.a = 2`) crashed with a null write, in a plain function as well as in a struct initializer, where a closure always captures `self` because every enclosing name is a capture candidate (`lift` adds `self` to the candidates) and a captured local is held in a cell.

**Cause.** `capture::lower` rewrites `AssignField` on a celled local into an `AssignPath` whose base is the cell reference `Local(holder, cell type)`. `Rewriter::stmt` visits the expressions of a statement the hook returned, and the expression hook turned that reference into a field read of the cell once more, so the base was the loaded first slot of the struct instead of the address of the struct. An expression the hook returns is not visited again, which is why reads were never affected.

**Decision.** The expression hook leaves `Local(holder, ty)` alone when `ty` is the cell type of that holder. Original references carry the type of the value, which is never the cell type, so the two cannot be confused.

**Consequences.** A struct initializer may declare closures. Not changed: a closure that does not mention `self` still captures it in an initializer or a method (a cell and a retain for nothing), which is a possible optimization.

### The initializer check looks into closures (2026-12-14)

**Problem.** `init_check` counted every closure as a use of `self`, so `self = [Bar(), Bar()].map { $0.foo }` in an initializer was rejected with "'self' is used before it is assigned" although the closure never mentions `self`.

**Decision.** A closure uses `self` when a capture entry names `self` or a member (or its value does), or when its body does, with the closure's parameters shadowing members. The body is scanned with a copy of the scanner state so the closure's locals do not leak out.

**Consequences.** `class_in_constrained_extension` passes (35 of 62). Found on the way: a closure declared in the initializer of a struct crashed at run time, see the cell decision below.

### An initializer may have a where clause (2026-12-14)

**Problem.** `items` copies the `where` tokens of an extension into the header of each member it extracts, but `init_decl` did not parse a `where` clause, so every initializer of `extension Array where Element == Foo` failed with `expected '{'`.

**Decision.** `init_decl` parses the clause with `where_clause`, as `func` does; bounds on the initializer's own parameters are merged and the rest becomes the context of the `FuncDecl`, which the signature code already handles for methods (a same-type requirement on an owner parameter becomes the fixed type of the receiver).

**Consequences.** `class_in_constrained_extension` now stops at `self = [Bar(), Bar()].map { $0.foo }` in the initializer ("'self' is used before it is assigned"), which is the next gap. A same-type requirement on a parameter of the initializer itself is still the unsupported one described in the parser.

### An initializer in an extension of Array, Set or Dictionary assigns the whole collection (2026-12-14)

**Problem.** `extension Array { init(twice x: Element) { self = [x, x] } }` registered, but `[Int](twice: 3)` went to the builtin collection constructor and failed with "Array takes a set or an array...", and the body was rejected because a collection has hidden members that an initializer cannot set one by one.

**Decision.** `collection_init` first looks for a declared initializer whose labels (after default completion) equal the call's labels and, when there is one, calls `init_call`; the builtin forms (`Array(x)`, `repeating:count:`, `uniqueKeysWithValues:`, `grouping:by:`) are tried only otherwise. The initializer body is checked like that of an enum: `self` starts as a zero value and must be assigned on every path, then it may be mutated (`self.append(x)`).

**Consequences.** A user initializer with the same labels as a builtin form shadows it. An initializer in a constrained extension (`where Element == Foo`) still fails to parse (`expected '{'`).

### A member without a type takes the type its default constructs (2026-12-14)

**Problem.** `class Bar { var foo = Foo() }` was rejected with "give the member 'foo' a type", because the parser inferred a member type only from an `Int`, `Bool` or `String` literal. `class_in_constrained_extension` starts with it.

**Options.** Infer the type in the checker from the checked default expression; or extend the syntactic inference of the parser to calls of a type.

**Decision.** The second. `Signatures` is built from declarations before any body is checked, so a field type must be known without checking expressions. A call whose callee starts with an uppercase letter (`Foo()`, `Box<Int>(value: 4)`, `[Int].init()` through `TypeCall`) gives its type.

**Consequences.** A generic type constructed without arguments (`Box(value: "s")`) still fails, with the arity message of the type. `class_in_constrained_extension` now stops at its next gap, which is three separate features: an initializer in an extension of `Array` (`init(withAThing:)` with `self = [...]`), an initializer in a constrained extension (`expected '{'`), and the memberwise initializer being hidden by an initializer declared in an extension. The same-type requirement on a parameter of the declaration itself (`where V == T.Iterator.Element`) was examined and left: both tests behind it need `Sequence` or `#function`, so fixing the error alone passes nothing.

### Lazy properties are desugared into a backing property and a computed property (2026-12-06)

**Decision.** `items` rewrites `lazy var x: T = e` in a type body into `var lazy_storage_x: (T)? = nil` and `var x: T { get { ... } set { ... } }`: the getter returns the backing value when it is there, otherwise evaluates `e`, stores it and returns it, and the setter stores `newValue`. The getter is `mutating` in a struct or an enum. A lazy property needs a type annotation and an initial value. The backing property is an ordinary member and not a `$` one, because the memberwise initializer does not apply the default of a hidden member. Three things the desugaring needs came with it: a closure literal followed by `(` is applied in place (the expected type of the call becomes its result type), and a computed property whose type is a function type can be called as `name(args)`.

**Consequences.** A struct that has a lazy property prints its backing member too. A lazy property of a class is evaluated with `self` available, so `[unowned self]` captures work. `capture_unowned` passes (33 to 34); `properties.swift` now stops at `class var`.

### Autoclosure parameters and primitive conformers of protocol values (2026-12-06)

**Problem.** `bool_as_generic` writes `y: @autoclosure () -> BooleanProtocol` on an operator whose operands are `Bool`, and `extension Bool: BooleanProtocol`.

**Decision.** `@autoclosure` is kept by the lexer and the parameter parser as a flag on `Param` and `ParamSig`. `check_values` wraps an argument that is not a closure literal in a closure without parameters. A custom operator whose operand types find no function retries with the later operands as `() -> T`, and when the function it finds has an autoclosure there, the call goes through `call_with`. `operator_function` also accepts a function whose protocol-valued parameters the operands conform to, and the closure types whose results do. `existential_conformers` lists the primitive types that conform through an extension, boxed like a struct.

**Consequences.** A closure literal passed to an autoclosure parameter is taken as the closure, not as the value. `nested_optional_multi_payload_enum_extra_inhabitant` stays out of reach: it needs `Codable`, function types with `inout` parameters (a function value cannot have an inout parameter at all yet) and `print(x as Any)`. `bool_as_generic` passes (32 to 33).

### An initializer calls super.init() by itself at its end (2026-12-06)

**Decision.** `with_implicit_super_init` appends `super.init()` to the body of a class initializer that has no `super.init` or `self.init` call, when the superclass has an initializer without parameters, or has no initializer and no members. It runs before the initialization check, so the existing rules (own members first, no `self` before the call) apply to it.

**Consequences.** The call runs at the end, so the superclass initializer prints after the subclass body, as in Swift. An early `return` leaves the call out and is rejected as before. `issue-53000` passes (31 to 32).

### A collection literal sees through the optionals of its expected type (2026-12-06)

**Decision.** `ArrayLiteral` and `DictLiteral` strip the optionals from the expected type when what is left is an array, a dictionary or a set; the caller then promotes the collection to the optional as it does for any value. An expected type that is not an optional collection is left as it was.

**Consequences.** `Int??`-style nesting of a collection is promoted once per level by the caller. Other literals (a tuple, a closure) still do not see through an optional.

### A force unwrap is a written-back step of an update path (2026-12-06)

**Decision.** `x!` in the path of an update (`x![i] = v`, `x!.append(v)`, `d[k]![i] = v`, `s!.m = v`) is handled by the write-back that computed properties use: `$wb = x!`, the update on `$wb`, then `x! = $wb`. A class payload needs no store back.

**Consequences.** A shared array is copied once on the first change through the temporary, so an append through `x!` is linear in the first call. The subject of `x!` is evaluated twice. `optional_lvalues` passes (30 to 31).

### Dictionaries and sets print through a synthesized function (2026-12-06)

**Decision.** `$tableText` is a synthesized function like `$arrayText`: it walks the live slots of the table, writes `[key: value, ...]` for a dictionary (`[:]` when empty) and `[member, ...]` for a set, and shows each element as an array element is shown.

**Consequences.** The order is insertion order, which differs from Swift's hash order, so a program that prints a dictionary of several entries gets a different order from Swift. `String(x)` still rejects them; `String(describing:)` and interpolation accept them.

### The default print of structs, classes and optionals (2026-12-06)

**Problem.** A value that does not conform to `CustomStringConvertible` could not be printed unless it was an integer, a string, an enum without payloads, an array or a tuple, which blocked `issue-53000` and `optional_lvalues`.

**Decision.** `text_of` shows a struct declared by the program as `Name(member: value, ...)`, with each member shown as an array element is (strings and characters quoted). A class instance shows as `main.` and the name of its dynamic class, read from the descriptor, without its members, as Swift does. An optional shows as `Optional(value)` or `nil`. A conformance to `CustomStringConvertible` is used first, at any depth. String interpolation now builds `String(describing:)`, which accepts any of these; `String(x)` still rejects them, as Swift does.

**Consequences.** The module name is fixed to `main`, and a generic class shows its arguments without the `Swift.` prefix (`main.G<Int>`). Enums with payloads still cannot be printed. A struct prints through its members in declaration order, and a weak member shows as an optional.

### A type parameter may be bounded by a class (2026-12-06)

**Problem.** `archetype_casts` and `issue-53000` declare `T: C` and `T: BaseView & ConditionallyConformed`, which the bound check rejected as "'_' is not a protocol".

**Decision.** A bound may name a class, alone or in a composition. `Signatures::class_named` finds it, the bound checks accept it, and a type satisfies it when it is that class or a subclass. Inside the generic body the checker views a value of such a parameter as its class with a `Retag`: it converts to the class and its superclasses, member reads and method calls go through the class, and `x as! T`, `x as? T` and `x is T` check against the parameter, which `mono` replaces by the argument. Inference tries the expected result type first and retries without it when that fails, so `-> Any.Type { return typeof(u) }` takes `T` from the argument.

**Consequences.** A class bound is not part of the protocol closure, so a parameter bounded by `C` passed to a function bounded by a superclass of `C` is not accepted by the caller-bound check. Assignment to a member of such a value is not routed through the class view. `archetype_casts` passes. `issue-53000` now stops at `print(FinalController())`, since an instance of a class has no default description yet.

### Defaults of associated types and assignment through optionals (2026-12-06)

**Problem.** Four tests of the Swift suite stopped at "expected a newline or ';' between statements": `associatedtype A = Self`, `Int!`, `x! = 2` and `y? += f()`.

**Decision.** An associated type may have a default. `inferred_aliases` uses it when no requirement binds the type, and a default of `Self` becomes the conforming type. `T!` parses as `T?`. `x! = v` evaluates `x!` for its trap and assigns `x`; `x! op= v` assigns `x = x! op v`. `y? op= v` and `y? = v` become `if y != nil { y = y! op v }`, so the right side is not evaluated for nil.

**Consequences.** `T!` does not unwrap implicitly, so a use of a `T!` value where a `T` is expected needs `!`. The subject of `x!` and `y?` is evaluated twice, which is harmless for the variables and members it is used with. A cast to an optional type (`as? B?`) is still unsupported, so `optional.swift` stops there. The four files now stop at other errors: `generics.swift` at a duplicate generic overload, `where_clause_contextually_generic_decl.swift` at a same-type requirement on the declaration's own type parameter, `optional_lvalues.swift` and `optional.swift` at later features.

### A layer that outgrows a file is split by responsibility inside the layer (2026-12-06)

**Problem.** `check.rs` had 16310 lines, `tests/e2e.rs` 10166, `parser.rs` 5311, `sigs.rs` 4843, `codegen.rs` 3559 and `items.rs` 3311, which made every change hard to locate and review.

**Options.** Layers in the sense of the onion architecture (domain, application, infrastructure); a split by responsibility inside each existing layer; a split by line count only.

**Decision.** The second. The pipeline is already a one-way chain of layers and the invariant "nothing points backwards" holds, so an onion layout would add no boundary. Each oversized layer becomes `<layer>.rs` plus `<layer>/`, with one `impl` block per concern and the public API re-exported from the parent. The end-to-end suite is split by theme into `tests/e2e/`. The target is 500 to 1000 lines a file. The change moved code and changed visibility only; the 586 unit tests, the 1154 end-to-end tests and the Swift suite result are unchanged.

**Consequences.** A method called across submodules is `pub(super)`, which widens its visibility to the layer. `ast` and `tir` are split by the kind of node. A new function goes into the module of its concern, and a module that passes 1000 lines is split again.

### A type nested in a generic type takes the parameters of its owner (2026-12-06)

**Problem.** `nested_generics` nests `InnerStruct<U>` and `InnerClass<U>` in `OuterStruct<T>`, uses `T` in them, names them as `OuterStruct<Int>.InnerStruct<String>`, subclasses `OuterStruct<Y>.InnerClass<X>`, calls a `static func` of the nested type, declares a generic initializer and writes `Swift.print`. Chosen with the user: implement all of it as general features.

**Decision.**

- `hoist_nested_types` puts the generic parameters of an owner struct, class or enum in front of those of the nested type it hoists (`Outer$Inner<T, U>`), with their bounds, so `T` is in scope in the nested type. Inside the owner, `Inner<U>` and `Inner` are completed with the owner's parameters from the scope (`outer_parameters`, also for `Inner<U>(...)` calls); outside, `Outer<A>.Inner<B>` is one name with the arguments joined, in a type (`type_ref`) and in an expression (a capitalized member after a generic name). A nested type of a function or of an extension is hoisted as before.
- `static func` in a type is the receiver-less function `Type.$sfn_name`, called as `Type.name(...)`, `G<Int>.name(...)` and `Outer<A>.Inner<B>.name(...)`; the written type arguments are the explicit arguments of the call. A static method of an operator keeps its own path.
- A class that has no initializer and whose members that are not inherited all have a default value inherits the initializers of its superclass: the call is the call of the superclass initializer, the members of its result are moved into a new object of the subclass, the other members take their defaults, and the memory of the temporary object is freed without its `deinit`. A generic subclass needs its type arguments written.
- An initializer of a generic type may declare type parameters; the type arguments written on the type are the leading ones and the rest are inferred. A non-generic type still rejects them (the function name of such an initializer is not found by the instantiation).
- A superclass written with dots is normalized to the hoisted name when the declarations are registered, so the override tables find it.
- `Swift.name(...)` is `name(...)`, and `Swift.print(...)` is always the builtin, never a user-declared `print`.

**Consequences.** `nested_generics` passes, and with it one more test (29 of 62). `Box.Tag` without arguments is an error when `Box` is generic; write `Box<Int>.Tag`. A nested type that uses no parameter of its owner still carries them. A static stored property of a generic type, `Self.name` and a bare static name inside a type are still not supported. A protocol nested in a type is not supported.
### A where clause on a protocol adds bounds, and a type parameter may bind an associated type (2026-12-06)

**Problem.** `issue-53332` declares `protocol TypedSupportedType: SupportedPropertyType where FactoryType.BuildType == Self` and a generic class `Factory<BuildType: ...>` that conforms to a protocol whose associated type is `BuildType`.

**Decision.** `protocol_decl` parses `where` before the brace. A conformance requirement on `Self` joins the inherited protocols, and one on an associated type (`Item: P` or `Self.Item: P`) joins the bounds of that associated type, so conformers are checked for it. Every other requirement (same-type requirements, requirements on a nested projection) is parsed and dropped. `assoc_binding` falls back to the type parameter with the name of the associated type, as Swift infers it.

**Consequences.** A same-type requirement of a protocol is not enforced: a conformer that breaks it is accepted. `issue-53332` passes, so the harness is at 27 of 62. The remaining `expected '{'` failure is `nested_generics` (a superclass written as `Outer<Y>.Inner<X>`).
### callAsFunction, and the five features that callAsFunction_init_exec needs (2026-12-06)

**Problem.** `callAsFunction_init_exec` combines an initializer with default values, `.init(...)`, `callAsFunction`, `CustomStringConvertible` and a function whose body is one expression. Chosen with the user: implement each as a general feature.

**Decision.**

- A default value of an initializer parameter uses the completion of arguments that functions use; among several initializers the candidates are those whose completed arguments match the labels, and the ones that need no default win.
- `.init(...)` takes the type from the context (`let a: S = .init(3)`, `.init() as S`, an optional of a type), and `Type.init(...)` names the initializer of a type; both are the call of the type, for a type without type arguments.
- `callAsFunction` is an ordinary method. A call of a variable, or of an expression with `Apply`, whose type is not a function but has the method, is the method call. A trailing closure that follows an initializer call (`S() { 4 }`) is tried as an argument of the initializer first; when that fails it is the argument of `callAsFunction` on the made value.
- An unlabeled closure argument is not given to a parameter with a default value when the required parameters after it need the closure.
- `CustomStringConvertible` is a protocol that the prelude adds when the word occurs. A type that conforms is converted by its `description`, in `print`, in interpolation, inside a tuple and as an array element; for an enum, `description` wins over the case name.
- A function with a result type other than `Void` or `Never`, whose body is one expression that is not `print`, `fatalError`, `assert` or `precondition`, returns that expression. This is done in the parser.

**Consequences.** `callAsFunction_init_exec` passes (26 of 62). Overloads that differ only in what a trailing closure fits are decided by the failed first attempt, so an error inside the closure is reported as the error of `callAsFunction`. `.init` of a generic type needs the type arguments in the context and is rejected. The arms added to `FnCx::value` live in separate `inline(never)` methods: the frame of `value` grew enough to overflow the stack on a chain of 7500 operators. `print` of a struct that does not conform is still an error, and there is no reflection output (see the discussion of the standard print: no failing test needs it).
### A member path is as mutable as the variable it starts from (2026-12-06)

**Problem.** `bar.foo.x = 5`, where `foo` is a computed property of the variable `bar` and `x` has a mutating setter, failed with "its owner is a constant", because only a plain name counted as a mutable owner. `(foo.x, bar.foo.x) = (bar.foo.x, foo.x)` in `writeback` hit the same check.

**Decision.** `is_mutable_variable` follows member accesses: a path is mutable when it passes through a class instance (the instance is a reference, so a `let` holder does not matter) or when the path it extends is mutable. The placeholder of an optional chain is not a variable, so a mutating call through `c?.s` is still rejected.

**Consequences.** `writeback` passes, so the harness is at 25 of 62. The check is by name and type only: a path through a subscript or a call result is still treated as a constant.
### An assignment to _ evaluates its value and drops it (2026-12-06)

**Decision.** `_ = expr` is checked as an expression statement (`TStmt::Eval`), so a counted value is released right after the statement, and a call is made for its effects. A compound form (`_ += x`) is rejected. A tuple assignment already skipped `_` places.

**Consequences.** `super_constructor` passes, so the harness is at 24 of 62. `_ = expr` is not accepted as an expression, and `let _ = expr` keeps its existing meaning.
### A program may declare functions named print, tried before the builtin (2026-12-06)

**Problem.** `super_constructor` declares `func print(_ s: S)` and `func print(_ c: C)`, which were rejected as a reserved name. Printing a struct itself is not the gap: Swift needs `CustomStringConvertible` for that, and the test supplies its own overloads.

**Options.** Keep `print` reserved and print structs by default (a different output from Swift's `S(a: 1)`); let user overloads shadow the builtin completely (then `print("x")` inside the overload would fail); try the user functions first and fall back to the builtin.

**Decision.** The third. `print` is no longer reserved (`fatalError` still is). When the program declares any function of that name, a `print` statement is checked as an ordinary call first, and when that fails it is checked as the builtin; if both fail the error of the user overload is reported.

**Consequences.** A user overload wins over the builtin for the types it accepts, as in Swift. The first attempt is a full check of the call, so an error inside an argument is reported by the second attempt or, when that fails as well, by the first. Only the statement form is covered: `print` as a value or in an expression is still an error. `super_constructor` now stops at `_ = expr`, which is not supported; the harness stays at 23 of 62.
### UnicodeScalar is another name of Character (2026-12-06)

**Problem.** `super_constructor` and `writeback` stopped at `unknown type 'UnicodeScalar'`.

**Decision.** A `Character` is already a Unicode scalar (see the Character decision), so `UnicodeScalar` resolves to the same type in the three places that name the basic types.

**Consequences.** The two types are interchangeable, where Swift keeps them apart. `Unicode.Scalar` is not accepted. `super_constructor` now stops at printing a struct and `writeback` at assigning a property of a constant owner, so the harness stays at 23 of 62. The other `unknown type` failures need `ManagedBufferPointer` and `Numeric`, which are not provided.

### Variadic libc calls use the Apple arm64 stack convention (2026-11-20)

**Problem.** `print` of an `Int` calls libc's variadic `printf("%ld\n", value)`. Cranelift has no variadic calls, and on Apple arm64 every variadic argument is passed on the stack, so a plain two-parameter declaration passes the value in a register that `printf` never reads.

**Options.** Generate an integer-to-decimal routine in Cranelift IR (no variadic call, but code in every program); declare `printf` with padding parameters so the value lands on the stack (one declaration, one call); compile a small C runtime and link it (adds a toolchain step and a second artifact).

**Decision.** Declare `printf` with nine `i64` parameters: the format, seven padding values, then the value. The ninth integer argument goes to the first stack slot, which is where a variadic callee reads its first variadic argument. `Runtime::declare` and `Emitter::print_int` in `src/codegen.rs` implement it, with `VARIADIC_PADDING` as the constant. `print` of a `Bool` or `String` calls `puts`, which is not variadic.

**Consequences.** `print` of an `Int` needs no runtime support code. The trick is correct only on Apple arm64, and a port to another target must replace it. The end-to-end tests that print integers validate it.

**Reference.** [Writing ARM64 code for Apple platforms](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms) documents that variadic arguments are passed on the stack.

### Function cache keyed by typed IR (2026-11-20)

**Problem.** After an edit, only the functions affected by it should be recompiled, and nothing should be linked when the object did not change.

**Options.** Key by the item hash plus the signatures it references (also skips parsing and checking of unchanged items, but needs a way to find which names an item references from its tokens); key by a hash of the typed IR (the front end still runs on the whole file, but correctness follows from the key covering everything code generation reads).

**Decision.** Key by a stable FNV-1a hash of the typed IR, with struct types encoded by their field types and a stamp identifying the compiler (version, size and modification time of the executable). Entries hold machine code, alignment, relocations that name their targets by symbol, and the string literals used, so they do not depend on one build's numbering of functions and data. They live in one pack file under `.apus-cache/` next to the output (override with `APUS_CACHE_DIR`), which keeps only the entries the latest build used.

**Consequences.** Editing a callee's body does not recompile its callers, because the callers' typed IR is unchanged; changing a callee's result type does. The front end still lexes, parses and checks the whole file on every build that changes the source. Keys are 64 bits, so a collision is possible in principle; for thousands of functions its probability is around 10^-12, which is acceptable for a development cache but belongs in the threat model for cache poisoning. A corrupt or truncated cache file is ignored as a whole.

### Unchanged items skip parsing and checking through a signature digest (2026-11-20)

**Problem.** The front end lexed, parsed and checked the whole file on every build that changed the source, although a comment edit or a one-function edit leaves most typed IR unchanged.

**Options.** Track which names each item references and invalidate only its dependents (precise, but needs a reference extractor over tokens and a dependency graph); hash every function header and struct definition into one signature digest and trust a memoized result for an item only while the digest is unchanged (conservative, needs no reference tracking).

**Decision.** `signature_digest` hashes the header tokens of every function and the whole token stream of every struct, in source order. `ItemMemo` (the `items` file under `.apus-cache/`) maps an item hash to the function key of its typed IR, and is written only after a successful build. When the memo's compiler stamp and digest match, a function whose item hash is known and whose entry is in the cache is neither parsed nor checked. If any function is dirty, the other functions are parsed with `parse_signature`, which stops at the function header, so `Signatures` is built without reading their bodies; only dirty functions are fully parsed and checked.

**Consequences.** A comment edit checks nothing, and a body edit checks only that function. Any header or struct change, adding or removing a function, and reordering invalidate every memoized item, so those builds check everything as before. A body that was valid under an unchanged digest cannot become invalid, so skipped items need no re-check. The remaining front-end cost is lexing, splitting and hashing the file, plus a header parse per clean function when something is dirty.

### A switch on an enum lowers to an if chain in the checker (2026-11-20)

**Problem.** `switch` over a payload-less enum needs code generation, a cache key encoding and an exhaustiveness rule.

**Options.** Add `TStmt::Switch` and emit a Cranelift jump table (a new typed IR node in `key` and `codegen`); lower the switch in the checker to a temporary local plus a chain of `TStmt::If` on the existing `==` for integers.

**Decision.** An enum value is a 64-bit integer holding the case index, `TExpr::EnumCase` is its only new typed IR node, and the checker lowers `switch` to `let tmp = subject` followed by nested `If` statements. When the switch has no `default`, the last case becomes the final `else`, which is safe because exhaustiveness is checked first. A `default` must be the last case.

**Consequences.** `key` encodes an enum type as one tag, so renaming an enum or adding cases it never selects does not change a function's key; adding or reordering cases still invalidates through the signature digest. A switch costs a linear chain of comparisons, which is acceptable for a non-optimizing backend and will matter only for enums with many cases. The subject is evaluated once. Payload enums will need a new representation (tag plus slots) and a pattern-binding construct, so this lowering will be revisited then.

### A payload enum is a layout struct of one tag slot and the widest payload (2026-11-20)

**Problem.** An enum whose cases carry values needs storage, copying, parameter passing and result passing, and the typed IR should not grow a second aggregate kind.

**Options.** Add a tagged-union type to the typed IR and the backend; reuse the struct machinery with a synthesized layout.

**Decision.** An enum with at least one payload becomes `Ty::Struct` over a synthesized layout of `1 + widest payload` slots of 8 bytes. Slot 0 holds the case index and slot `1 + n` holds the nth payload value. All slots are typed `Int` in the layout, so a copy moves whole slots whatever case they hold; a value of another type is read back with the type recorded in the `Field` node. Construction is `TStruct`-style `StructInit` with the case index first, and the checker lowers `switch` as before, reading the tag with `Field` and binding payload values with `Let` statements at the start of the case body. Enums without payloads stay scalar (`Ty::Enum`). The layout is registered after the declared structs, so their ids do not move.

**Consequences.** Copy, parameter, result and cache key code is unchanged, and the key encodes a payload enum as a struct of `Int` slots. A value occupies the widest case's size even for `empty`. Equality, printing and member access on a payload enum are rejected. Payloads cannot be structs or payload enums, which would need nested layouts and recursion rules, and a struct field cannot hold a payload enum for the same reason. The bound names are immutable copies of the payload.

### Generics are checked once with opaque type parameters and monomorphized by substitution (2026-11-20)

**Problem.** Generic functions, structs and enums need a checking model, a representation per instantiation, and a place in the function cache and the item memo, without breaking the rule that a callee's body edit does not invalidate its callers.

**Options.** Check a generic body again for every instantiation with concrete types (C++ templates: permissive, uninstantiated bodies unchecked, operators on type parameters allowed); check it once with each type parameter opaque and substitute types in the typed IR (Swift without protocols: sound, uninstantiated bodies checked, no operators on type parameters).

**Decision.** `Ty::Param(i)` is an opaque type. A generic function is checked once into a typed IR that mentions `Param` and carries `type_args` on each call. `Signatures` (`src/sigs.rs`) interns struct and enum instances by definition and type arguments, so `Box<Int>` is a layout of its own and `Box<T>` inside a generic body is a symbolic instance. Type arguments are inferred by unifying parameter types with argument types, and for a `let` annotation or a `return` the expected type seeds the unification. `mono` (`src/mono.rs`) turns each call with concrete `type_args` into an instance: it substitutes the types of the generic typed IR, names the result `name<Type,...>` and rewrites calls transitively, with one instance per name. An instance is an ordinary function, keyed by its typed IR like any other. Generic function items hash their whole text into the signature digest, and the item memo keeps, for each non-generic function, the keys of its own entry and of every instance it needs.

**Consequences.** Editing a generic function body rechecks every function, but only instances whose typed IR changed are recompiled. Editing a non-generic function leaves the instances of other callers in the cache and the object. Instances are compiled once however many callers use them. A type parameter supports no operators until protocol constraints exist. A generic argument that becomes a struct field or an enum payload must not be a struct or an enum with payloads; the error is reported where the instance is created. Instance names are readable (`id<Int>`), so a user function can never collide with one.

### A class is a heap block behind a pointer and is never freed (2026-11-24)

**Problem.** A class needs reference semantics, so its lifetime must be managed somehow, and the choice touches the checker, the typed IR, the cache key and code generation.

**Options.** Leak (`malloc` only); reference counting like Swift; one program-wide arena. The language has no `deinit`, `weak`, `unowned` or `isKnownUniquelyReferenced`, so no program can observe the difference between leaking and reference counting except through memory use. Reference counting would also turn every copy of a struct that holds a class reference from a slot move into a per-field retain, which rewrites the copy, parameter, result and key machinery that structs and payload enums share.

**Decision.** `Ty::Class(StructId)` is a type of its own that shares the struct layout table: one 8-byte slot per member. A class value is a 64-bit pointer, so it is copied, passed and returned like an `Int`, never through the struct memory path. `TExpr::New` allocates with libc `malloc` and stores the members; nothing frees. Member reads and `AssignField` work on the pointer unchanged, and a class member may be assigned through a `let` binding or a parameter when the member is `var`. The key encodes a class with its own tag, so a class and a struct with the same members never share a key.

**Consequences.** Every copy of a class reference is visible in the typed IR as a value of `Ty::Class`, and allocation is the single `New` node, so a later lowering pass can insert retain and release without changing the checker. Introducing `deinit` or `weak` is the point where leaking stops being observably correct and reference counting must replace it. Programs leak every instance, which is acceptable for a short-lived compiler experiment. `==` and printing are rejected for classes.

### A member of a type is an item of its own and lowers to a function (2026-11-24)

**Problem.** Methods and initializers are written inside the type body, but a type item is hashed as a whole and its tokens feed the signature digest, so editing one method body would have invalidated every memoized function and defeated incremental builds.

**Options.** Keep members inside the type item and recheck everything on a method edit; split the members out of the type item in `items` and give each its own hash and signature.

**Decision.** `split_items` removes every `func`, `mutating func` and `init` at brace depth 1 of a struct, class or enum and emits it as an `ItemKind::Method` named `Type.member`. The owner is part of the member's hash, because the same text in two types is two functions; the header (everything before the body) is the member's signature hash, so the digest changes when a method is added, removed or re-declared but not when its body is edited. A member parses as a `FuncDecl`, and the driver attaches the owner. In `Signatures` a method is the function `Type.method` whose first parameter is `self`, an initializer is `Type.init` returning the type, and a call through a value (`x.m(a)`) is lowered by the checker to a plain `Call` with the receiver first, so the typed IR, the key and the backend know nothing about methods. A struct or an enum with payloads is already passed by address, so a `mutating` method receives the caller's own storage and writes through it; the receiver must be a `var` variable (or `self` in a mutating method), never a temporary. A class receiver is a pointer, so a class method may change members without being `mutating`.

An initializer starts from a zero-filled `self` (`TExpr::Zero` members in a `StructInit` or a `New`), runs its body and returns `self`. `init_check` rejects an initializer unless top-level `self.member = value` statements, whose values do not mention `self`, set every member before any other use of `self` and before any `return`; a `let` member is assignable inside an initializer only. A type with an `init` has no memberwise initializer.

**Consequences.** Editing a method body checks and compiles only that method, and the callers keep their cache entries. Adding, removing or re-declaring a method rechecks every function, like a function header change. Zero values are never observable because of the initialization rule. Generic types and generic methods are rejected because a method of `Box<T>` would need to be generic over the type's parameters and its self type inferred at the call; enums without payloads are plain 64-bit values with no storage to write through.

### A member of a generic type is a generic function over the type's parameters (2026-11-24)

**Problem.** A method of `Box<T>` must be checked once, instantiated per type argument, and called through a value whose type already fixes the arguments.

**Options.** Give the method type parameters of its own and repeat the type's arguments at every call; treat it as a generic function whose parameters are the type's, so the existing check-once-and-substitute model and `mono` apply unchanged.

**Decision.** In `Signatures`, a member of a generic type has the type's parameters as its `generics`, and its `self` parameter (or the result of an `init`) is the identity instance `Box<T>`. A call through a value (`b.get()`) unifies the parameter types, receiver included, with the argument types, so `Box<Int>` against `Box<T>` fixes `T`, and records the result as `type_args` on an ordinary `Call`. `Type<Int>(...)` and `Type(...)` reach an initializer through the same inference, with explicit arguments checked against the substituted parameter types. `mono` instantiates `Box.get<Int>` like any generic function, and `items` marks the members of a generic type as generic, so their whole text joins the signature digest and the driver hands them to the instantiator.

**Consequences.** Editing a method body of a generic type rechecks every function, as editing a generic function does, but only instances whose typed IR changed are recompiled, and editing a caller leaves the instances in the cache. A method of a generic type cannot yet declare type parameters of its own, because a call would have to infer both groups. The type parameter supports no operators, as before. A mismatch after the receiver has fixed a parameter is reported with the concrete type, so `b.set(true)` on `Box<Int>` says `expected Int`.

### A name that is not in scope falls back to a member of self (2026-11-24)

**Problem.** Swift code reads and assigns members and calls sibling methods without writing `self.`, and the initialization rule must keep working when the member is named bare.

**Options.** Rewrite the syntax tree before checking, replacing every bare member name with `self.name`; resolve in the checker only when the ordinary lookup fails.

**Decision.** The checker resolves a name in this order: a local or a parameter, then a member of `self`. A bare call prefers a method of the enclosing type over a function of the same name, as Swift does. All three forms (read, assignment target, call) reuse the explicit paths, so mutability, `mutating` and `let` rules are identical to writing `self.`. `init_check` now tracks scopes: the parameters and the locals declared so far shadow a member, a nested block shadows only inside itself, and a bare member name or a bare method call counts as a use of `self`, while `name = value` at the top level initializes `name`.

**Consequences.** A local declared later in a block does not shadow an earlier use, which is what the checker does too, so the two agree. A member is visible by its bare name only inside the type's own methods and initializers. The rule is conservative in one direction only: an initializer that Swift would accept may be rejected, never the reverse.

### A method's own type parameters follow those of its type (2026-11-25)

**Problem.** `func map<U>(...)` inside `Box<T>` needs both groups of parameters inferred at one call, and a plain type's method with `<U>` must still be instantiated and keyed like a generic function.

**Options.** Nest two substitution levels (type arguments fixed by the receiver, then method arguments); append the method's parameters to the type's and reuse the single flat inference.

**Decision.** In `Signatures` the `generics` of a member are the type's parameters followed by the method's, so `Ty::Param(i)` for `i` below the type's count still names the type's parameters and the identity instance of `self` is unchanged. A call through a value unifies receiver and arguments as before, and `mono` sees one flat list. A method parameter that repeats a name of its type is rejected, and so is any type parameter on an `init`, because `Type<Int>(...)` gives explicit arguments for the type only. `items` marks a member generic when its type is generic or its own header has `<` after the name, so its whole text joins the signature digest.

**Consequences.** Editing the body of a generic method rechecks every function, and only instances whose typed IR changed are recompiled; editing a caller reuses the instances. A type parameter that appears only in the result cannot be inferred and is reported as such. Explicit type arguments on a method call are still not accepted.

### An enum initializer assigns self, and a scalar enum is mutated through a one-slot cell (2026-11-25)

**Problem.** An enum without payloads is a 64-bit value in a register with no storage to write through, so `mutating` has nothing to receive, and `init` has no members to initialize.

**Options.** For `mutating`: make the method return the new `self` and let the caller reassign (no new storage, but it competes with the method's own result); pass the address of a one-slot cell, as structs are passed, and let the caller copy the value back (the model of structs and payload enums). For `init`: reuse the member rule with a single pseudo-member `self`.

**Decision.** An initializer of an enum starts from a zero value and must assign `self` on every path before any other use of it: a top-level `self = value`, or an `if`/`else` whose branches both do (`check_enum_initialization`). A payload enum starts from a zero layout, a scalar enum from `Zero`. `E(...)` and `E<T>(...)` reach `E.init` as they do for structs. For `mutating` on a scalar enum, `Signatures::enum_cell` interns a one-slot struct layout per enum and the method's `self` parameter has that type. The callee copies the slot into a mutable local `self`, and writes it back at the end of the body and before every `return` (a `return` with a value is evaluated first). The caller wraps the call in `let cell = [x]`, the call, and `x = cell[0]`; only a statement consisting of the call may do this, and only one such call per statement, because the write-back cannot be placed inside an expression.

**Consequences.** The typed IR, the key and the backend gain nothing new: the cell is a struct and the write-back is an `Assign`. A statement like `let n = flag.flip()` or `if x.next() > 0` is rejected until expressions can carry statements. The cell adds a stack copy per call, which is acceptable for a non-optimizing backend. A generic enum without payloads cannot use `mutating` because its type arguments cannot be inferred from a cell.

### Single inheritance lays out the superclass first and dispatches on a class tag (2026-11-25)

**Problem.** A subclass must be usable wherever its superclass is expected, share the superclass members, and run the override of the actual class when a method is called through a superclass type, without giving up the typed IR that the function cache keys on.

**Options.** For dispatch: a vtable in a data symbol with indirect calls (new relocations, a table per class, function addresses in the IR); a hidden class tag in every object and a compare-and-call chain in code. For `super.init`: initialize the superclass part in place (needs a second entry point per initializer); build a separate superclass instance and copy its members.

**Decision.** Every class object starts with a hidden slot `$class` that holds the class's struct id, followed by the superclass members, then the class's own. Member indices of a superclass are therefore valid in every subclass, and `Ty::Class(sub)` is accepted wherever `Ty::Class(super)` is expected (`Signatures::is_subclass`, used by `expect`). A method call resolves the nearest implementation up the chain (`resolve_method`). When a strict subclass of the static receiver type implements it differently, the checker emits `TExpr::Virtual`: the codegen loads the tag, compares it with each overriding class and calls that implementation, falling back to the static one. `super.method(...)` is a plain `Call` to the superclass implementation. `override` is required exactly when a superclass has the method, and must keep the parameters, labels and result. A subclass initializer must set its own members, then call `super.init(...)` at its top level, and may use `self` only after it; `super.init` is lowered to a call of the superclass initializer (or memberwise initializer) followed by member copies into `self`. `===` and `!==` compare two references of related classes by address and reuse the integer comparison.

**Consequences.** A virtual call costs a load and a compare per overriding class, which is linear in the number of overriders and acceptable for a non-optimizing backend; a real vtable can replace `Virtual` later without touching the checker rules. Adding or changing an override changes the signature digest, so every function is checked again, while editing an override body checks and compiles only that body. The typed IR of a caller lists the overriders, so adding a subclass changes the key of every function that calls the method through the superclass type. Generic classes are excluded because a subclass of `Box<T>` would need the superclass arguments to be part of the layout and the tag.

### Classes are reference counted by a pass over the typed IR (2026-11-25)

**Problem.** Leaking every instance made `deinit`, `unowned` and bounded memory impossible, and structs that hold class references copied them with a plain slot move.

**Options.** Emit retain and release in code generation (no new IR, but variable lifetimes and temporaries would live inside the Cranelift block structure); insert them in a pass over the typed IR (the function key sees the counted code, and the backend learns only primitives). For the destructor: one program-wide function that switches on the class tag (needs every class, including generic instances found only in checked bodies, at every build); the address of a per-class drop function in each object (found by scanning the `New` nodes of the functions that were rechecked).

**Decision.** Every class object starts with four hidden slots: class tag, strong count (a new object holds 1), the address of its class's drop function, and the unowned count. `rc::insert` runs after monomorphization and before keying, on every non-generic function and every instance. A value is owned (`New`, a call, `StructInit`, `Retain`, a read of an unowned member) or borrowed (a local, a field). Consuming positions (`let`, assignment, member assignment, constructor arguments, `return`) take an owned value and wrap a borrowed one in `Retain`; call arguments and operands are borrowed, and an owned value in such a position is bound to a temporary (`Bind`) that is released after the statement, or before the branch for an `if`, `while` and `for` header. Parameters are not owned by the callee. A local owned value is released, in reverse order of declaration, at the end of its block and before every `return`, which evaluates its result first; released locals are cleared, so a release of a variable that was never assigned, or already released, does nothing. Assigning evaluates the new value, releases the old one, then stores. A struct with class members is retained and released member by member, from the layout. `Release` decrements, and the last one calls the drop function in the header. `Signatures::construct` and the pass fill the tag and drop slots, because a generic class only knows its concrete type after monomorphization. `rc::drop_function` builds, as typed IR, the function `Class.$drop`: it marks the object as being destroyed, runs `deinit` from the class up through its superclasses, releases the members, marks the count as 0 and frees the memory unless unowned references remain. The driver builds one drop function for every class that a rechecked function creates and records its key with that function in the item memo.

An `unowned` member does not retain: assigning it counts an unowned reference, reading it takes a strong reference and traps if the count is 0, and releasing the last unowned reference to a deinitialized object frees its memory. `super.init` moves the members of a temporary superclass instance into `self` and frees it without running its `deinit`.

**Consequences.** The typed IR gains `Retain`, `Bind`, `Moved`, `Release`, `Clear`, `Free`, `FuncAddr` and the unowned counterparts; the backend gains inline retain and release and one indirect call. Every object is 32 bytes larger. A release costs a branch on null, a load and a compare, and an object that is freed costs an indirect call. A cycle of strong references still leaks, and `weak` waits for an optional type. A method called from a superclass initializer through `super.init` dispatches on the temporary superclass instance. The superclass-first layout of inheritance keeps working because the drop function walks the same chain.

### Optional is a builtin generic enum, and a nested struct is stored inline (2026-11-25)

**Problem.** `weak` has to read as nil, which needs an optional type; an optional member of a class or a struct (`var next: Node?`, `weak var parent: Parent?`) needs structs inside structs, which the layout did not allow, and a class could not name itself.

**Options.** For the type: a nullable pointer for classes only (nothing to store, but `Int?` is missing); a builtin generic enum `Optional<Wrapped>` with cases `none` and `some`, reusing the payload enum machinery, generics and monomorphization. For nesting: box every struct member in the heap; store it inline and flatten the layout.

**Decision.** `Optional<Wrapped>` is registered first by `Signatures::collect`, `T?` is parsed as `Optional<T>`, and the type prints as `T?` in messages. A payload slot of an enum has the type of the payloads that use it (all cases must agree when it is a class or a struct, otherwise it is an `Int` slot), so classes and structs are counted by the reference counting through the layout. `none` fills the slots with `Zero`. The checker inserts the `some` wrapper where a value meets an optional type (`coerce`: a `let` annotation, an assignment, a `return`, an argument, a member initializer, a payload) and gives `nil` its type from the expected type; `x == nil` compares the tag, `x!` is `Unwrap` and traps on nil. `??`, `?.` and `if let` bind the subject once, with `Bind`, and use `Select`, a conditional expression whose two arms are owned values. A struct member is stored inline: `TStruct` records for each declared member the first slot it occupies and the flattened slot types, and the IR keeps member indices. Reading a struct member yields the address inside the parent, so a `Bind` of a struct copies it. A class registers its id before its members are resolved, so it can refer to itself.

A `weak` member has the type `Optional<Class>`, must be a `var`, and counts through the same unowned count slot as `unowned`: assigning counts a reference to the new target and releases the old one, reading yields an owned optional that is nil when the strong count is 0, and the drop function releases it as a weak reference. The memory of a dead target is kept until its last weak or unowned reference goes.

**Consequences.** An optional of a class costs two slots, not one. A member of a member cannot be assigned in place. A function that reads a weak member holds a strong reference for the statement. A cycle that does not use `weak` or `unowned` still leaks.

### An optional chain is a subject and a link, and a cast tests the class tag (2026-11-25)

**Problem.** `a?.b.c` must short-circuit as a whole and produce one optional, a `guard let` binding must outlive the statement, and a downcast needs a runtime test that works with the reference counting.

**Options.** For chains: give each `?.` its own optional result (`a?.b?.c` is then required); parse the rest of the postfix expression as one link whose base is a placeholder. For casts: store the class name in each object; compare the class tag that dispatch already uses.

**Decision.** `ExprKind::OptionalChain` holds the subject and a link whose base is `ChainValue`; a nested `?.` inside the link starts a nested chain. The checker evaluates the subject once with `Bind`, pushes the unwrapped value for `ChainValue`, checks the link, and wraps the result once (an optional result is not wrapped again), through `Select`. As a statement, a chain becomes an `if` on the tag, so a call that returns nothing can be chained. `guard let` lowers to a hidden holder, an `if` on the tag whose body is the `else` body, and a binding declared in the current scope; `require_exit` accepts the `else` body only when every path returns. `while let` keeps a flag and re-evaluates its subject at the top of every iteration. A `switch` is lowered inside its own block, so its subject is released where the `switch` ends. `is`, `as?` and `as!` bind the operand once and compare its class tag with the tags of the target class and of every subclass (`Signatures::class_tags`); a cast between unrelated classes is rejected. `as?` yields `Optional<Target>`, `as!` unwraps it and traps on nil, an optional operand is looked through, and casts bind tighter than `??` and looser than ranges. A local declared with a type annotation now has the annotated type, which a subclass instance assigned to a superclass annotation needs for casts to see the declared type.

**Consequences.** A cast costs one comparison per class in the family of the target. Casts work on class references only: no protocols, no `Any`, no casts of values. A mutating call inside a chain is rejected because the unwrapped value is a copy. `guard` accepts `return`, `break`, `continue` and `fatalError` as a way out.

### break and continue are depth-indexed jumps over loops and switch blocks (2026-11-25)

**Problem.** `break` and `continue` must leave scopes that own reference-counted locals, re-run a `while` condition that owns temporaries, and, as in Swift, `break` inside a `switch` must leave the switch.

**Options.** Lower to flag variables in the checker (no new IR, but every later statement is wrapped in an `if`); add jump nodes to the typed IR and resolve targets in the backend.

**Decision.** `TStmt::Break(depth)` and `TStmt::Continue(depth)` count the enclosing breakable constructs outward from zero. The breakable constructs are `While`, `ForRange` and the new `TStmt::Block`, which a `switch` lowers into. The checker resolves labels to depths (`jump_depth`); an unlabeled `continue` skips switches, and `continue` cannot name a switch label. `rc::insert` releases the locals of every scope above the target before the jump, and a `continue` in a `while` whose condition owns temporaries first re-evaluates the condition flag. Codegen keeps a stack of exit and continue blocks; a `for` loop continues at a latch block that increments the variable.

**Consequences.** The key encodes the depth, so moving a `break` out of a nested loop changes the key. `guard` accepts a `break` as its way out only when it leaves the guard's own scope: a `break` inside a `switch` nested in the `else` body does not count. Labels apply to loops and switches only, and a label cannot be reused by an enclosing statement.

### String equality is an inline byte loop and struct equality is a chain of member comparisons (2026-11-25)

**Problem.** `==` on `String` and on structs was rejected, and a literal is a NUL-terminated byte sequence with no length.

**Options.** For strings: call libc `strcmp`; emit a comparison loop in Cranelift IR. For structs: synthesize a function per struct; lower the comparison in the checker to the existing `==` on each member.

**Decision.** `TExpr::Binary` with `Eq` or `Ne` on two `Str` operands compiles to an inline loop that compares bytes until they differ or both reach the NUL. A struct comparison is lowered by `struct_equality` into `&&` over the leaves of the member tree, comparing `Field` paths of two `Bind` temporaries (the first leaf binds the operands, so each is evaluated once and left before right). Leaves are `Int`, `Bool`, `String` and enums without payloads; nested structs are flattened, while a class, a payload enum (including an optional) or a type parameter is rejected with the member's name.

**Consequences.** No runtime support code and no new typed IR node, so the cache key is unchanged; every string comparison costs a small loop at its use site. A struct with no members compares as `true` without evaluating its operands. A string cannot contain NUL, so the loop is exact.

### A switch on a scalar compares the subject with literal cases (2026-11-25)

**Problem.** `switch` accepted only enums, whose cases are patterns over a closed set; `Int`, `Bool` and `String` need value cases and a different exhaustiveness rule.

**Options.** A new typed IR node with a jump table; lower to the same if chain as enums, comparing the subject with each case value.

**Decision.** `CaseLabel::Values` holds expressions: literals (negative `Int` included) and, for an `Int` subject, ranges (`a...b`, `a..<b`). The parser reads a case as values when it starts with a number, a string, `-`, `true`, `false` or a name that is not followed by `.`. `value_switch` binds the subject once, tests `==` for a literal and `>=`/`<=`/`<` for a range, and shares the chain construction with enum switches (`chain_branches`). A case value that is not a literal is rejected, so a case never evaluates code. `Bool` is exhaustive when `true` and `false` both appear; `Int` and `String` need `default`. A literal of another type and an enum pattern on a scalar are rejected, and so is a value case on an enum.

**Consequences.** No change to the typed IR, the key or the backend. A switch costs a linear chain of comparisons, and a string case costs a byte loop. Overlapping cases are accepted and the first one wins, with no warning. A `case let` binding or a `where` clause is not supported.

### A protocol requirement on a type parameter is a Witness node resolved by monomorphization (2026-11-25)

**Problem.** A generic body is checked once with opaque type parameters, so a call such as `x.area()` or `a == b` on a `T` has no callee until the type is known, and the typed IR, the cache key and the backend should stay free of dynamic dispatch.

**Options.** Lower the call to a pseudo function `P.area` and let `mono` rename the callee (no new IR, but operators on `Int` need an expression and not a call); add a `TExpr::Witness` node that `mono` replaces by a call, an operator or a virtual call.

**Decision.** `protocol P { func m(...) -> R }` declares method requirements, including `mutating` ones, whose types may mention `Self` (a `Ty::Param(0)` in the protocol's own scope). A type declares conformance after its name (`struct S: P, Q`; for a class the first name is the superclass when it is not a protocol). `Signatures` keeps the protocol table, and `check_conformances` verifies for every declared protocol that each requirement has a method of the same labels, parameter and result types (with `Self` replaced by the type) and `mutating` flag; a generic method cannot satisfy a requirement. A constraint `<T: P & Q>` is stored as `bounds` next to `generics` in `FuncSig` (the owner type's bounds first), and `unsatisfied_bound` checks every inferred or explicit type argument: a concrete type must conform, a type parameter of the caller must carry the protocol in its own bounds. A generic type checks the bounds of its arguments when they are concrete, and `mono` re-checks everything when it substitutes. In a generic body, a method call on a `Ty::Param` receiver and the operators `==`, `!=`, `<`, `>`, `<=` and `>=` become `TExpr::Witness { protocol, method, self_ty, args, ret }`. After substitution, `resolve_witness` in `mono` replaces it by `Witnessed::Call` of `Type.method` (with the type arguments of a generic type), `Virtual` when a subclass overrides it, or `Operator` for the built-in types. `Equatable` is implicit for `Int`, `Bool`, `String` and enums without payloads; a struct declares it and `$equal<S>` is synthesized as an instance from the same member-by-member lowering that `==` on a struct uses. `Comparable` is implemented by `Int` only, and implies `Equatable` in a constraint.

**Consequences.** The key encodes a `Witness` by protocol, method and type, and only generic bodies contain one, so reference counting and the backend never see it. A mutating requirement is satisfied by a struct, or by a non-mutating method of a class; an enum without payloads cannot satisfy it yet because its mutation goes through a cell. A protocol is used as a constraint only: there is no existential type, no associated type, no protocol inheritance, no default implementation and no static requirement. `Equatable` cannot be declared by a generic type or a class, and a user type cannot be `Comparable`, because there is no operator overloading. The protocol declaration joins the signature digest as a whole, so editing a requirement rechecks every function.

### Existentials are class references, and a value of another type is boxed (2026-11-25)

**Problem.** `let x: P` needs one representation for a value of any conforming type, a way to call a requirement on it, and reference counting, without a second aggregate kind in the typed IR.

**Options.** A class reference where a non-class conformer is boxed in a synthesized class (reuses the object header, counting, drop and tag dispatch); only class conformers (smallest, but a struct or an enum cannot be used); an inline layout of a tag and the widest payload (keeps value semantics, but the slot typing rule forbids two class or struct conformers).

**Decision.** An existential `P` is a pointer to a class object. A class conformer is stored as it is, and any other conformer (struct, enum, `Int`, `Bool`, `String`) is wrapped in `$Box<S>`, a synthesized generic class with one member `value: S`. A requirement called on an existential becomes a tag comparison chain over the class tags of every conformer, in the style of `Virtual`: the case of a class calls its method, the case of `$Box<S>` calls `S.method` with `value`. A protocol with associated types or a requirement that mentions `Self` cannot be used as a type, nor can `Equatable` and `Comparable`, and a `mutating` requirement cannot be called on an existential, because a copy of an existential shares its box.

**Implementation.** `Signatures::existential` registers, per protocol, a pseudo class that has only the object header, so the reference counting, the optionals, the members and the casts of classes apply unchanged; `is_subclass` accepts a non-generic class that conforms to the protocol. `coerce` boxes any other non-generic conformer with `construct(box_of(S), [value])`, where `$Box` is a builtin generic class with the member `value`. A call on an existential is `TExpr::Dispatch { protocol, method, args, ret }`; `mono` replaces it by `Virtual` over every non-generic conformer (`existential_conformers`), whose last case is the default. A class case calls its own resolved method, and a boxed case calls a thunk `$box<S>.method`, built by `boxed_requirement` as an ordinary instance, that reads `value` and calls `S.method`. The box classes of every non-generic type that declares a user protocol are instantiated when the signatures are collected, so that their tags, which are structure identifiers, do not depend on which functions a build checks: a clean function keeps cached tags, and an incremental test guards this.

**Consequences.** Adding a conformer changes the key of every function that calls a requirement of that protocol through an existential, as adding an override does, while unrelated functions stay cached. `is`, `as?` and `as!` from an existential to a class reuse the tag test; a cast to a protocol is rejected. A boxed struct has reference semantics through the box. A generic type cannot be stored in an existential, because the chain cannot list the instances, and an existential does not satisfy a constraint (`T := P`) yet. Calling a requirement of a protocol that nobody conforms to is an error reported while monomorphizing, without a line number. `Rewriter::expr` keeps its big arms in separate functions: a larger frame made a 120-term expression overflow the default thread stack in a debug build.

### An associated type is an opaque projection of a type parameter, bound by typealias (2026-11-25)

**Problem.** A requirement such as `func first() -> Item` mentions a type that only the conforming type knows, and a generic body must name it (`C.Item`) without knowing it.

**Options.** Infer the binding from the method signatures (Swift; needs a matching pass over every requirement); require an explicit `typealias` in the conforming type; a new `Ty` variant for the projection versus an extra field on `Ty::Param`.

**Decision.** `associatedtype Item` in a protocol registers a global identifier (`Signatures::assoc_types`). A conforming struct, class or enum binds it with `typealias Item = Type` in its body, and `check_conformances` rejects a missing binding. `Ty::Assoc` packs the type parameter index and the identifier into one word, so that `Ty` stays two words: a third word made `TExpr` larger and the checker overflowed the default thread stack on a 120-term expression, so a unit test now guards the size. Inside a protocol, a bare name resolves to the projection of `Self`; in a signature or a body, `T.Item` is a scope entry that `scope_for` adds for every type parameter whose constraints declare `Item`, and `type_scope` does the same for the members of a generic type, projecting a concrete argument through its binding at once. The projection is opaque (copy, pass, return and store) and compares equal only to itself; `unify` ignores it and `coerce` checks it after the other parameters are inferred. `subst` replaces it by the binding of a concrete argument (`assoc_binding`, which follows the superclass chain) or by the projection of the caller's own parameter. Inside the type's own members, its aliases are in scope, so a member may write `Item` for the bound type.

**Consequences.** `mono` needs no change: types of a generic body are substituted by `subst`, and a missing binding is reported there. An associated type has no constraints of its own (`associatedtype Item: P` and `where` clauses are not supported), so its values support no operation, and a nested projection (`C.Item.Item`) is rejected. A protocol with associated types must stay a constraint, which the existential plan already assumes. The binding is part of the type item, so editing a typealias rechecks every function through the signature digest.

### fatalError is a statement that writes to standard error and traps (2026-11-25)

**Problem.** A path that must never run needs a diagnostic, and a function that returns a value has to be allowed to end in one without a dummy `return`.

**Options.** Write to standard output with `puts`; write to standard error and trap; trap silently. A `Never` type usable in expressions versus a statement.

**Decision.** `fatalError()` and `fatalError("literal")` are statements, checked like `print` (a reserved name, no value). The checker turns them into `TStmt::Fatal(text)` holding `Fatal error: <message>` and a newline. The backend flushes every C stream with `fflush(NULL)`, so output printed before the call survives, writes the text with `write(2, ...)` and traps. `always_returns` and the `guard` exit analysis treat it as the end of a path, as they treat `return`.

**Consequences.** The message must be a string literal, because a `String` has no operations yet. There is no `Never` type, so `x ?? fatalError()` and `-> Never` are rejected. Live objects are not released, so their `deinit` does not run. The process ends with a trap signal and not with a status code.

### Deep input is bounded by the parser and every pass runs on a large stack (2026-11-25)

**Problem.** The parser, the checker, `mono`, the reference counting pass, the key and the code generator recurse over the depth of an expression, so a long chain such as `1 + 1 + ...` overflowed the default 2 MiB thread stack, and the limit depended on the frame size of each function: adding a match arm to `Rewriter::expr` made a 120-term expression crash twice.

**Options.** Swift's parser caps structure nesting at 256 (`StructureMarkerRAII`, the error `structure nesting level exceeded maximum of 256`) and parses an operator chain as a flat sequence, with only a complexity limit in the type checker; `rustc` grows the stack on demand with `stacker`; a flat representation of chains in the syntax tree and the typed IR with iterative passes.

**Decision.** Two limits in `limits.rs`, both enforced by the parser as errors with a line number. `MAX_NESTING` (256, as in Swift) bounds the recursion of the parser itself: blocks, parentheses, argument lists, type arguments, prefix operators, `??` and `?.` chains. `MAX_DEPTH` (8000) bounds the depth of the tree that the later passes walk: `Expr` carries its own depth, computed when a node is built, and the parser adds the depth of the open blocks, of an `else if` chain and of the cases of a `switch` (lowered to nested `if` statements), so a chain of operators, of member accesses or of calls is accepted up to 8000 links. `driver::build_with` runs on a thread with a `STACK_SIZE` of 256 MiB and the code generation workers use the same size. The limit was measured in a debug build, which has the largest frames: 15000 operator terms fit in 256 MiB, so 8000 leaves a margin of nearly two, and tests build every shape (operators, methods, `else if`, `switch`, nested blocks, parentheses, prefix operators) at its limit, plus a parallel build.

**Consequences.** A program beyond a limit gets an error instead of a crash. Unlike Swift, a long operator chain is limited, by 8000 terms, because the tree is deep and not flat. The 256 MiB is address space and is committed only when used. Postfix parsing now moves the expression instead of cloning it at every link, which was quadratic. A new construct that adds a recursion level or a lowering that nests statements must be counted in the parser, and the frame size of the recursive functions no longer decides the limit as long as the margin holds.

### Explicit type arguments reuse the inference path of a call (2026-11-25)

**Problem.** A type parameter that appears only in the result (`func none<T>() -> T?`) cannot be inferred, and explicit arguments were accepted only for types and initializers.

**Decision.** `f<Int>(x)` already parsed as `GenericCall`; `generic_call` now hands a name that is not a type to `call_with`, whose `explicit` path resolves the arguments, checks their number and passes them to `finish_call`, where the constraints are checked like inferred arguments. A method call `base.name<Args>(...)` is a new `ExprKind::GenericMemberCall`: the parser takes the type arguments only when `(` follows on the same line, and `a.b < c` stays a comparison. `method_call` prepends the type arguments of the receiver's type to the explicit ones, so the count that the caller writes is that of the method only, and the same path serves a call through `self` and a bare call inside a method. A requirement called through a constraint or a protocol value takes no explicit arguments.

**Consequences.** `a.b<c>(d)` is read as a generic call, as `a<b>(c)` already was. An initializer still cannot have type parameters of its own.

### A nested member assignment stores through the address of the container (2026-11-25)

**Problem.** `AssignField` names a local, so only `x.m = v` could be assigned; `c.a.b = 1` has to write into storage that is inside another value (inline in a struct) or behind a reference (a class).

**Decision.** `TStmt::AssignPath { base, index, value }` evaluates `base`, a chain of `Field` reads, to the address of the container and stores the member there. Reading a struct member already yields the address inside its parent, and a class member yields the pointer, so one chain serves both. The checker builds the chain with `assignable_path`, which accepts a root variable (or an implicit `self` member) followed by members and refuses a call result or an `unowned` or `weak` hop, because reading such a member takes a counted reference that the chain would evaluate twice. A value-type member on the path must be `var`; a class member on the path need not be, because the object it holds is mutated and not the member. The root variable must be `var` unless the path crosses a class, since then the storage being changed is the object's. The reference counting pass shares its three store routines through a `Holder` that is a local or a path, so the old value of a counted member is released, and a weak or unowned member keeps its own counting, as with `AssignField`. A one-level assignment to a local keeps `AssignField`, so existing keys do not change.

**Consequences.** The base of a path is evaluated twice (to release the old value and to store), which is correct because it consists of field reads only. A path through an optional (`a?.b = 1`) and through a call result is still rejected.

### An initializer is named after its labels and types, and may delegate to another (2026-11-25)

**Problem.** An initializer was the function `Type.init`, so a type had one. Several initializers need distinct names and a way to choose among them, and the usual reason to have several is that one calls another.

**Options.** Overload by the labels only (deterministic, no typing of the arguments before the choice) or by the labels and the types of the arguments (as Swift does); for delegation, copy the code of the other initializer or call it.

**Decision.** `FuncDecl::with_owner` names an initializer `Type.init(label:Type,...)` from its parameters (`_` for a missing label, the type as written), so two initializers with the same labels and types are a duplicate, and `Signatures` keeps the names of the initializers of a type in declaration order. A call `Type(args)` goes through `init_call`. With one initializer the old path and its messages stay. With several, the ones whose argument labels match are the candidates; their argument expressions are checked once, with an expected type only where every candidate agrees on the parameter, and `initializer_score` picks the candidate whose parameters match best (an exact or generic match counts, a conversion such as a subclass, an optional or a protocol value does not), a tie being an ambiguity error and no match listing the choices. `self.init(args)` is a statement that builds a value with `Type(args)` and replaces `self`: a struct or enum assigns it, a class moves the members of the built object into `self` and frees it without running `deinit`, as `super.init` does. `init_check` accepts a delegating initializer when `self.init` is a top-level statement, is called once and nothing before it uses `self`; after it `self` is complete. For an enum, `self.init` counts like `self = ...` on a path, so both branches of an `if` may delegate. An initializer that delegates to itself, directly, is an error.

**Consequences.** Cycles through several initializers are not detected and recurse at run time. A `nil` or other literal without a type cannot choose between candidates that disagree on that parameter. A `let` member can still be assigned after delegating. The names of initializers are part of the symbols, so a signature change renames the function.

### A string is a counted block and its operations are one typed IR node (2026-11-25)

**Problem.** A string was a pointer to static NUL-terminated bytes with no length, so no operation could create one; concatenation needs heap memory, and the memory has to be released.

**Options.** Leak what an operation allocates (the first step of classes); count references. The same choice for a payload that mixes a string with another type at one position, where one slot cannot tell the counting pass which case it holds.

**Decision.** A string value points at its first byte, with a header before it: the reference count at `-16` and the length in bytes at `-8`, and a NUL after the last byte, so `puts`, the equality loop and every earlier use of the pointer still work. A literal is read-only data with the immortal count `i64::MIN`; retaining or releasing it is skipped by a sign test. `needs_rc` counts `Ty::Str`, so the pass that handles classes handles strings: variables, parameters, results, members, payloads and optionals. A payload enum gives a string at a position that other cases fill with another type a slot of its own after the shared ones (`CaseSig::slots`), so the layout alone says which slots are counted. `TExpr::StrOp` carries the operations: concatenation and `String(Int)` allocate (`allocates` makes the pass treat the result as owned), and `count`, `isEmpty`, `hasPrefix`, `hasSuffix` and `contains` read. `String(Int)` is `snprintf` with the Apple arm64 variadic padding, `String(Bool)` and `String(enum)` are `Select` over literals, ordering is `memcmp` and then the lengths, and `contains` is `memmem` with an explicit answer for an empty needle. The lexer splits a literal at `\(` into `Token::Interp` pieces and the parser rewrites it as `text + String(code) + ...`, so the conversion rules are those of `String(x)`. `String` is `Comparable`.

**Consequences.** `count` and the searches work on UTF-8 bytes, which equals Swift for ASCII and differs for combining characters and emoji; there is no `Character` type, indexing or slicing. Ordering is by bytes, which is the order of code points. A payload enum that mixes a string with other types is slightly larger. A 3 million iteration loop of concatenations keeps the resident set at 1.4 MB. A struct, a class or an optional cannot be interpolated.

### A leading dot takes its enum from the expected type (2026-11-25)

**Problem.** `.circle(5)` has no type name, so the checker has to find the enum from the context.

**Decision.** The parser reads a leading `.name` or `.name(args)` as `ExprKind::ImplicitMember`; a statement cannot start with it, and a `.` on a new line already began a new statement. The checker uses the expected type that `nil` already uses, and so every place that sets it gives a type to a leading dot: an annotation, a `return`, an assignment, an argument whose parameter type is known, a member initializer, a payload, and now the other side of `==` and `!=` (`c == .red` and `.red == c`; the typed IR keeps the order of the operands). `enum_case` and `enum_construct` take an `EnumTarget` (definition, explicit arguments, name) instead of an expression, so the implicit form reuses them with the expected type as context, which also infers the arguments of a generic enum, and a local that shares the name of the enum does not hide it. A context `E?` looks through to `E` and wraps the result; when `E` has no such case, `.none` and `.some(x)` mean the cases of the optional.

**Consequences.** Only enum cases are implicit members: there are no static members, no `.init` and no cases of a struct. A context that is not decided before the operand (a `let` without annotation, `print(.a)`) is an error. An optional compared with an implicit case is still rejected, because equality on optionals is not supported.

### Classes dispatch and cast through a descriptor in the object header (2026-11-25)

**Problem.** The single inheritance decision compared the class tag with the tags of every subclass that existed when a function was checked, both for overridden methods and for casts. The instances of a generic class (`Derived<Int>`) are created while the bodies are checked, and an incremental build checks only the dirty functions, so the list of instances differed between builds and a cached caller could dispatch or cast with an incomplete list.

**Options.** Allow generic hierarchies without override and casts (sound, small); a descriptor in the header (exact, large); restrict the subclass to a plain class (closed world, but `Derived<T>: Base<T>` is not expressible).

**Decision.** The third header slot of an object, which held the address of the drop function, holds the address of the descriptor of its class: the drop function, the descriptor of the superclass, then one function address per virtual method. `Descriptor` (typed IR) carries the names, so the key of a function that creates or tests a class contains them. `construct` writes a `ClassDesc(ty)` placeholder and `mono` expands it in the function that creates the object (`Rewriter::describe`), once the type is concrete: it builds the chain of superclasses, resolves each virtual method to the function of the nearest class that declares it, and creates the instance of a generic method of a generic class like any other call, recording the dependency. The code generator emits a descriptor as a data blob with relocations to function and descriptor symbols (`Literal::with_relocs`, cache format 2), defined once per name, in writable data because it holds addresses. The virtual methods of a class are those of its superclasses first and its own after, each class sorted by name, so a slot is the position of the name in that list and stays valid in every subclass. A call is `TExpr::VCall { slot }`, a load of the descriptor and of the entry and an indirect call, and only when some subclass declaration overrides the method, which is read from the declarations and not from the instances; otherwise it stays a plain call. A cast is `TExpr::InstanceOf`: a loop over the descriptors of the object and its superclasses comparing with the target. `rc` adds the classes of every descriptor to those that need a drop function, because the table points at them. The class tag in the header stays for dispatch through a protocol value, whose conformers are plain classes.

**Consequences.** The key of a caller no longer contains the list of overriders, so adding a subclass recompiles no caller; it changes only when the first override makes a call virtual. Every class that is created adds one descriptor and the functions of its table to the object, even if a method is never called. A method with type parameters of its own cannot be overridden or be an override, because it is not in the table. An override must keep the signature of the method it replaces after the type arguments of the superclass are applied. A call through the table costs two loads more than a direct one and replaces a chain of comparisons, with no difference in a loop that calls two overrides (0.55 s against 0.60 s for 50 million iterations). The earlier decision's tag comparison for overridden methods and for casts is superseded; the part about layout, `super` and initializers stands.

### A payload value may carry a label, required at construction and optional in a pattern (2026-11-26)

**Problem.** The payload of a case was a list of types, so `case rect(width: Int, height: Int)` could not be declared and the call `.rect(width: 1, height: 2)` was rejected.

**Decision.** `EnumCaseDecl` and `CaseSig` keep a label (or none) per value, parsed like an argument label: a name followed by `:`. A construction goes through `expect_label`, as a call does, so a declared label must be written, and a value without a label cannot be given one; the implicit form (`.rect(width: 1, height: 2)`) and the inference of a generic enum use the same path. A pattern may bind with `case .rect(let w, let h)` or repeat the labels (`width: let w`, `width: _`); a label that it writes must be the one the case declares. The labels take no part in the layout or in the keys, because the values keep their positions.

**Consequences.** Two cases cannot be told apart by their labels, since the name of the case is what selects it. `_` as a label and a label that differs from the name of a binding (`case rect(width w: Int)`) are not supported.

### Several patterns of one case share one set of bound names (2026-11-26)

**Problem.** A case that lists several patterns could not bind payload values, because the body needs one local per name while each pattern reads it from another slot.

**Decision.** `case_patterns` returns a test and a prelude for every pattern. The first pattern declares its names; a later one must bind exactly the same names (`the patterns of a case must bind the same names`), and `bind_payload` reuses the local of a name already in the scope of the case, requiring the same type, while a name that is bound twice by one pattern is still an error. The body is checked once. If no pattern binds anything, the tests are joined with `||` into one branch as before; otherwise every pattern becomes a branch of the chain with its prelude and a copy of the body, which uses the same locals, so only one copy runs.

**Consequences.** The code of a shared body is repeated once per pattern. Patterns that bind nothing may not be mixed with patterns that bind, because the names would differ. A pattern list that mixes a case with a class payload and a case with an `Int` at the same position still falls under the layout rule for payloads.

### The deinit of a generic class is an instance created with its descriptor (2026-11-26)

**Problem.** A `deinit` of `Box<T>` is generic over the type's parameters like a method, but the drop function that calls it is built from the typed IR of a concrete class after monomorphization and never passes through it, so nothing created the instance of the `deinit` for `Box<Int>`.

**Decision.** `Signatures::deinit_of` and `deinit_name` give, for a class instance, the function `Owner.deinit` with the type arguments of that instance and the name that `mono` gives its instance (`mangled_call`, shared by `Instantiator::instance_for`, so the two cannot differ). `describe`, which already runs for every class that an object of the program belongs to, creates the instance for every class in the chain of superclasses that has one and records it as a dependency of the function that creates the object, so the instance is compiled, keyed and listed in the item memo like a method. `rc::drop_function` calls it by that name, walking from the class up through its superclasses as before. The restriction on a `deinit` in a generic class is gone.

**Consequences.** Editing the body of a `deinit` of a generic class rechecks every function, as editing any generic body does, and recompiles only its instances. A `deinit` is part of the object whenever any descriptor of the class exists, even for a class that is only cast to.

### An optional comparison is a lowering over the tag and the payload (2026-11-26)

**Problem.** Equality was supported for scalars, strings and structs, but `a == b` on `T?` was rejected: an optional is a payload enum, and a payload enum has no equality.

**Decision.** `==` and `!=` with an optional on either side coerce both operands to that optional type (a plain value is wrapped, so `a == 5` and `5 == a` work, and so does `c == .red`) and `optional_equality` lowers the comparison: both operands are bound once, left before right, and the result is `tags are equal && (tag is none || payload equal)`. The payload goes through `equality_of`, which picks the comparison of the payload type: the operator for `Int`, `Bool`, `String` and enums without payloads, `struct_equality` for a struct, `optional_equality` again for a nested optional, and a `Witness` for a type parameter that is `Equatable`, so `Optional<T>` works in a generic body. `struct_equality` compares its leaves with `equality_of`, and `equality_leaves` accepts an optional leaf whose wrapped type is comparable, so an `Equatable` struct may have optional members. `conforms` makes `Optional<T>` `Equatable` when `T` is, and the instance that `mono` builds for it (`equality_function`) uses the same lowering. `.some` and `.none` of an optional context now mean the cases of the optional itself, even when the wrapped type is an optional.

**Consequences.** An optional of a class, of a struct with a class member, or of a payload enum cannot be compared, as the wrapped type cannot. The comparison of an optional string allocates nothing and keeps the resident set flat in a loop of 2 million comparisons.

### A Character is a Unicode scalar and the character operations are string operations over UTF-8 (2026-11-26)

**Problem.** A string had no operation on its characters, and `count` is the number of bytes. The language has no collection, so an operation cannot return an array, and a grapheme cluster, the unit of Swift's `Character`, needs Unicode tables.

**Decision.** `Ty::Char` is a 64-bit scalar value (`TExpr::Char` is its literal). A string literal whose expected type is `Character` (or an optional of it) is checked to hold exactly one scalar, and the expected type now also reaches the other operand of a comparison when it is a string literal, so `c == "a"` and `"a" < c` work; a `switch` on a `Character` takes literals and ranges (`"a"..."z"`), `Character` is `Equatable` and `Comparable`, and `String(c)`, an interpolation and `print(c)` encode it as UTF-8 (`StrOp::FromChar`). `Character(65)` and `Character("w")` check that the value is a scalar (not above U+10FFFF, not a surrogate) or that the string holds exactly one, and trap otherwise. `c.isLetter`, `isNumber`, `isWhitespace`, `isUppercase`, `isLowercase`, `isPunctuation`, `isASCII` are tests over ASCII ranges and `c.unicodeValue` is the value; a scalar above 127 is none of those. A `for c in s` lowers to a loop over a byte offset that decodes the scalar at the offset (`CharAt`) and advances by its width (`CharWidth`) before the body, so `continue` still advances. The members of `String` are `StrOp` nodes, which allocate when they build a string: `first` and `last` are optionals built with `Select`, `reversed` copies scalar by scalar, `uppercased` and `lowercased` change ASCII letters only, `prefix(n)`, `suffix(n)`, `dropFirst(n)` and `dropLast(n)` count `n` scalars from the start or the end (a negative `n` traps, a count above the length takes everything), `replacingOccurrences(of:with:)` replaces non-overlapping matches from the left (an empty target changes nothing), `trimmed()` removes ASCII whitespace at both ends, and `firstIndex(of:)` is the offset in scalars of the first match (an `Int?`, not a `String.Index`). `contains` takes a `Character` too.

**Consequences.** `count` stays the number of bytes while `prefix`, `suffix`, `dropFirst`, `dropLast`, `firstIndex` and the loop count scalars, so `s.prefix(n).count` can exceed `n`. A grapheme cluster (an emoji with a modifier, a letter with a combining mark) is several `Character` values. Names that Swift spells differently are `trimmed()` (Swift trims with a character set) and the `Int` result of `firstIndex(of:)`. `split`, `joined` and the subscripts are described in a later decision. A loop of a million iterations that trims, reverses, changes the case, replaces and searches a string keeps the resident set at 1.5 MB.

### An array is a builtin generic class with a separate buffer and copy on write (2026-11-26)

**Problem.** The language had no collection. An array needs value semantics (`let b = a; a.append(1)` must not change `b`), a lifetime, elements of any type that fits, and a place in the function cache, without a second aggregate kind in the typed IR.

**Options.** For semantics: reference semantics as a plain class (smallest, but unlike Swift); a copy at every assignment and call (simple, O(n) everywhere); copy on write, deciding at the write from the reference count. For storage: elements inline in the object (one allocation, but a growing array would change its address); a separate buffer behind a fixed-size object.

**Decision.** `Array<Element>` is registered after `$Box` as a generic class with the members `count`, `$capacity` and `$buffer` (all `Int`), so `[T]` is parsed to `Array<T>` and everything that a class has (reference counting, the descriptor and drop function, monomorphization, unification of `[T]` against `[Int]`) applies unchanged. The buffer is a `malloc` block of 8-byte elements. An element must fit one slot (`Int`, `Bool`, `Character`, `String`, a class, an enum without payloads, an array, a type parameter); structs, optionals and enums with payloads are rejected where `[S]` is formed, with a message. `TExpr::ArrayOp` has four operations: `Buffer` builds the buffer of a literal from owned elements, `Get` checks the index (one unsigned comparison, a trap) and reads, and `Append` and `Set` return an owned array. They share `unique_array`: when the strong count is 1 the object is reused (the buffer grows with `realloc` when needed) and retained once, otherwise a new object is built, its elements are retained one by one, and the old reference stays with its holder. The checker lowers an update to an assignment of the result to the same place (`a = Append(a, x)`, `s.items = Set(s.items, i, v)`), through the existing assignment of variables, members and nested members, so the old reference is released by the assignment and the count is 1 again afterwards. `a[i] += 1` binds the index once in the `Set` and reads the old element with `Get` on the same place. `for x in a` binds the array and a position, so a write to the array inside the loop copies it and the loop sees the old contents. `rc::drop_function` adds `DropArray`, which releases every element that is counted and frees the buffer. `rc` treats `Buffer` operands and the stored value as consumed, an index and the array as borrowed, and the result of `Append` and `Set` as owned; the key encodes the operation, the element type and the result type.

**Consequences.** A copy happens only when a second holder exists, so a loop that appends to a variable is amortized O(1) per element (capacity at least 4, then doubling) and a copy costs one retain per counted element. Reading `a[i]` of a counted element retains it where it is consumed, as a member read does. The array object is 56 bytes (the four header slots and three members). Two holders of one array are never visible to the program, because every write goes through the unique check. A loop that appends to the array it iterates copies it once. `a[i][j] = x` is rejected because an element of an array is not a place yet; a struct member that holds an array can be updated (`bag.items.append(1)`), as can a class member. `[]` needs a type from its context. There is no `==`, `+`, slicing, `removeLast` or `insert` yet, and the whole `String` side (`split`, subscripts) still waits.

### A multi-slot array element is stored inline with a stride (2026-11-26)

**Problem.** Arrays accepted only one-slot elements, so `[Int?]`, `[Point]` and `[Shape]` were rejected.

**Options.** Box every struct element in the heap (one slot, but an allocation and an indirection per element, and a second kind of ownership); store it inline in the buffer with a stride equal to its slot count, the way a struct member is stored in its parent.

**Decision.** The buffer stride is the number of flattened slots of the element (8 bytes for a one-slot element). A struct value is an address, so `Get` returns the address inside the buffer, `Buffer`, `Append` and `Set` copy the slots in with `copy_struct`, `unique_array` copies and retains an element through its counted slots, and `DropArray` releases the counted slots of every element. `Append` and `Set` first copy a struct value to a stack slot, because the value may point into the buffer that `realloc` or the unique copy is about to move (`a.append(a[0])`). `Set` releases the old element before it overwrites it. The rule that rejected these types in `instantiate_struct` is gone; only `Void` is refused.

**Consequences.** An array of optionals costs two slots per element and an array of a struct as many as the struct has slots. Reading an element of a struct type yields an address into the buffer, as reading a member does, so a binding copies it and the address is never kept across a write. Nothing in the typed IR, the key or the reference counting changed beyond the element type in the key.

### Array operations: codegen for the structural ones, synthesized functions for the equality ones (2026-11-26)

**Problem.** `removeLast`, `insert`, `+`, `first`, `last`, `contains` and `==` had to fit the copy-on-write model, and the last two need the equality of an element of any type inside a loop that an expression cannot contain.

**Options.** For equality: emit a comparison loop at every use site (large, and recursive for `[[T]]`); call a synthesized function per array type, as `Equatable` on structs already does with `$equal`. For `removeLast`, which both changes the array and yields a value: a statement only, as with `append`; an expression that also assigns (needs statements inside expressions).

**Decision.** `Insert`, `RemoveLast` and `Concat` join the `ArrayOp` set. `Insert` checks `0 <= index <= count`, makes the array unique with room for one more, `memmove`s the tail by one stride and stores the value; `RemoveLast` checks for an empty array, makes it unique, decrements the count and releases the removed element; `Concat` builds a new object and retains the elements of both sides (`copy_elements`, shared with the unique copy). The first two are updates, lowered like `append` to an assignment, so they work on variables and members; `+` is an expression and `+=` an update. `first` and `last` are `Select` over the count that yield an optional of the element. `a == b` and `contains` call the synthesized functions `$equal<[T]>` and `$contains<[T]>`: `equality_function` for an array compares the counts and then each pair through `equality_of`, which makes `[[T]]`, `[Int?]` and `[P]` work, and `contains_function` loops with `equality_of` against the wanted value. Both go through `mono::instance_for`, so a generic body that calls them with a type parameter gets one instance per element type. `Array<E>` conforms to `Equatable` when `E` does. An element that is not equatable is rejected where `==` or `contains` is written, by a trial `equality_of`.

**Consequences.** The result of `removeLast` cannot be used (`let x = a.removeLast()` is rejected with a message that points to the statement form), so a program reads `last` first. An empty literal on the right of `+`, `==` or `!=` takes the type of the left side. A class element is not equatable, so `contains` on `[C]` is rejected. A struct member of an array type is still not accepted in an `Equatable` struct.

### An element of an array is a place that makes its container unique first (2026-11-26)

**Problem.** `g[0][1] = x` changes the array held by an element of `g`. Computing the inner result first (`g = Set(g, 0, Set(g[0], 1, x))`) is wrong for copy on write: when `g` is shared, the inner array is held once by the shared buffer, so it would be changed in place and the other holder of `g` would see it.

**Options.** Copy the whole outer array and every inner array on any nested write (always correct, quadratic for a loop); make each container on the path unique from the outside in, then update the innermost array, so that the unique copy of an outer array retains its inner arrays and the inner write sees a count of 2.

**Decision.** `update_stmts` handles a target `base[index]` by emitting the updates of `base` itself: first `Unique`, which makes `base` unique (`ArrayOp::Unique`, the same `unique_array` that `append` uses) and recurses outwards, then `Within { index, inner }`, which is `base = Set(base, index, <inner update applied to Get(base, index)>)`. The inner update is any update (`Element`, `Append`, `Insert`, `Remove`, `RemoveLast`, or another `Within`), so `g[0][1] = x`, `g[0].append(x)` and `cube[0][0][0] = x` share one rule, and the root can be a variable, a member of a struct or a class, or an implicit member. The statements are wrapped in a block that is always entered, and `rc` treats `Unique` as owned like the other operations.

**Consequences.** After the unique pass the outer buffer is held once, so an inner array that is also held elsewhere has a count of 2 and is copied, and one that is held only by the buffer is changed in place and stored back without a copy. A nested write on a shared outer array copies that array once and retains its elements. An index expression is evaluated once per level of the path and once more for each outer level's unique pass, so an index with a side effect runs several times. A struct element cannot be changed through a member (`ps[0].x = 1`) because the member path stops at an array element.

### An expression may run statements after its value is read (2026-11-26)

**Problem.** `let x = a.removeLast()`, `a.remove(at: i)` and `while let x = a.popLast()` both yield a value and change the array, and the array is changed by assigning a new object to its place. Hoisting the assignment before the statement would be wrong for a loop condition, and an expression could not contain a statement.

**Options.** Hoist the update before the enclosing statement (breaks `while let` and short-circuit operators); a place reference passed to the operation (a local lives in an SSA variable and has no address); add `TExpr::Then { value, after }`, which evaluates `value` and then runs the statements `after`, in the position where the expression stands.

**Decision.** `Then` is the new typed IR node. The checker builds `removeLast()` as the element at `count - 1`, `remove(at:)` as the element at the index, and `popLast()` as the `Select` of nil or the last element, each followed by the existing update statements of the same place (`update_stmts`, so a variable, a member, a nested element and an implicit member all work, with the same mutability checks). `popLast` guards the update with `count != 0`, read again after the value. In `rc`, the value of a `Then` is made owned (a `Retain` when it was borrowed) and the `after` statements go through the ordinary block rewriting, so the removed element is released by the update while the result keeps its own reference. The code generator evaluates the value, copies a struct value to a stack slot, because the update may move the buffer under the address, and then runs the statements. `removeAll()` is an update that assigns an empty array. The key encodes `Then` with its statements.

**Consequences.** The result of the three members can be bound, passed, combined (`a.removeLast() + a.removeLast()` removes two elements in order) and used as the subject of `while let` and `if let`. A place is read once for the value and once for the update, so an index with a side effect in the place or in `remove(at:)` runs twice. `Then` makes the enum cell restriction (a mutating call that produces a value) removable the same way, which is left for later.

### A member of a struct element is written through the element's address after the array is made unique (2026-11-26)

**Problem.** `ps[0].x = 1` changes a struct that lives inline in the buffer of `ps`; the array has value semantics, so the write must not be seen through another holder of the same buffer.

**Options.** Rebuild the element (`ps = Set(ps, 0, copy of ps[0] with x changed)`, needs a struct update expression that does not exist and copies every slot); make the array unique and write the member through the address that `Get` already yields for a struct element, with the nested member assignment that stores through the address of a container (`AssignPath`).

**Decision.** `assignable_path` accepts a subscript as the root of a member path: its value is `Get(array, index)`, which is the address of the element in the buffer (bounds-checked), and it counts as crossing a class when the element is a class, so a member of a class element needs no unique array. `update_stmts` adds `element_prefix` before a member update: when the member path starts at an element of a struct type, the array that holds it is made unique with the `Unique` update of the previous decision, at every level of nesting, and then `assign_nested` stores through the address. The updates that take a place (`append`, `insert`, `removeLast`, element assignment, `+=`) therefore work on members of elements as well.

**Consequences.** A write to a member of a shared array copies it once (retaining the elements) and then writes in place; an unshared array is written in place. The array of a constant (`let ps`) is rejected for struct elements and accepted for class elements, as in Swift. The index expression is read once for the unique pass and once for the write, as for the other element paths. A mutating method called on an element (`ps[0].move()`) is not supported yet.

### split, joined and subscripts are synthesized functions and four byte-level string operations (2026-11-26)

**Problem.** Arrays make `split` and `joined` possible, but building an array of strings needs a loop, which an expression cannot contain, and Swift subscripts a string with `String.Index`, which this compiler replaced by an `Int` scalar offset in `firstIndex(of:)`.

**Options.** Build the array in the code generator (a large routine that knows the array layout); synthesize typed IR functions per use, as for `$equal` and `$contains`, over a few new string operations. For subscripts: a `String.Index` type (large); an `Int` offset in scalars, as `firstIndex(of:)` returns, with `s[a..<b]` taking scalar offsets.

**Decision.** Four `StrOp`s were added: `ByteIndexFrom` (the first match of a needle from a byte offset, or -1), `ByteSlice` (the bytes between two offsets, trapping unless `0 <= start <= end <= length`), `ScalarAt` (the scalar at an offset in scalars, trapping outside the string) and `ScalarSlice` (the scalars of `[low, high)`, trapping unless `0 <= low <= high <= scalar count`). `split_function` and `joined_function` build `$split` and `$joined` as typed IR with loops over these operations; a call carries `String` as its only type argument so that `mono::instance_for` creates the instance, as for `$equal`. `s.split(separator:)` takes a `String` or a `Character`, omits empty pieces, and with an empty separator returns the whole text as one piece (none for an empty text). `a.joined(separator:)` needs `[String]`, and the separator defaults to the empty string. The checker routes a subscript on a `String` to `ScalarAt` for an `Int` and to `ScalarSlice` for `a..<b` and `a...b`, whose result is a new `String` and not a `Substring`.

**Consequences.** A subscript costs a scan from the start, linear in the offset, so a loop over `s[i]` is quadratic: use `for c in s`. The result of a slice is a copy. `split` has no `maxSplits`, no `omittingEmptySubsequences: false`, and splits only on a separator, not on a predicate; `joined` is defined only for `[String]`. A string subscript cannot be assigned. Offsets count scalars, so a string with a combining mark counts the mark as an element.

### A dictionary and a set are one insertion-ordered table class, written in code generation (2026-11-26)

**Problem.** `Dictionary` and `Set` need hashing, equality, growth, removal, value semantics and a deterministic iteration order, for keys of any comparable type, and the cache and the tests need the same output on every run.

**Options.** For the order: insertion order (deterministic, a compacting rebuild after removals) or hash order (smallest, but it changes with the hash function and the capacity). For the structure: a struct of arrays composed in the typed IR (no new backend code, but every operation is IR and slow to emit), or a table class in code generation. The choice was insertion order and code generation, with the key semantics kept out of the generator: hashing and equality of a struct, optional or array key are typed IR functions, as `$equal` already is.

**Decision.** `Dictionary<Key, Value>` and `Set<Element>` are builtin generic classes registered after `Array`, with the members `count`, `$used`, `$capacity`, `$entries` and `$table`, so reference counting, the descriptor and drop function, monomorphization and unification apply unchanged. The entries live in a buffer of `capacity` records of `1 + key slots + value slots` words (a hash, the key, the value; a `Set` has no value), in insertion order; a removed record keeps its place with the hash `-1`. `$table` is an open-addressing index of `2 * capacity` words (capacity is a power of two, at least 4) holding the record index or `-1`, with linear probing, so the table is at most half full. Lookup compares the stored non-negative hash and then the key. `DictOp` has `Find`, `Set`, `Remove`, `Key`, `Value` and `Live`. `Set` and `Remove` make the table unique first (`unique_table`: reuse when the count is 1 and the records fit, rebuild in place with a compaction when they do not, copy with a retain of every live key and value when it is shared), then probe, replace the value or append a record, or mark the record removed. `DropTable` releases every live key and value and frees both buffers. A key of `Int`, `Bool`, `Character`, an enum or `String` is hashed and compared inline (a scrambling multiply, FNV-1a over the bytes); any other key goes through the synthesized `$hash<K>` and `$equal<K>`, which `mono` instantiates from the key type found in the operation (`hash_function` mixes the leaves of a struct, the tag and payload of an optional, and the count and elements of an array with `HashMix`). `keys` and `values` are the synthesized `$keys` and `$values`. The checker lowers a read to `Select` over `Find` and `Value`, a write to an update of the place (`Set`, or `Remove` for `nil`), `d[k, default: x] += 1` to a `Set` of the default or stored value combined with the right side (the key is bound once), `for (k, v) in d` to a loop over the records that skips the removed ones, and `removeValue` and `updateValue` to a `Then` over the lookup and the update. A literal builds an empty table (all five members zero, so no buffer exists until the first insertion) and a chain of `Set`s; a `Set` literal needs a `Set<E>` annotation.

**Consequences.** Lookup, insertion and removal are O(1) on average; a removal leaves a record that the next growth drops; iteration is in insertion order, and replacing a value keeps the key's place. A copy is made only at the first write to a shared table and retains every live key and value. A key must be hashable: `Int`, `Bool`, `Character`, `String`, enums without payloads, structs whose members are such values, optionals and arrays of these; a class is not. Iteration order differs from Swift's, which is unspecified.

### A dictionary entry reached through a default is a place that is ensured, then stored back (2026-11-26)

**Problem.** `d[k, default: []].append(x)` changes the array held by an entry that may not exist yet, and the array has value semantics: reading the entry (`Select` over `Find` and `Value`) retains it, so the append would see a count of 2 and copy the whole array on every call.

**Options.** Treat the entry as an optional that is read, changed and written back as a value (a copy per update, quadratic for a loop); insert the default first, then change the stored array while it is still held only by its entry, and store the result back.

**Decision.** Two operations were added to `DictOp`. `Ensure(dict, key, default)` makes the table unique, as `Set` does, and inserts the default only when the key is absent; when it is present the incoming key and default are released. It returns the owned table. `Store(dict, index, value)` releases the value at a record, moves the new owned value in and returns the table retained, without a unique check, because it only follows `Ensure`. A target `base[key, default: x]` of an update becomes the update `Default { key, default, inner }` of `base`: `base = Store(Bind(held, Ensure(base, Bind(k, key), default)), Bind(at, Find(held, k)), <inner update applied to Value(held, at)>)`, where the inner update is any update of the stored value, including another `Default` and an element assignment. The value that the inner update reads is the borrowed value of the record, so an array held only by its entry has a count of 1 and is changed in place, and one that is shared (the table was copied, which retains every value) has a count of 2 and is copied once. The key is bound once and evaluated before the default and the inner update.

**Consequences.** A loop that appends to entries is amortized O(1) per element (100000 appends keep their results). A write to a shared dictionary copies the table once at `Ensure`. A struct value reached through a default (`d[k, default: P()].x = 1`) and an optional chain (`d[k]?.append(x)`) are not supported. `Store` assumes that `Ensure` ran on the same table just before it; it is not a general operation.

### Table equality is a synthesized function that looks every record up in the other table (2026-11-26)

**Problem.** `==` on a dictionary or set has to ignore the insertion order, which differs between two tables that hold the same entries, and it has to compare values of any equatable type.

**Options.** Compare the records pairwise in order (wrong for two tables built in different orders); sort both (no ordering exists); look each live record of the left table up in the right one after comparing the counts.

**Decision.** `equality_function` handles a table type: it returns false when the counts differ, then walks the records of the left table and, for each live one, finds its key in the right table with `Find` (hashing and comparing keys as every lookup does) and returns false when it is missing or, for a dictionary, when `equality_of` says that the two values differ. Equal counts and every left key present on the right make the two key sets equal. The checker routes `==` and `!=` through the existing `$equal<T>` call, so nested collections (`[[String: Int]]`, `[Int: [Int]]`), struct keys and values, and generic code with an `Equatable` bound reuse it, and a trial `equality_of` on the value type rejects a dictionary whose values cannot be compared. `Dictionary<K, V>` conforms to `Equatable` when `V` does and `Set<E>` always does, because a key is hashable only if it can be compared. An empty literal on the right takes the type of the left side.

**Consequences.** Equality costs one lookup per entry, O(n) on average. A dictionary of class values has no `==`. A struct member of a dictionary type is still not accepted in an `Equatable` struct.

### Set algebra is a family of synthesized functions over the records of two tables (2026-11-26)

**Problem.** `union`, `intersection`, `subtracting`, `symmetricDifference`, `isSubset(of:)`, `isSuperset(of:)` and `isDisjoint(with:)` each need a loop over one or both sets and a lookup in the other.

**Options.** Emit each as a code generator routine (seven routines that all repeat the table walk); build them as typed IR functions from `Live`, `Key` and `Find`, as `$equal` for tables is built.

**Decision.** `set_function` builds `$union`, `$intersection`, `$subtracting`, `$symmetric`, `$subset` and `$disjoint` as typed IR, instantiated per set type by `mono::instance_for` (`SetOp::from_callee` selects the body). `union` starts from the left set and adds the live keys of the right one, so the first insertion copies the table because it is shared; `intersection` and `subtracting` start from an empty set and add the live keys of the left one that are present, or absent, in the right one; `symmetricDifference` adds the keys of each side that the other lacks; `isSubset` compares the counts and then looks every left key up in the right set; `isDisjoint` returns false at the first common key; `isSuperset(of:)` is `isSubset` with the arguments swapped. The result keeps the order of the left set, then the right one. The argument of an operation takes the type of the receiver, so an array literal is read as a set (`a.union([4, 5])`).

**Consequences.** Each operation is O(n) on average in the size of the walked set. The results are new sets and the operands are not changed. The mutating forms (`formUnion`, `formIntersection`, `subtract`, `formSymmetricDifference`), `isStrictSubset` and `isStrictSuperset` are not provided, and the operations apply to `Set` only, not to the keys of a dictionary.

### Collection initializers are named calls of three builtin types and a type written as a literal (2026-11-26)

**Problem.** `[Int]()`, `[String: Int]()`, `Set<Int>()`, `Set(array)` and `[Int](repeating: 0, count: n)` were rejected: a bracket form is a literal and not a callee, and the names `Array`, `Set` and `Dictionary` resolved to the builtin classes, whose memberwise initializer would have exposed the hidden members.

**Options.** Add initializers to the builtin class declarations (they would have to be written in the language and would still show the hidden members); intercept the three names in the checker and build each result from the existing operations.

**Decision.** A call whose name is `Array`, `Set` or `Dictionary`, with or without explicit type arguments, goes to `collection_init` before any user type is looked up. In the parser, a collection literal that is directly called (`[T]()`, `[K: V]()`) is read as a type when its single element is a type name, a generic name or another such literal (`expr_as_type`), and becomes `ExprKind::TypeCall`, which `collection_init` receives too. With no arguments the result is an empty table or array and its type comes from the explicit arguments or from the expected type (`let s: Set<Int> = Set()`). `Set(x)` builds a set from an array with the synthesized `$toset` (a loop of `Set` operations), accepts a set as it is, and infers the element type from the argument; `Array(x)` accepts an array as it is and a set through `$keys`; `Array(repeating:count:)` calls the synthesized `$repeating`, which traps on a negative count and appends the value `count` times, so each element is an independent value under copy on write. An element type that cannot be a key is rejected where the set is formed.

**Consequences.** The three names cannot be redefined by a program. `Dictionary` takes no arguments yet (no `uniqueKeysWithValues:` or `grouping:`), and `Set` and `Array` take one sequence that is an array, a set or a literal. `Array(repeating:count:)` runs a loop of appends, O(count). A type written as an optional or a nested generic inside the brackets of an initializer (`[Int?]()`) is not parsed, because `?` does not continue an expression.

### A closure is a lifted function and an environment on the stack, with variables captured in cells (2026-11-26)

**Problem.** `map`, `filter`, `sorted(by:)` and `Dictionary(grouping:by:)` need closures, closures see and change the variables around them, and locals live in SSA variables that have no address.

**Options.** For lifetime: escaping closures (a counted heap environment, new reference counting rules, much larger) or non-escaping only (a function type is a parameter type, the environment lives in the caller's frame). For capture: by value (a copy, but `var n = 0; xs.forEach { n += $0 }` would not work) or by reference. For calls: specialize every function per closure (no indirect calls, but a new kind of generic argument) or one indirect call through a pointer.

**Decision.** `Ty::Func` is an interned signature (parameters and result, substituted and unified like a generic instance), written `(A, B) -> R` in a type and allowed only as the type of a parameter, of a local `let` and of a local function; a function type in a field, a result, a generic argument or an array element is rejected, which is what keeps every closure from outliving the frame that made it. A closure expression or a local function is checked in a child `FnCx` and lifted to the function `Owner.$closureN` (numbered in source order, so it is stable) whose first parameter is the environment. A free name is found by scanning the body (`free::names_in`); every such name that is visible in the enclosing function (and `self`) is captured. A captured variable is moved into a one-slot cell (`Signatures::cell_of`, a layout struct), by the pass `capture::lower` over the typed IR: the variable of the enclosing function becomes a cell (a parameter is copied into a cell at entry), its reads become `Field` of the cell, and its writes `AssignPath`; inside the closure the variable is `EnvCell`, the address of the same cell loaded from the environment. The environment is a stack slot that holds the code address and the cell addresses (`TExpr::Closure`), a call is an indirect call that passes the environment first (`TExpr::CallValue`), and a function value is just that environment pointer, so it is passed and bound like an `Int`. The lifted function is registered in the signatures and instantiated through `mono::instance_for` like a generic function, with the enclosing generics as its type arguments (a dummy argument when there are none), so it is keyed, cached and listed in the item memo with the function that holds it. The arguments of a call that are closure literals are checked after the others: the parameter types come from what the other arguments fixed, and the result type is inferred from a single-expression body (a longer body needs `-> R`). Higher-order members are typed IR functions built per array and closure type, as `$equal` is: `$map`, `$filter`, `$reduce`, `$forEach`, `$containsWhere`, `$firstWhere`, `$firstIndexWhere`, `$allSatisfy`, `$sortedBy` and `$sorted` for arrays (the sort is a stable bottom-up merge sort that uses `<` or the closure), and `$mapValues`, `$filterEntries`, `$forEachEntry`, `$containsEntry`, `$allEntries` and `$grouping` for dictionaries; a `Set` converts to its keys first, and `filter` converts back.

**Consequences.** A closure costs a stack slot and one indirect call; capturing a variable costs a cell for that variable in the enclosing function, even when it is only read. A function value cannot be stored, returned or kept, so no closure can outlive its environment, and no reference counting of environments exists. Capture is by name, so a name that the closure also declares for itself is captured needlessly. A multi-statement closure whose result type cannot be taken from the callee needs `-> R`. A dictionary closure takes the key and the value as two parameters (`{ k, v in ... }` or `$0, $1`) where Swift passes one tuple. An operator is a function value only where a closure is expected. A local function may call itself (see the later decisions for generic local functions and for calls to functions declared after it).

### The remaining closure members reuse the same functions, and reduce(into:) copies its accumulator (2026-11-26)

**Problem.** `compactMap`, `flatMap`, `min(by:)`, `max(by:)`, `count(where:)`, `sort(by:)` and `reduce(into:)` were missing; `reduce(into:)` changes its first parameter, which the language has no `inout` for.

**Decision.** `HofOp` gained `CompactMap`, `FlatMap`, `CountWhere`, `MinBy`, `MaxBy`, `Min` and `Max`, built like the other members as typed IR functions per array and closure type: `$compactMap` keeps the payload of the non-nil results, `$flatMap` appends the elements of each returned array (two nested loops, so no intermediate concatenation), `$countWhere` counts, and `$minBy` and `$maxBy` scan once with the first element as the start (`min()` and `max()` use `<` for `Int`, `Character` and `String`; `max(by:)` keeps the last of equal elements as Swift does). `sort` and `sort(by:)` are updates of the place, lowered like `append`: `a = $sorted(a)` or `$sortedBy`, so a copy is untouched. `reduce(into:)` is the existing `$reduce` with a closure whose first parameter is rebound to a mutable local initialized from the parameter, returned at the end (`closure_into`), so `acc.append(x)`, `acc[k, default: 0] += 1` and `$0 += $1` change that local and the new value becomes the next accumulator. A set gets the non-mutating members through its keys.

**Consequences.** `reduce(into:)` needs a closure literal, not a function value. A closure for `compactMap` must return an optional and one for `flatMap` an array, which are the only forms checked. `sort` is a statement on a variable, a member or an element, as `append` is.

### An operator in an argument position is the closure that applies it (2026-11-26)

**Problem.** `reduce(0, +)` and `sorted(by: <)` pass an operator as a value, and an operator has no type of its own: `+` is an addition of integers or a concatenation of strings or arrays, `<` an order on three types.

**Options.** Give each operator a family of function values with overloads (a type-directed lookup that the checker does not have); desugar the operator to a closure at parse time and let the closure's checker pick the meaning from the parameter types it receives.

**Decision.** In expression position, a binary operator token that is directly followed by `)` or `,` (which no operand can be) is parsed as the closure `{ $0 op $1 }` for `+ - * / % < > <= >= == != && ||`; the unary reading of `-` is skipped in that position. The closure is then checked like any other: its parameter types come from the expected function type, so `+` adds integers in `reduce(0, +)` and concatenates strings in `reduce("", +)`, and a type error is reported as for the written closure.

**Consequences.** An operator reference works wherever a closure literal does, which is wherever a function type is expected; `let f = +` has no expected type and is rejected as an expression. The operators `===`, `!==`, `??` and the prefix operators are not covered. A wrong arity shows as a missing `$1`, as for `{ $0 + $1 }`.

### An escaping closure is a counted heap environment over counted heap cells (2026-11-26)

**Problem.** A function value could only be passed down: its environment lived in the caller's frame, so a function type was refused in a result, a field, an array or a generic argument.

**Options.** Keep two representations, the stack environment for a closure that is only passed down and a counted heap object for one that escapes (fast, but needs an escape analysis and two kinds of cell); make every environment and every cell a counted heap object (one representation, one `malloc` more per closure and per captured variable).

**Decision.** Every closure is heap-allocated. A captured variable lives in a cell, now the builtin generic class `$Cell<T>` (a class whose only member is `value`, registered after `Set` and instantiated by `Signatures::cell_of`), so the reference counting, the drop function, the descriptor and monomorphization of a class apply to it and a cell of a type parameter is substituted with the function that holds it. `capture::lower` makes a captured local of the enclosing function a reference to its cell (`Field` of the cell for a read, `AssignField` or `AssignPath` for a write, a parameter is copied into a cell at entry), and inside the closure a captured variable is the cell reference loaded from the environment (`EnvCell`). The environment (`TExpr::Closure`) is a class-shaped object: the four header slots (a count of 1 and a descriptor), the code address, the number of captured cells, and the cells themselves, each retained by the environment. Its descriptor names a drop function `$envdrop` that is instantiated per number of captured cells by `mono::instance_for` when the closure is rewritten: it releases every cell and frees the environment. `Ty::Func` is a counted pointer, so it is retained and released everywhere a class or a string is (locals, struct and enum slots, array elements, dictionary entries, parameters and results, the drop of a containing object), a closure expression is an owned value, and an indirect call reads the code address from slot `HEADER_SLOTS`. The restrictions of the earlier decision are gone: a function type may be a field, a result, an element or a generic argument. A function value is called by its name, by a field (`button.action(4)`) or where it is produced (`adder(1)(2)`, `steps[0](3)`, `ExprKind::Apply`), and `closure_value` looks through an optional expected type.

**Consequences.** Creating a closure costs one `malloc` for its environment and one for each captured variable, and a variable is a cell for the whole function that declares it; two million closures that are created and dropped in a loop keep the resident set at 1.5 MB. A closure that captures the variable that holds it, or two closures that capture each other, is a reference cycle that leaks, as every cycle of strong references does; there is no `weak` or `unowned` capture list yet. A closure keeps what it captured alive until its last reference is released, so a captured instance runs its `deinit` then. The per-call-site stack slot of the earlier design is gone, and the non-escaping uses (`map`, `filter`, `sorted(by:)`) pay for the heap environment as well.

### The mutating set operations assign the result of the non-mutating ones (2026-11-26)

**Decision.** `formUnion`, `formIntersection`, `subtract` and `formSymmetricDifference` are updates of the place, lowered like `append` and `sort`: `s = $union(s, other)`, `$intersection`, `$subtracting` and `$symmetric`, the synthesized functions of the set algebra decision, so a set that is shared with another variable is copied by the first insertion and the other one is untouched. `isStrictSubset(of:)` and `isStrictSuperset(of:)` are `$strictSubset`, which differs from `$subset` in rejecting equal counts, with the arguments swapped for the superset.

**Consequences.** The mutating forms are statements (`let t = s.subtract(x)` is rejected with the message for statements), work on a variable, a member or an element of a collection, and cost what the non-mutating form costs (a new table), not an in-place update. Their argument takes the type of the set, so an array literal is read as a set.

### A tuple is a builtin generic struct with numbered members (2026-11-26)

**Problem.** `Dictionary(uniqueKeysWithValues:)`, `zip` and `enumerated()` produce and consume pairs, and the language had no tuple type.

**Options.** A new `Ty::Tuple` with its own layout, copy, comparison and hash rules; a family of builtin generic structs, so that the layout, the copy, the reference counting of members, the equality leaves and the hashing of a struct apply unchanged.

**Decision.** `$Tuple2`, `$Tuple3` and `$Tuple4` are generic struct declarations with the members `0`, `1`, `2` and `3`, registered after `$Cell`; a tuple type `(A, B)` is parsed to `$Tuple2<A, B>` (a parenthesized list that is not followed by `->` and has two to four types), displayed as `(A, B)`, and `Signatures::tuple_of` and `tuple_elements` build and take it apart. The expression `(a, b)` is `ExprKind::Tuple` and becomes a struct initialization whose members take the expected element types; `t.0` reads the member named `0` (the parser accepts an integer after the dot), and `t.0 = x`, `swapped.0 += "y"` and `v.1 = 20` use the struct member assignment. `let (a, _, c) = t` (`StmtKind::LetTuple`) binds the value once and declares one local per name, and `for (a, b) in pairs` loops over an array of pairs as it loops over a dictionary. Because a tuple is a struct, `==` and `!=` compare its leaves, it is `Equatable` when its members are, and it is hashable, so `[(Int, Int): String]` works. `zip(a, b)`, `a.enumerated()` and `Dictionary(uniqueKeysWithValues: pairs)` are the synthesized functions `$zip`, `$enumerated` and `$fromPairs`: the first two build an array of pairs eagerly (`zip` stops at the shorter array, `enumerated` yields `(offset, element)`), and the last builds the dictionary and traps on a duplicate key as Swift does. The initializer takes anything that is an array of two-element tuples: a literal, `zip(...)`, or the result of `map { ($0, f($0)) }`.

**Consequences.** A tuple is a value like a struct: copied by member, passed and returned by address. A tuple has at most four elements. `zip` and `enumerated` allocate an array, and `zip` takes arrays only. A closure with two parameters is not applied to a tuple (`pairs.map { a, b in ... }` is not accepted), the pair is `$0` with `.0` and `.1`.

### An assignment through ?. is a guarded update of the payload in place (2026-11-26)

**Problem.** `d[k]?.count += 1`, `maybe?.x = 5` and `d[k]?.items.append(x)` assign or mutate through an optional chain, which was only accepted as an expression or as a call statement, and the entry or the payload is a value inside a table or an optional.

**Options.** Rebuild the whole value and store it back (needs a struct update expression that does not exist and copies every slot); update the payload where it lives, as `ps[0].x = 1` writes through the address of an element, behind a check that the value is present.

**Decision.** The parser accepts an optional chain on the left of an assignment and `?[` as the start of a link. `chain_update` splits the chain into its root (the subject) and the member names of the link. For a dictionary subject (`d[k]`), the guard is `Find(d, k) >= 0`, the prelude makes the table unique with `Ensure` and a zero value that is dropped because the key is present (`Update::EnsureKey`) and finds the entry again, and the root is the entry's value, which is the address of the record in the buffer for a struct and the pointer for a class. For an optional variable or member the guard is the tag of the optional, and the root is its payload slot. The member names are walked with `hop` and the last one is assigned with the existing nested member assignment (`assign_at`), so `?.count += 5`, `?.inner.count = 7`, a class member and a collection member (`?.members.append(x)`, which uses the update of the collection) all share the rules and the mutability checks of a plain nested assignment. A call of a mutating collection member directly on the entry (`d[k]?.append(x)`) is `Update::Default` without a default, inside the same guard. The whole statement is an `if` on the guard, so nothing happens and nothing is inserted when the key or the value is missing.

**Consequences.** The entry or payload is changed in place, and a table or an optional that is shared with another variable is copied first (the table by `Ensure`, the optional by the ordinary assignment path). The key expression is evaluated for the guard and again for the update. A `let` dictionary is rejected even for class values, where Swift would accept it. Calls of user methods on the payload keep the earlier behavior (a mutating call inside a chain is rejected), and chains longer than one `?.` on the left of an assignment are not supported.

### A default entry is ensured with its default, then its value is written in place (2026-11-26)

**Problem.** `d[k, default: P()].x = 1` changes a member of a value that may not be in the dictionary yet, and the default must be inserted exactly when the key is absent.

**Decision.** The update of a member whose base path ends in a subscript with a default (`default_member_update`) is the sequence of the optional-chain update without its guard: `d = Ensure(d, k, <default>)` (the existing `Update::EnsureKey`, now taking the default expression, which makes the table unique and inserts the default only when the key is missing and drops it otherwise), a lookup of the entry, and a nested member assignment through the address of the record (a struct) or the pointer (a class), walking the member names between the subscript and the target. It serves every update, so `.x += 1`, `.inner.x = 3` and `.tags.append(x)` work as well, with the mutability checks of a plain nested assignment.

**Consequences.** The default expression is evaluated once, as an argument of `Ensure`, and the key twice (the ensure and the lookup). A `let` dictionary is rejected, even for class values. A shared dictionary is copied by `Ensure` before the entry is written.

### A weak or unowned capture is a cell that holds the object weakly (2026-11-27)

**Problem.** A closure that is stored in an object and captures the object strongly is a reference cycle that leaks; Swift breaks it with a capture list (`[weak self]`, `[unowned self]`), which this language had no syntax for.

**Options.** A new kind of environment slot with its own retain, release and read code; reuse the weak and unowned members of classes, which already count unowned references, read as nil or trap when the object is gone, and release the reference when the holder is dropped, by holding the object in a cell class whose only member is weak or unowned.

**Decision.** `{ [weak self, unowned other] params in ... }` is parsed as a capture list in front of the parameters (and `[weak self] in` alone for no parameters); the list is taken only when it is followed by `in`, a parameter list or a parameter name, so `{ [1, 2].count }` stays an array literal. Two builtin generic classes were added after the tuples: `$WeakCell<T>` with `weak var value: T?` and `$UnownedCell<T>` with `unowned let value: T`. For a name listed as `weak` or `unowned`, the closure expression creates a fresh cell at the place where the closure is made (`construct` of the cell class with `Some(x)` or `x`, so the existing rules for weak and unowned members count the reference), and the environment retains that cell like any other. Inside the closure the name is declared with the type `T?` (weak) or `T` (unowned), as a constant, and `capture::lower` reads it as the field of the cell loaded from the environment, which the reference counting pass already turns into a weak read (nil when the object is gone) or an unowned read (a trap when it is gone); it reads the member of the cell class, so no new typed IR node and no new code generation were needed. The enclosing variable stays an ordinary variable and is not moved into a strong cell. A nested closure that uses the name inherits the kind and shares the parent's cell. `[self]` is accepted as the default strong capture; any other entry without `weak` or `unowned` is rejected, because a copy of a value is not supported, and `weak` or `unowned` on a value that is not a class instance is an error.

**Consequences.** `{ [weak self] in self?.x }` needs the explicit `?.` as in Swift, because `self` is optional inside the closure. A closure with a weak capture keeps the object only as long as another strong reference does, so an object that stores such a closure is freed when its last strong reference goes (a loop of one million objects that each store a closure over themselves keeps the resident set at 1.4 MB). A weak or unowned capture costs one cell per closure creation.

### A copied capture is a private cell made when the closure is made (2026-11-27)

**Decision.** A capture list entry without `weak` or `unowned` (`[x]`) or with a value (`[x = expr]`, `[weak held = b]`) captures a copy: the closure expression evaluates the value in the enclosing function at the moment the closure is made, puts it in a fresh `$Cell<T>` that no variable shares, and the environment retains that cell, so the enclosing variable is neither moved into a cell nor seen by the closure afterwards. Inside the closure the name is a constant (assigning to it is rejected). A struct is copied by member, an array, a dictionary or a string is shared until one side changes it (copy on write), and a class instance is the same instance (the reference is copied). The entry `[self]` stays the default capture by reference. A nested closure that uses a copied name shares the parent's cell.

**Consequences.** `fs.append({ [i] in i * 10 })` in a loop captures each value of `i`. A copied capture costs one cell per closure creation. An entry that names a variable that does not exist, or an expression that does not type check, is reported where the capture list is written.

### Tuple labels are part of the type, and the other tuple forms lower to existing statements (2026-11-27)

**Problem.** Labeled tuples (`(min: Int, max: Int)`, `r.min`), destructuring assignment, tuple patterns in `switch` and the printing of a tuple were missing.

**Decision.** The labels are part of a tuple type, carried as extra generic arguments of the builtin tuple structs: `$Tuple2` and its siblings now have the generics `T0 T1 L0 L1`, the members use only the `T`s, and an `L` is a label token, a new `Ty::Tag(i)` that names an interned label (`Tag(0)` for no label). `Signatures::tuple_of_labeled`, `tuple_elements` and `tuple_labels` build and read it, the type is displayed as `(x: Int, y: Int)`, and a type written with labels is parsed to the name `$Tuple2(x,y)`, which `resolve_type` reads back. `member_of` turns a label into the member position, so `t.x` and `t.0` read the same member and every assignment path accepts a label. A labeled and an unlabeled tuple of the same element types are different types; `coerce` converts between them where each pair of labels agrees or one side has none, by retagging the value (`TExpr::Retag`, a node that changes only the static type, since the layouts are identical), and a literal takes the labels of the expected type; `==` converts its right side the same way. `enumerated()` yields `(offset:, element:)`. `(a, b) = value` (`StmtKind::Assign` with a tuple target) evaluates the value into a hidden local and assigns each element through the ordinary assignment of its target (so a variable, a member and an element all work, and `_` skips one). `switch (a, b)` binds the subject and each element once, then tests each pattern element with the existing value test (literals and ranges), binds `let` names as constants at the start of the body, and joins the alternatives of a case with `||`; a switch with no `default` must end with a case that matches every tuple. A tuple is printed and converted to a `String` as Swift prints it: `(1, "a")`, `(x: 3, y: true)`, with the elements `Int`, `Bool`, `String`, `Character`, an enum without payloads or another tuple.

**Consequences.** A labeled tuple costs nothing at run time; the label lives only in the type. A case that binds names takes one tuple pattern, as an enum case does. Tuples hold at most four elements, patterns inside patterns are not supported, and a tuple that holds a struct, a class or an array cannot be printed.

### if case is a switch with one case and a default that is not a break target (2026-11-27)

**Decision.** `if case <pattern> = <subject> { ... } else { ... }` (`StmtKind::IfCase`) takes the same pattern as a `case` of a `switch`: an enum case with bindings (`.circle(let r)`, `.some(let v)`, `.none`), a tuple pattern (`(0, let y)`), or a literal or range. The parser shares the case-label code with the `switch`. The checker lowers it through `switch_stmt` with two cases, the pattern with the `then` body and a `default` with the `else` body (empty when there is none), so the exhaustiveness, binding, tuple and value rules are the ones of the switch. The result is wrapped in an `if true` block for the scope of the subject, and it is not registered as a target of `break`: a `break` or a `continue` inside the body leaves the enclosing loop, as in Swift, and `else if case` chains. The names bound by the pattern are visible only in the `then` body.

**Consequences.** `if case` costs what a switch costs (one comparison chain). Only one pattern per statement is supported: `if case .a = x, cond`, `guard case`, `while case` and the `case let .circle(r)` spelling are not.

### Condition lists are evaluated in order and bind names for what follows (2026-11-27)

**Decision.** `if`, `while` and `guard` take a comma-separated list of conditions (`StmtKind::IfConds`, `WhileConds`, `GuardConds` with `Vec<Condition>`). A `Condition` is a Bool expression, a `let` or `var` binding of an optional, or `case <pattern> = <subject>` with the patterns of a `switch`. The conditions run left to right and stop at the first that fails; a name bound by one is visible in the later conditions and in the `then` body (for `guard`, in the rest of the scope, and the `else` body must leave the scope). A `while` evaluates the whole list again on every iteration, and a label, `break` and `continue` apply to the loop as before.

**Consequences.** A failed condition costs no more than the comparisons before it. The `case let .circle(r)` spelling, `where` clauses and nested tuple patterns are still unsupported.

### A let before a pattern applies to the bindings of its first pattern (2026-11-27)

**Decision.** `case let .circle(r)` and `case let .rect(w, h)` are read as `case .circle(let r)` and `case .rect(let w, let h)`: after `case`, an optional `let` makes every payload position of the first pattern a bare name or `_`. The parser has one `case_label` for `switch`, `if case`, `guard case` and `while case`. As in Swift, the `let` covers only the first pattern of a list; a later alternative spells its own `let` (`case let .a(r), .b(let r)`), and a `let` inside a pattern that is already under a shared `let` is an error.

**Consequences.** No checker or code generation change, since the parser produces the same `Pattern`. `case let (a, b)` for tuples and `case var` are still unsupported.

### A where clause guards a case and a failed guard falls to the next case (2026-11-27)

**Decision.** `case <pattern> where <condition>:` (`SwitchCase::guard`) is accepted on every kind of `switch`. As in Swift, the guard belongs to the last pattern of the case only: `case .a, .b(let n) where n > 5` matches `.a` unconditionally. A case with a guard never counts toward exhaustiveness for the pattern the guard belongs to, and a last tuple case with a guard is not taken as the default. On values and on tuple cases with several patterns, which bind no names, the guard is `&&`-ed into the test of the last pattern. Where names are bound (enum payloads, a tuple pattern with `let`), the checker allocates a hidden `matched` flag per switch and lowers the cases to sequential `if !matched && test { matched = true; bindings; if guard { body } else { matched = false } }` followed by `if !matched { default }`, because the guard can run only after the bindings and a failed guard must continue with the later cases. A switch without a guard keeps the `else if` chain.

**Consequences.** A guarded switch costs one flag and the tests of the cases before the match. `where` on `for`, `if case` and `guard case` is not supported (the condition lists already take `, condition`). The Bool switch error named the case that was present instead of the missing one; it is fixed.

### zip converts each sequence to an array before pairing (2026-11-27)

**Decision.** `zip(a, b)` accepts anything a `for` loop walks: an array, a `String` (elements are `Character`), a `Set` (insertion order), a `Dictionary` (elements are `(key, value)` pairs) and a range written in the argument (`zip(0..<3, xs)`, `zip(xs, 1...2)`). The checker converts each argument to an array and passes both to the existing `$zip`: a string through the synthesized `$characters`, a set through `$keys`, a dictionary through `$entries` (a mode of the table listing function that builds pairs), and a range through `$range(lo, hi)`, where an inclusive range passes `hi + 1`. The result is still an array of pairs, so `zip(...)` of any sequences can be looped over, indexed and counted.

**Consequences.** Each converted sequence costs one array allocation before `zip` allocates its own. An inclusive range ending at `Int.max` traps on the addition instead of iterating. A range with no upper bound (`zip(0..., xs)`) and a range held in a variable are not supported, since ranges are not values.

### A tuple pattern element is a pattern of its own (2026-11-27)

**Decision.** An element of a tuple pattern is `_`, `let x`, a value or range, another tuple pattern in parentheses (`TuplePart::Tuple`), or an enum pattern such as `.circle(let r)` or `Shape.square` (`TuplePart::Enum`). The checker splits the subject once into hidden locals, one per element and recursively one per element of a nested tuple (`explode_tuple`), then `match_parts` walks the pattern and the locals together: a value goes through the existing value test, an enum pattern through `case_patterns` (a tag test, with the payload bindings as statements that run in the body), a `let` binds a copy of the element, and the tests of all elements are joined with `&&`. The rules of the flat form carry over: a case with several tuple patterns cannot bind names, an arity mismatch is an error at any depth, and the names must be distinct.

**Consequences.** A nested pattern costs the hidden locals and one comparison per tested element. A switch whose last case contains an enum pattern or a value is not taken as matching every tuple, so such a switch needs a `default`; the exhaustiveness of enum cases inside tuples is not computed. Tuples still hold at most four elements. `case let (a, b)` is still unsupported.

### where on for and on case conditions is a rewrite in the parser (2026-11-27)

**Decision.** `for x in xs where cond { body }` (and the `for (k, v)` form) is parsed as a loop whose body is `if cond { body }`, and `case P = s where cond` in an `if`, `guard` or `while` is parsed as the two conditions `case P = s, cond`. No checker or code generation change: the filter sees the loop variable, a `continue` or labeled `break` in the body keeps its meaning, and the binding rules are the ones of a condition list.

**Consequences.** A filtered loop costs one comparison per element. Errors in the condition are reported against the line of the `for` or the condition list, not of a separate clause.

### A tuple holds two to five elements and one parenthesized name is a grouping (2026-11-27)

**Decision.** `MAX_TUPLE` (5) bounds the tuple types, literals and patterns. Tuple struct definitions are registered for two to five elements, and the weak and unowned cell definitions follow them in the definition table. A single element in parentheses is not a tuple, as in Swift: `(Int)` is `Int`, `(x)` is `x`, and `let (a) = e` or `var (a) = e` binds one name.

**Consequences.** A six-element tuple is rejected with a message naming the limit. A one-element tuple with a label (`(x: 1)`) is not supported.

### A local function that a function before it calls is declared up front (2026-11-27)

**Problem.** A local function saw only the local functions declared before it, so two local functions could not call each other.

**Options.** Declare every local function of a block at its start (Swift's rule, but a call before the definition runs reads an unset variable); declare only the functions that an earlier local function mentions; accept only a run of adjacent declarations.

**Decision.** `block` first scans its statements for a local function that an earlier local function of the same block names (`free::names_in`), and declares that name at the start of the block as a variable of its function type holding `Zero`, a null function value that retain and release already skip. The later declaration then assigns the closure to that variable instead of declaring a new one, so the earlier closure captures it through a cell like any variable, by reference, and sees the function once it is assigned. A statement that is not a local function and that names a function that is not assigned yet, directly or through an earlier local function that calls it, is rejected with "used before the local function that it needs is declared".

**Consequences.** Two local functions that call each other form a reference cycle through their cells and leak, as every strong cycle does. Only the functions that an earlier function names pay for the extra variable.

### A generic local function is a template that each call checks again with concrete types (2026-11-27)

**Problem.** A function type is a concrete signature, so a local function, which is a value, could not have type parameters.

**Options.** Make a generic local function a generic lifted function with its own type arguments, which needs the environment to be generic too; keep a template and check its body once per call with the type parameters bound to the inferred types.

**Decision.** A local function with type parameters is recorded as a template (`FnCx::templates`, registered at the start of its block and dropped when the block ends, and inherited by the closures it contains) and produces no statement. A call by name that is not a variable builds a signature from the template with its parameters appended to those of the enclosing function, checks the arguments with the existing closure-last rules, infers the arguments with `infer_from` (the enclosing parameters are bound to themselves), checks the bounds like a global call, then resolves the parameters and the result again with the type parameters bound to the concrete types and lifts the body as a plain local function, called where it is produced. Because the instance is an ordinary local function, a bound needs no witness: the operators of the concrete type apply. The names that the template mentions are captured by a closure that calls it, so a template can be called from a closure and from another template. A type parameter of the template hides a name of the same spelling in the enclosing scope while it is resolved.

**Consequences.** Every call lifts and compiles its own copy of the body and allocates an environment; two calls with the same types are not shared. A call from inside the body of the template reaches the instance being checked, so recursion works for the same type arguments only. A template cannot be passed as a value (`let g = twice`), and its associated-type projections (`T.Item`) are not resolved.

### Library members are Swift source that is added to a program when it uses their names (2026-11-27)

**Problem.** Array slicing members and `lazy` need generic code over closures and arrays, which the checker can only produce by building typed IR by hand for every member (as for `map` and `sorted`).

**Options.** Add more synthesized typed functions; write the members in the language itself and compile them like user code.

**Decision.** `src/array_prelude.swift` and `src/lazy_prelude.swift` hold ordinary generic functions and a generic struct. `prelude::extras` scans the tokens of the program: when a word such as `prefix`, `dropFirst`, `reversed` or `drop` appears the array source is appended to the program text, and when `lazy` appears the lazy source is. The result is lexed once more, so the added items are split, hashed, checked and cached like any other item, and their lines follow those of the program. The checker reaches them by name (`library_call`: the receiver goes first, the other arguments use the closure-last rules of a generic call, `finish_call` infers the type arguments): `a.prefix(2)` is `_arrayPrefix(a, 2)`, `s.prefix(while: p)` is `_stringPrefixWhile(s, p)`. A keyword may now label an argument and a parameter (`prefix(while:)`, `func f(while p: ...)`), because `while` is a keyword of the language. `dropFirst()` and `dropLast()` pass a count of one.

**Consequences.** A program that never uses these words pays nothing. A program that does adds the parsing of the library source (a few hundred lines), and every generic function in it is part of the signature digest. A user type named `LazySequence`, or a function named like a library function (they start with an underscore), collides with the library. `prefix`, `suffix`, `dropFirst`, `dropLast` and `drop(while:)` on an array copy the elements; there is no slice type, and a negative count is a fatal error. Arrays still have no `drop`/`prefix` that returns a view.

### A lazy sequence is a struct of a function that makes an iterator (2026-11-27)

**Problem.** `xs.lazy.map { ... }.filter { ... }.first` must evaluate the closures only for the elements that the result needs, and the sequence must be reusable. Arrays are always evaluated at once.

**Options.** Fuse a chain of members into one loop at check time (no type, but a chain cannot be held in a variable); give every stage a runtime representation.

**Decision.** `LazySequence<T>` (in the lazy source) has one member, `make: () -> () -> T?`: calling it returns a fresh iterator, a closure that returns the next element or `nil` and keeps its position in a captured variable. `_lazyArray` iterates over an array by index, and every member is a method that returns a new `LazySequence` whose `make` calls the `make` of the receiver: `map` and `filter` pull one element at a time, `prefix` stops pulling after its count, `prefix(while:)` after the first failure. Terminal members (`first(where:)`, `contains(where:)`, `reduce`, `forEach`, `allSatisfy`) pull until they know the answer. The checker adds four things: `.lazy` on an array, a string (its characters), a set (its keys), a dictionary (its `(key, value)` pairs) or a range, which converts the source to an array and calls `_lazyArray` (a member named `lazy` that a type declares still wins); the properties `first`, `count` and `isEmpty` (`_lazyFirst`, `_lazyCount`, `_lazyIsEmpty`); `for x in lazy`, rewritten to `let $iterator = $sequence.make()` and `while let x = $iterator() { ... }`, so `break` stops pulling; and `Array(lazy)` / `Set(lazy)` through `_lazyToArray`. A label `while:` or `where:` on a member of a lazy sequence selects the method named `prefixWhile`, `dropWhile`, `firstWhere` or `containsWhere`, since the language has no overloads.

**Consequences.** Each stage costs a heap environment and an indirect call per element. A source that is a range is turned into an array first (a range is not a value), so an infinite range (`(1...).lazy`) is still not supported, and the source of a lazy sequence is read when the iterator is made. Not provided on a lazy sequence: `min`, `max`, `sorted`, `reversed`, `contains(_:)`, `flatMap`, `suffix`, `zip`, `last`, a pair pattern in `for (a, b) in lazy`, and a lazy view of an existing lazy sequence by `.lazy`. `lazy` works through the closures of the language, so a stage that captures a variable by reference sees later changes of it.

### The ternary operator is a Select, and its mark is a question mark with a space on each side (2026-11-27)

**Problem.** `cond ? a : b` was missing. The token `?` already ends a type (`Int?`) and starts an optional chain (`x?.y`, `x?[i]`), so `c ? .red : .blue` and `c ? [1] : [2]` would be read as a chain.

**Options.** Look at what follows `?` and guess; give the lexer the whitespace rule of Swift (a ternary mark has whitespace on both sides, a chain or an optional type has none before it).

**Decision.** The lexer emits `lexer::TERNARY` (`"? "`) for a single `?` that has whitespace before and after it, and `?` for every other one, so the existing chain and type rules are untouched. `Parser::ternary` sits below `||` and above assignment (the lowest level, right associative): the condition, the mark, an expression, `:` and an expression, so `a ? b : c ? d : e` nests to the right, and the mark and the `:` may both start a new line (no expression can start with the mark, so a line that does continues the previous one). The checker lowers `ExprKind::Ternary` to `TExpr::Select`, which `??` and the dictionary lookup already use and which evaluates only the chosen branch. The condition must be `Bool`. The expected type goes to the first branch, and the type of the first branch goes to the second; a `nil` branch takes the optional of the other branch's type, so `c ? 1 : nil` is `Int?`. The result is the type that the other branch converts to (`c ? 1 : o` with `o: Int?` is `Int?`), and a mismatch is reported as `expected A, but found B`. Both branches are coerced to that type, so reference counting treats a borrowed and a freshly built value alike.

**Consequences.** `a ?b : c` and `a? b : c` are not ternaries. Because the token differs, `x ?.y` (a space before `?`) is no longer an optional chain, and the hash of an item changes when the spaces around a `?` change. A ternary whose two branches are both `nil` needs an optional type from its context. Branches that are closure literals need their parameter types written or taken from the context.

### A rebuild is bounded by the linker and the first read of a new file (2026-11-27)

**Problem.** On gen1000 a one-function edit cost 149 ms against 161 ms for a cold build, and a comment edit 62 ms of wall time for 20 ms of CPU time. Candidates named in the open decision: the pack file, the Cranelift backend, assembling and hashing the object, the linker.

**Measurement.** A temporary timer around every stage of `build_with` (release build, gen1000, ms): lex and split 7, digest, memo and pack load 4 to 5, parse of the changed function 1.5, check and resolve 0.15, backend construction 0.2, compile of the changed function 0.4, assemble 1.1, saving the pack and the memo 1.7, link 48 to 50; a cold build spends 69 on the link and 29 on parsing, checking and compiling 1000 functions in parallel. The linker is the fixed cost: `ld` takes 45 ms even for an object of 145 KB, and about 50 ms for an object with a single function, whatever the flags (`-no_uuid`, `-no_function_starts`, `-no_adhoc_codesign` change nothing); `-print_statistics` shows the time in reading `libSystem.tbd` and the dylibs that it re-exports. Separately, the first read of a file that was just written takes 21 to 29 ms on this machine (0.1 ms afterwards) because of the endpoint security software, so every edit build that follows a save pays it before apus starts working, and a cold build of an old file does not; together with the parallel cold build this is why an edit looked as costly as a cold build. A comment edit reuses the object, skips the link and costs 14 ms inside `build_with`.

**Options.** Link against a stub of `libSystem` that lists only the functions that the object imports; write the executable without `ld`; accept the cost.

**Decision.** `Linker::Ld` first links against `<cache>/libSystem.tbd`, a text stub generated from `codegen::LIBC_IMPORTS` (the same list that `assemble` declares as imports) with the install name `/usr/lib/libSystem.B.dylib`, so `dyld` still binds the symbols in the real library. If that fails it links with `-lSystem` as before and then with `cc`. `Linker::LdStub` is the stub alone, so a test can show that the fast path works and does not hide behind the fallback.

**Consequences.** `ld` takes 31 ms instead of 45 ms; a one-function edit on gen1000 went from 88 to 75 ms and a cold build from 94 to 84 ms in the same harness. A new libc function must be added to `LIBC_IMPORTS`, which is where it is declared anyway; if it is missing, the build falls back to the slower link and `the_minimal_system_library_stub_links_a_working_program` fails. What is left is `ld` itself (about 30 ms), which only a linker of our own would remove.

### The upstream test harness counts only what the dialect can be asked to run (2026-11-27)

**Decision.** `bench/swift_tests.py` (run with `just swift-tests`, which passes `--baseline bench/swift_tests_passing.txt`; the checkout of swiftlang/swift comes from `--swift-repo` or `APUS_SWIFT_REPO` and must be at the pinned commit `fb5b4b0a9`) walks `test/Interpreter` and classifies each file from its directives before running anything. It is applicable when the `RUN:` lines are `%target-run-simple-swift`, or `%target-build-swift %s -o %t/x`, `%target-codesign` and `%target-run %t/x`, each optionally piped into `%FileCheck %s` and nothing else; `REQUIRES` names only `executable_test`, `OS=macosx` and `CPU=arm64`; no `UNSUPPORTED` or `XFAIL` line names this platform; the code (comments removed) imports only `Swift`; and it uses none of the numeric types other than `Int`, concurrency, `#if`, `@available`, noncopyable types, macros or unsafe pointers. A test that is not applicable is counted under the first reason that excludes it. An applicable test is built into its own cache directory and run, and the result is one of pass, build-error (with the first error message normalized into a category: quoted names become `'_'`, numbers `N`), crash (a panic or a signal of the compiler), run-fail (a non-zero exit), check-fail (the output does not satisfy the CHECK lines) and timeout. CHECK, CHECK-NEXT, CHECK-SAME, CHECK-NOT and CHECK-LABEL are implemented, with literal text, `{{regex}}` parts and flexible horizontal whitespace; CHECK-LABEL is matched like CHECK. `--check` fails when a test in the baseline stops passing or the compiler crashes on any test. `bench/test_swift_tests.py` tests the classifier and the checker and runs in `just verify`.

**First run.** 62 of 435 files are applicable and none passes: 60 stop at the first top-level statement (the program has no `func main()`), one at an invalid escape sequence and one at a name that cannot be parsed. Not applicable: compile flags 209, other RUN lines 95, `StdlibUnittest` 22, Objective-C interop 18, numeric types 14, noncopyable types 4, concurrency 4, CHECK-DAG 2, optimization-mode requirements 2, `#if` 1, `CPU=arm64e` 1, `simd` 1.

**Consequences.** The harness cannot say anything about the 209 tests that pass compiler flags or the 95 with other RUN forms. FileCheck variables (`[[x:...]]`), `--check-prefix` and CHECK-DAG are not implemented and make a test not applicable. A pass means that the output matches, not that the test tests what its name says; a test that passes for a trivial reason goes to an exclusion list when one is needed.

### Top-level statements are the body of a synthesized main, and top-level variables are global cells (2026-11-27)

**Problem.** The tests of swiftlang/swift are written as top-level statements, and most of them declare a variable at the top level and use it from a function or a closure. A program could only have `func main()`.

**Options.** Make the top-level variables locals of an implicit `main` (small, but a function could not see them); make them real globals from the start (what Swift does); when statements and `func main()` both exist, reject the program, ignore the statements, or keep both as Swift does (the first version rejected it, then the name of the synthesized function was changed so that both are accepted).

**Decision.** `items::split_items` collects every run of tokens that is not a `func`, `struct`, `class`, `enum` or `protocol` declaration (a run ends at the next declaration that starts a line outside any brackets), drops `import X` lines, and joins the runs in source order into one item, a synthesized `func main() { ... }` flagged as top-level (`Item::is_top_level`, `FuncDecl::as_top_level`). The function is named `items::TOP_LEVEL` (`$top-level`, a name no program can write) and `define_entry` calls it in preference to `apus_main`, so a program may define its own `func main()` next to the statements and it is an ordinary function, as in Swift. `mutating`, `override`, `init` and `deinit` at the top level are still rejected with a message that says so. The rest of the pipeline sees an ordinary function. In a top-level function, a `let` or `var` that is a direct statement is a global (`FnCx::global_declaration`): it is checked as a local, then registered in `Signatures` by name (type and mutability, in declaration order) and stored into its cell. A global is a `$Cell<T>` whose pointer lives in a zero-initialized 8-byte data slot named `apus_global_<name>`; `main` starts by allocating every cell (`TStmt::SetGlobal` of a new zero cell), so a function that runs before the declaration sees zero. A function reads a global as a pseudo-local that `capture::lower` rewrites like a captured variable, except that the cell reference is `TExpr::GlobalCell` (a load of the slot) instead of an environment entry, so every kind of place (assignment, member and element updates, `append`, mutating methods, reference counting of the stored value) works as it does for a captured variable. `check_func` declares the globals that a body mentions (`free::names_in`) below the parameters, so a parameter or a local shadows a global, and a member of `self` wins over a global of the same name; a closure declares them again in its own scope instead of capturing them. `assemble` defines a data slot for every `apus_global_` symbol that an entry refers to. The driver checks the top-level `main` first and always (it is never taken from the memo), so that the globals are registered before any other function, generic or not, is checked; its signature hash is its whole text, so editing a top-level statement rechecks every function.

**Consequences.** A program that is mostly top-level code rebuilds as slowly as a program whose signatures change (every function is rechecked, though only the changed ones are compiled again). A global that is declared after a closure or a function that uses it can be seen by functions but not by the statements of `main` above the declaration (`cannot find`). Only `let` and `var` of one name are globals: a tuple pattern, `guard let` or `if let` at the top level declares locals of `main` that functions cannot see. Globals are never freed, and there is no lazy initialization or initialization order across files. A zero cell is what a function sees before the declaration runs; Swift leaves that undefined.

**Harness after this change.** 5 of the 62 applicable tests pass (`break_continue`, `conversions`, `hello_func`, `hello_toplevel`, `object`), and `bench/swift_tests_passing.txt` lists them. The first errors of the other 57, by frequency: `expected a newline or ';' between statements` 11, `expected ','` 11, `expected '{'` 6, `expected a name` 4, `expected 'var' or 'let' in a struct or class body` 4, `expected a parameter name after '_'` 3, `expected ':'` 3, a program with statements that defines `main` 2, `unknown type` 2, `expected an expression` 2, `cannot find function` 2, and a few single causes. Most are syntax the dialect does not parse yet; they are the backlog for M12c.

### Survey of the first errors of the upstream run-pass tests (2026-11-27)

After M12b, 57 of the 62 applicable tests fail to build. The line of the first error, read in each file, shows that the count by message hides the cause: they are about 25 separate features of Swift, and one test often needs several. Features by the number of tests whose first error they are (counted by hand from the failing line of each file, so approximate; a test is counted once, and most of these would unlock a test only up to its next error):

| feature | tests | example |
| --- | ---: | --- |
| access and declaration modifiers and attributes before a declaration (`public`, `private`, `final`, `@inline(never)`, `@_eagerMove`) | 6 | `public class BaseView { }` |
| `extension` declarations, also with `where` | 2 | `extension Array where Element == Foo {` |
| computed properties (`var x: T { ... }`, `get`, `set`), also `{ get }` in a protocol | 4 | `var description: String {` |
| a stored property with a default value (`var next: Node? = nil`, `var x = 0`) | 2 | `let next = Node()` |
| several names in one declaration (`var a, b: Int`) | 3 | `struct BigStruct { var a,b,c,d,e,f,g,h:Int }` |
| `inout` parameters | 3 | `func foo(_ x: inout Int)` |
| variadic parameters (`Int...`) | 2 | `func vf(x: Int..., y: Int...)` |
| default values of parameters | 1 | `func foo(_ a: Any, p2: Bool = true)` |
| labels and `_:` in function types, a parameter with only a type (`_: T`) | 6 | `-> (_ y: Int) -> Int`, `func b(_: B)` |
| `where` clauses, protocol inheritance (`protocol P: Q`, `: class`), primary associated types | 9 | `protocol P4: P1 {` |
| operator functions (`func ==`, `func &&&`, `func <+>`) | 4 | `func ==(a: Foo, b: Foo) -> Bool` |
| `any P`, `Any`, protocol composition `A & B` | 4 | `let a: (any Numeric)? = 42` |
| `typealias`, the type name `Void`, the empty tuple `()` | 4 | `-> Void`, `var x = ()` |
| `do`/`catch`/`throws`/`try`, `defer` | 2 | `do {` |
| `Int!`, `unowned(unsafe)`, `lazy var`, metatypes `T.Type`, the escape `\u{...}` | 5 | `print("Hello \u{2603}\n")` |
| the multi-line ternary with `?` at the start of a line | 1 | `? "fizz"` |
| hexadecimal integer literals | 1 | `var someval = 0xFFeeFF0033` |

**Reading.** No single change moves the pass rate: the largest groups (modifiers, computed properties, `where` and protocol inheritance) each hold under ten tests, and a test that passes the first one meets the next. The cheapest items are the ones with one local change and no new semantics: ignoring the access modifiers and `@inline`-like attributes, the type name `Void`, the escape `\u{...}`, `_: T` parameters, several names in one declaration, and a default value of a stored property. The expensive ones are `extension`, computed properties, `inout`, variadics, `any` and `throws`, each of which is a feature with its own design. Order for M12c: cheap items first (about a third of the first errors), re-run the harness after each, and take the expensive features one at a time in the order of what the next run shows.

### The cheap items of the upstream survey (2026-11-27)

**Decision.** Seven items, each in its own commit, each with tests of its own:

- `Void` is read as the result type of any function, method or protocol requirement (`Signatures::resolve_result`), as it already was for closures.
- A string may contain `\u{...}` (1 to 8 hexadecimal digits that name a scalar), `\r` and `\'`; an integer literal may start with `0x`, `0b` or `0o`, may contain `_`, and a prefix without digits or a value that does not fit in `Int` is an error.
- A parameter written `_: T` has no name; the parser calls it `$unnamedN` after its position, so it cannot clash.
- Before the items are split, `items::without_modifiers` removes `public`, `private` (also `private(set)`), `internal`, `fileprivate`, `open`, `package`, `final`, `convenience` and `required` when they start a declaration, and the attributes that mean nothing here (`@inline(...)`, `@inlinable`, `@usableFromInline`, `@discardableResult`, `@escaping`, `@frozen`, `@_eagerMove`, `@_optimize(...)`, `@_transparent`, `@_alwaysEmitIntoClient`, `@_semantics(...)`, `@_effects(...)`, `@_noAllocation`). The words are kept where they are names (`var open = 1`), and an attribute with a meaning (`@autoclosure`) is kept so that it is an error. Removing them before hashing means that adding `public` to a declaration does not change its hash.
- `var a, b: Int` gives every name without a type or a value the type that follows (`Parser::push_statement` for statements, the struct body for members), and `let a = 1, b = 2` declares each name with its own value. A member with a default value is declared with one name.
- A stored property may have a default value: `var a = 1`, `var next: Node? = nil`, `var xs: [Int] = []`. Without a type, the type comes from a literal (`Int`, `Bool`, `String`); any other value needs a written type. The memberwise initializer (`struct_init`) takes the members in declaration order and a member that has a default may be left out; an initializer that is written (`init(...)`) starts with `self.member = default` for each such member of its own type, inserted into its body before the initialization check, unless the body delegates with `self.init(...)`.

**Consequences.** A default value is evaluated where the initializer is called (memberwise) or at the start of the initializer, so it sees the names of that place; a default value in a generic type is rejected with a message. An attribute that is not on the list is still a parse error. The upstream harness goes from 5 to 7 passing tests (`destructors` and `interpolation` pass now); the first errors move deeper (the commonest are now `inout` and variadic parameters, function-type labels, and `where` clauses and protocol inheritance), which is what the survey predicted: most tests need several features.

### print takes several items, a separator and a terminator (2026-11-27)

**Decision.** `print(a, b, c)`, `print(a, separator: s)`, `print(a, terminator: t)` and `print()` are accepted; the values come first and the labels `separator:` and `terminator:` follow, once each. A call with one value and no label keeps its earlier path (`print_one`). Otherwise `print_many` turns every item into a `String` with the conversion that `String(x)` uses (`text_of`: `Int`, `Bool`, `Character`, `String`, enums without payloads and tuples) and emits `TStmt::PrintPart` (a new statement that writes a `String` without a newline, `printf("%s")`) for the items, the separator between them and the terminator; without a terminator the last item is a `TStmt::Print`, which adds the newline, and `print()` prints an empty line. A separator or a terminator that is not a literal is evaluated once into a hidden local of the statement. The default separator is a space.

**Consequences.** A value that is printed as a part is converted to a `String` first, so an item costs one allocation; a single value still prints directly. Arrays, dictionaries, structs and classes still cannot be printed. The upstream harness passes one more test (8 of 62).

### An inout argument is copied into a cell and written back after the call (2026-11-27)

**Problem.** Parameters are passed by value (a struct by address, but immutable in the callee), so a function could not change the variable of its caller. Swift's `inout` is written `func f(_ x: inout T)` and called `f(&place)`, where the place is any variable, member, element or global.

**Options.** Pass the address of the place (a local lives in an SSA variable and has no address; an element or a member may move when a container is made unique); make the caller's variable a captured cell and pass the cell (only for a variable, not for a member or an element); copy the value into a fresh cell, pass the cell and assign the cell's value back to the place after the call, which is how Swift defines `inout` for a place that is not a stored variable.

**Decision.** The third. A parameter marked `inout` (`Param::is_inout`, `ParamSig::is_inout`) is declared in the callee as a mutable variable of its own type, and `capture::lower` turns it into a cell reference: the parameter local itself is the holder (`inout_params`), so its reads and writes become reads and writes of the cell's value, exactly as for a variable that a closure captures (closures that use it capture the cell, a call that passes it on writes back into it). At the call, `&place` (`ExprKind::InOut`, a unary `&` that the parser accepts anywhere and the checker allows only as an argument for an inout parameter) is checked by `inout_argument`: the place is read once, the value is copied into a `$Cell<T>` bound to a temporary (`TExpr::Bind`), and the statements that read the cell back into a hidden local and assign it to the place by `update_stmts` (so a variable, a member, an element, a global and an implicit member work, with the same checks, for instance that a `let` cannot be written) are collected in `FnCx::inout_after`. `with_inout_writes` wraps the call, as an expression or a statement, in `TExpr::Then` with those statements, so the write-back runs after the call and before the value is used; the code generator accepts a `Then` whose value is `Void`. In `finish_call` an inout argument is not coerced: its type must be exactly the parameter type, and for inference its place type stands in for the cell. A generic function may have inout parameters (`swap<T>`).

**Consequences.** The place is read once before the call and written once after it, which is Swift's behavior for a place that is not a stored variable and equals it when no other access overlaps (Swift rejects the overlapping cases, apus does not check them). An inout call costs a cell allocation. Not supported yet, each with a message or a parse error: `inout` in a function type or a closure, in a local function, in a protocol requirement, and `&` anywhere else.

### A protocol may inherit from protocols, and a where clause adds conformance requirements (2026-11-27)

**Problem.** `protocol P4: P1`, `protocol P: class` and `func f<T>(...) where T: P` were parse errors.

**Decision.** `ProtocolDecl` has a list of inherited protocols and a class-only flag (`: class` and `: AnyObject` set it, and are not names). `Signatures` keeps both in `ProtocolSig`, rejects an unknown name and an inheritance cycle before the requirements are resolved (`validate_inheritance`), and answers `protocol_closure`, a protocol followed by every protocol it inherits, without duplicates. The closure is used in four places: a type that declares `P4` has `P4` and every ancestor in its declared conformances, so `conforms(S, P1)` holds; the conformance check of the type checks the requirements of every protocol in the closure, and rejects a class-only protocol for a type that is not a class; the bounds of a generic function, method, struct or enum are stored expanded (`expanded_bound`), so a function bounded by `P4` can call the requirements of `P1`, pass its value to a function bounded by `P1`, and name the associated types of `P1`; and a call through a value of the protocol type (`dispatch_call`) looks the requirement up in the closure and dispatches on the protocol that declares it. A protocol may inherit from `Equatable`. A `where` clause (`Parser::where_clause`) after the signature of a function, or after the inheritance list of a struct, class or enum, adds `T: P & Q` to the bounds of the type parameter it names; the parameter must be one of the declaration's own parameters.

**Consequences.** A same-type requirement (`T == U`), a requirement on an associated type (`T.Element: P`), a `where` clause that names a type parameter of the enclosing type, and a `where` clause on an extension are rejected with a message. A value of one protocol type cannot be converted to a value of an inherited protocol type (`let n: Named = person`), although the concrete value can be. The upstream harness stays at 9 of 62: the commonest first error among the tests of this kind moves from `expected '{'` (10 to 3) to `extension`, which is now the first blocker of most of them (`extension X: P where ...`, `extension Int: P`, protocol extensions).

### An extension adds the members of a type and its conformances, for a user type or a basic type (2026-11-27)

**Problem.** `extension Foo { ... }` and `extension Int: P { ... }` were parse errors, and most of the remaining upstream tests start with one.

**Decision.** The items stage knows `extension` (`ItemKind::Extension`, named `extension T`). As for a type body, its methods and initializers are taken out as items of their own, owned by the extended type (`T.name`), so an edit of one method recompiles only that method and the digest of the extension holds the header only; the methods of an extension of a generic type are generic items, which is decided after all items are known because the extension does not repeat the type parameters. What stays in the extension (its conformance list and its `typealias` lines) is parsed into `Decl::Extension`. `Signatures::collect` merges the conformances and aliases into the declaration of the user struct, class or enum before anything is registered, so the rest of the system sees a type that declared them (existentials, bounds, conformance checks and associated types work as before), whichever order the type and the extension are written in. For `Int`, `Bool`, `String` and `Character` the conformances go to a table of basic types (`primitive_conformances`) that `declared_conformances` and the conformance check read, `owner_name` answers the name of a basic type, and `member_owner` accepts it as the owner of a method, so `Int.describe` is an ordinary method whose receiver is an `Int`; a method call on a `String` or a `Character` looks for the method of an extension before the built-in members. An extension may add methods (also mutating ones and initializers for a user struct), conformances and `typealias`; it may not declare a stored property. Rejected with a message: an extension of a protocol, of `Array`, `Dictionary`, `Set` or `Optional`, of an unknown type, an extension with a `where` clause, a mutating method, an initializer or a type alias on a basic type, and a method that the type already has.

**Consequences.** A value of a basic type cannot be boxed as a protocol value (`let d: Describable = 5`), because only user types get a box. The conformances of a basic type are checked once, at the extension. An extension method may override nothing: a method of the same name is a duplicate. The upstream harness stays at 9 of 62; the first error of five tests is now the `where` clause of an extension (conditional conformance), of one test an extension of a protocol, and `expected ','` (function types with labels, variadic parameters, `any`) is the commonest again.

### Default values, variadic parameters, `any` and underscores in function types (2026-11-27)

**Decision.**

- **Defaults and variadics are completed before the arguments are checked.** `complete_arguments` rewrites the argument list of a call to a function or a method so that it has one argument per parameter: an argument whose label is the parameter's label is taken; otherwise a parameter with a default value gets the default expression (cloned) as an argument with the parameter's label; a variadic parameter takes its first labeled argument and the unlabeled ones that follow and gets them as one array literal, or an empty one. Every later step (labels, types, generic inference, closures that are checked last, `inout`) sees an ordinary complete list, and a call to a function without defaults or variadic parameters is not copied. A default value is checked where the call is, not where the function is declared. Arguments that are left over make the count error, and labeled leftovers say that the labeled arguments must be in the order of the parameters.
- **A variadic parameter is an array.** `T...` (`Param::is_variadic`) is registered with the type `[T]`, so the callee reads an array; the call side builds the array, and a generic function infers `T` from it.
- **Rejected with a message:** a default value or a variadic parameter in a protocol requirement, a default value in an initializer, either in a local function, and `inout` together with `...`.
- **`any P`** is read as `P`: the parser drops `any` before a type name, so `any Shape`, `[any Shape]` and `(any Shape)?` are the existential types that `Shape` already was. The standard protocols (`Numeric`, `Collection`) do not exist, so `any Numeric` is still an unknown protocol, and `Any` is unknown.
- **Function types** accept `_ name: T` and `_: T` for a parameter, and ignore the name, since a function type has no argument labels; `inout` in a function type is still not supported.

**Consequences.** The completed list holds a clone of each default expression for each call. The upstream harness goes from 9 to 11 of 62 (`functions` and `slices` pass now) and the first error `expected ','` falls from 10 tests to 2.

### A where clause on an extension becomes a condition of each member and of the conformances (2026-12-01)

**Problem.** `extension Box: P where T: P`, `extension Array where Element == Int` and `func f() where T == Int` in a generic type were parse errors. The conformance of a type was merged statically into its declaration, which cannot express a conformance that depends on the type arguments.

**Decision.**

- **Members.** `items` copies the extension's `where` tokens into the header of each member it extracts (joined with `,` when the member has a clause of its own), so the member is an ordinary item with its own hash and a contextual `where`, which also makes the clause legal on a member of a type body. The parser keeps a requirement that names no parameter of the function itself as `FuncDecl::context`; `register_func` resolves it against the type parameters of the owner. A protocol requirement adds to the bound of that parameter, so the existing bound check at the call rejects other arguments.
- **Same-type requirements.** `T == X` (a concrete type) is stored as `FuncSig::fixed`. The receiver is the instance of the owner with `X` in that position, the name `T` resolves to `X` in the signature and in the body (`member_scope`), and `finish_call` starts inference with `X` preset, so a receiver with another argument is a type mismatch (`expected Box<Int>, but found Box<String>`). Two extensions of one type may not declare a method of the same name, even with different conditions.
- **Conditional conformances.** An extension with both a conformance list and a `where` clause is kept as `Conditional` in `Signatures` and is not merged into the declaration. `declared_conformances` adds its protocols for an instance when `condition_holds` evaluates the requirements on the type arguments; a type parameter counts through the bounds of the calling generic function (`conforms_in`). `check_conformances` checks the requirements of the protocol against the identity instance. A type alias in such an extension is rejected.
- **Builtin generic types.** `Array`, `Dictionary` and `Set` may be extended (`Element`, `Key`, `Value`). `method_call` looks for a user method before the built-in members of these types, as it already did for `String` and `Character`; a conformance of such a type is always conditional, possibly with no requirements. `Optional` still cannot be extended.

**Consequences.** A conditional conformance cannot be boxed as a protocol value, as no generic type can. A same-type requirement on an associated type or on a generic type argument (`T == [U]`) is rejected. `Y: P where T: P` checks its requirements once, on the generic instance. The harness goes from 11 to 12 of 62 (`conditional_conformances_smoke`); the other four tests of this kind now stop at another feature (`Any` and `as?`, nested types and stored properties in an extension, `Error`).

### An extension of a protocol is a set of generic functions over an implicit Self (2026-12-01)

**Problem.** `extension P { func m() }` must give every conforming type a method, and may supply a default for a requirement, while a protocol has only a requirement list and no body.

**Options.** Copy each method into every conforming type (small, but one copy per type and a different meaning from Swift for a call through a generic parameter); treat it as a generic function over `Self` and reuse the check-once-and-substitute model.

**Decision.** `member_owner` gives a method of a protocol the receiver type `Param(0)` named `Self` and the bound of the protocol with its ancestors, so `P.m` is `m<Self: P>`; `where Self: Q` adds to the bound as for any other member (`FuncDecl::context`), and `items` treats the members as generic items. In the body, `self.req()` is the existing witness call. `Signatures::extension_method` finds `P.m` for a concrete type (through its declared conformances, ancestors included), for a type parameter (through its bound) and is tried after the methods of the type itself, in `method_call` and in the bare-call fallback to `self`. A requirement that a type does not implement is accepted when an extension supplies it; `resolve_witness` and the dispatch chain of a protocol value call the default as the instance `P.m<Concrete>` (`boxed_requirement` takes the type arguments of the call). A method of the type shadows the extension.

**Consequences.** A method that is not a requirement is called statically, as in Swift. Not supported, each with a message: a `mutating` method, an initializer, a conformance, a type alias or a same-type requirement on `Self` in a protocol extension; a call of an extension method that is not a requirement through a protocol value (the value would have to be `Self`); a constraint on an associated type. The upstream harness stays at 12 of 62: the first error of `archetype_casts` moves on to `Any.Type`.

### A property is a set of hidden methods, and a static stored property is a hoisted global (2026-12-01)

**Problem.** `var x: T { ... }`, `{ get set }` requirements, `willSet`/`didSet` and `static` were parse errors, and reads and writes of a member are spread over many paths of the checker (field read, assignment, compound assignment, implicit `self`, nested places).

**Decision.**

- **Accessors are methods.** `items::computed_property` takes the accessors out of the type body and emits them as members of their own, `$get_x(): T` and `$set_x(_ newValue: T)` (also `set(v)`), so they are hashed, cached and rechecked like any method and editing an accessor body leaves the type item and the digest alone. The parser makes `$set_`, `$willSet_` and `$didSet_` functions `mutating` (`FuncDecl::is_setter`; `FuncSig` keeps the flag only for a value type, so a class setter works on a constant reference). A type has a property exactly when it has the method `$get_x`, with no declaration to keep in step.
- **Reads and writes.** `field_of` and the bare-name fallback call the getter (`computed_read`); an assignment, `+=` and the like are rewritten to a call of `$set_x` with the new value (`computed_assign`, which builds the binary expression for a compound assignment and keeps the mutability rules of a mutating method), and a missing setter is a "get-only" error.
- **Observers.** `var x: T = v { willSet { } didSet { } }` stays a stored property in the type; the observers become `$willSet_x(_ newValue)` and `$didSet_x(_ oldValue)` (custom names are accepted). `observed_assign` evaluates the new value once into a hidden local, calls `willSet`, reads the old value when there is a `didSet`, stores through the ordinary path with `raw_assign` set (so the store does not observe itself), then calls `didSet`. An initializer, and the observers of the same property, store without observing.
- **Protocols.** A requirement `var x: T { get }` or `{ get set }` is the requirement `$get_x` and the mutating `$set_x`. A computed property satisfies it by its methods; a stored property satisfies it when its type matches and, for `set`, it is a `var` (`Signatures::stored_property`), through accessor functions that `mono` generates on demand (`property_function`, `boxed_requirement`). The read goes through `witness_call` for a type parameter and `dispatch_call` for a protocol value, and a protocol extension may supply a computed property.
- **Static.** `static var x: T { ... }` is the receiver-less function `Type.$sget_x` (and `$sset_x`), read and assigned as `Type.x`. A static stored property is moved by `hoist_static_properties` to a top-level variable named `Type$x` at the start of the synthesized main (which also calls the user's `func main()` when there are no other top-level statements), and every `Type.x` in the token stream becomes that name, so reads, assignments and nested updates use the machinery of top-level globals.

**Consequences.** Statics are initialized once, in source order before the other top-level statements, not lazily. A static stored property of a generic type, a static method, `static` in a protocol, `Self.x` and a bare static name inside the type are rejected or not found. A computed property cannot be mutated in place through its getter (`a.items.append(x)` where `items` is computed). `override var` and observers on an inherited property are not supported, observers do not run for an `inout` argument or an in-place mutation such as `append`, and a `lazy var` is still unsupported. The upstream harness stays at 12 of 62; `properties.swift` now stops at `static func`.

### An operator function is a top-level function named after its operator and operand types (2026-12-01)

**Problem.** `func +(a: Interval, b: Interval)`, `static func ==`, `prefix func -` and custom operators such as `infix operator <+>` were parse errors, and the signature table holds one function per name, so one operator could not be defined for several operand types.

**Options.** Make the signature table overload-aware (a change in every lookup of a function); rename each operator function to a name that carries the operator and its operand types, and resolve a use from the operand types. Resolve through `Equatable` and `Comparable` witnesses instead (needed for generic bodies, but those protocols are built in and a change there is large).

**Decision.**

- **Names.** `items::rename_operator_functions` turns `func <op>(a: A, b: B)` into `func $op<hex of op>$A_B`, drops `prefix` and `infix`, and gives each parameter the label `_`, as in Swift. `Signatures::collect_operators` builds a table of (operator, operand types, function) after the functions are registered.
- **Static operators.** `hoist_static_operators` moves `static func <op>` out of a struct, class, enum or extension body to the top level and replaces `Self` by the type name. A generic type is rejected with a message.
- **Built-in operators.** A binary or prefix operator whose operand types match an operator function exactly is a call of it; this is tried before the built-in meaning, except for `===`, `!==`, `&&` and `||`. `!=` follows from a user `==`. A compound assignment (`+=`) calls an `inout` operator function of that name when one exists for the type of the target, through the same path as any call with an `inout` argument.
- **Custom operators.** `infix`, `prefix` and `postfix` `operator` lines are read from the source before lexing (`lexer::declared_operators`), so the lexer emits each declared operator, longest first, as one `Token::Operator`; the declaration is dropped by `items`. The parser reads a custom infix operator at a level looser than `||`, left associative (Swift's `DefaultPrecedence`), and a custom prefix operator like `-`. Both become `Call { callee: "$opcall<hex>" }`, which the checker resolves from the operand types (`custom_operator`), so no new syntax tree node exists. (Superseded in part by the precedence decision: the rank and associativity now come from `precedencegroup`, and `postfix` is read.)

**Consequences.** The operands must match an operator function exactly: no coercion and no literal conversion. A declared operator is also a token inside string interpolation only when it is declared in the same file (the interpolation is lexed with the same list). `<`, `>`, `<=` and `>=` are not derived from a user `<`. An operator function is not yet usable as a function value (`reduce(x, <+>)`) or through a generic bound (`T: Equatable` uses the built-in comparison). The tests that run the compiler (`tests/e2e.rs`) were written on a machine that cannot run them (Linux x86_64), so they have not been run; the unit tests of the lexer, items, parser and checker cover each step.

### A composition and Any are existentials named after their members (2026-12-01)

**Problem.** `P & Q` and `Any` were unknown types, and an existential could only be cast to a class.

**Options.** Register a synthesized protocol that inherits its members for every composition (needs the set of compositions before the signatures are collected, which the bodies hide); treat the name itself as the key and expand it where a protocol is looked at.

**Decision.** The parser reads `A & B` in a type position as one name, the members sorted and joined by ` & `, so the order does not matter; `T: A & B` already expanded into bounds. `Signatures` expands such a name where it looks at a protocol: `protocol_closure` lists the members (so `dispatch_call` finds a requirement of any member and the dispatch is over the conformers of that member), `conforms_in` requires every member, and `existential` checks every member. `Any` has no members and every type conforms. All existentials point at the same objects, so `is_subclass` accepts an existential of `P & Q` where `P` is wanted (`existential_implies`) and the conversion is free. `cast_boxed` casts an existential to a non-generic value type by testing the class of `$Box<T>` and reading its `value`.

**Consequences.** The boxes of every non-generic struct and enum and of `Int`, `Bool`, `String` and `Character` are now instantiated when the signatures are collected (before, only those that declare a protocol), so that their tags do not depend on which function is checked first; it costs one box instance per type. A cast from an existential to a protocol or to a generic type is still rejected, `Any` cannot be printed or compared, and an optional existential is not cast to a value type. The runtime tests of this step (`tests/e2e.rs`) could not be run on the Linux machine they were written on; their builds succeed there.

### A throwing function returns a $Result, and try hoists the unwrapping before its statement (2026-12-01)

**Problem.** `throws`, `throw`, `try`, `do`/`catch` and `defer` were parse errors, and the compiler has neither exceptions nor a way to leave an expression early.

**Options.** A hidden `inout` error cell on every throwing function (the result type is unchanged, but every call path, closure, requirement and virtual call would change); return an enum that holds the value or the error, so that `throws` is part of the result type. Check `try` only in the forms where the statement can be split (`try f()`, `let x = try f()`), or hoist the unwrapping of every call before its statement.

**Decision.**

- **Result.** A builtin generic enum `$Result<Value>` has the cases `success(Value)` and `failure(Value, Error)`; the failure holds a filler value in the first slot because two payloads at one position must agree when they are classes or structs. `Error` is a builtin protocol without requirements, so a thrown value is an `Error` existential (boxed as any existential). `func f() throws -> T` has the signature result `$Result<T>` and remembers `T` (`FuncSig::throws`); `Void` is kept as `Bool` inside the enum. `return v` returns `success(v)`, `throw e` returns `failure`, and a throwing function without a result ends with an implicit `success`.
- **try.** A call that produces a `$Result` is unwrapped where it is checked (`unwrap_thrown`) and needs a `try` around it (`try_depth`). The call is bound to a hidden local in `FnCx::prelude`, then `if case .failure(let e) = t { throw e }` and `guard case .success(let v) = t else { fatalError() }` are lowered from synthesized syntax, and the expression becomes `v`. `lower_stmt` puts the prelude of a statement in front of it. `try` in a loop condition or in an operand that is evaluated conditionally (`&&`, `||`, `?:`, the right side of `??`) is an error, because the prelude would run once or always.
- **Where an error goes.** `FnCx::handlers` says what `throw` does: `Function` returns a failure, `Block` stores the error in an optional local and breaks out of a `do` block (a break target that unlabeled `break` and `continue` skip, `TargetKind::Do`), `Force` (`try!`) stops the program. `do { } catch` is that block followed by `if let` over the stored error and an if chain over casts to the catch types (`catch let e as T`, `catch is T`, `catch T.case(let x)`, `catch let e`, `catch`); no match throws again, which is an error in a function that does not throw. `try? e` runs `e` in such a block and gives an optional (not nested when `e` is already an optional).
- **defer.** `FnCx::defers` holds the deferred blocks of every open block. They are lowered again, in reverse order, before the end of the block and before each `return`, `break`, `continue`, `throw` and `try` exit that leaves the block (`run_defers`, using the number of frames each break target had when it was opened); a return value is stored in a hidden local before the deferred blocks run.

**Consequences.** The cost of `throws` is one enum value per call. Not supported, each with a message or a parse error: `rethrows`, typed `throws`, a throwing initializer, closure, function type, protocol requirement or mutating method of an enum, `throws` on a local function, `catch .case` without the type name, several patterns in one `catch`, and `catch ... where`. A deferred block that names a variable which a nested scope shadows at the exit sees the inner one, because the block is lowered again at the exit. Evaluation order differs from Swift when a statement has side effects before a `try` that fails: the hoisted calls run first. A `try` that covers a `Void` call gives a `Bool` where a value is needed. The runtime tests of this step could not run on the Linux machine they were written on; their builds succeed there.

### A projection has the constraints of its declaration and of the where clauses of a function (2026-12-01)

**Problem.** `T.Item` was opaque: a value of it could be copied, passed and returned, but it had no requirements, `associatedtype Item: P` and `where T.Item == X` were errors, and `T.Inner.Item` was rejected.

**Options.** Give each projection a constraint list in the signature table and consult it wherever a type parameter's bounds are read; or replace a projection by a known type. For a same-type requirement: remember the equality and compare types by it everywhere, or rewrite the projection in the types that the body sees.

**Decision.**

- **Path.** `Ty::Assoc` packs the type parameter and a path of up to three identifiers into the same word (2 bits of depth, 14 of index, 16 per identifier), so `Ty` stays two words. `subst` follows the path through the bindings (`project`), and the scope of a function or type has an entry for every name on the path (`push_projection`, `T.Inner.Item`).
- **Declaration.** `associatedtype Item: P & Q` is kept in the protocol (`ProtocolSig::associated_bounds`) and expanded with the inherited protocols. `FnCx::bound_of` returns the bounds of a type parameter or of a projection, and the requirement call, the operators, the property accessors and the extension methods use it. A binding by `typealias` must conform to the constraints of its associated type (`check_requirements`).
- **where.** The parser reads a dotted name in a `where` clause. For a function, `T.Item: P` is stored in the signature (`projected_bounds`) and extends `bound_of` for that projection; `T.Item == X` becomes a rewrite from the projection to `X` (`rewrites`). The rewrite is applied to the scope before the parameter types are resolved, so a parameter written `T.Item` is `X`, and `subst_with` applies it to the types that come from requirements and from generic calls in the body. A rewrite to another projection (`A.Item == B.Item`) makes both one type, and the bounds of the first move to the second.
- **Call.** `unsatisfied_projection` checks both kinds against the type arguments of a call, in the same place as the constraints of the type parameters themselves, with the caller's own bounds when the argument is another type parameter.

**Consequences.** `mono` and the backend are unchanged: a witness on a projection is substituted like any other. Not supported: a requirement on an associated type in the `where` clause of a generic type, of a method of a generic type or of an extension (the message says the name is not a type parameter of the declaration), a default for an associated type (`associatedtype A = Int`), a path longer than three, a requirement on `Self.Item` in a protocol and `where` on an `associatedtype`. A rewrite is not applied to a type that a value already had before the call of a requirement, for instance a variable declared from an earlier call with the unrewritten type.

### A generic operator function is found by unifying its parameter types with the operands (2026-12-01)

**Problem.** `func <+><T, U>(l: T?, r: U)` and `func +<T>(a: Box<T>, b: Box<T>)` were rejected, because an operator function was found by comparing its parameter types with the operand types for equality.

**Options.** Instantiate a generic operator function for each pair of operand types when the signatures are collected (not possible: the types come from the uses); find the function by unifying its parameter types with the operand types and let the ordinary generic call infer the arguments and check the constraints.

**Decision.** `rename_operator_functions` keeps the type parameters after the operator name (`func $op…<T, U>(…)`, so the item is generic as any generic function). `operator_function` and `inout_operator_function` try an exact, non-generic match first and then the first generic operator function (in the order of its mangled name) whose parameter types unify (`Signatures::unify`) with the operand types; `operator_call` is then `finish_call`, the same path as a call by name, so inference, the constraints of the type parameters and the where requirements on associated types apply. A use inside a generic function unifies a pattern with the caller's own type parameters.

**Consequences.** If two generic operator functions both match, the one that sorts first wins without a diagnostic; Swift ranks them by specialization. An operand that needs a coercion (a literal to a type parameter's argument, a subclass for its base) is matched by `unify` only as the callee's inference would match it. A generic operator function of a generic type (`static func` in `struct Box<T>`) is still rejected, as is `postfix`.

### An operator token carries its rank, and the parser builds its levels from the ranks an item uses (2026-12-01)

**Problem.** A custom infix operator had one fixed place, below `||`, so `precedencegroup` and `infix operator <+>: AdditionPrecedence` could not be honored, and `postfix` operators did not exist. An item is parsed alone and cached by the hash of its tokens, so the declarations, which the items stage removes, cannot be seen by the parser.

**Options.** Pass the declarations to every parse (the cache key of every item would then depend on all of them); resolve them in the lexer, which reads the whole source, and carry the result in the token, so that the hash of an item changes exactly when the precedence of an operator it uses changes.

**Decision.** `Token::Operator` holds an `OperatorToken`: the text, a rank, an associativity and the set of fixities declared for the symbol. The lexer scans the source for `precedencegroup` blocks and `infix`/`prefix`/`postfix operator` lines. The standard groups have the ranks 0 (Assignment), 100 (Ternary), 200 (Default), 1000 (`||`), 2000 (`&&`), 3000 (comparison), 4000 (`??`), 5000 (casts), 6000 (ranges), 7000 (`+ -`), 8000 (`* / %`) and 9000 (shifts); a custom group is `(h + l) / 2` between its `higherThan` and `lowerThan` neighbors, one above its only `higherThan` neighbor, one below its only `lowerThan` neighbor, or the default rank. A cycle, an unknown group and a group without room are errors. The parser keeps the eight built-in levels and adds a level for each other rank that its tokens use (`levels_for`); an operator whose rank equals a built-in level joins it, so `<+>: AdditionPrecedence` mixes with `+` and `-` in one left-to-right chain. A group associates to the left, to the right (the right operand is parsed at the same level) or not at all (a second operator of the level is an error). `postfix func` is named with the key `postfix <op>` (so that it does not clash with `prefix func` of the same symbol), `postfix_rest` reads a postfix operator after any operand, and a symbol declared both infix and postfix is infix only when an operand starts on the same line right after it. A `prefix` use needs a `prefix` declaration.

**Consequences.** The default group is left associative here, although Swift makes `DefaultPrecedence` non-associative. A rank below the default (`lowerThan: DefaultPrecedence`) gets the loosest binary level, but still binds tighter than `?:` and assignment. Two unrelated groups that both sit one above the same group share a rank and so a level, whatever their associativity (each operator keeps its own). `assignment: true` is read and ignored. The `static` operator functions of a type are now hoisted for custom operator tokens too, which they were not before. Redeclaring a built-in operator is not supported.

### A nested type is an item named after its owner, and a name is found through the contexts around it (2026-12-01)

**Problem.** The last open item of the survey, the stored properties of a type nested in an extension, was in fact the lack of nested type declarations: a `struct` inside a type, an extension or a function was a parse error.

**Options.** Hoist the type to the top level and rewrite every reference to it by token (`Outer.Inner` and a bare `Inner` inside the owner); give the type definitions an owner and resolve a name through the owners around the place that names it.

**Decision.** The second. The items stage (`hoist_nested_types`) moves a `struct`, `class` or `enum` that is declared directly in the body of a type or an extension, or anywhere in the body of a function, out to the top level as an item of its own named `Owner$Name`; a function counts as an owner under its name (`Outer$method`, `work`), so a local type is `work$Point`. The recursion gives `A$B$C`. Nothing that refers to the type is rewritten. The scope that a member, a method or a type's fields are checked in holds a context entry (`$owner:Outer$method`), and `Signatures::qualify` tries the name against the context and then against each prefix of it (`Outer$method$X`, `Outer$X`), then at the top level, so a nested type hides a top-level type of the same name inside its owner and a local type is visible only in its function. A dotted name (`Outer.Inner`) is the same lookup with the dots turned into `$`. In expressions, `qualified_type` does it for a call and for an enum, and `nested_type_of` for `Outer.Inner(...)` and for `Outer.Mode.case`. `display` shows `Outer.Inner` for `Outer$Inner`.

**Consequences.** The checker, the cache keys and the backend see ordinary types with an odd name, and each nested type is cached by its own hash. A nested type of a generic type could not use the type parameters of its owner at that time; the decision of 2026-12-06 changed it. A nested protocol, a static member or a static property reached through a nested type's name, a nested type declared inside a computed property or an `init` default value, and a nested type in a closure are not supported. A bare name that matches no context falls back to the top level, so a nested type is not visible outside its owner by its short name. Names of functions with a `$` in them (accessors, operators) are contexts too, and the lookup stops before the empty prefix so that `Box` never matches the builtin `$Box`.

### Survey of the first errors after the items of M12c (2026-12-01)

**How it was measured.** `bench/swift_tests.py` at the pinned commit (a detached `git worktree` of the checkout in `.connect0459/refs/swift`, which stays at its own commit), with a release build, on the Linux x86_64 machine of this session. A program built there does not run correctly (every integer prints as 0), so the **build errors are reliable and the pass count is not**: 13 of the 62 applicable tests build (7 pass and 6 fail a CHECK line here only because of the platform), 49 do not. The baseline file lists 12 tests; `protocols.swift` builds and passes even here, so it is probably a new member, which `just swift-tests --write-baseline` on macOS arm64 must confirm. Compared with the survey of 2026-11-27 (5 of 57 failing tests built) the first errors moved from the shape of declarations (modifiers, extensions, computed properties, `where`, `inout`) to the shape of types and expressions.

**First errors, grouped by what a test lacks** (the tests of one row are named in the second column; "also" counts the other failing files that use the feature anywhere, by a rough text search, so it shows how much the feature would unlock beyond the first error):

| feature | first errors | tests | also |
| --- | ---: | --- | ---: |
| the empty tuple as a type and a value: `() -> ()`, `HeapBuf<()>`, `init(dummy: ())`, `var x = ()` | 4 | closures, optional, super_constructor, rdar15674812, generic_tuple | 17 |
| `typealias` outside a type body (a tuple type, a generic instance, a function type) | 3 | tuples, constructor, function_metatypes | 6 |
| `assert(cond)` and `assert(cond, "message")` | 2 | field_offset_generic, generic_implicit_closure | 3 |
| `case is T:` and `var` in a pattern (`case .some(var v)`) | 2 | checked_cast_test, array_of_optional | 2 |
| the default of a member declared `var x: T?` (`nil`) and the no-argument initializer that follows from it; an inferred member type from a call (`var foo = Foo()`) | 2 | deinit_recursive_no_overflow, class_in_constrained_extension | 2 |
| `override init()`, a protocol requirement `init()`, `override var` of a computed property | 4 | issue-53000, opt_unowned, generic_class_empty_field, properties | 4 |
| accessor forms: `_read`, `_modify`, `mutating set`, `nonmutating set` | 3 | generalized_accessors, writeback, lifetime_nonmutating_address_only | 8 |
| bitwise operators `& \| ^ << >> ~` (first error: `where i & 1 == 0`) | 1 | statements | 9 |
| a function overloaded by its labels or its parameter types (today a duplicate function) | 2 | functions, selector_arguments | 0 |
| `subscript` declarations (also with variadic parameters and a static one) | 2 | multiple_varargs, subscripting | 2 |
| metatypes and key paths: `Any.Type`, `X.Type`, `\.bitWidth` | 3 | issue-85020, dependent_reabstraction, external_key_path_ref | 9 |
| `Int!` (an implicitly unwrapped optional) | 1 | optional_lvalues | 6 |
| `associatedtype A = Type` (a default), a primary associated type `protocol P<T>`, a `where` on a protocol | 4 | generics, where_clause_contextually_generic_decl, extended_existential_copying, issue-53332 | 3 |
| a class constraint on a generic parameter (`T: SomeClass`), `unowned(unsafe)` in a struct, `Error` as its own conformer | 3 | archetype_casts, rdar108705703, error_self_conformance | 12 |
| an extension or a superclass named through a nested type: `extension Outer.Inner: P where U == String`, `OuterStruct<Y>.InnerClass<X>` | 2 | conditional_conformances_runtime, nested_generics | 2 |
| `inout` and `@autoclosure` in a function type or a parameter type | 2 | nested_optional_multi_payload_enum_extra_inhabitant, bool_as_generic | 2 |
| a trailing closure on `S.init() { ... }`; `catch .case(let a, _) as T where ...`; `lazy var` | 3 | callAsFunction_init_exec, wildcard_dispatch_on_catch, capture_unowned | 2 |
| the standard library: `UnicodeScalar(65)`, `ManagedBufferPointer`, `Sequence` with `where V == T.Iterator.Element`, `#function`, `@_silgen_name` | 5 | simple, generic_ref_counts, algorithms, defer, rdar149782365 | 4 |

**Reading.** The commonest cause is no longer a missing declaration form but small gaps in the type system and in expressions: the empty tuple (4 first errors, and the feature in a third of the failing files), a top-level `typealias`, `assert`, two patterns, the nil default of an optional member and bitwise operators together are 14 first errors with a local change each and no new runtime concept. The expensive rows are the ones that need a new part of the model: overloading (the signature table keys a function by its name), subscripts, metatypes and key paths, and anything that needs the standard library (`Sequence`, `ManagedBufferPointer`), which is out of scope until a prelude for it exists. The `also` column shows that bitwise operators (9 files), metatypes (9) and accessor forms (8) would unlock more than their first errors suggest.

**Order for the next round of M12c**, cheapest and widest first, re-running the harness after each item and writing the baseline on macOS arm64: (1) `()` as a type and a value, with `Void` equal to it; (2) `typealias` at the top level and in a function; (3) `assert`; (4) `case is T` and `var` in patterns; (5) `nil` for an optional `var` member and the types of members taken from a call; (6) bitwise operators and shifts in the precedence model of the last round (the `BitwiseShiftPrecedence` rank already exists); (7) `override init`, `init()` in a protocol and `override var`; (8) the accessor forms; then overloading, subscripts and the rest by what the next run shows.

**Not in scope, with the reason.** Metatypes, key paths and the standard library rows depend on runtime type information or on library code that apus does not have; they move to the list of unsupported features of the harness instead of being fixed one by one.

### The empty tuple is the Void type, a value in every position (2026-12-02)

**Problem.** `Void` existed only as the result of a function, and `()` was not an expression, so `(T) -> ()`, `HeapBuf<()>`, `init(dummy: ())` and `var x = ()` were errors.

**Options.** Resolve a value-position `()` to a builtin empty struct (no backend change, but a call that returns `Void` could not be bound to a value, and `Void` would be two types); make `Void` a type that has a value everywhere.

**Decision.** The second. The parser reads `()` as the type `Void` (also as a type argument and as a result) and as the expression `Tuple([], [])`. `resolve_type` resolves `Void` anywhere, so a parameter, a member, a local, a generic argument and an optional payload may be `Void`; `()` checks to `TExpr::Zero(Ty::Void)`. `value()` no longer rejects a `Void` expression: `let r = f()` binds a `Void` value (the call still runs), `return f()` and `return ()` are valid in a function that returns `Void`, `print(())` and `"\(())"` give `()`, and every other use is a type mismatch (`expected Int, but found Void`). The typed IR keeps `Void` as it was. In the backend a `Void` **result** is still no return value, and a `Void` **value** is one zero word: `slot_type` maps `Void` to `i64` for parameters, locals, fields, payloads and array elements, `value()` yields a zero for an expression that has no value but has the type `Void`, and `return` of a `Void` expression in a `Void` function evaluates it and returns nothing. Generic code needs nothing more: `T := Void` makes a result with no value, a parameter or a field with one word.

**Consequences.** A struct that holds a `Void` member is one word larger (as a `Void`-argument class instance is, which only matters for layout). `$Result` still keeps `Void` as `Bool` internally, which can now be simplified. The first errors of `generic_tuple` (now passes), `closures`, `optional`, `super_constructor` and `rdar15674812` moved on to `init()` in a protocol, `as? B?`, `override init` and `AnyObject`. Overloading a function by `(T) -> ()` against `(T) -> U`, which `closures` also needs, is not decided here.

### A type alias is an item that the signature table expands where it resolves a name (2026-12-02)

**Problem.** `typealias` was a member of a type that bound an associated type; at the top level or in a function it was a parse error (`typealias Interval = (lo: Int, hi: Int)`, `typealias BChar = B<Character>`).

**Decision.** `Decl::Alias` (name, type parameters, target) is a new item kind (`ItemKind::Alias`), taken from the source up to the end of its statement; its hash is its signature hash, so editing a target rechecks the functions. A `typealias` in the body of a function (any depth) is moved out by `hoist_nested_types` and named like a local type, `work$Pt`, with a `;` closing it. A `typealias` inside a type or an extension is still the binding of an associated type. `Signatures` keeps the aliases; `qualify` finds them through the same context chain as a nested type, so a local alias is visible only in its function. `resolve_type` expands an alias: the type arguments are resolved at the use, bound to the alias's parameters in a fresh scope with the context of the alias itself, and the target is resolved there, so `Pair<Int>`, `Boxed<String>` (an alias of `Box<Pair<String>>`) and an alias of a function type work in every type position. A wrong number of arguments, a clash with a type name, a duplicate and a cycle (`A = B`, `B = A`, found at collection) are errors; a depth counter stops a runaway expansion. In expressions `alias_callee` replaces an alias callee by its target (with the type arguments written after the alias), so `BChar()`, `IntBox(v: 3)` and `Boxed<String>(v: ...)` construct values and `M.on` names a case of an alias of an enum.

**Consequences.** A generic alias used as a constructor needs its type arguments (`B<Int>(v: 1)`, not `B(v: 1)`), and the message says so; an alias of an enum that carries type arguments is not usable as the base of a case; a type parameter of an alias cannot be constrained; and a protocol or a composition can be named by an alias only in type positions (a conformance list still needs the protocol's own name). The runtime tests of this step could not run on the machine they were written on; they build there. The first errors of `tuples`, `constructor` and `function_metatypes` moved on to a user `print` that overloads the built-in one (overloading), a generic initializer (`init<T>`) and a `typealias` in a protocol with `inout` in a function type. A `typealias` also ends a run of top-level statements, as a `func` does.

### assert and precondition test a condition and stop with a message on standard error (2026-12-02)

**Decision.** `assert(cond)`, `assert(cond, message)` and `precondition` (the same here: the compiler has no optimization levels, so both always check) are statements, lowered by `FnCx::assertion` to `if !cond { stop }`. The condition must be a `Bool`. Without a message the stop is `TStmt::Fatal("Assertion failed\n")`. The message is any `String` expression and is only evaluated when the condition fails, because it is in the branch: it becomes a new statement, `TStmt::FatalText(expr)`, which the backend lowers to `fflush`, a `write` of `Assertion failed: `, a `strlen` of the message and a `write` of it, a newline and a trap (`strlen` joins `LIBC_IMPORTS`; reference counting treats the message as a borrowed temporary, and a path ends after it as after `Fatal`). Used as a value, `assert` gives the same message as `fatalError`. A function that the program declares with the same name replaces it, so a program may define its own `assert`.

**Consequences.** `assert(false)` does not end a path for the checker (a function that ends with it needs a `return`), the labels `file:` and `line:` are not accepted, and `assertionFailure`, `preconditionFailure` and `precondition` with a closure message are not provided. `field_offset_generic` and `generic_implicit_closure` pass the harness and join the baseline.

### A type pattern is a cast test, and a payload pattern may bind with var (2026-12-02)

**Decision.** `CaseLabel::Types` holds `TypeCase`s: `is T` (several may share a case: `case is A, is B`) and `let x as T` / `var x as T`. `Pattern` records which of its bindings were written `var` (`case .some(var v)`, `case var .pair(a, b)`, `case let .pair(a, var b)` is not valid Swift and is not read), and `bind_payload` declares those names mutable. `type_condition` tests a type pattern against a subject, by the casts that already exist: `is` is the `is` cast, and `let x as T` is the `as?` cast whose payload becomes `x`. It serves `switch` (`type_switch`, the shape of `value_switch`: the subject is bound once, a `where` guard uses the matched flag), `if case`, `guard case` and `while case`, because `case_condition` is the one place that all of them use. A switch that has a type case cannot also have value or enum cases, and it needs a `default`, or a last case without `where` whose type is the type of the subject or a superclass of it (`case is Foo` for a `Foo`), as in Swift.

**Consequences.** Type cases work for what the casts work for: a class instance up or down the hierarchy and an existential or `Any` down to a class, a struct, an enum or a basic type; a cast to a protocol or to a generic type is still rejected. `var` is not read in a tuple pattern (`case (var a, _)`). `array_of_optional` builds; `checked_cast_test` moves on to a subclass that has no initializer of its own and must inherit the `init()` of its superclass.

### A var member of an optional type defaults to nil (2026-12-02)

**Decision.** In a struct or class body, a `var` (or `weak var`) member whose written type is optional and that has no default gets the default `nil`, as in Swift; a `let` member does not. The parser attaches the `nil` expression to the field (`var a, b: Int?` gives both the default), so everything that already handles a default value handles this one: the memberwise initializer may leave the member out, and a written initializer starts with `self.member = nil` unless it delegates with `self.init(...)`. A written default replaces it. The only new code is in the memberwise initializer of a generic type, which used to reject every default: `nil` is now accepted there. A member that is left out is skipped while the type arguments are inferred from the members that were given, and is checked as `nil` against its type once they are known (`Box(value: 1)` for `class Box<T> { var value: T; var next: Box<T>? }`). A type that has nothing else to infer from (`Box()`) is still an inference error, and a default other than `nil` in a generic type is still rejected.

**Consequences.** The default of an inherited member is still not applied by the initializer of a subclass, as before. This session ran on a Linux host, where the generated code cannot run correctly (printing an integer already fails), so the new runtime tests in `tests/e2e.rs` were not run; the parser and checker tests and the compile step of the end-to-end tests were, and the programs were run with Bool-only output. The upstream harness needs macOS arm64 too, so its baseline was not regenerated; `just swift-tests` should be run there.

### The bitwise operators are Int operators with Swift precedence and smart shifts (2026-12-02)

**Decision.** `&`, `|`, `^`, `<<` and `>>` are `BinOp`s, `~` is `UnaryOp::BitNot`, and `&=`, `|=`, `^=`, `<<=`, `>>=` are compound assignments; all of them take and give `Int` only (`Bool` has `&&`, `||` and `!`). They sit in the builtin precedence table as in Swift: `&` with multiplication, `|` and `^` with addition, and a new level above multiplication for the shifts (`BitwiseShiftPrecedence`, rank 9000), so `1 | 2 & 3` is `1 | (2 & 3)`, `1 + 2 << 3` is `1 + (2 << 3)` and `a & 1 == 0` compares the masked value. The shift level is left associative here, where Swift makes it non-associative. A shift is Swift's smart shift: an amount of 64 or more gives `0` (or the sign for `>>`), and a negative amount shifts the other way, so `smart_shift` in the backend is two shifts, two range tests and three selects, and nothing traps. The thirteen operators that were functions are now nineteen: a lone `&`, `|`, `^`, `<<` or `>>` where a closure is expected is the closure that applies it (`reduce(0, |)`), and a program may define the operators for its own types with `func |(...)` and `prefix func ~(...)`. The cache key gives each operation its own code.

**The right shift is lexed with spaces.** The lexer cannot tell `Array<Array<Int>>` from `a >> b`, and the type parser and the item splitter both count single `>` tokens. A `>>` or `>>=` is one token only when whitespace stands on both sides of it (the rule that already makes `?` the ternary mark); otherwise the characters stay separate `>` tokens. `a>>b` is therefore not a shift, which Swift accepts. `<<` has no such conflict. A lone `&` before `)` or `,` is the operator function, not the start of an `inout` argument.

**Consequences.** Not provided: `&+`, `&-`, `&*`, `&<<`, `&>>`, `~=`, the sized integer types and `Int` members such as `nonzeroBitCount`. Runtime tests of this change were written but not run here for the reason given in the optional member decision; the operators were run on a Linux host with comparisons printed as Bool, which all held, including the shift edge cases.

### An initializer may be marked override, and the mark is checked but not required (2026-12-02)

**Decision.** `override init(...)` parses to an initializer flagged as overriding. `Signatures::check_init_override` checks the flag: the owner must be a class with a superclass, and the parameters (labels and types, with the type arguments of a generic superclass substituted) must equal those of an initializer of the nearest superclass that declares any; when no superclass declares an initializer, only the empty `override init()` is accepted, because the memberwise initializer of a class whose members all have defaults is called as `A()`. Initializers are not dispatched through the class tag, so the flag changes nothing in the typed IR, the key or the backend.

**Leniency.** Swift requires the mark when a subclass initializer repeats a designated initializer of its superclass. This dialect does not: a subclass initializer without the mark keeps compiling, as it did before, so only the opposite mistake (a mark with nothing to override) is an error. This is a false pass for the diagnostics tests of M12d, to be tightened there.

**Consequences.** A subclass still has to declare its own initializer when its superclass declares one (the initializers are not inherited), so a test that relies on an inherited `init()` still fails. `required init` and `convenience` stay ignored modifiers.

### An initializer requirement is a witness without a receiver (2026-12-02)

**Decision.** `protocol P { init(n: Int) }` declares a requirement named after its labels and types, `init(n:Int)` (`ast::init_shape`, the same text that names an initializer after its owner), flagged as an initializer; its result is `Self`. `check_requirements` accepts a conforming type that declares an initializer with the same labels and parameter types (with `Self` replaced by the type); a missing or different one is the usual "does not implement the requirement" error. In a generic body, `T(args)` on a type parameter or an associated type (`param_init`) picks the initializer requirement of the constraints, through protocol inheritance, whose labels equal the argument labels, checks the arguments against its parameter types, and builds `TExpr::Witness` with that name and `Self` as the result. After substitution `resolve_witness` replaces it by a `Witnessed::Call` of the initializer of the concrete type (`matching_initializer`), with the type arguments of a generic type. The typed IR, the key and the backend gain nothing. Initializers are not dispatched through the class tag, so a class gives its own initializer, and a subclass that does not declare one fails when it is substituted, as `required init` would require.

**Consequences.** Several requirements with the same labels and different types resolve to the first one declared. A generic requirement (`init<T>(...)`), a failable requirement (`init?`) and `required` as a mark are not provided (`required` is ignored as a modifier). `T.self`, metatypes and `T.init(...)` are not provided, so `makeOne(Child.self)` of the upstream tests still fails. An extension of `Int`, `Bool` or another builtin cannot declare an initializer (a method of a builtin type cannot be an initializer), so `extension Bool: Initializable { init() { self = true } }` still fails. Runtime tests of this change were written but not run on the Linux host for the reason in the optional member decision; the programs were run with Bool-only output.

### An overridden property is a set of overriding accessors, and a stored base property gets accessors of its own (2026-12-02)

**Decision.** `override var x: T { get set }` emits `$get_x` and `$set_x` like a computed property, with the getter marked `override` (`computed_property`'s `overriding` flag), so `check_override` applies the rules of a method: a superclass must have the getter and the type must match. A setter may have no counterpart in the superclass, so a missing mark on a `$set_` method is not an error. `override var x: T { willSet didSet }` becomes one overriding `$set_x(_ newValue: T)` whose body runs the `willSet` body in a `do` block, reads `super.x` when there is a `didSet`, stores through `super.x = newValue`, and runs the `didSet` body with the old value (`observing_setter`), so a subclass observer wraps the observers of the base property (subclass `willSet`, base `willSet`, store, base `didSet`, subclass `didSet`, as in Swift). A read of a property whose getter is overridden below dispatches through the vtable (`computed_read` builds a `VCall` as a method call does); assignment already did.

**A stored base property.** When a class declares a stored `var x` and a subclass overrides `x`, `split_items` adds the items `Base.$get_x` (`return x`) and `Base.$set_x` (`x = newValue`) to the base class (`stored_accessor_items`), unless a class between them already has a getter. The accessor items make every read and write through the base type go through the vtable. Inside `$get_x` and `$set_x` of the property, in an initializer on an own stored member of the class (`own_stored_member`), and under `raw_assign`, the checker reads and stores the field directly (`stores_directly`, and the same test in `computed_read`), so the accessors do not call themselves and an initializer does not run an override on a half-built object. When the base property has observers of its own, `observed_assign` leaves the write to the setter, which runs them. A subclass initializer that assigns an inherited property after `super.init` goes through the setter and so runs the override, as in Swift.

**`super.x`.** `super.x` reads call the superclass getter without dispatch (`super_member_read`), and `super.x = v` and `super.x += v` call the superclass setter (`super_member_assign`). When the superclass has no accessor, `super.x` is the stored field.

**Consequences.** The mark `override` is required on a getter, as on a method, but a missing one on an observer-only or setter-only override is not reported. `override` on a `static` or `class var`, `override let`, and overriding a stored property by a stored one with a different default are not provided. `final`, `@objc` and `dynamic` are ignored as before. The upstream harness could not be run here (macOS arm64 only), so `classes` and `properties` are not yet in the baseline; the programs of this decision ran on the Linux host with String and Bool output and matched the Swift order of the observers.

### A part of a computed property is changed through a temporary, and _read and _modify are lowered to ordinary members (2026-12-02)

**Decision.** *Modifiers.* A `get` or `set` block may start with `mutating` or `nonmutating`. The accessor item keeps the word in front of its `func`, and `nonmutating` clears the mutating flag that the parser gives a `$set_` function (`FuncDecl::as_nonmutating`), so `h.number = 7` is accepted on a constant struct that stores through a reference; `mutating get` marks the getter mutating. *Write back.* `update_stmts` finds the innermost computed property of a value type in the path of a target (`foo.x.0 = 4`, `bar.foo.x.0 += 1`, `b.items[0] = 1`) and, for a mutation of the property itself, the property (`b.items.append(4)`, `h.counter.bump()` with a `mutating` method of a user type): it reads the property into a hidden `var`, applies the update to the copy by recursion (so nested computed properties unwind from the inside out), and assigns the copy back through the setter, once per statement. A property of a class type is read once into a constant and not written back, because the reference is shared; a get-only property that needs a write back reports the usual "get-only" error. Arrays, dictionaries and sets count as value types. *Coroutines.* `_read { ...; yield e; rest }` becomes the getter `{ ...; let $yielded = e; rest; return $yielded }`, so the code after the yield runs before the caller uses the value; a `_read` without a top-level yield replaces each `yield` by `return`. `_modify { before; yield &v; after }` becomes `$modify_x(_ $apply: (T) -> T)` whose body is `before; v = $apply(v); after`; an assignment through the property calls it with a closure, `x op= e` as `{ $0 op e }`, and `x = e` as `{ e }` when there is no setter (a setter, if there is one, serves a plain assignment; `_modify` serves the compound forms).

**Consequences.** The right-hand side of a compound assignment through `_modify` is evaluated inside the closure, after the `before` code, where Swift evaluates it first. A `_read` or `_modify` needs a yield at the top level of its body; a nested one is rejected for `_modify`, and for `_read` it is a plain return. A `_modify` that mutates in place through `inout` closures is not provided because function types have no `inout` parameters. Write back is not applied to a property read through `?.` or `super`, and `static` `_modify` is not provided. Properties declared at the top level of a program (`var x: Int { _read { ... } }` outside a type, as `generalized_accessors` writes) are still not supported, so that test still fails. Runtime tests were written but not run on the Linux host for the reason of the optional member decision; the programs ran there with Bool and String output and gave the Swift results (`generalized_accessors` order of messages included).

### A computed variable at the top level is a set of global functions (2026-12-02)

**Decision.** `hoist_global_properties` runs after the static properties are hoisted: a `var name: T { ... }` that starts a statement outside any bracket and has accessors (`get`, `set`, a bare getter body, `_read`, `_modify`) is cut out of the token stream and replaced, in place, by the functions that `computed_property` makes for a member, renamed `$gget_name`, `$gset_name` and `$gmodify_name` (the member prefix `$set_` would make a function mutating, which a free function cannot be). A variable with a value, one with observers, and one inside a function or a type are left alone. In the checker, a name that is not a local, a member or a global variable and has `$gget_name` is a call of it (`Ident` in `value`); `global_assign` turns `name = v` and `name op= v` into a call of `$gset_name`, or of `$gmodify_name` with the closure of the member case (the compound forms prefer it, and a plain assignment uses it when there is no setter), and a property without both reports "get-only". Every function can use the variable because the accessors are ordinary functions, and they are cached and rechecked like any function.

**Consequences.** Top-level observers (`var x = 0 { didSet { } }`) are still not supported, and a part of a top-level computed variable cannot be changed in place (`x.0 = 1`, `x.append(1)`), because the write back works on members. The name `$gget_x` is visible to nothing a program can write. This makes the `x` of `generalized_accessors` buildable and gives the Swift order of messages when run with Bool output on the Linux host; the upstream harness itself needs macOS arm64 and was not run.

### A function that shares its name is renamed after its parameters (2026-12-02)

**Problem.** The signature table keys a function by its name, so `func f(_ a: Int)` and `func f(_ a: String)` were a duplicate.

**Options.** Turn the table into a map from a name to a list of candidates (every lookup, the instantiator and the item memo would change); rename each function of a shared name after its parameters before the table is built and keep a list of the candidates per base name, as initializers already do.

**Decision.** `ast::disambiguate_overloads` runs in the driver after parsing: a top-level, non-initializer function whose name is shared gets the name `f(_:Int)` (label and written type per parameter, as `init_shape` does), and a function with a unique name is not touched, so its symbol and cache key stay the same. `Signatures` records, for every function whose name has a `(` and no owner, the base name and its candidates (`overloads`). `call_with` sends a call whose base name has candidates to `overload_call`: the candidates are the ones whose labels match after defaults and variadics are filled in; one candidate goes through the ordinary argument check, several are scored with the machinery of initializers (`best_candidate`, shared with `choose_initializer`: an exact or generic match counts, a conversion such as `Any` does not), and a tie or no fit is an error that lists the choices. With several candidates only the ones that take exactly the given arguments are scored, so defaulted parameters help only when the labels leave one candidate.

**Consequences.** Adding an overload changes the header of a function and so the signature digest, as any header change does. A function with a unique name that later gains an overload is renamed, which changes its symbol. Not covered yet: overloaded methods and static members (the vtable, witnesses and `resolve_method` all key by `Type.name`), literals that could be several types (an `Int` literal against `Int` and `Double` has no second type here), and a function name used as a value, which is not supported for any function (`var f: (Int) -> Int = double` is `cannot find 'double' in scope`), so `selector_arguments` and `functions` still stop there. The end-to-end test was written on a machine that cannot run it (Linux x86_64) and has not been run; the checker tests cover the rules.

### A function name used as a value is the closure that calls it (2026-12-02)

**Problem.** A bare function name was `cannot find 'f' in scope` outside a call, so a function could not be stored, passed or compared with a function type, which `selector_arguments` needs.

**Options.** Give a function its own typed IR value (a code pointer with an empty environment, new in the key and the backend); desugar the name to a closure whose body calls the function, which the existing closure machinery lifts and counts.

**Decision.** When an identifier is neither a local nor a member, `function_reference` looks for a function of that name (or the candidates of an overloaded name). With an expected function type, the candidates are the ones with that arity whose parameter and result types are equal, and every generic function of that arity; without one, the non-generic ones. One candidate becomes the closure `{ f($0, $1) }` with the labels of its parameters, built in the syntax tree and checked by `closure_value` with the parameter and result types of the candidate (or the expected type, which instantiates a generic function); none is `no function 'f' has the type that is expected here`, several is `ambiguous use of 'f' as a value`.

**Consequences.** A function value costs a closure environment like any closure, and calling it through the value is an indirect call. A function with an `inout` parameter and a method are not accepted as values, and a function that is not generic and not overloaded needs no annotation (`let f = double`), while an overloaded or generic one does. Function values do not compare, as before. `selector_arguments` now builds; the end-to-end test was written on a machine that cannot run it and has not been run.

### A method name shared anywhere is renamed after its parameters everywhere (2026-12-02)

**Problem.** Methods, overrides, protocol requirements, witnesses and the vtable all find a member by `Type.name`, so overloading a method would have needed each of the 44 lookups to know about candidates, and an override of one overload in a subclass that declares only that one would no longer match the name in its base class.

**Options.** Rename only the types that declare several members of one name (a subclass or a conformer with one member keeps the plain name and no longer matches); rename every member of that base name in the program, so a name that is the same text in a base class, a protocol, a conformer and an extension stays equal.

**Decision.** `disambiguate_overloads` collects, per owner (a type, an extension target, a protocol with its requirements), the distinct parameter shapes of each base name. A base name that has two or more shapes for one owner is overloaded: every method, protocol requirement and extension method of that name, in any owner, is renamed `name(shape)` (label and written type per parameter). `Signatures` keeps the set of overloaded base names. `method_call` (also for implicit `self` and `super`) asks `method_member` first: it gathers the candidates for the receiver type from the class chain, the declared conformances and extensions, and the requirements of the bound or the existential, keeps those whose labels match, scores several with the machinery of initializers and replaces the base name by the chosen member name. The rest of the call, including the vtable slot and the witness, then runs on a member name that is an ordinary unique name.

**Consequences.** A subclass, a conformer and the protocol must write the parameter types of an overloaded member the same way (`Int` against `Int`, not `Self` against the concrete type, nor `Array<Int>` against `[Int]`), because the shape is the written text. Names with a `.` in the shape (a nested type) are not listed as virtual candidates. A mutating overloaded method called through a computed property in a statement of its own is not written back (`is_mutating_call` does not know the member). Static methods are not overloadable, and a method of an overloaded name cannot be used as a value. The end-to-end test needs macOS arm64 to run its integers, but it prints strings only and was run here.

### A subscript is a pair of hidden accessor methods, and its arguments are an index tuple (2026-12-02)

**Problem.** `subscript` was a parse error, and the checker handles `a[i]` only for `String`, arrays and dictionaries.

**Options.** A new declaration node that the checker resolves itself (new paths for hashing, caching, inheritance and overloads); lowering to methods as for computed properties.

**Decision.** `items::subscript_members` turns `subscript(params) -> T { get set }` (or a bare body, or `_read`) into `$get_subscript(params) -> T` and `$set_subscript(params, _ newValue: T)`; parameters without a label get `_`, as Swift subscripts have none by default. The setter is mutating through the existing `$set_` rule. The parser reads `x[a, label: b]` as an `Index` whose index is a tuple (one unlabeled argument stays a plain index). `subscript` in the checker sends a read to `method_call` with `$get_subscript`, `subscript_assign` sends an assignment or a compound assignment to `$set_subscript`, and `computed_kind` counts a user subscript as a computed place, so `p[1].x = 5` and `l[0].append(9)` are written back through the setter. Overloads reuse the method renaming: `$get_subscript` and `$set_subscript` are allowed as overloadable bases. Builtin types keep their own subscripts unless the index has a label.

**Later addition.** `static subscript` becomes `$sget_subscript` and `$sset_subscript` (receiver-less, like a static property), read and assigned as `Type[i]` where the base names a type; `x[]` is an index with no arguments, so a `()` argument cannot be passed to a subscript. Variadic parameters need no work of their own, since the accessors are ordinary functions.

**Protocols.** `subscript(params) -> T { get set }` in a protocol is the requirement `$get_subscript(params) -> T` and the mutating `$set_subscript(params, _ newValue: T)` (`Parser::subscript_requirement`; parameters are unlabeled unless a label is written). Both names are overloadable bases, so the renaming of methods applies to requirements as well, and `has_subscript_accessor` also accepts a requirement of the bound or the existential, so reads and writes go through `witness_call` and `dispatch_call` like a property. A protocol extension supplies a subscript as an ordinary member.

**Generics.** `subscript<T: P>(...) -> R where ...` moves the type parameter list to both accessor functions and the `where` clause after the parameters (before the setter's body, after the getter's result); the type arguments are inferred, as Swift has no explicit ones for a subscript. Choosing among overloads now scores an exact type 3, a structured generic parameter (`[T]`) 2 and a bare type parameter 1, so `f(Int)` beats `f<T>(T)` and `f<T>([T])` beats `f<T>(T)`; bounds are still not part of the score.

**Consequences.** `x[(1, 2)]` with one tuple parameter reads as two arguments. Static subscripts cannot be overloaded (as static methods), a bare static name inside the type is not found (write `Type.name`), and a write back through a static subscript is not provided. `static` and generic requirements, `override` subscripts, a closure argument to an overloaded method or subscript (its parameters have no expected type while the candidates are scored), two subscripts that differ only by a bound (they share one shape), `_modify` and `?.` writes through a subscript are not provided. Members declared as `var a = [1]` still need a type annotation, which the tests write. The upstream harness gains one test (19 of 62); `multiple_varargs` and `subscripting` stop at other features.

### A metatype is a generic struct with no members, and its name is a synthesized function (2026-12-03)

**Problem.** `T.Type`, `X.self` and `type(of:)` were errors, and the generic machinery (substitution, unification, hashing, instantiation) knows only the types it already has.

**Options.** A new `Ty` variant with its own table, as for function types (every pass that walks types needs a case); a runtime value that points at a type descriptor (needed for `Any.Type` and for `type(of:)` on a class or an existential, and a new part of the backend); a builtin generic struct `$Meta<T>` without members.

**Decision.** The third, for static types only. `$Meta` is registered after the cells, so `Int.Type` (parsed as `$Meta<Int>` after any type, also `T.Type?`) resolves through the ordinary struct path and every generic rule works for it: `func f<T>(_ t: T.Type)` infers `T` from `Int.self`, a member or a local may hold one, and the value is an empty struct (zero words). `X.self` with a type on the left (a name that is not a variable, a nested path, `X<Int>`, `[E]`, `[K: V]`, a tuple type) builds it; `x.self` on a variable is `x`. `type(of: v)` is `$Meta` of the static type of `v`, and `v` is only checked, not evaluated. Printing, interpolation and `String` conversion of a metatype call `$typeName<T>()`, a synthesized function like `$equal` that mono creates per type and that returns the name Swift prints (`Int`, `Box<Int>`, `Array<Int>`, `Dictionary<String, Int>`, `Optional<Int>`, `(Int, String)`). `.init` is accepted after any expression by the parser; the checker takes `t.init(args)` on a metatype as `T(args)` (through the witness for a type parameter, by name for a type with no type arguments) and reports anything else as before.

**Consequences.** A metatype carries no information at run time, so `Any.Type`, `AnyClass`, `type(of:)` of a class instance or of an existential (always the static type), comparing metatypes, a metatype as a dictionary key and `t.staticMethod()` (static methods do not exist yet) are not provided; `X.Type` is not a subtype of `Any.Type`. A nested type argument inside a name prints as the signature table spells it (`Box<[Int]>`). `dependent_reabstraction` now stops at `as X.Type` (a plain `as` coercion), `function_metatypes` at `unsafeBitCast`, `issue-85020` at `Any.Type` and `external_key_path_ref` at key paths, so the harness stays at 19 of 62.

### A metatype holds the address of a class descriptor, and a descriptor carries its type name (2026-12-03)

**Problem.** The static metatype of the previous decision has no run-time content, so `Any.Type`, `type(of:)` of an existential or of a class and `P.Type` could not be expressed, and the type name was a constant of the code that printed it.

**Options.** An integer type id with a synthesized name function (the id is baked into cached machine code, and the function must know every box instance, including those that generic code creates later); the descriptor that every class object already points at (its `$drop` header slot), which is a stable symbol per class and exists for the box class `$Box<X>` of every value type.

**Decision.** The second. `$Meta<T>` has one `Int` member, the descriptor address. `X.self` is `ClassDesc(X)`; `mono::describe` answers it with the descriptor of `X` for a class and of `$Box<X>` for a struct, enum or builtin type (the same descriptor that boxing into `Any` uses, so the two agree), after substitution, so generic code works. `type(of: v)` reads the descriptor from the object (`Field` at `DESC_SLOT`) when `v` is a class instance or an existential, and is the static `ClassDesc` otherwise. A descriptor now has a name slot (`DESC_NAME`, before the method slots) that points at an immortal string literal holding the name Swift prints (`Int`, `Dog`, `Array<Int>`, `Dictionary<String, Int>`, `Optional<Int>`; the key of a function includes it); printing, interpolation and `String` conversion read it (`TExpr::DescName`). The synthesized `$typeName` function is gone. `==` and `!=` on two metatypes compare the words. `X.Type` converts to `Y.Type` where `X` is a subclass of `Y` or conforms to the protocol `Y` (`Signatures::meta_converts`, a `Retag` in `coerce`), so `Any.Type`, `P.Type` and `Base.Type` accept it. `AnyObject` is a built-in existential that every non-generic class conforms to, and `AnyClass` is `AnyObject.Type`. `t.init(args)` on `P.Type` is a hoisted chain: the descriptor and the arguments go to temporaries, each conformer of `P` whose descriptor matches runs its initializer through a `Witness` (a value type is boxed), and no match stops with a message. A protocol may now declare `init(...)` and still be used as a type, since an initializer is not called through a value.

**Consequences.** A class descriptor is the identity, so the metatype of a generic class instance is as exact as its instance name. `P.self` (the protocol itself) is rejected, `type(of:)` of a value of a type parameter is the static type, a metatype is not hashable and cannot be cast with `as?`, and `t.init` through `P.Type` builds only the conformers that are not generic (those that `existential_conformers` lists) and is hoisted before its statement, so it cannot sit in a conditionally evaluated operand. A struct needs an explicit `init` to satisfy an initializer requirement, as before. The descriptor of every class grows by one word. The harness stays at 19 of 62: `issue-85020` now stops at `Numeric`.

### A plain as is a coercion that reuses the rules of an annotated binding (2026-12-06)

**Problem.** `e as T` without `?` or `!` was a parse error, and `as` took only a name, so `b as X.Type` and `5 as Int?` could not be written.

**Options.** Treat it as another `Cast` flag (the cast machinery checks class references at run time and has no conversion for values); a new expression that checks the operand against the target and calls the converter that `let x: T = e` uses.

**Decision.** The second. `as` followed by neither `?` nor `!` parses a full type and builds `ExprKind::Coerce`. The checker resolves the type, passes it as the expected type of the operand (so literals, `nil` and `[]` take it) and runs `coerce`, which already knows subclass to superclass, a value to an existential, a value to an optional, labeled tuples and metatypes. A result whose type differs from the target is retagged, so `Sq() as Shape` has the type `Shape`. The arm lives in its own non-inlined function because a larger `expr_kind` frame overflowed the stack on the long operator chain test in a debug build. Inside the body of a generic type, a bare name of that type takes the type's own parameters (`func f(_ x: Box) -> Box` in `struct Box<T>`), found through a `$self:` mark that `member_scope` adds to the scope.

**Consequences.** `as` never fails at run time. The bare name rule does not check that the scope holds the parameters of this very type, so a method of `Box<T>` that names another generic type with a parameter called `T` and no arguments is accepted where Swift rejects it. `dependent_reabstraction` now stops at the associated type inferred from a method signature, so the harness stays at 19 of 62.

### An associated type that has no typealias is inferred from the signature of a requirement's method (2026-12-06)

**Problem.** A conformance such as `struct Counter: Source { func next() -> Int }` was rejected until it also wrote `typealias Item = Int`, although the method already says it.

**Options.** Infer on the checked types after every signature is resolved (needs the bindings to be types that depend on the arguments of a generic owner, while `assoc_binding` reads `TypeRef` aliases); infer on the syntax before the definitions are registered and add the result as an ordinary alias.

**Decision.** The second, in `infer_associated_types`, right after extensions are merged. For each struct and enum, each protocol it conforms to (and the protocols those inherit) and each associated type without a typealias, the requirements are scanned in order. A method of the type with the same name, parameter count and labels is matched against the requirement position by position, parameters first and then the result, descending through type arguments of the same name (`[Item]` against `[String]`). The first position where the requirement writes the bare associated name gives the binding, which is appended to the aliases of the type. A bare name of the owner in the binding gets the owner's own parameters (`X` becomes `X<Y>`), so every later stage treats it like a written typealias, and conformance checking still compares the whole signature, so an inference that disagrees with another position is reported as a mismatch of that requirement.

**Consequences.** An explicit typealias always wins. Only methods declared in the type's own body are searched: members from extensions, operators, properties, subscripts, initializers and overloaded methods (renamed before this pass) do not infer, and a binding that needs two positions to agree is taken from the first. Defaults declared in the protocol (`associatedtype Item = Int`) are still not supported. `dependent_reabstraction` now stops at boxing `X<Y>.Type` into `Any`, so the harness stays at 19 of 62.

### Any holds a value of a generic type, other protocols do not (2026-12-06)

**Problem.** `let x: Any = b` with `b: X<Y>.Type` failed with "generic and cannot be stored in a value of the protocol" because a box for an existential may only hold a type with no type arguments.

**Options.** Lift the limit for every protocol (a requirement is called through a chain over `existential_conformers`, which lists only non-generic types, so a generic conformer would be unreachable); lift it for `Any`, which has no requirements.

**Decision.** The second: `boxable` skips the type-argument test when the protocol is `Any`. The box is the ordinary `$Box<T>` instance of the generic type, so descriptors and reference counting need no change.

**Consequences.** `Any` can hold `Box<Int>` and `Int.Type`-like metatypes of generic types. It still cannot be printed, cast back with `is` or `as?` (a cast to a protocol type is rejected), or built from an array literal or an array value (an array is a class, and a class is stored as it is). A generic type in a protocol with requirements is still rejected. `dependent_reabstraction` passes, so the harness is at 20 of 62.

### A catch may carry a where clause, and a try at the top level ends the program on an error (2026-12-06)

**Problem.** `wildcard_dispatch_on_catch` stopped at `catch .C2(let errno, _) as testError where errno == 2`, then at a trailing comma in an array literal, then at the `try` of a top-level statement.

**Decision.** `Catch` has an optional guard. A catch pattern may be followed by `as T`, which gives the pattern the type name that `catch T.case` spells out. `catch_chain` appends the guard to the condition list of the `if` that it lowers to: after the pattern for a case pattern, after the type test for `is T`, and after the binding for `let e as T`. The conditions of one `if` are evaluated in order, so the guard sees the bound names. A guard on a catch without a pattern is rejected, since there is no optional to bind in a condition list. `collection_literal` accepts a comma before `]`. A top-level function gets a `TopLevel` handler, so a throwing call under `try` that is not inside a `do` writes "Fatal error: Error raised at top level" and traps, like `try!`.

**Consequences.** The harness stays at 20 of 62: `wildcard_dispatch_on_catch` now stops at `String.startIndex`, so it waits for `String.Index`. The other four tests of the `expected '{'` category are not syntax gaps in the same sense: `conditional_conformances_runtime` needs a type declared in a constrained extension and `is P` on `Any`, `extended_existential_copying` primary associated types, `issue-53332` a `where` clause on a protocol declaration, and `nested_generics` a superclass written as `Outer<Y>.Inner<X>`.

### String.Index is a struct that holds a scalar offset (2026-12-06)

**Problem.** `str[str.startIndex]` could not be written: a string subscript took an `Int`, and `firstIndex(of:)` returned an `Int` offset, which Swift does not allow.

**Options.** An alias of `Int` (small, but an `Int` and an index would be interchangeable); a distinct type that holds a UTF-8 byte offset (O(1) subscripts, but every existing string operation counts scalars); a distinct type that holds the scalar offset the operations already use.

**Decision.** The last, chosen with the user. `String.Index` is a built-in struct (`STRING_INDEX_DEF`, registered after `$Meta`, so the definition numbers of user types shift by one) with one `Int` member. `startIndex` is the offset 0 and `endIndex` the scalar count. `index(after:)`, `index(before:)`, `index(_:offsetBy:)` and `distance(from:to:)` are arithmetic on the member. `<`, `>`, `<=` and `>=` compare the members, and `==` and `!=` are the ordinary struct equality. A string subscript and a slice take an index or an `Int` for each bound (`string_offset`), and `firstIndex(of:)` returns `String.Index?`.

**Consequences.** An index is not an `Int`: `let n: Int = s.startIndex` is rejected. The `Int` subscript stays as an extension of the dialect, so `s[3]` is accepted where Swift rejects it. An index carries no check against the string it came from, and `index(after:)` past the end is caught only when the index is used (the subscript traps). A subscript still costs a scan from the start, since the offset counts scalars. `wildcard_dispatch_on_catch` now stops at printing an array (`print(name)` for a variadic `String...`), so the harness stays at 20 of 62.

### An array is printed by a synthesized function over its element text (2026-12-06)

**Problem.** `print(names)` for a `String...` parameter stopped with "cannot print a value of type [String]", and an expression cannot contain the loop that builds the text.

**Options.** A function in the library source (needs a closure per element type, and a source added to every program that prints); a synthesized function per array type, as for `$joined` and `$contains`.

**Decision.** The second. `$arrayText` is created by `mono` for each array type (`array_text_function`): it builds `[` then the elements separated by `, ` then `]`. An element is shown as `print` shows it inside a tuple: a `String` or a `Character` in double quotes, an `Int`, a `Bool` and an enum without payloads plainly, a tuple or an array through the same conversion, so `[[1, 2], [3]]` and `[(1, "p")]` work. `text_of` converts an array, so `print`, `print` with several items and the elements of a tuple accept it.

**Consequences.** Strings are not escaped (Swift prints `"a\"b"` for `a"b`). An array of optionals, structs, classes, dictionaries or sets cannot be printed yet, and neither can a dictionary or a set itself. The harness is at 21 of 62 with `wildcard_dispatch_on_catch`.

### A protocol that a generic type conforms to is called and cast through a witness table (2026-12-06)

**Problem.** `conditional_conformances_runtime` stores `Y<X>`, a `Dictionary` and a type nested in a generic type in `Any`, casts them with `as? P` and `is P`, and calls a requirement through the result. A dispatch was a chain of class tags over `existential_conformers`, which lists only types without type arguments, so no generic instance could be a case, and a cast to a protocol was rejected.

**Options.** Find every generic instance that is boxed anywhere in the program while monomorphizing, and put the instances in the chain (a fixed point over all functions, and the chain of a function that did not change would depend on the other functions, which the per-function cache cannot express); or let every object say how it conforms, which is what a class descriptor already does for its own methods.

**Decision.** The second. `Signatures::witness_layout` lists the protocols that some generic type conforms to, by declaration or by a conditional extension, and that can be used as a type (no associated types, no `Self` in a requirement, not `Equatable`, `Comparable` or `Error`); each takes one marker slot and one slot per requirement of the protocol and its parents, in name order. A class descriptor has a new slot, `DESC_WITNESS`, that points at a table of that size (the methods moved from slot 3 to 4). `Instantiator::describe` fills the table of every class it describes: for a protocol that the class conforms to, the marker is the address of the drop function, and each requirement is the function that the chain used to call for this type (the method, an instance of a generic method, a protocol extension default, or the `$box<S>.method` thunk for a boxed value, now with the type arguments of a generic `S`). A dispatch on a protocol of the layout becomes a `VCall` whose slot is `WITNESS_CALL` plus the table index, which the code generator reads through the descriptor and the table; any other protocol keeps its chain. `is`, `as?` and `as!` to such a protocol are `InstanceOf` with a negative class operand that the code generator reads as a marker index, and give the same object retagged as the protocol. A generic value or a generic class conforms to the protocol as a value (`boxable`, `is_subclass`).

**Also in this step.** A same-type requirement may name a type that mentions the other parameters; the parameter is left unbound in the signature and `infer_from` resolves it once the others are known, so `extension Dictionary: P where Value == (Key) -> Bool` and `extension Pair: P where B == (A) -> Int` work, and a requirement that mentions the constrained parameter is rejected. `join_extension_names` turns `extension Outer.Inner` into `extension Outer$Inner`. A type nested in an extension whose `where` clause has same-type requirements has the fixed parameters replaced by their types in the tokens of its body, so `Inner` of `extension Outer where T == Int` can use `T?` as `Int?`; this is the only way a nested type sees a parameter of its owner. `Outer.Inner<String>()` is a generic call on the nested type.

**Consequences.** A program in which a generic type conforms to a protocol gets a table in every class descriptor and instantiates every requirement of the protocols that the class conforms to, used or not. The key of a function changes with the layout (the slot numbers and the descriptor contents are in the key). A protocol that no generic type conforms to still uses the chain and still rejects a cast to it. A composition (`P & Q`) is not in the layout, so a generic value cannot be stored in one. Nested types in a generic type without a same-type extension still cannot use the parameters of the owner. The harness is at 22 of 62.


### A cast to a protocol is resolved while monomorphizing, and a primary associated type is only parsed (2026-12-06)

**Problem.** `extended_existential_copying` declares `protocol P1<P1T>`, uses `any P1<Int> & P2<Int>` and `any AnyObject & P1<Int>`, and casts a value of a type parameter with `(v as? P1)?.printValue()` where `P1` has only non-generic conformers.

**Options.** Put every protocol in the witness layout (every descriptor would carry every table); decide the cast in the checker (it cannot, since the source is a type parameter and the conformers of a protocol are known only to `mono`); a deferred node resolved by `mono` like a dispatch.

**Decision.** The third. `TExpr::Conforms { object, protocol }` is what a cast to a protocol checks into. While monomorphizing, the dispatch hook is asked for the method `$conforms`: for a protocol of the witness layout it answers the marker slot and the node becomes the table test, and for any other protocol it answers the class tags of the conformers and the node becomes a comparison of the tag in the object header with each of them (the object is bound once, so it is evaluated once). A source that is not a class reference after substitution is an error of `mono` (`$conforms-nonclass`), so `test(5)` is rejected while `test(Small() as any P1<Int>)` is accepted, since an existential value is a class reference. The checker accepts a class or a type parameter as the source and gives back the same object retagged as the protocol. A protocol may now list primary associated types (`protocol P<T>`, each must be declared with `associatedtype`); the list is checked and dropped, and `P<Int>` as a type, in a composition or after `any`, names the protocol without checking the argument. A protocol with associated types is usable as a type when no requirement mentions them or `Self`, and `AnyObject` is accepted as a member of a composition.

**Consequences.** `P<Int>` and `P<String>` are the same type, so a value that binds the associated type to another type is accepted where Swift rejects it, and a requirement that mentions a primary associated type still cannot be called through the protocol value. A value of a type parameter that holds a struct or an integer cannot be cast to a protocol. Casting to a protocol reads the tag or the descriptor of the object, so it works for every class reference, including a box. The harness is at 23 of 62.

### A protocol value is printed through a tag chain over its conformers (2026-12-15)

**Problem.** `functions` returns `(String, String, String, Number, Number)` and prints it, but a protocol value could not be printed at all, alone or inside a tuple or an array. The text of a value depends on the type it holds, which is known only at run time.

**Options.** Expand the print in `mono` into a tag comparison chain over the conformers, as a requirement call already is; expand it in the checker into `is`/`as?` casts (no new IR, but the conformers would be listed while checking, so adding one would invalidate more functions, and a generic conformer is out of reach); print only protocols that refine `CustomStringConvertible` (does not cover `Number`).

**Decision.** The first. The checker emits `TExpr::Dispatch` with the pseudo requirements `$show` (as `print` shows a value) and `$showElement` (as a tuple or an array shows an element, so a `String` is quoted). `mono` answers them with the chain it uses for a requirement: each conformer calls `$show<T>`, a synthesized function whose body is the ordinary text of `T`, and a boxed conformer goes through a thunk that reads `value`. A tuple literal also takes the element types of the expected tuple type, so `("1", 42)` converts to `(String, Number)`.

**Consequences.** `Any` and `AnyObject` are still not printed, because a generic type can be stored in `Any` and the chain cannot list its instances (the last case would print it wrongly). A protocol that refines `CustomStringConvertible` keeps using `description`. Adding a conformer changes the key of every function that prints a value of that protocol. `functions` passes, so the harness is at 43 of 62.

### An unowned local variable is a local held in an unowned cell (2026-12-15)

**Problem.** `unowned let b = a` and `unowned var b = a` inside a function were rejected, although an `unowned` member and an `unowned` capture already exist.

**Options.** A flag on every local in the typed IR, with the reference counting pass handling it; keep the declaration as the ordinary one and lower the local into the existing `$UnownedCell<T>` (one member declared `unowned`), the way a captured variable becomes a cell.

**Decision.** The second. The parser wraps the declaration in `StmtKind::Unowned` (`unowned` and `unowned(unsafe)` are accepted, and `unowned(unsafe)` behaves as `unowned`); the checker checks the inner declaration, requires an initial value and a class type, and records the local. `capture::lower` turns a recorded local into an `$UnownedCell`, so a read is a read of the unowned member and an assignment is an assignment of it, and the reference counting needs no change.

**Consequences.** An unowned local does not retain, traps when read after its instance is gone, and is released with the other locals. A closure cannot capture it (an error; the capture list `[unowned b]` is the way to capture weakly). `weak` locals, an optional `unowned` and `unowned` on a member of a struct are still rejected, so `rdar108705703` (`unowned(unsafe) var x: AnyObject?` in a struct) still fails and the harness stays at 43 of 62.

### An unowned member of a struct is an unowned slot of its layout, and an optional one counts the payload (2026-12-16)

**Problem.** `unowned var x: AnyObject?` in a struct (`rdar108705703`) was rejected by the parser. Lifting that alone was not enough: copying and releasing a struct counted its class slots from the layout, so an unowned member kept its instance alive.

**Options.** Make the reference counting pass expand struct copies member by member (a larger IR and more code per copy); record in the layout which slots are unowned and let the backend count them. For an optional: treat it as `weak` (reads nil when the instance is gone); count the payload as unowned and trap on a read after the instance is gone, as Swift does.

**Decision.** The second of each. `TStruct` carries a flag per flattened slot, set for the class slots of an unowned member (also those inside an optional or a nested struct), and `retain`/`release` of a struct use `retain_unowned`/`release_unowned` for them. `RetainUnowned`, `LoadUnowned` and `ReleaseUnowned` act on the payload slot when their operand is an optional. A struct's memberwise initializer retains its unowned arguments as unowned, like a class. The parser accepts `unowned(unsafe)` and `unowned(safe)` on a member, both meaning `unowned`. An unowned member may have the type `C` or `C?`.

**Consequences.** `AnyObject` can be printed (a class instance, by its type name; a generic class instance is printed with the name of the last conformer, as a known limit), and printing a protocol value no longer fails when no type conforms to the protocol. Arrays have `startIndex` and `endIndex`. `rdar108705703` passes, so the harness is at 44 of 62. `weak` on a struct member is still rejected.

### A local function keeps its declared parameters beside its binding, and an inout one can only be called (2026-12-16)

**Problem.** A local function is lifted to a closure value, and a function type `(A) -> R` cannot say that a parameter is `inout` or variadic, so both were rejected. `properties` (`func increment(_ x: inout Int)` inside `test()`) needed `inout`.

**Options.** Add `inout` to function types (every value, closure and protocol requirement would see it, and unification and code generation change); or keep the declared parameters of each local function in a table next to its binding, as the labels already were, and support direct calls only.

**Decision.** The second, chosen by the user. `FnCx::local_params` maps the local of a local function to its `ParamSig`s (label, `inout`, variadic) in place of the label table. An `inout` parameter is a cell in the function type (`cell_of(T)`) and in the lifted closure, where the parameter is declared as an inout parameter of the plain type, so `capture::lower` treats it as for a top-level function. A direct call goes through `apply_value`, which completes variadic arguments with `complete_arguments` and passes an `inout` argument through `inout_argument`, so the copy-in and write-back of the inout decision apply. The table follows the binding into the closures that capture the function, into the function itself (recursion) and into hoisted functions.

**Consequences.** Naming a local function with an `inout` parameter as a value (`let h = g`) is an error, and a generic local function with an `inout` or a variadic parameter is rejected. Default values of parameters of local functions are still not supported.

### A requirement called on a protocol that no type conforms to compiles to a trap (2026-12-16)

**Problem.** `var q: P? { didSet { ... } }` with `q?.items[0]` is valid Swift when nothing conforms to `P`, but the build stopped with "no type conforms to the protocol" (the first error of `properties` after local functions).

**Decision.** `dispatch_target` in `mono.rs` returns an empty chain instead of an error, and `dispatch_expr` turns an empty chain into `Then { Zero(ret), [Fatal] }`. No value of the protocol exists, so the call can only be reached through a path that Swift also never runs; the trap is a guard. The code generator, after a `Then` whose statements end the block, continues in a fresh unreachable block so that the surrounding expression still compiles.

**Consequences.** The test that expected the error now expects the build to succeed. `properties` runs and stops at an earlier-recorded limit: an `inout` argument that is a property with observers is written back without running them.

### The write-back of an inout argument is an ordinary assignment (2026-12-16)

**Problem.** `increment(&ds.x)` with `x` observed stored the new value through `update_stmts`, which never runs `willSet` and `didSet`; the inout decision listed it as a limit and `properties` failed on it.

**Decision.** `inout_argument` stores through `assign`, the path of the statement `x = v`, so observers of members, class members and globals run once, after the call, with the value the callee left. An argument that is not a variable, a member, an element or a default entry keeps the earlier message ("only a variable, a member or an element can be changed").

**Consequences.** A `willSet` sees the old value in the property and the new one as `newValue`, as for an assignment. In-place changes such as `append` still do not run observers. The harness had a separate fault, fixed in the same change: a `// CHECK-NEXT:` after code on a line was ignored, which made `properties` fail on a correct output.

### Numeric is a standard protocol that only Int meets, and Any can be printed (2026-12-16)

**Problem.** `issue-85020` stopped at `unknown type 'Numeric'`, and behind it needed `(any Numeric)?`, `any Numeric.Type`, `type(of:)` of both, `"\(instance)"` for an `Any`, and the choice between `init(of: Any.Type)` and `init(of: Any)`.

**Options.** A marker protocol without requirements, like `Hashable` (the constraint exists but `a + b` does not work in the generic body); or a standard protocol with requirements, as `Comparable` has them. Chosen by the user: the second.

**Decision.** `Numeric` is declared in `standard_protocols` with `+`, `-` and `*` over `Self` and cannot be declared again. Only `Int` conforms, as `Comparable` is limited to `Int`, `String` and `Character`: a user type that declares it is an error ("only Int is Numeric yet"), because `Double` and the sized integers do not exist and the operator requirements of a user type would need static operator witnesses. `parameter_operator` gives a type parameter the three operators and `assigned_value` the compound forms; `mono` answers the requirement with the builtin operator. The protocol may be used as a value although its requirements mention `Self`, and `existential_conformers` lists `Int`, `Bool`, `String` and `Character` when they conform without an extension. `Any` is shown like any protocol value: `shows_dynamically` accepts it, and its conformers are the non-generic declared types plus the generic instances that exist when the chain is built (`generic_conformers`, sorted by name), restricted to types that have a text (`Int`, `Bool`, `String`, `Character`, enums and declared structs and classes). In `candidate_score` a parameter that accepts the argument by conversion scores one more than a parameter of type `Any`, so `init(of: Any.Type)` beats `init(of: Any)` for a metatype.

**Consequences.** A requirement cannot be called on an `any Numeric` value (it mentions `Self`). A generic instance that appears only when `mono` instantiates a generic function after the chain was built is missing from it. The message for `+` on an unconstrained type parameter is now "needs the constraint 'Numeric'" (two tests that expected "expected Int" changed). A conformer with no text, such as `String.Index`, is left out of the chain of `Any`.

### ManagedBuffer is a prelude over an array, and isKnownUniquelyReferenced reads the count (2026-12-16)

**Problem.** `generic_ref_counts` stopped at `unknown type 'ManagedBufferPointer'`. The real types allocate their elements after the header, which a dialect without pointers cannot do; the test needs only the creation, `Storage.self` and `isUniqueReference()`.

**Options.** A prelude that models the buffer with an array (chosen by the user), a type with a reference only, or no support.

**Decision.** `managed_prelude.swift` declares `ManagedBuffer<Header, Element>` (a class holding the header as an optional behind a `header` property, `capacity` and an array of elements) and `ManagedBufferPointer<Header, Element>` (a struct with `init(bufferClass:minimumCapacity:makingHeaderWith:)`, `header`, `capacity` and `isUniqueReference()`). `prelude::extras` adds it when the program names either type, as for the other preludes. `isKnownUniquelyReferenced(&x)` is a built-in of `FnCx::unique_reference`: it takes one class instance and compares its reference count slot with one, so `&` writes no cell and adds no reference. Three gaps that the test showed are closed with it: a `typealias` in a struct or an enum is now in the scope that resolves its field and case types (`type_scope`; methods already had it), so `typealias T = Int; var x: Wrap<Int, T>` works; `Arg::trailing` marks the closure written after the parentheses and it fits the last parameter whatever its label (`run(base: 1) { ... }`, `S(start: 2) { ... }`), and a variadic parameter no longer takes it.

**Consequences.** `bufferClass` is checked as a type and then ignored: the buffer is always a `ManagedBuffer`, because `init` through the metatype of a generic class is not supported. There are no element accessors, no tail allocation and no `withUnsafeMutablePointer...`. A trailing closure fills only the last parameter, not an earlier one that Swift's forward scan would pick when later parameters have defaults.

### Overloads are told apart by bounds, and scored on the values that line up with their parameters (2026-12-16)

**Problem.** `generics` declares `foo1<T: P1>`, `foo1<T: P2>` and `foo1<T: P3>`, which was "duplicate function 'foo1(_:T)'", and `multiple_varargs` overloads `foo(a: Int..., ...)` with `foo(a: [Int], ...)`, which was "ambiguous use of 'foo'".

**Decision.** `disambiguate_overloads` appends the bounds of the type parameters (`[T:P1]`) to the name of a top-level function whose name and parameter shape another function shares. `Cand` carries the bounds of its signature. `candidate_score` drops a candidate whose bound does not hold for the type arguments that the arguments fix, and adds to the score the number of protocols in the closure of its bounds (weight 64 below the type score), so `pick(S3())` prefers `T: P3` to `T: P2` and `both(S3(), S3())` prefers `P3, P3` to `P3, P1`. `aligned_values` completes the arguments of a candidate that has a variadic or defaulted parameter (`complete_arguments`) and scores one value per parameter: the checked argument, a zero of the parameter type for a default or for variadic values of the element type, and nothing for an array passed to a variadic parameter. `overload_call` falls back to the candidates that match by labels when none has as many parameters as there are arguments, and checks the arguments of the chosen candidate again through its parameters when the counts differ.

**Consequences.** `f(1)` with `f(_: Int, b: Int = 1)` and `f(_: String, b: Int = 1)` picks the first, as Swift does; the unit test that expected a rejection now expects this. Overloads of methods and initializers are still ranked by the earlier rules and carry no bounds in `Cand`. `multiple_varargs` passes. `generics` now stops at `'S' does not define the associated type 'SubSequence'`.

### A concrete type names its associated types, and a class bound builds a value (2026-12-16)

**Problem.** `generics` stopped at "'S' does not define the associated type 'SubSequence'" for `associatedtype SubSequence = MySlice<Self>`, then at `S.SubSequence()` and `S.SubSequence.self`, then at `T()` for `func parse<T: Base>() -> T` with `required init()` in `Base`.

**Decision.** A default of an associated type replaces `Self` at any depth (`replacing_self`), not only when the default is `Self` alone. `Signatures::member_type(ty, name)`, the lookup that `assoc_binding` did by id, finds a typealias, an inferred or defaulted associated type or a generic parameter of a concrete type by name; `resolve_type` uses it for a dotted name whose head resolves to a type (`Shelf.Item`, `Pair<Int>.Item`, whose arguments belong to the head). In an expression, `member_type_target` turns `Shelf.Item(...)` into a call of the struct or class that the name stands for, with that type as the expected type. For `T()` on a type parameter bounded by a class, `class_bound_init` picks an initializer of the bound class by its labels and emits the witness `TExpr::Witness` with the class as the protocol and the initializer's shape as the requirement; `mono` answers it with the initializer of the same shape of the type that the parameter is bound to, so `parse<D1>()` runs the `init()` of `D1`.

**Consequences.** `required` is not checked: any initializer of the bound class can be called through the parameter, and a subclass that lacks the same shape fails when the program is monomorphized, not where it is declared. `Type.Name(...)` accepts only an associated type or alias that stands for a struct or a class, not an enum. `generics` passes.

### The setter and the modify accessor of a protocol extension are found like its getter (2026-12-16)

**Problem.** `lifetime_nonmutating_address_only` declares `var someProperty: SomeStruct { nonmutating set { ... } get { ... } }` in an extension of a protocol and writes `c.someProperty.x = 32` on a class instance. The getter of a protocol extension was already found as an extension method, so a read worked, but `c.someProperty = v` was "cannot assign to 'someProperty': it is a get-only property" and the write through a part was "'SomeClass' has no member 'someProperty'".

**Decision.** `computed_assign` looks for `$set_` and `$modify_` first on the type and then, through `extension_method`, in the protocols that the type conforms to, as it does for `$get_`. `computed_kind`, which decides whether a path goes through a computed property, takes the getter of an extension the same way. The write through a part then reads the property, changes the copy and calls the setter, which is the existing write-back for computed properties.

**Consequences.** The order is as in Swift for a `nonmutating` setter on a class: the getter prints, the part is changed, the setter prints, and the instance is released at the end of the function. `lifetime_nonmutating_address_only` passes. A property that a protocol extension declares for a struct that conforms (a mutating setter on a variable) takes the same path and is not covered by a test of its own.
