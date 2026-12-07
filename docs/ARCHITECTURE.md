# Architecture Overview

This document gives agents and new contributors a fast, accurate picture of apus. Update it as the codebase evolves.

apus compiles a Swift subset (a dialect, not Swift) to a native macOS arm64 executable. Its goal is a fast edit-and-rebuild loop: after editing one function, only that function is recompiled.

The unit of incremental work is the **item**: a top-level `func`, `struct`, `class` or `enum`, or a method or initializer of a type, which `items` splits out of its type body. Everything is organized so that an item can be hashed, parsed, checked and compiled without looking at the bodies of other items.

## 1. Project Structure

```text
apus/
├── src/            # The compiler library and the command line (src/main.rs)
│   ├── lexer.rs, prelude.rs, items.rs, ast.rs, parser.rs      # Front end
│   ├── types.rs, sigs.rs, check.rs, mono.rs, init_check.rs    # Type system and checking
│   ├── tir.rs, codegen.rs, key.rs, link.rs                    # Typed IR, code generation, linking
│   ├── entry.rs, cache.rs, stamp.rs, memo.rs                  # Persistent incremental state
│   ├── driver.rs, limits.rs                                   # Stage wiring, resource limits
│   └── *_prelude.swift                                        # Library members written in the dialect
├── tests/          # End-to-end suite (tests/e2e/<theme>.rs), cli.rs, incremental.rs
├── bench/          # Generated 1000-function benchmark, swiftc comparison, Swift test-suite runner
├── examples/       # Stage-level benchmarks (front_bench, phase_bench)
├── docs/           # ARCHITECTURE.md, todo.md (milestones, open decisions, decisions)
└── justfile        # Developer commands
```

### Module layout

A layer is a module, and a layer that outgrows one file becomes `<layer>.rs` plus a `<layer>/` directory (the same shape as `codegen.rs` and `codegen/table.rs`). The parent file keeps the layer's types and public API and re-exports what callers used to import, so splitting a layer never changes a `use` outside it. A file stays between 500 and 1000 lines where the code allows.

- Behavior that belongs to one type is split by responsibility into several `impl` blocks, one per submodule: `FnCx` in `check/`, `Signatures` in `sigs/`, `Parser` in `parser/` and `Emitter` in `codegen/`. A submodule sees the private fields of its parent, and a method called from a sibling module is `pub(super)`.
- Free functions are grouped by concern in the same way: `items/` (operator renaming, nested type hoisting, members, statics, subscripts, accessors), `check/` (synthesized functions such as equality, hashing and the higher-order members) and `ast/` and `tir/` (declarations, statements, expressions, operation tables, rewriter).
- Unit tests sit in `<layer>/tests.rs` or `<layer>/tests/<theme>.rs`, and the end-to-end suite is `tests/e2e/<theme>.rs` with the shared helpers in `tests/e2e/main.rs`.
- The layer rule is unchanged: modules of one layer may depend on each other freely, and no module depends on a later layer.

## 2. High-Level System Diagram

```text
source → lexer → items → parser → check → mono → codegen → link → driver
                                           ↑
                                  cache (function entries)
```

All stages exist. `codegen` is split into `compile_function`, which turns one typed function into a cacheable entry, and `assemble`, which builds the object file from entries. See `todo.md` for what is planned.

## 3. Core Components

### 3.1. Front End

**`lexer`** turns source text into tokens. Comments and whitespace produce no tokens, but every token remembers its line. The parser relies on lines to decide where statements end.

**`prelude`** looks at the tokens of a program and, when it uses a word of the library (`lazy`, `prefix`, `dropFirst`, `reversed` ...), returns Swift source for the library members (`array_prelude.swift`, `lazy_prelude.swift`). The driver appends it to the program text and lexes the result again, so the library is split, hashed, checked and cached like user code.

**`items`** splits the token stream into top-level items, takes the methods and initializers out of each type body as items of their own, and computes a content hash for each. It is the only stage that sees the whole file; later stages receive one item at a time.

**`ast` and `parser`** define the syntax tree and parse a single item into it. The parser never looks at tokens outside the item it was given. Every statement and expression remembers its line.

### 3.2. Type System and Checking

**`types`, `sigs` and `check`** hold the type system and the checker. `Signatures` (in `sigs`) is built once from the declarations of all items; it also interns the instances of generic structs and enums, so it grows while functions are checked. `check_func` checks one function using only that function's body and the signatures, and produces typed IR. A generic function is checked once with opaque type parameters (`Ty::Param`), and calls to generic functions record their `type_args`. The only whole-program information a function body can see is a signature, never another body.

**`mono`** turns calls with concrete type arguments into instances: it substitutes the types of the generic function's typed IR, names the instance `name<Type,...>`, and does the same for the calls inside it, one instance per name. An instance is an ordinary typed function from then on.

**`init_check`** decides, from the syntax of an initializer and the names of the type's members, methods and the initializer's parameters, whether it sets every member before using `self`, with or without writing `self.`.

**`tir`** is the typed IR that `check` produces and `codegen` consumes. Every expression carries its type, so `codegen` never infers anything.

### 3.3. Code Generation and Linking

**`codegen`** turns typed IR into a Mach-O object through Cranelift, with no optimization. `compile_function` is a pure function of one typed function and the struct layouts. It returns a `FuncEntry` (machine code, relocations that name their targets by symbol, and the string literals it uses) without touching any shared state, so entries can be cached and compiled in parallel. `assemble` defines the entries in one object file and emits the C `main` that calls the program's `main`.

**`link`** runs the system linker on the object file: `ld` called directly against a generated stub of `libSystem` that lists only the libc functions the object imports, then against the real `libSystem` with the SDK location cached, then `cc`.

### 3.4. Incremental State

**`key`** computes the cache key of a function: a stable hash of its typed IR, with struct types encoded by their field types rather than by declaration order, plus a stamp identifying the compiler.

**`entry`, `cache` and `stamp`** hold the persistent state under `.apus-cache/` next to the output. `entry` serializes one function. `cache` keeps entries in one pack file and saves only the entries the latest build used, so the cache never outgrows the program. `stamp` records the last build (source hash, object hash and the output file's size and modification time) so an unchanged build can stop immediately.

**`memo`** stores, next to the cache, which function keys each item hash produced in the last successful build (its own entry and the generic instances it needs) and the signature digest it was built under. The driver trusts it only while the compiler stamp and the digest match, and then skips parsing and checking of functions it still knows.

### 3.5. Driver

**`driver`** wires the stages together and reports errors with their line. `src/main.rs` is the command line on top of it.

### 3.6. Invariants

- An item's hash depends only on its normalized tokens. Whitespace, comments and line shifts never change it, except that a `?` with whitespace on both sides is a different token (the ternary mark) from one without.
- Hashes are persisted, so the hash function must be deterministic across runs and Rust versions.
- The parser is stateless across items. Parsing item A never depends on item B.
- Checking a function depends only on its own body and on signatures.
- Syntax nodes compare by shape; their lines are metadata and do not affect equality.
- Layers depend only on earlier layers. Nothing points backwards.
- Struct fields are private. Data is read through methods; behavior lives on the type that owns the data. Fields of enum variants are public because pattern matching is the interface of a sum type.
- A generic function is an exception to the callee-body rule below: its whole text is part of the signature digest, so editing it rechecks every function. Its instances are still recompiled only when their typed IR changes.
- A cache key depends only on a function's typed IR and the layouts of the structs it uses. Editing a callee's body therefore never invalidates its callers; changing a callee's signature does, because the caller's typed IR changes.
- Compilation of a function is deterministic and independent of other functions, so parallel and sequential builds produce identical entries.
- Cache files are untrusted input: a corrupt or truncated file is ignored, never trusted partially.
- An enum without payloads is a 64-bit integer holding the case index. An enum whose cases carry values is a struct of one tag slot and as many 8-byte slots as its widest case, so it is copied and passed like a struct. `switch` has no typed IR node of its own: `check` lowers it to a temporary local and a chain of `if` statements, with payload bindings as `let` statements at the start of each case.
- Integer arithmetic traps on overflow and on division by zero, as Swift does.
- A struct is a value. It lives in memory as one 8-byte slot per field, and an expression of struct type evaluates to the address of its storage. A struct is copied at `let` and assignment. A parameter is passed as a pointer and is immutable, so the callee never changes the caller's value. A result is written to memory supplied by the caller.
- A class is a heap block of one 8-byte slot per member behind a 64-bit pointer (`Ty::Class`). It is copied, passed and returned as a scalar, `TExpr::New` allocates it with `malloc`, and nothing frees it. Members are read and assigned through the pointer, so a copy of the reference shares the instance.
- A method is the function `Type.method` with `self` as its first parameter, an initializer is `Type.init` returning the type, and a call through a value is lowered by `check` to a plain call. A `mutating` method receives the address of the caller's variable. An initializer starts from a zero-filled `self` and `init_check` guarantees that no zero is observed.
- A member's hash includes its owner, and the signature digest includes its header but not its body, except for the members of a generic type: those are generic functions over the type's parameters, so their whole text is part of the digest and `mono` instantiates them per type argument.

### 3.7. Cross-Cutting Concerns

**Dialect.** Statements end at a newline, `;` or `}`. A binary operator must stay on the same line as its left operand, and so must the `?` of a ternary, whose mark is a `?` with whitespace on both sides (any other `?` is an optional type or an optional chain). The entry point is `func main()`. Type inference flows from an initializer only; there are no overloads, and integer literals are always `Int`. Argument labels must match the declaration exactly.

**Errors.** Every stage returns a `Result` whose error carries the line of the offending token or node.

**Performance.** The reference point is `swiftc -Onone`. On the generated 1000-function program in `bench/`, apus builds in about 85 ms against 2.4 s. Of that, about 8 ms is parsing, 9 ms is checking, 12 ms is Cranelift code generation (in parallel) and 30 to 45 ms is linking through `ld`. Rebuilding after one edited function takes about 75 ms, of which the link is the largest part (see the decision on rebuild cost in `todo.md`). Each stage must justify its cost against these numbers.

## 4. Data Stores

- **Name**: `.apus-cache/` next to the output
- **Type**: Local files (no database)
- **Purpose**: Keep compiled functions and build records between runs so that an unchanged function is never compiled again
- **Key files**: the entry pack file (`cache`), the last-build stamp (`stamp`), the item-hash to function-key memo (`memo`). Their semantics are described in 3.4.

## 5. External Integrations / APIs

- **Cranelift**: machine code generation for `codegen`. Integrated as a Rust library.
- **System linker (`ld`, `cc`) and `libSystem`**: produce the final executable in `link`. Invoked as subprocesses against the SDK of the host.

## 6. Deployment & Infrastructure

- **Target**: native macOS arm64 executables only. apus is a command line tool built with Cargo; it has no hosted runtime.
- **CI/CD**: GitHub Actions (`.github/workflows/ci.yml`) on `macos-latest` runs `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-targets` and the coverage gate. A `gate` job fails the workflow if any required job fails.
- **Monitoring and logging**: not applicable.

## 7. Security Considerations

- **Untrusted input**: cache files are treated as untrusted. A corrupt or truncated file is ignored, never trusted partially.
- **Resource limits**: `limits.rs` bounds nesting and recursion depth, and runs the compiler on a thread with a large stack.
- **Compiled programs**: classes are allocated with `malloc` and never freed.
- **Authentication, authorization and encryption**: not applicable.

## 8. Development & Testing Environment

- **Local setup**: `just setup` installs the pre-commit hooks and builds. The toolchain is pinned in `rust-toolchain.toml`. See `CONTRIBUTING.md`.
- **Testing**: `just test` runs unit tests and the end-to-end suite. `just swift-tests` runs the Swift test suite against a recorded baseline (`bench/swift_tests_passing.txt`).
- **Coverage**: `just coverage` requires at least 80% of lines and 90% of functions.
- **Code quality**: `cargo fmt` and `cargo clippy -D warnings`. `just verify` runs everything CI runs.
- **Benchmarks**: `just bench-front` and `just bench-vs-swiftc`.

## 9. Future Considerations / Roadmap

Milestones, open decisions and dated decisions live in `todo.md`. This document describes only what is currently true.

## 10. Project Identification

| Item | Detail |
| --- | --- |
| **Project name** | apus |
| **Repository** | <https://github.com/connect0459/apus> |
| **Language** | Rust (edition 2024) |
| **Last updated** | 2026-12-07 |
| **Maintainer** | [connect0459](https://github.com/connect0459) |

## 11. Glossary / Acronyms

| Term | Description |
| --- | --- |
| **Item** | The unit of incremental work: a top-level `func`, `struct`, `class` or `enum`, or a method or initializer of a type |
| **Typed IR (`tir`)** | The intermediate representation produced by `check`, in which every expression carries its type |
| **Signature digest** | A hash of every item's declaration header, used to decide whether unchanged items can skip parsing and checking |
| **Monomorphization (`mono`)** | Turning a generic function and concrete type arguments into an ordinary typed function, one per instance name |
| **Function entry (`FuncEntry`)** | The cacheable output of compiling one function: machine code, symbolic relocations and string literals |
| **Cranelift** | The code generator library behind `codegen` |
| **Dialect** | The Swift subset apus accepts, which differs from Swift in places |
