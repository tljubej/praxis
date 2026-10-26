# Praxis Programming Language

## Technical Design and Implementation Plan

**Status:** Draft implementation contract  
**Version:** 0.3  
**Date:** 2026-07-23  
**Primary implementation language:** Rust  
**Execution model:** Cranelift JIT  
**Editor target:** VS Code through the Language Server Protocol

---

## 1. Executive summary

Praxis is a small, statically typed, garbage-collected programming language designed specifically for Advent of Code-style puzzle solving. It favors rapid iteration, concise data manipulation, practical parsing, strong diagnostics, and interactive crash inspection over systems-programming concerns.

The language is procedural and expression-oriented. It supports functions, closures, records, enums, pattern matching, mutable local state, and functional collection pipelines. Every runtime value, including integers and booleans, is a garbage-collected object referenced through the uniform `GcRef` representation. Type inference should remove nearly all annotations from normal puzzle solutions. There is no ownership system, no lifetime syntax, no user-visible trait system, no user-defined operator overloading, and no manual memory management.

Praxis runs through a low-latency JIT pipeline:

```text
source -> parse -> resolve -> infer -> typed IR -> lower -> Cranelift -> execute
```

It does not produce standalone binaries. The compiler and runtime live in one Rust executable. Standard collections reuse Rust implementations behind a stable runtime ABI. Generated code treats collection objects as opaque garbage-collected references and calls Rust runtime wrappers for operations such as vector growth, hash-map insertion, sorting, and formatting.

Input parsing is a first-class language feature. `read PARSER` is an ordinary expression that lazily reads the process input into an immutable source buffer, applies a compile-time parser expression to the entire buffer, and returns the inferred typed value. Parser structure is written outside backtick templates, where whitespace is insignificant. Literal input syntax is written inside backticks, where punctuation and whitespace describe the input and typed captures extract values.

```praxis
var segments = read lines(`{x1:int},{y1:int} -> {x2:int},{y2:int}`)
```

Because `read` is an expression, its result may be bound with `var`, passed directly to a function, or used in another expression.

Runtime failures are not handled manually. Bounds errors, parse mismatches, missing keys, overflow, failed assertions, and explicit panics stop normal execution and enter an interactive crash REPL. The user can inspect the stack, select frames, print local variables, evaluate expressions against captured state, edit the program, and reload it with the same input.

The project also includes a language server and a minimal VS Code extension. The language server reuses the compiler front end and provides diagnostics, completion, method suggestions, hover types, signature help, go-to-definition, references, rename, semantic highlighting, and input-parser assistance.

---

## 2. Goals and non-goals

### 2.1 Goals

Praxis must:

- Make common Advent of Code input formats concise and obvious to parse.
- Type-check programs before execution.
- Infer local, function, closure, record, collection, and parser-result types aggressively.
- Make procedural loops and functional pipelines equally natural.
- Provide strong built-in collections, grids, counters, queues, heaps, and graph algorithms.
- JIT compile quickly enough that the edit-run cycle feels immediate.
- Reuse Rust standard-library collection implementations where practical.
- Report source-oriented errors with exact input and program locations.
- Enter an interactive debugger after runtime failure in terminal sessions.
- Provide a useful VS Code editing experience from an early project stage.
- Keep language semantics small enough for a single implementation team or coding agent to complete incrementally.

### 2.2 Non-goals

Praxis is not intended to provide:

- Standalone executable generation.
- A stable C or Rust foreign-function interface for user programs.
- Ownership, borrowing, or lifetime annotations.
- Manual memory management.
- User-defined traits, interfaces, protocols, or type classes.
- User-defined operator overloads.
- Exceptions or recoverable parse errors.
- Async programming, threads, or concurrency in the first release.
- Macros or general compile-time metaprogramming.
- A package registry in the first release.
- ABI stability across compiler versions.
- Systems-programming performance or memory predictability.
- Arbitrary user extension of iteration, hashing, formatting, parsing, or ordering.

### 2.3 Design priority order

When two goals conflict, use this order:

1. Correctness and diagnostics.
2. Input ergonomics.
3. Edit-run-debug speed.
4. Language simplicity.
5. Runtime performance.
6. Implementation cleverness.

---

## 3. User experience

### 3.1 Command-line workflow

```text
praxis run day05.px < input.txt
praxis run day05.px --input input.txt
praxis check day05.px
praxis lsp
```

`run` parses, type-checks, JIT-compiles, and invokes the generated program entry point.

`check` runs the front end without executing code.

There is no `watch` and no general `repl` command. The crash debugger's `reload` is the edit-and-rerun loop — it keeps the input buffer and recompiles from disk — and its prompt is the only REPL.

`lsp` starts the language server over standard input and standard output.

### 3.2 Source files

Use `.px` as the source extension.

A single file is the normal program unit. Top-level statements are wrapped in a generated entry function.

```praxis
var numbers = read lines(int)

out(numbers.sum())
```

### 3.3 Complete representative program

```praxis
var segments = read lines(`{x1:int},{y1:int} -> {x2:int},{y2:int}`)

fn overlaps(segments, diagonals) {
    var counts = Counter[(Int, Int)]()

    for segment in segments {
        var dx = sign(segment.x2 - segment.x1)
        var dy = sign(segment.y2 - segment.y1)

        if !diagonals && dx != 0 && dy != 0 {
            continue
        }

        var distance = max(
            abs(segment.x2 - segment.x1),
            abs(segment.y2 - segment.y1),
        )

        for step in 0..=distance {
            var point = (
                segment.x1 + dx * step,
                segment.y1 + dy * step,
            )
            counts[point] += 1
        }
    }

    counts.values().count(|n| n >= 2)
}

out(overlaps(segments, false))
out(overlaps(segments, true))
```

---

## 4. Language surface

### 4.1 Lexical conventions

- UTF-8 source files.
- Unicode identifiers are allowed, but ASCII identifiers are recommended.
- `//` starts a line comment.
- `/* ... */` is a nestable block comment.
- Statements are separated by newlines or semicolons.
- Semicolons are optional except when two statements share one line.
- Braces delimit ordinary language blocks.
- Backticks delimit literal parser templates inside parser expressions.

### 4.2 Bindings, reassignment, and shadowing

Every binding stores a `GcRef`, but bindings still have static source-language types.

`var` is the language's one binding form (ADR-125). It introduces a name, and that
name may be reassigned to another value of the same inferred static type:

```praxis
var score = 0
score += 10
score = 25
```

There is **no immutable binding**. A function parameter, a `for` loop's variable and
a name a pattern introduces are all bindings in exactly this sense, and all of them
may be assigned:

```praxis
fn clamp_low(n) {
    if n < 0 { n = 0 }
    n
}
```

This is invalid because reassignment does not change a binding's type:

```praxis
var score = 0
score = "high" // error: expected Int, found Text
```

Rebinding the *name* and mutating the *object* remain separate things:

```praxis
var values = Vec[Int]()
values.push(42)
```

The reference stored in `values` is unchanged by the `push`; the referenced vector is
what is mutated. `values[0] = 7` and `p.x = 7` are likewise writes to an object, not
to the binding.

#### Rust-style shadowing

A later `var` declaration may shadow an earlier binding with the same name in the same
lexical scope. The new binding is a distinct symbol and may have a different type:

```praxis
var a = 4
var a = "Foo"
out(a) // Text
```

This is not reassignment. The compiler allocates a new binding and gives it a new
symbol ID. Name lookup after the declaration resolves to the new binding.

The initializer of a shadowing declaration is resolved before the new binding enters
scope, matching Rust behavior:

```praxis
var a = 4
var a = a + 1 // the right-hand a is the previous Int binding
```

Closures created before a shadowing declaration retain the binding they originally
captured:

```praxis
var a = 4
var show_old = || out(a)
var a = "Foo"
show_old() // prints 4
```

Shadowing and assignment therefore serve different purposes:

- `var name = ...` followed by another `var name = ...` creates a new binding and may change type.
- `name = ...` updates the existing binding and must preserve its type.
- A captured binding that something reassigns is represented by a GC-managed cell so closures observe later reassignment. One nothing reassigns is copied into the closure's environment, which is why the distinction is the compiler's to make and not the programmer's.
- Passing an argument copies its `GcRef`. Mutating the referenced object is shared; rebinding a local variable never rebinds the caller's variable.

### 4.3 Built-in scalar types and uniform object representation

All runtime language values are GC-managed objects. Variables, fields, tuple elements, enum payloads, function arguments, return values, closure captures, and collection elements are represented uniformly as `GcRef`.

| Type | Runtime payload | Notes |
|---|---|---|
| `Bool` | boolean payload | `true` and `false` may be immortal singleton objects |
| `Int` | signed 64-bit payload | default integer type |
| `UInt` | unsigned 64-bit payload | explicit use only |
| `Float` | IEEE 754 binary64 payload | puzzle convenience |
| `Byte` | unsigned 8-bit payload | byte-oriented input |
| `Char` | Unicode scalar payload | validated scalar value |
| `Text` | immutable UTF-8 payload or source-slice metadata | always referenced through `GcRef`; `+` concatenates (§4.13) |
| `Unit` | no user payload | may be one immortal singleton object |
| `Never` | no runtime value | diverging control flow |

The implementation may temporarily load scalar payloads into machine registers while evaluating an operation, but no language-visible storage location contains an unboxed scalar. An arithmetic result becomes a `GcRef` before it can be stored, passed, returned, captured, or inspected by the debugger.

This uniform model is normative even if later optimizations intern small integers, use tagged pointers, or eliminate allocations through escape analysis. Such optimizations must preserve reference and aliasing semantics.

The first implementation may omit `UInt` and `Float` until the integer pipeline is stable, but their reserved type names should not be reused.

### 4.4 Composite types

```text
(Int, Int)
Vec[Int]
Set[Text]
Map[Text, Int]
Option[(Int, Int)]
Grid[Char]
```

There is no user-written generic constraint syntax. Generic-looking collection types are built-in type constructors understood by the compiler.

### 4.5 Records

```praxis
struct Point {
    x: Int
    y: Int
}

var p = Point { x: 3, y: 4 }
```

Field punning is supported:

```praxis
var p = Point { x, y }
```

**A field is an assignable place**, in every spelling an assignment has:

```praxis
struct Point { x: Int, y: Int }
var p = Point { x: 3, y: 4 }
p.x = 5
p.y += 1
```

The binding is not what is written — the *object* is — so the receiver need not be
reassigned anywhere, exactly as `var values = Vec[Int]()` followed by `values.push(42)` is
(§4.2), and every reference to that record observes the write. A compound
operator reads and writes one place: `nodes(i).count += 1` evaluates `nodes(i)`
once.

`min=` and `max=` are among the spellings, and mean here what they mean in §6.2:
keep the better of the place and the candidate. "An absent entry accepts the
first value" is the `Map` clause and has nothing to apply to — a field is always
present — so what a field's update needs is only that its type satisfies
`SupportsOrd` (§5.4).

Parser templates can generate anonymous structural records without requiring a declaration.

### 4.6 Enums

```praxis
enum Tile {
    Empty
    Wall
    Number(Int)
    Portal(Text)
}
```

Pattern matches are exhaustive:

```praxis
var cost = match tile {
    Empty => 1
    Wall => panic("wall has no traversal cost")
    Number(n) => n
    Portal(_) => 0
}
```

An arm may carry a guard, `pattern if condition => body` (ADR-176): a `Bool`
tried after the pattern matches, with its bindings in scope, and a false guard
sends the value on to the next arm. A guarded arm covers nothing — it never makes
a match exhaustive and never makes a later arm unreachable — because what it
claims depends on a condition the coverage check cannot evaluate. A negative
integer literal, `-1`, is a pattern too (ADR-177).

### 4.7 Option and absence

`Option[T]` represents normal domain-level absence. It is not an error channel.

```praxis
match map.get(key) {
    Some(value) => use(value)
    None => use_default()
}
```

Indexing a missing map key faults instead of returning an option:

```praxis
var value = map[key]
```

The user chooses between explicit absence with `.get` and assertion-like access with indexing.

### 4.8 No user-visible traits

The language does not contain `trait`, `impl`, `interface`, `where`, or equivalent syntax.

The compiler owns closed tables describing which built-in shapes support:

- Equality.
- Structural hashing.
- Total or partial ordering.
- Formatting.
- Iteration.
- Numeric operations.
- Collection methods.

Records, tuples, and enums automatically support structural operations when their fields support those operations. Users never derive or implement them.

The implementation may internally use capability constraints during inference. They must not appear in source syntax or ordinary diagnostics.

### 4.9 Functions

```praxis
fn manhattan(a, b) {
    abs(a.x - b.x) + abs(a.y - b.y)
}
```

The last expression is returned. Explicit `return` is supported.

The compiler infers parameter and return types from use where possible. Recursive functions require enough annotation to break inference cycles.

```praxis
fn factorial(n: Int) -> Int {
    if n <= 1 { 1 } else { n * factorial(n - 1) }
}
```

**A name has exactly one signature** (ADR-089). There is no arity-based
overloading, no optional or default parameters, and no named arguments — a call
with the wrong number of arguments is `Y024`, which names the counts. The
labelled and optional arguments in §7.5 (`skip:`, `fill:`, `ragged`, variadic
`block`) belong to the parser-expression grammar and are not ordinary calls; §7.5
says so, and that boundary is what this rule keeps.

Where another language would overload, Praxis uses a second name. §6.3 already
does: `min`/`min_by`, `max`/`max_by`, `find`/`position`.

### 4.10 Closures

```praxis
var offset = 10
var adjusted = values.map(|x| x + offset)
```

Closures capture values automatically. Mutable captures use GC-managed environment cells. There are no move closures, borrow captures, or lifetime rules.

### 4.11 Control flow

Supported constructs:

- `if` and `else` expressions.
- `match` expressions.
- `for` loops over built-in iterable shapes — the ten collections of §6.1 and
  `Text`, which yields the `Char`s §4.13's subscript answers (ADR-099).
- `while` loops.
- `loop` for explicit infinite loops.
- `break`, optionally with a value in expression loops.
- `continue`.
- `return`.

Blocks are expressions.

### 4.12 Numeric behavior

Integer arithmetic is checked by default. Overflow faults and enters the crash debugger.

Explicit alternatives:

```praxis
a.wrapping_add(b)
a.saturating_add(b)
a.checked_add(b) // returns Option[Int]
a.wrapping_sub(b)
a.checked_mul(b) // returns Option[Int]
```

**The family is three modes — `wrapping_`, `saturating_`, `checked_` — over the
three operators that overflow without a divisor: `add`, `sub` and `mul`.** Nine
rows. `checked_*` answers a real `Option[Int]` (§4.7), so a miss is matched, not
sentinelled.

There is **no `_div` or `_rem` form**: "Division by zero always faults" below is
that closure, and a `checked_div` answering `None` for a zero divisor would
contradict it. Division's one overflowing case, `Int::MIN / -1`, is guardable by
two comparisons that cannot themselves fault. There is **no `_neg` or `_abs`
form** either — `0.wrapping_sub(x)` and `0.checked_sub(x)` already spell them.

`wrapping_mul` is the row a program reaches for on purpose: a hash or a
random-number step multiplies modulo 2⁶⁴ by design (REP-46).

**Bits and powers are methods, not operators** (ADR-169, ADR-170).
`bit_and`, `bit_or` and `bit_xor` read an `Int` as its 64-bit two's-complement
word and cannot fault. `shl(n)` drops the bits that pass bit 63, `shr(n)` copies
the sign bit in, and both fault `IntOverflow` on a count outside `0..=63`.
`rem_euclid(m)` is the remainder in `0..|m|` and faults only on a zero modulus.
`pow(e)` is checked like `*`, and a negative exponent faults `NoAnswer`.

Division by zero always faults.

#### Float behavior

`Float` is IEEE-754 binary64 (§4.3). Float literals (`3.14`, `1e10`) and Int
literals (`42`) are typed strictly by their syntax: a Float operand makes the
operation Float, an Int operand makes it Int. There is **no implicit widening**;
mixing the two is a type error. Cross-type conversion is explicit:

```praxis
var f: Float = 5.to_float()    // Int -> Float (always exact)
var n: Int   = 3.9.to_int()    // Float -> Int, truncates toward zero
```

Float arithmetic **never faults** — per IEEE-754, `1.0 / 0.0` is `inf`,
`-1.0 / 0.0` is `-inf`, and `0.0 / 0.0` is `NaN`. Comparison uses IEEE-754
ordering, so `NaN` compares unequal to everything (including itself): `NaN ==
NaN` is `false`, `NaN < x` is `false`.

The sole faulting Float operation is the narrowing `Float.to_int()`: it faults
(`FloatToInt`) on `NaN`, `±infinity`, or a finite value outside the signed
64-bit range — these have no exact `Int` representation. (Integer division by
zero faults; float division by zero does not.)

`out()` and `to_text()` format finite values in the shortest form that reads
back as **the same `Float`** — so a whole-numbered value keeps a fractional
part: `1.0` prints `1.0`, not `1`, and `1e10` prints `10000000000.0`. `42` is an
`Int` literal and the two types never mix, so a `Float` printed as `42` would
not read back as a `Float` at all, and a `Vec[Float]` would print exactly like a
`Vec[Int]`. The special values are `inf`, `-inf`, `NaN` (ADR-083). The stdlib Float methods
are `abs`, `sqrt`, `floor`, `ceil`, `round`, `sign`, `to_int`, `to_text`,
`is_nan`, `is_infinite`, `min(other)`, `max(other)`; `pi()` and `e()` are
prelude free functions. `%` (remainder) is not defined for floats.

**`-0.0` is a value, and unary `-` on a `Float` is IEEE-754 `negate`** — the
sign bit flipped, nothing else — not a subtraction from zero. `0.0 - x` is not
that negation, because `0.0 - 0.0` is `+0.0`; that was REP-50.

The two zeros are **one value to a container and two to a bit pattern**, and the
distinction is worth stating because it is easy to get backwards:

- `==` cannot see the difference. IEEE-754 says `-0.0 == 0.0`, and `FLOAT.equals`
  agrees.
- **A container treats them as one key.** ADR-045 decided exactly this: its
  `compare` callback "treats `-0.0` and `+0.0` as equal", and `f64::total_cmp`
  was *rejected* for splitting them. So `m[-0.0] = 1` followed by `m[0.0] = 2`
  leaves a map of length one.
- The **rendering** rule above still requires `-0.0` to print as `-0.0`, because
  the rendered form must read back as the same `Float` — and `-0.0` and `0.0` are
  different `Float`s even though they compare equal.
- `1.0 / x` is the observation that tells them apart: `-inf` against `inf`.

See ADR-037 for the implementation: floats ride the uniform `i64` scalar channel
as their bit pattern, bit-casting to `f64` at arithmetic/comparison points.

### 4.13 Text behavior

**`+` on two `Text`s is concatenation** (ADR-085), and the result is a new
immutable `Text` — §4.3 makes `Text` immutable, so neither operand is touched.

```praxis
var a = "asd"
var b = "qwe"
var c = a + b        // "asdqwe"

var s = ""
s += "one "          // `s = s + "one "`, the same operator
s += "two"
```

This is §4.12's rule with a third type in it, not a second rule: **a `Text`
operand makes the operation `Text`**, exactly as a `Float` operand makes it
`Float`. So the mixed forms are type errors and not coercions:

```praxis
var bad = "count: " + 3    // error: expected Text, found Int
```

There is **no implicit conversion to `Text`**. A language whose `+` stringifies
its other operand has no error left to report there, and what an expression
means starts depending on its neighbours.

**`+` is the only operator defined for `Text`.** `-`, `*`, `/` and `%` report
`Y016` — the code §4.12's `%`-on-`Float` uses, for the same reason: both operands
agree and the operation still has no meaning. `"ab" * 3` is repetition in some
languages; it is not a spelling here, which keeps it available to mean that
later.

**`t[i]` and `t.get(i)` answer a `Char`** (§4.3), indexing by Unicode scalar
value and not by byte, and faulting if `i` is out of range. They are one row and
one answer in two spellings. `Char` and `Int` convert explicitly in both
directions — `Char.to_int()` never faults, and `Int.to_char()` faults
(`InvalidChar`) on a value that is not a Unicode scalar — which is §4.12's
`Float`/`Int` rule with a third type in it, exactly as `+` above is §4.12's
operand rule with a third type in it (ADR-086).

A character literal is written `'#'` — one Unicode scalar, a text literal's
escapes plus `\'` (ADR-141) — and **`"#"[0]` remains the spelling for a
character read out of a text the program did not write down**. Either is what
makes a `Grid[Char]` cell comparable to a character a program chose, rather than
only to another cell.

**A `Text` is iterable and yields those same `Char`s** (§4.11, ADR-099):

```praxis
var digits = 0
for c in line {
    if c >= "0"[0] && c <= "9"[0] { digits += 1 }
}
```

The loop indexes the `Text` in place through the same length and subscript the
two spellings above call, so `for c in t` and `t[i]` cannot disagree — including
about indexing by Unicode scalar rather than by byte. There is deliberately no
`Text.chars()`: the `for` is the spelling, and two spellings for one question is
what ADR-077 refused.

The `to_text` family was taken whole and is `Int`, `Float` and `Char`: each
answers exactly the characters `out` writes, because the method and the printer
share one renderer per scalar (ADR-143). `Bool` has no row and there is no
universal `T.to_text()` — that is §8.1's question, and §8.1 answers it. A hole
in a text literal renders **any** value, through the same `format` callback `out`
dispatches to, so a labelled line is `out("n = {n}")` whatever `n` is (ADR-147).
That is not a coercion for `+`: `"n = " + n` is still a type error, because a
hole is a rendering site the program wrote and an operator is not.

A sequence goes the other way through two rows rather than one (ADR-144):
`seq.join(sep)` on a sequence of `Text`, and `chars.to_text()` on a `Vec[Char]`,
which is how a `Grid` row is rendered back as the line it was read from.

---

## 5. Type system

### 5.1 Model

Use an HM-inspired inference engine with extensions for:

- Mutable variables.
- Nominal records and enums.
- Anonymous structural records generated by parser expressions.
- Built-in collection constructors.
- Closure types.
- A small internal capability system.
- Monomorphization of inferred polymorphic functions.

### 5.2 Inference behavior

The following should require no annotations:

```praxis
fn total(values) {
    values.sum()
}

var values = Vec[Int]()
values.push(1)
values.push(2)
out(total(values))
```

Inference determines:

```text
total: Vec[Int] -> Int
values: Vec[Int]
```

### 5.3 Generalization and shadowed bindings

- A binding nothing reassigns may be generalized, under the value restriction.
- A binding some assignment writes is **not** generalized: assignment instantiates a
  scheme rather than constraining it, so a generalized reassigned binding would keep
  its old scheme and var a later use pick any instance of it.
- Which of the two a binding is, is inferred, not declared (ADR-125).
- Every shadowing declaration is inferred independently and receives a new symbol ID.
- A shadowing initializer resolves names in the preceding environment; the new symbol becomes visible only after its initializer is checked.
- Shadowed bindings may have unrelated types.
- Assignment to a `var` never re-runs inference and must preserve the binding's established type.
- Function declarations are generalized after their bodies are checked.
- Recursive declaration groups are inferred together and may require annotations.
- Top-level values may be generalized only when initialization has no mutable capture.

### 5.4 Internal capabilities

The inference engine may create internal constraints such as:

```text
SupportsEq(T)
SupportsHash(T)
SupportsOrd(T)
Iterable(T, Item)
Numeric(T)
```

Constraint resolution is closed and compiler-defined. No user code can add a capability implementation.

Diagnostics translate capability failures into concrete language terms:

```text
error: values of type Grid[Point] cannot be sorted directly
hint: use sort_by(|value| ...)
```

Do not mention an internal trait or capability name to the user.

### 5.5 Structural equality and hashing

Tuples, records, and enums receive compiler-generated equality and hash procedures. Procedures are emitted or referenced through a type descriptor.

A type is hashable when all recursively contained fields are hashable. Function and closure values are not hashable.

### 5.6 Anonymous record identity

Anonymous records are structurally identified within one compilation session by an interned ordered field set:

```text
{ x: Int, y: Int }
```

Field order in source does not affect type identity after canonicalization.

**A shape's field order is its first spelling's** (ADR-152). Identity by field
set makes every spelling of a shape one type, and a type has exactly one field
order because a field read compiles to a slot index against it — so the order
cannot belong to whichever producer built a given value. The first spelling
anywhere in the program registers its order; every later one, whether a
`{ x: 1, y: 2 }` literal or a named-capture template, is laid out and displayed
in it. A program with one spelling of each shape therefore does preserve source
order, which is what the original sentence here promised.

An anonymous record is written as well as derived: `{ x: 1, y: 2 }` is a record
literal with no head, admitted wherever a `{` cannot open a block (ADR-152).
Its **type** is written too: `{ x: Int, y: Int }` in any annotation is a `struct`
body with no name, and it is the type a literal or a template of that field set
has (ADR-187). A written type is a spelling for the order rule above, counted
where it is written.

**Canonicalization is for anonymous shapes only**, and a record the *runtime*
builds is therefore nominal (ADR-158). The runtime fixes a value's layout before
any program is read, so it cannot take part in an order derived from the
program's first spelling — and a shape whose order came out of the user's source
while its layout came out of the runtime would read the wrong field, silently,
which is the bug this rule exists to close. A nominal def keeps its declaration's
order, and for a prelude record the declaration is the method catalog row (§5.7).

### 5.7 Method resolution

Method resolution uses a closed compiler table keyed by receiver type shape and method name.

Example entries:

```text
Vec[T].push(T) -> Unit
Vec[T].len() -> Int
Iterable[T].map((T) -> U) -> Vec[U]
Iterable[T].to_set() -> Set[T]
Text.ints() -> Vec[Int]
Map[K,V].get(K) -> Option[V]
Grid[T].neighbors4(Point) -> Vec[Point]
Grid[T].around4(Point) -> Around4
```

A row's result may be a **nominal record the prelude declares and no syntax
names** — `Around4` and `Around8` are the two (§6.4, ADR-158). The catalog row
*is* the declaration, so the row's field order is the record's field order, and
because a field read compiles to a slot index against it (§5.6) that order is
also the layout the runtime assembles a value in. Nominal is what makes that
safe: §5.6's canonicalization applies to anonymous shapes only, so a named def
keeps the row's order verbatim rather than taking whichever order the user's
source happened to establish first. A record is a result and never a receiver —
no row dispatches on one.

The sequence rows answer `Vec`, not the `Seq[U]` they once wrote: §6.3's
pipeline is eagerly materialized, so `Seq[T]` is never a row's result type
(ADR-028 decision 2, ADR-126).

`Iterable[T]` is a **receiver shape and not a type**: it is the ten things a
`for` loop can walk, bound to what each yields, and no annotation names it
(ADR-127). It is the one receiver the table does not unify with the call site's;
what unifies is the item, against the same answer `for x in receiver` binds. A
row constrains which of the ten it accepts by writing a shape there —
`Iterable[(K, V)].to_map()` is "a `Map` or a `Counter`", because those are the
two whose item is a pair.

Every row is a method, including the ones that take no arguments, and every call
site writes the parentheses: `v.len()`, `grid.width()`. There is no property form
(ADR-077). A bare `receiver.name` is a **field** read and only that — the two
constructs have different lowerings (a slot index against the record's definition,
versus a call through the catalog), and a receiver whose type is not yet known
cannot tell them apart, which is what REP-28's deferred field requirement depends
on.

The language server uses the same table for completion and signature help.

---

## 6. Collections and standard data types

### 6.1 Required collection set

- `Vec[T]`
- `Deque[T]`
- `Map[K, V]`
- `Set[T]`
- `Counter[T]`
- `MinHeap[T]`
- `MaxHeap[T]`
- `BitSet`
- `Grid[T]`
- `Range`

**`Vec[T]` has a literal** (ADR-099). `[a, b, c]` is `Vec[T]`, and `[]` is a
`Vec` whose element type its use decides — exactly what `Vec()` is, because the
literal *is* an allocation followed by one `push` per element:

```praxis
var v = [1, 2, 3]        // Vec[Int]
var empty: Vec[Text] = []
v.push(4)                // a literal is a Vec, so it is mutable afterwards
for x in [1, 2, 3] { out(x) }
```

No other collection has a literal, and there is no immutable array distinct from
`Vec`: a second sequence type would need its own descriptor, its own catalog
rows and its own answer to what `[1] + [2]` means, and `Vec` already has all
three.

A `[` that **begins** an expression opens a literal; a `[` that continues one is
a subscript (`m[k]`, `grid[x, y]`). The tie is broken by position, the same way
a type constructor's brackets are told from a subscript's (ADR-065) and a
line-leading `(` from an argument list's (ADR-049). So a subscript is written on
one line with its receiver.

**Every one of these but `Grid` converts to every other**, through §6.3's
`to_vec`/`to_set`/`to_map`/`to_counter`/`to_deque`/`to_min_heap`/`to_max_heap`/
`to_bitset` (ADR-127). The route out of any collection is a pipeline over it,
and the route back in is naming what it becomes:

```praxis
var s = Set()
s.insert(3)
s.insert(1)
var ordered = s.to_vec().sorted()
var again = ordered.to_set()
```

There is no `to_grid()`: a grid needs a width, and an item sequence does not
carry one.

### 6.2 Collection semantics

`Counter[T]` behaves as a map whose absent values read as zero.

```praxis
counts[key] += 1
```

Every place supports the language-defined update assignments:

```praxis
distance[key] min= candidate
best[key] max= score
grid[x, y] min= cost
row[i] max= score
run.fastest min= elapsed
best max= n
```

`min=` keeps the smaller of the place and the candidate and `max=` the larger.
The value type must satisfy `SupportsOrd` (§5.4) and the comparison is that
type's own, so a `Text` or a `Float` place updates as readily as an `Int` one.

Which places have them follows from what a place *is*, not from a list:

- A name, a record field, a `Vec` or `Deque` element and a `Grid` cell are places
  that are always there. Out of range is out of range — an index that names no
  element faults exactly as it does for a read or a plain store — so an update
  never inserts.
- A `Map` entry may be absent, and **for `min=` and `max=` an absent entry
  accepts the first value.** This is the case no read-modify-write expresses,
  because a subscript read of an absent key faults (§4.7).
- A `Counter` has none: its absent keys read as zero rather than as absent, so
  the comparison would have to be given a meaning for that zero. A `Text` has
  none because it is immutable and has no store at all.

#### Which receivers a subscript reads and writes

Six types read through a subscript: `Vec`, `Deque`, `Text`, `Map`, `Counter` and
`Grid`. **Five of them write**, and the one that does not is `Text`, because a
`Text` is immutable (§4.3):

```praxis
var v = [1, 2, 3]
v[0] = 100
v[2] += 10

var counts = Map[Text, Int]()
counts["a"] = 1
counts["a"] += 2
```

A `Vec` and a `Deque` store **replaces** the element at that index and never
appends: `v[v.len()] = x` is an out-of-range fault, and `push` is the spelling
that grows a sequence. A store is checked against the collection's element type,
and a compound operator evaluates its receiver and every index once.

#### Enumerating a keyed collection

`Map` and `Counter` answer `keys()` and `values()` as two index-aligned `Vec`s,
and `to_vec()` as the `(K, V)` pairs themselves — which is the only spelling that
joins the two halves, and the one a pipeline over the collection yields:

```praxis
var m = Map[Text, Int]()
m["a"] = 1
var pairs = m.to_vec()
var loud = m.filter(|p| p.1 > 0).map(|p| p.0)
```

A pair is not orderable (ADR-045), so `pairs.sorted()` is an error and
`pairs.sorted_by_key(|p| p.1)` is the spelling (§6.3).

### 6.3 Functional sequences

The language exposes compiler-known sequence pipelines without a user-visible iterator type. **A pipeline's receiver is anything a `for` loop can walk**, and it yields what the `for` loop's variable would bind (ADR-127):

| Receiver | Item |
| --- | --- |
| `Vec[T]`, `Deque[T]`, `Set[T]`, `MinHeap[T]`, `MaxHeap[T]` | `T` |
| `Range`, `BitSet` | `Int` |
| `Text` | `Char` |
| `Map[K, V]` | `(K, V)` |
| `Counter[T]` | `(T, Int)` |

```praxis
var values = [3, -1, 4]
var answer = values
    .filter(|x| x > 0)
    .map(|x| x * x)
    .sum()

var counts = ["a", "b", "a"].frequencies()
var loud = counts.filter(|p| p.1 > 1).map(|p| p.0)
```

`Grid[T]` is not in the table: `grid.map(fn)` is §6.4's shape-preserving row and answers a `Grid`. A grid enters a pipeline through `grid.cells()` or `grid.positions()`.

**A pipeline's currency is `Vec`.** Every streaming stage answers a `Vec`, whatever the receiver was, and a program that wants a collection back says which one — `set.filter(p)` is a `Vec[T]` and `set.filter(p).to_set()` is a `Set[T]`. Iteration order is deterministic and seed-independent for every receiver, so a pipeline's answer is a function of its input alone.

Streaming stages and sinks:

- `map`, `filter`, `filter_map`, `flat_map`
- `take`, `skip`, `take_while`, `step_by` — the last keeps positions 0, n, 2n, … and faults `InvalidSize` for a step of zero or less, checked before the loop (ADR-179)
- `enumerate`, `zip`
- `fold`, `reduce`, `sum`, `product`, `count`
- `any`, `all`
- `find` — the first matching **element**, as `Option[T]`
- `position` — the first matching element's **index**, as `Option[Int]`
- `min`, `max`, `min_by`, `max_by`, `min_by_key`, `max_by_key` — the last two take the `(T) -> K` key `sorted_by_key` takes, `K` orderable, and keep the first of a tie (ADR-175)

Barriers — they need the whole sequence before answering, so they are runtime calls rather than fused stages, and a chain ends at one and begins again from its result:

- `sorted`, `sorted_by_key`, `unique`, `frequencies`, `reversed`, `join`, `chunks`, `windows`, `pairs`, `combinations` — the last two select every pair and every `k`-subsequence in index order (ADR-178)

`sorted_by_key(|item| key)` is how a keyed collection orders its items: no composite is orderable (ADR-045), so a pipeline whose item is a pair has no `sorted`, and the closure extracts an orderable key from an item that is not.

Conversions:

- `to_vec()` — the item sequence as a `Vec`. On a `Vec` receiver this is the receiver itself, not a copy.
- `to_set()` — a `Set[T]`, duplicates dropped and no order kept. `unique()` is the ordered answer to a different question: a `Vec[T]` in first-occurrence order.
- `to_map()` — a `Map[K, V]`, on a pipeline whose item is a pair. Last wins.
- `to_counter()` — a `Counter[T]`, on a pipeline whose item is a `(T, Int)` pair, taking each pair's count. `frequencies()` is the other direction: it *counts* occurrences rather than reading a count.
- `to_deque()`, `to_min_heap()`, `to_max_heap()`, `to_bitset()` — the same for the remaining constructors. `to_bitset()` needs `Int` members and faults on a negative or oversized one, as `BitSet.insert` does.

There is no `to_grid()`: a grid needs a width, and an item sequence does not carry one.

```praxis
var words = ["the", "cat", "the"]
var tally = words.frequencies()
var top = tally.to_vec().sorted_by_key(|p| 0 - p.1).take(5)
var back = top.to_counter()
```

**There is no `collect`, and this is the one place the list is shorter than a Rust programmer expects.** A chain that ends on a streaming stage materializes on its own — `v.map(f)` *is* a `Vec[U]` — so the spelling named a step the compiler takes anyway (ADR-126). `to_vec` is not its return: for nine of its ten receivers it is the only way to reach a `Vec` at all.

The compiler fuses every non-barrier chain into a single loop over the source (ADR-029). A receiver that indexes itself — `Vec`, `Deque`, `Range`, `Text` — is walked in place with no intermediate allocation; the rest are snapshotted once before the loop, which is what a `for` over them already does (ADR-127). `v.map(f).filter(p).sum()` is one loop with zero intermediate `Vec`s, and `v.map(f).to_set()` is one loop that inserts into the `Set` directly.

`chunks(n)` and `windows(n)` are the two barriers that answer a sequence of sequences (ADR-149). A chunking partitions — every element once, in order, with a short last chunk when the length does not divide — and a window slides by one and keeps only the runs that fit, so `[1, 2].windows(5)` is `[]` where `[1, 2].chunks(5)` is `[[1, 2]]`. Both fault with `InvalidSize` on a size of zero or less, which is the only thing either refuses: a run of zero elements is not a short run, and a negative one names nothing. The `Vec[Vec[T]]` they answer labels the outer vector `VEC` at every length — passed rather than inferred, because the empty answer has no first element to infer from.

### 6.4 Grid

Coordinates use `(x, y)` with `x` increasing rightward and `y` increasing downward.

Required API:

```text
grid.width()
grid.height()
grid[x, y]
grid.get(x, y)
grid.contains(x, y)
grid.positions()
grid.cells()
grid.row(y)
grid.column(x)
grid.neighbors4(point)
grid.neighbors8(point)
grid.around4(point)
grid.around8(point)
grid.count4(point, value)
grid.count8(point, value)
grid.count4_where(point, fn)
grid.count8_where(point, fn)
grid.find(value)
grid.find_all(value)
grid.map(fn)
grid.transpose()
grid.rotate_left()
grid.rotate_right()
```

**A neighbourhood comes in two shapes and they answer different questions** (ADR-158). `neighbors4`/`neighbors8` answer a `Vec[(Int, Int)]` **clipped** to the grid, which is what a graph walk consumes — `bfs(start, |p| grid.neighbors4(p))` is §6.5's own spelling and the neighbour closure is typed `(T) -> Vec[T]` — and in which the position of an element carries no meaning. `around4`/`around8` answer a **nominal record with one named field per direction**, every field an `Option[(Int, Int)]`: `Around4 { up, left, right, down }` and `Around8 { up_left, up, up_right, left, right, down_left, down, down_right }`, the 3×3 block in reading order with the centre skipped. The `None` is the half a clipped `Vec` cannot carry — a direction that leaves the grid still had a direction — and the field is the *position*, because the cell is one subscript away and the position is what a further step needs. The two records are declared by the method catalog and by nothing else; no annotation names them, and their field order is their layout order (§5.7).

**The counts answer a number without building a collection.** `count4(p, v)` and `count8(p, v)` compare each in-bounds neighbouring cell to `v` through the value's own equality (§5.5), the same path `find` takes, so the receiver's `T` carries no bound; `count4_where(p, f)` and `count8_where(p, f)` run a predicate instead, and only that pair can fault, because only that pair calls back into program code. A neighbour off the grid has no cell, so it is not counted and the predicate never sees one: `grid.count4_where((0, 0), |c| true)` is 2.

### 6.5 Graph helpers

Provide closure-based algorithms that do not require materializing a graph object:

```praxis
var distance = bfs_distance(
    start,
    |state| neighbors(state),
    |state| state == goal,
)
```

Initial algorithms:

- BFS traversal.
- BFS shortest distance.
- DFS traversal.
- Dijkstra.
- A-star.
- Flood fill.
- Connected components.
- Topological sort.

**A helper's name says which of three questions it answers** (ADR-157): the bare name is the whole walk, `_distance` is the number, and `_path` is the route, from the start to the goal inclusive. So every goal-directed search comes in both forms over the same arguments, and a reader who knows one family knows all four.

| Name | Scheme |
|---|---|
| `bfs` / `dfs` | `forall T. (T, (T) -> Vec[T]) -> Vec[T]` |
| `bfs_distance` / `dfs_distance` | `forall T. (T, (T) -> Vec[T], (T) -> Bool) -> Option[Int]` |
| `bfs_path` / `dfs_path` | `forall T. (T, (T) -> Vec[T], (T) -> Bool) -> Option[Vec[T]]` |
| `dijkstra` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int) -> Map[T, Int]` |
| `dijkstra_distance` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Bool) -> Option[Int]` |
| `dijkstra_path` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Bool) -> Option[Vec[T]]` |
| `a_star_distance` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Int, (T) -> Bool) -> Option[Int]` |
| `a_star_path` | `forall T. (T, (T) -> Vec[T], (T, T) -> Int, (T) -> Int, (T) -> Bool) -> Option[Vec[T]]` |
| `flood_fill` | `forall T. (T, (T) -> Vec[T]) -> Set[T]` |
| `components` | `forall T. (Vec[T], (T) -> Vec[T]) -> Vec[Vec[T]]` |
| `topo_sort` | `forall T. (Vec[T], (T) -> Vec[T]) -> Vec[T]` |

A helper takes a goal predicate **if and only if** it answers an `Option`: a search that looks for a goal may not find one, and a walk that always reaches at least its own start has no absence to report — `dijkstra`'s unreachable state is simply missing from its table. **There is no `a_star`.** "Every state A\* reaches" is a property of the heuristic rather than of the graph, so the family has no whole-walk form, and one name outside the naming rule is the whole cost of having the rule. Connected components and topological sort are `components` and `topo_sort` (ADR-182): they answer about the whole graph, so they take the list of every node where a walk takes a start. `components` floods from each listed node no earlier component took; `topo_sort` is Kahn's algorithm taking the earliest-listed ready node first, and faults `NoAnswer` on a cycle or an edge to an unlisted node — keeping the rule above, since neither takes a goal and neither answers an `Option`.

A distance and a route are two projections of **one** search: the runtime's goal-directed walks answer a `Route { cost, states }`, `X_distance` reads `cost` and `X_path` reads `states`, so the number is always that route's price and the two forms fault on exactly the same graphs. `dfs_path` answers the route depth-first descent reached the goal by, which need not be a shortest one; `bfs_path` is the one that promises shortest.

---

## 7. Unified input parser DSL

### 7.1 `read` expression and the two parser modes

`read PARSER` is an ordinary prefix expression. It applies `PARSER` to the complete process-input source and returns the parser's statically synthesized result type.

```praxis
var segments = read lines(`{x1:int},{y1:int} -> {x2:int},{y2:int}`)
```

Because it is an expression, the result may be stored in a rebindable variable:

```praxis
var values = read lines(int)
values = values.filter(|value| value > 0)
```

It may also be passed directly:

```praxis
solve(read grid(char))
```

The runtime lazily reads standard input once into an immutable, GC-managed source buffer. Every `read` expression parses that entire buffer from its beginning; it is not a consuming stream operation. This makes repeated reads deterministic, though normal programs should generally parse once.

Parsing an existing `Text` object uses a separate expression:

```praxis
var sample_values = parse(sample, lines(int))
```

A parser expression has two visual modes:

1. **Parser-expression mode:** outside backticks. Whitespace and indentation are ignored.
2. **Template mode:** inside backticks. Characters describe input syntax; `{...}` introduces typed captures.

This boundary is normative.

```praxis
var segments = read lines(
    `{x1:int},{y1:int} -> {x2:int},{y2:int}`
)
```

No whitespace outside the backticks consumes input. Spaces inside the backticks are part of the template's whitespace-matching rules.

### 7.2 Template whitespace

Inside a backtick template:

- Punctuation and non-whitespace text match literally.
- A run of ordinary spaces matches one or more spaces or tabs.
- `\s*` matches zero or more spaces or tabs.
- `\s+` matches one or more spaces or tabs.
- `\n` matches one line ending.
- `\t` matches one tab.
- `\x20` matches exactly one ASCII space.
- Backticks and backslashes use ordinary escapes, and so do braces: `\{` and `\}` are a literal brace, because a bare `{` opens a capture (ADR-171).

The flexible ordinary-space rule is intentional because AoC inputs frequently align columns with variable spacing.

**A template ends at the line it opens on** (ADR-094). A raw newline may not
appear inside one; `\n` above is how a template matches a line ending, and it is
the only way. This is the rule a `"…"` literal already follows, and it is what
bounds the report when a template is left unclosed — an unterminated template
names its own line rather than the rest of the file. A raw newline never had a
meaning here in any case: it is whitespace but not a space, so it fell through to
"literal text" and matched LF while failing on CRLF, where `\n` matches both.

### 7.3 Captures

Named capture:

```text
{name:int}
```

Anonymous capture:

```text
{int}
```

Named captures produce an anonymous record. Anonymous captures produce a scalar when there is one capture and a tuple when there are multiple captures.

```praxis
lines(`{int}`)          // Vec[Int]
lines(`{int},{int}`)    // Vec[(Int, Int)]
lines(`{x:int},{y:int}`)// Vec[{ x: Int, y: Int }]
```

Named and anonymous captures may not be mixed in one template.

### 7.4 Atomic parsers

Required atomic parsers:

```text
int
uint
float
byte
hex
bin
char
digit
word
identifier
text
rest
```

Semantics:

- `int`: signed decimal integer, surrounding horizontal space handled by caller.
- `word`: non-empty run excluding whitespace and parser-delimiter punctuation.
- `identifier`: ASCII-like identifier syntax by default.
- `text`: minimally consumes text until the following template literal can match. "The following literal" is the whole run of literal parts up to the next capture, so `` `{a:text} bar` `` and `` `{a:text}\s+bar` `` are one policy in two spellings and read the same input the same way. A run that can match the empty string (`\s*`, or a literal with no whitespace run in front of it and no text) constrains nothing, and a capture with nothing to stop before takes the rest of its region.
- `rest`: consumes the remainder of the current region.
- `digit`: one decimal digit, returned as `Int` or `Byte`; choose `Int` for v1 consistency.
- `hex`, `bin`: an unsigned run of hexadecimal (either case) or binary digits, returned as `Int`; no sign and no prefix, and a run past `Int`'s range is a mismatch (ADR-172). `Text.int_radix(r)` reads the same digits in any base `2..=36` from text the program holds.

### 7.5 Structural parser constructors

Every example below is written as `read constructor(...)`, because a parser
expression is a **sublanguage** and `read` (or `parse(text, ...)`) is where it
begins — §7.1. That is what makes a labelled argument such as `skip:` or
`ranges:` legal: it belongs to the parser-expression grammar and has no meaning
in an ordinary call, where it is a parse error at the `:`.

#### Whitespace is data when the parser offered it reads it

One rule, stated once, that every constructor below inherits — `lines`,
`sections`, `csv`, `sep`, `ws`, `chars`, `matrix`, `grid` and template captures
alike. **A run of whitespace the parser offered it does not read is not data and
not a mismatch.**

There is one question — *does the parser offered these bytes read them?* — so
there is one answer, and the half of the machinery that can ask it is the half
that decides:

- **The deciding half asks the child.** Wherever a construct requires its child
  to consume a region exactly — a line, a section, a CSV field, a `ws`/`sep`
  token, a matrix cell, a template capture — what the child leaves over is
  forgiven if it is whitespace and is a mismatch otherwise. The same question
  applied to a whole line: a **trailing** line of nothing but whitespace is
  offered like any other, and belongs to nobody only when the parser makes
  nothing of it — no element for `lines`, no cell for `grid`, no token for
  `matrix`. A child that succeeds **vacuously** has made something of it:
  `ws`, `sections` and a nested `lines` answer an all-whitespace region with an
  *empty* collection, not a failure, so `lines(ws(int))` over
  `"1 2\n3 4\n  \n"` is three elements — the last one empty — where
  `matrix(int)` over the same bytes is a 2x2 grid, because `matrix` has no
  zero-token row to make. `matrix(P)` is therefore **not** a synonym for
  `lines(ws(P))`; it splits a row into tokens itself, and the two differ exactly
  where a line has no tokens. (`csv` is not in that list: it always makes at
  least one field, so `csv(int)` fails on a blank line and `lines(csv(int))`
  drops it.)
- **The other half decides nothing.** A region does not end in **empty** lines:
  the trailing run of lines holding no bytes at all is not part of it — the
  file's own terminator, the `"\n\n"` an editor leaves behind, any number of
  them. That is decided before any parser runs, which is why it is restricted to
  lines with nothing in them to decide about.

Three facts follow, and they are one answer rather than an answer with
exceptions:

- *Trailing* whitespace — at the end of the input, of a region, or of a line —
  is offered, and is nobody's only if nobody reads it. `int` cannot read the
  space in `"1 "`, so it is padding, and `lines(int)` over `"1\n2\n  \n"` is two
  elements.
- Whitespace a parser **can** read is data. `char` reads a space as a cell, so
  `grid(char)` over a file whose last row alone ends in a space is a **ragged
  grid**, *and* `grid(char)` over `"ab\ncd\n  \n"` is three rows, *and*
  `grid(char)` over `"  \n  \n"` is a 2x2 grid of spaces. `lines(rest)` is
  lossless for the same reason.
- An **interior** blank line is structure and no constructor skips one.
  `lines(int)` over `"1\n  \n2\n"`, `grid(digit)` over `"12\n  \n34\n"` and
  `matrix(int)` over `"1 2\n  \n3 4\n"` all fault, and they fault by the same
  rule — a blank line is a zero-element, zero-cell, zero-token row, and the
  count check rejects it like any other row of the wrong size. The *diagnostics*
  differ: three messages and three spans, and only `grid`'s names the offending
  line. `sections` is the one construct for which a blank line is *its own*
  separator, interior or trailing, which is its definition and not an exception
  to this rule.

Only *trailing* runs are forgiven at all. An interior run is data: `lines(int)`
over `"12junk"` is a mismatch, and so is `chars(digit, skip: none)` over
`"1\n2"`.

A root parse runs against the whole input with no terminator trimmed off it,
which is why `parse(t, rest)` is the identity on `t`. There is no special case
for the file's newline anywhere, and a new constructor must not grow one.

**A root parse does not require exhaustion.** Requiring a region to be filled is
a *parent's* decision, made by whoever computed the bound — a line, a section, a
CSV field, a token, a matrix cell, a template capture. Nobody bounded the root,
so nothing requires it to be consumed, which is why `scan(...)` and a
root-level `choice(...)` may match a fragment and stop. This is the same rule as
`choice`'s, not an exception for the root: the combinator never decides, the
bound does.

#### `lines(parser)`

Split the current region into logical lines and apply `parser` to each line. Each application must consume the entire line.

```praxis
read lines(int)
```

Result: `Vec[Int]`.

#### `sections(parser)`

Split the current region on one or more blank lines and apply `parser` to every section.

```praxis
read sections(lines(int))
```

Result: `Vec[Vec[Int]]`.

#### Heterogeneous `sections`

Named arguments parse fixed sections in order:

```praxis
var data = read sections(
    rules: lines(`{before:int}|{after:int}`),
    updates: lines(csv(int)),
)
```

Result:

```text
{
    rules: Vec[{ before: Int, after: Int }],
    updates: Vec[Vec[Int]],
}
```

`repeated(parser)` consumes all remaining sections, so it may appear only as the
final named argument:

```praxis
var bingo = read sections(
    draws: csv(int),
    boards: repeated(matrix(int)),
)
```

`repeated(parser, N)` consumes exactly `N` consecutive sections. It is bounded,
so it may be any named argument and other fields may follow it. `N` is a
whole-number literal of at least 1: the parser plan is built when the program is
compiled, so there is no value in scope to read a count from. Fewer than `N`
sections is a parse fault, as too few sections for a fixed field already is.

```praxis
var data = read sections(
    shapes: repeated(block(`{i:int}:`, rows: grid(char)), 6),
    regions: lines(`{w:int}x{h:int}: {counts:ws(int)}`),
)
```

#### `csv(parser)`

Split the current region on commas. Apply `parser` to each field.

Horizontal whitespace around a comma is ignored, and it is ignored *by the rule
above and not by a trim*: the field is handed to `parser` whole, `parser` skips
what it does not read (§7.4 puts surrounding horizontal space on the caller for
every numeric atomic), and a leftover run of whitespace is forgiven. So
`csv(int)` over `" 1, 2, 3"` reads three ints — and `csv(char)` over `"a, ,c"`
reads three characters, one of them a space, because `char` reads a space
wherever it is offered one. `csv` is not `sep(",", …)` with a trim bolted on;
the two answer the same way for the same reason.

#### `ws(parser)`

Split on a run of **whitespace** — every whitespace character, a line ending
included, not only spaces and tabs. That names the *separator*; a token itself
contains no whitespace of any kind, so a line ending terminates a token too —
`ws(int)` over two lines of two numbers is four tokens, not three. §7.2's
template whitespace policies are a separate rule with their own wording; this
entry governs only what `ws` splits on.

#### `sep(separator, parser)`

Split on the exact string separator, with no implicit trimming unless the separator contains spaces.

```praxis
read sep(" -> ", word)
```

#### `chars(parser, skip: policy)`

Apply a parser repeatedly to characters. Optional `skip` policies, each stated
by what it skips between matches:

- `none` — nothing; every byte of the region belongs to the character parser.
- `whitespace` — spaces and tabs. **Horizontal whitespace only**; not line
  endings.
- `newlines` — spaces, tabs **and** line endings.

`newlines` is therefore the *broader* policy: it skips everything `whitespace`
skips and line endings besides. The names suggest the opposite containment, so
they are spelled out here rather than left to be inferred.

The policy governs the region's interior. A file's own trailing newline is
whitespace the character parser declined, so no policy has to absorb it — which
is why the example below reads a newline-terminated file without
`skip: newlines`. An *interior* run is still the policy's business:
`chars(digit, skip: none)` over `"1\n2"` is a mismatch.

```praxis
read chars(one_of("^v<>"), skip: whitespace)
```

#### `grid(cell_parser)`

Parse rectangular lines into `Grid[T]`. Every row must have the same cell count.

```praxis
read grid(char)
read grid(digit)
```

#### `grid(cell_parser, ragged, fill: value)`

Permit uneven rows and pad to the maximum width.

#### `matrix(element_parser)`

Parse lines containing whitespace-separated elements into a rectangular `Matrix[T]` or `Grid[T]`. Prefer one standard type; the implementation should use `Grid[T]` unless matrix-specific algebra is later added.

#### `block(parser...)`

Apply sequential parsers within one current region. A positional parser contributes its captures directly. A named argument contributes one field.

```praxis
read sections(
    block(
        `{source:word}-to-{destination:word} map:`,
        ranges: lines(`{destination:int} {source:int} {length:int}`),
    )
)
```

Result:

```text
Vec[{
    source: Text,
    destination: Text,
    ranges: Vec[{
        destination: Int,
        source: Int,
        length: Int,
    }],
}]
```

A positional template with named captures is flattened into the enclosing block result. A positional parser returning a scalar must be explicitly named to avoid an unclear field name.

**A block item is offered its own lines** (ADR-090). A *template* item gets the
line it starts on, plus one more line for each `\n` the template itself writes;
any other item is offered the rest of the region, because `lines`, `sections`,
`grid` and `matrix` compute their own extent. This is why
`` `  Starting items: {items:csv(int)}` `` in §7.7 stops at the end of its line
even though its capture is the template's last part, and why the
`ranges: lines(...)` item above still takes every line that is left.

#### `one_of(chars)`

Match one character from a literal character set.

```praxis
read chars(one_of("LR"))
```

#### `optional(parser)`

Return `Option[T]`. Failure must consume no input. This is parser-level optionality, not exception recovery.

#### `choice(...)`

Parse one of several full alternatives and generate an anonymous enum.

```praxis
read choice(
    Number: `{name:word}: {value:int}`,
    Operation: `{name:word}: {left:word} {op:char} {right:word}`,
)
```

**Result cases are matched with an ordinary variant pattern** (ADR-091). There is
no leading-dot form and no flattening of the payload's fields into the variant's
own braces — the sentence this replaces named a surface the language never had. A
case whose template has named captures carries an **anonymous record** as its
payload (§5.6), and two spellings reach its fields:

```praxis
match r {
    Number(p) => p.value
    Operation({ left, op, right }) => 0
}
```

`Number(p)` binds the whole payload record and reads it with `p.value`.
`Operation({ left, op, right })` takes it apart in the pattern — and that record
pattern has **no head** because the payload record is anonymous: there is no name
a head could write.

#### `scan(parser)`

Find repeated parser matches inside otherwise irrelevant text. This supports puzzles that embed instructions in corrupted text.

```praxis
read scan(choice(
    Multiply: `mul({left:int},{right:int})`,
    Enable: `do()`,
    Disable: `don't()`,
))
```

`scan` returns matches in source order and ignores unmatched text. `scan_exact` is a stricter future variant requiring full consumption.

### 7.6 Nested parser example

The previously ambiguous structure is written:

```praxis
var groups = read sections(lines(csv(int)))
```

Its result type is:

```text
Vec[Vec[Vec[Int]]]
```

All whitespace in the parser expression is ignored. No indentation or line break outside a backtick template is part of the input.

### 7.7 Repeated labeled blocks

```praxis
var monkeys = read sections(
    block(
        `Monkey {id:int}:`,
        `  Starting items: {items:csv(int)}`,
        `  Operation: new = old {operator:char} {operand:word}`,
        `  Test: divisible by {divisor:int}`,
        `    If true: throw to monkey {if_true:int}`,
        `    If false: throw to monkey {if_false:int}`,
    )
)
```

Spaces inside backticks describe the input. Because ordinary template spaces match horizontal-space runs, the indentation accepts equivalent aligned spacing. Exact indentation can use `\x20` if a puzzle requires it.

### 7.8 Type derivation

Parser result types are determined at compile time:

| Parser | Result type |
|---|---|
| `int` | `Int` |
| `` `{int}` `` | `Int` |
| `` `{int},{int}` `` | `(Int, Int)` |
| `` `{x:int},{y:int}` `` | anonymous record |
| `lines(P)` | `Vec[result(P)]` |
| `sections(P)` | `Vec[result(P)]` |
| `csv(P)` | `Vec[result(P)]` |
| `ws(P)` | `Vec[result(P)]` |
| `grid(P)` | `Grid[result(P)]` |
| `optional(P)` | `Option[result(P)]` |
| `choice(...)` | anonymous enum |
| named `sections` | anonymous record |
| `block(...)` | flattened anonymous record |

### 7.9 Parser AST

The input parser DSL must have its own typed AST. Do not lower it immediately into string splitting calls.

Suggested nodes:

```text
ParserRoot
ParserExpr
  Atomic(kind)
  Template(parts)
  Lines(child)
  SectionsHomogeneous(child)
  SectionsNamed(fields, repeated_tail?)   // each field is One(name, P) or Counted(name, N, P)
  Csv(child)
  WhitespaceSeparated(child)
  Separated(separator, child)
  Characters(child, skip_policy)
  Grid(child, options)
  Block(items)
  Optional(child)
  Choice(cases)
  Scan(child)

TemplatePart
  Literal(text, whitespace_policy)
  Capture(name?, parser)
```

The compiler performs:

1. Parser-expression parsing.
2. Static validation.
3. Result-type synthesis.
4. Parser plan construction.
5. Lowering into typed parser operations.
6. JIT compilation or calls into optimized runtime parser helpers.

### 7.10 Input buffers and source locations

The first `read` lazily reads standard input once into an immutable GC-managed source buffer; later `read` expressions reuse it. Text slices retain:

```text
owner reference
byte offset
byte length
line/column mapping handle
```

Every parser node carries a parser-source span. Every captured value may carry an optional source span in debug mode. Parse faults can therefore show both:

- The failing input location.
- The responsible parser-expression location.

### 7.11 Parse fault behavior

There is no user-visible `ParseError` or `Result`.

A mismatch creates a runtime fault containing:

```text
input span
parser span
expected description
actual preview
parser path
partial root value
```

The program enters the crash debugger when interactive.

---

## 8. Output and diagnostics

### 8.1 Output

```praxis
out(part1)
out("Part 2: {part2}")
```

`out` writes one value followed by a newline.

`dbg(value)` prints to standard error and returns the value.

```praxis
var next = dbg(candidates).first()
```

### 8.2 Compile diagnostics

Diagnostics must include:

- Error code.
- Primary source span.
- Concise explanation.
- Related spans when inference connects distant expressions.
- A concrete suggestion when available.
- Type names in user-facing syntax.

Example:

```text
error[T012]: expected Int, found Text

  day03.px:18:14
  18 | total += line
     |          ^^^^ this value is Text

hint: parse it with the input parser or call line.int()
```

### 8.3 Input diagnostics

```text
input fault: expected integer

  input.txt:18:6
  move x from 2 to 7
       ^

while matching parser:

  day05.px:4:12
  lines(`move {count:int} from {source:int} to {target:int}`)
              ^^^^^^^^^^^

path: moves[13].count
```

---

## 9. Runtime failure and crash REPL

### 9.1 Fault model

The language has no exceptions and no user-facing error propagation type.

Runtime faults include:

- Input parser mismatch.
- Integer overflow.
- Division by zero.
- Out-of-bounds index.
- Missing map key through indexing.
- Failed assertion.
- Explicit `panic`.
- Reached `unreachable`.
- Invalid internal runtime state.

### 9.2 Do not unwind Rust through JIT frames

Rust panics must not cross the runtime ABI. Runtime wrappers must prevent panic escape and translate unexpected panics into internal faults.

Generated code uses explicit fault propagation through a hidden runtime context.

Every potentially faulting operation can set:

```text
RuntimeContext.pending_fault
```

Generated code checks the fault flag at defined safepoints and branches to a fault epilogue.

### 9.3 Preserving debugger state

Each generated function owns a debug frame with:

```text
function id
current source span
caller frame pointer
named local slots
local type descriptors
active input parser path
```

On fault propagation, the function copies or links its debug frame into a persistent crash snapshot before returning. GC references in snapshots become roots. By the time control returns to the host, all language frames have produced stable snapshots even though native stack frames have unwound normally.

A frame's recorded span is the whole function, so the *line* a frame is showing is a separate question, and it has three answers ranked by how well each is known. A stop's innermost frame is at its marker (§9.8). A frame that is not the innermost is in a call, and each call records at compile time which function it targets — so the frame above names the call this one is inside, which is an answer a loop cannot spoil. Anything else — the innermost frame of a fault, or a caller whose call went through a closure value and so has no name to match — is recovered from the temps: one that carries a source span and never received a value is an expression that started and did not finish.

Every function whose body is source has a span, including a lifted closure, whose extent is its literal. `(0, 0)` means the body is one nothing wrote: the adapter behind a `fn` used as a value, and the debugger's own synthetic evaluator function.

This design avoids:

- Rust panic unwinding.
- Platform signal tricks.
- `longjmp` across Rust frames.
- Keeping arbitrary JIT stacks suspended.

### 9.4 Interactive behavior

When attached to a terminal, a fault enters:

```text
runtime fault: map key was not present

  day05.px:47:22
  var next = graph[current]
                   ^^^^^^^^^

Praxis crash>
```

Required commands:

```text
bt                  show stack trace
frame N             select frame
up                  move toward caller
down                move toward callee
locals              show locals in selected frame
                    disambiguate shadowed names with source line or symbol ID
p EXPR              evaluate a read-only expression
type EXPR           show inferred expression type
source              show program source near the fault
input               show input near the active parser cursor
parser              show active input parser near the fault
heap EXPR            recursively inspect a value
restart             rerun compiled program with same input
reload              recompile source and rerun with same input
quit                 exit
help                 show commands
```

### 9.5 Debug expression evaluation

`p EXPR` performs:

1. Parse expression using ordinary Praxis syntax.
2. Resolve names against the selected frame snapshot.
3. Type-check using captured local types.
4. JIT-compile a synthetic read-only function.
5. Execute with references to snapshot slots.
6. Format the result.

Mutating expressions are rejected in the initial debugger. This prevents changes to a state that cannot safely resume.

### 9.6 Noninteractive behavior

If standard input or output is not a terminal, a fault:

1. Prints the diagnostic.
2. Prints the stack trace.
3. Prints top-frame locals up to configured limits.
4. Exits nonzero.

Flags:

```text
--debug=auto
--debug=always
--debug=never
```

### 9.7 Reload behavior

`reload` retains:

- Original input bytes.
- Input filename metadata.
- Command-line arguments.
- Debugger display preferences.

It discards old JIT code and crash snapshots after the new compilation succeeds. A failed recompilation leaves the crash REPL active and prints compile diagnostics.

### 9.8 Breakpoints

A statement may carry a trailing `:bp` marker:

```text
var next = graph[current] :bp
```

The marker is syntax, not a callable. It is decided by position and adjacency — a `:` immediately followed by an identifier spelling `bp`, at the one place in the grammar where a statement has ended — so `bp` remains an ordinary identifier everywhere else.

Reaching a marker stops the program **after** the marked statement has run, so the values it produced are visible. A marker on a block's trailing expression stops after that expression is evaluated and before the block yields it; the block's value is unchanged.

A marker with no statement in front of it to mark **is** a statement, and the stop is at the line it stands on — before the statement below it. That is what puts a marker on a blank line, at the head of a block, or under a declaration. The one position where it reads otherwise is under a block's trailing expression, where source order puts the stop after the tail: the marker rides the block exactly as a trailing one does, and the block's value is again unchanged. A marker never changes what a program computes, in any position it can be written in.

A marker may carry a **condition**, and stops only when the condition is true:

```text
var next = graph[current] :bp next == goal
```

The condition is an ordinary expression of the program, compiled at the point the marker stands and evaluated in the scope it stands in, and it must be `Bool`. It cannot be anything else: the debugger cannot evaluate it, because a stop's frames are live and §9.5's evaluator requires a program whose frames have unwound. It is admitted only when it begins on the marker's own line, which is §4.11's rule for `break` and `return` at a third position — a newline ends a statement, so the statement written under a marked one is never a guard. A guarded marker costs the condition plus a branch; the stop itself is the same single call.

A stop is not a fault. The frame chain is deep-copied out of the live debug stacks the same way §9.3 copies it on a fault, and handed to a host handler that receives the copy and **no runtime context**. Withholding the context is what makes the copy sound without registering it as a root set: a handler that cannot reach the heap cannot allocate, cannot collect, and therefore cannot invalidate the references it is holding.

The handler answers one of two things:

```text
continue    return to the program; the next marker stops again
detach      return to the program; no marker stops again this run
```

There is no third answer that ends the program. §9.2 forbids unwinding Rust through JIT frames, and the fault epilogue that can unwind them is reached by raising a fault — which would report a failure that did not happen.

Commands at a stop are §9.4's, minus the ones that require a program whose frames have unwound (`p EXPR`, `heap EXPR`, `restart`, `reload`), plus `continue`. `type EXPR` remains available: it type-checks against the frame's captured locals and executes nothing.

The `--debug` modes of §9.6 govern a stop as they govern a fault. A host that declines to prompt prints the stop's frame and locals and lets the program continue, which makes a marker a trace point rather than a prompt nobody is present to answer.

The wrapper a marker compiles to neither allocates nor faults, so a marked statement costs one call: no root spill before it, no fault check after it, and nothing at all in a program that contains no marker.

---

## 10. JIT architecture

### 10.1 Compiler pipeline

```text
Source manager
  -> Lexer
  -> Lossless syntax tree
  -> AST lowering
  -> Name resolution
  -> Type inference
  -> Typed HIR
  -> Monomorphization
  -> MIR
  -> Simplification and fusion
  -> Cranelift IR
  -> JIT finalization
  -> Generated entry invocation
```

### 10.2 Cranelift integration

Use the Cranelift JIT/module crates. The host registers runtime symbols such as:

```text
praxis_alloc
praxis_int_add
praxis_vec_push
praxis_map_get
praxis_map_insert
praxis_text_format
praxis_write_stdout
praxis_set_fault
```

Generated functions treat every language value as an opaque `GcRef`.

### 10.3 Uniform JIT calling convention

Every generated function receives a hidden first parameter followed only by `GcRef` arguments and returns one `GcRef`:

```text
fn(RuntimeContext*, GcRef...) -> GcRef
```

The context provides:

- GC state.
- Pending fault.
- Debug frame chain.
- Input source table.
- Interned strings.
- Output handles.

No source-language scalar has a separate ABI representation. Generated code may load an `Int`, `Bool`, `Byte`, `Char`, or `Float` payload into a machine register for a local computation, but it must materialize a valid object reference before any safepoint, call, store, return, closure capture, or debugger-visible sequence point.

Function calls copy object references. They do not clone objects. A callee that mutates a referenced collection changes the shared object. Rebinding a callee-local binding changes only that local slot.

### 10.4 Runtime call fault protocol

Runtime wrappers must not panic across the ABI.

A wrapper either:

- Returns normally and leaves `pending_fault` clear.
- Sets `pending_fault` and returns a defined dummy value.

Generated code checks `pending_fault` immediately after calls that can fault. Later optimization may combine checks when safe.

### 10.5 JIT code lifetime

One compiler process may host multiple JIT generations in debugger reload mode.

Use generation arenas:

```text
JitGeneration {
    module
    code memory
    data memory
    type descriptors
    source map
}
```

A generation is released only after no running code or debugger expression references it.

---

## 11. Rust collection reuse and runtime ABI

### 11.1 Principle

Reuse Rust collection implementations internally, but never expose Rust collection layouts or Rust ABI details to JIT-generated code.

Generated code must not call mangled methods such as `Vec::<GcRef>::push` directly.

Instead, expose stable project-owned wrappers whose language-value parameters and results are all `GcRef`:

```rust
#[no_mangle]
pub extern "C" fn praxis_vec_push(
    ctx: *mut RuntimeContext,
    vec: GcRef,
    value: GcRef,
) -> GcRef {
    // Validate descriptors, access Rust Vec<GcRef>, push, and return Unit.
}
```

### 11.2 Uniform Rust collection wrappers

All collection elements are `GcRef`, including integers, booleans, bytes, characters, records, tuples, enums, text, and nested collections.

```text
Vec[T]       -> Rust Vec<GcRef>
Deque[T]     -> Rust VecDeque<GcRef>
MinHeap[T]   -> Rust BinaryHeap<HeapEntry>
MaxHeap[T]   -> Rust BinaryHeap<HeapEntry>
Grid[T]      -> Rust Vec<GcRef> plus width and height
```

The static type `T` is enforced by the compiler and recorded in the collection object's type descriptor. The runtime wrapper verifies descriptor compatibility in debug builds and at unsafe ABI boundaries, but ordinary generated code does not carry per-element dynamic tags beyond each object's descriptor pointer.

This intentionally trades allocation and indirection for a much smaller implementation surface. Later optimizations may specialize storage internally, but specialized collections must remain observationally equivalent to a vector of object references.

### 11.3 Maps, sets, and counters

Reuse Rust hash collections behind opaque GC objects:

```text
Map[K, V]    -> Rust HashMap<DynamicKey, GcRef>
Set[T]       -> Rust HashSet<DynamicKey>
Counter[T]   -> Rust HashMap<DynamicKey, GcRef> // values are Int objects
```

`DynamicKey` stores a rooted `GcRef` and its type descriptor. Its Rust `Hash` and `Eq` implementations delegate to descriptor functions generated or selected by the compiler. The static type checker guarantees that one collection instance receives only the declared key and value types.

Collection methods take and return `GcRef`. For example:

```rust
#[no_mangle]
pub extern "C" fn praxis_vec_push(
    ctx: *mut RuntimeContext,
    vec: GcRef,
    value: GcRef,
) -> GcRef; // Unit on success, fault sentinel protocol on failure
```

### 11.4 Runtime object descriptors

Each GC object type has a descriptor:

```rust
struct TypeDescriptor {
    id: TypeId,
    name: &'static str,
    size: usize,
    align: usize,
    trace: unsafe fn(*mut u8, &mut Tracer),
    drop_value: unsafe fn(*mut u8),
    format: unsafe fn(*const u8, &mut Formatter),
    equals: Option<unsafe fn(*const u8, *const u8) -> bool>,
    hash: Option<unsafe fn(*const u8, &mut DynamicHasher)>,
}
```

Exact Rust types may differ, but all operations must be centralized in descriptors rather than scattered type switches.

### 11.5 Reallocation safety

Generated code must not retain pointers into a Rust vector across an operation that may mutate capacity.

Safe initial strategy:

- Keep all indexed access behind runtime calls.
- Later expose data pointers only within compiler-proven non-mutating regions.
- Reload the data pointer after every possible growth operation.

### 11.6 ABI versioning

The runtime ABI is private to one Praxis executable build. Still, define a runtime ABI version constant and assert compiler/runtime agreement at startup to catch accidental internal mismatch.

---

## 12. Garbage collector

### 12.1 Initial collector

Implement a precise, non-moving, single-threaded mark-and-sweep collector.

Reasons:

- Stable object addresses simplify Rust collection wrappers.
- No write barrier is required.
- Cranelift code can use ordinary opaque pointers.
- Debugger snapshots can retain references safely.
- Advent of Code workloads are short-lived and generally moderate in heap size.

### 12.2 Object header

Conceptual layout:

```text
GcHeader {
    descriptor pointer
    size or size class
    mark bits
    allocation flags
    linked-list or page metadata
}
object payload
```

### 12.3 Root tracking

Use compiler-managed shadow-stack frames or explicit root frames.

Every language value is a GC reference. A function roots references live across allocation safepoints; MIR liveness computes the minimal root set. There is no separate pointer-kind analysis for primitive versus composite locals.

Runtime roots include:

- Current generated frames.
- Global values.
- Interned texts.
- Input buffers.
- Crash snapshots.
- Active debugger-expression arguments.

### 12.4 Safepoints

Initial safepoints:

- Every GC allocation.
- Runtime calls that may allocate.
- Selected loop backedges for long allocation-free loops only if interruption support is added.

### 12.5 Finalization

No user-visible finalizers.

The collector invokes internal drop functions during sweep so Rust collections release their backing allocations.

### 12.6 Text slices

A source slice stores:

```text
owner: GcRef
start: usize  // private runtime metadata
length: usize // private runtime metadata
```

Never expose a raw interior pointer as a long-lived language value. Runtime operations may calculate temporary pointers while the owner is rooted.

---

## 13. Intermediate representations

### 13.1 Lossless syntax tree

The parser should produce a lossless tree retaining trivia. This is required for:

- Formatter.
- Language server incremental edits.
- Accurate diagnostics.
- Code actions.

Use immutable green nodes plus lightweight red wrappers, or an equivalent rowan-style design.

### 13.2 AST

The AST exposes typed node wrappers over syntax nodes. It should avoid copying source strings.

### 13.3 HIR

HIR resolves names and removes surface sugar:

- Top-level statements become generated `main`.
- Method calls become resolved intrinsic or function calls.
- `for` becomes explicit sequence iteration.
- Pattern matching becomes a structured decision representation.
- `read` and `parse` parser expressions become typed parser plans.
- String interpolation becomes an `Interp` node: the literal fragments' decoded
  text paired with the holes' expressions (ADR-147).

### 13.4 Typed HIR

Every expression and pattern has an interned type ID. Store source spans and inferred substitutions.

### 13.5 MIR

MIR contains:

- Basic blocks.
- Explicit branches.
- Local slots containing `GcRef` for every language value.
- Typed reference values plus explicitly marked transient scalar payload temporaries.
- Calls.
- Allocation instructions.
- Bounds and overflow checks.
- Fault edges.
- GC safepoints.
- Debug-local metadata.

MIR does not need to be SSA initially. The Cranelift lowering layer creates SSA values and block parameters.

### 13.6 Monomorphization

Inferred polymorphic functions are instantiated for concrete use sites.

Cache instances by:

```text
FunctionId + canonical type arguments + relevant representation choices
```

The user never writes type arguments.

---

## 14. Compiler and repository architecture

Suggested Cargo workspace:

```text
praxis/
  Cargo.toml
  crates/
    praxis-cli/
    praxis-source/
    praxis-syntax/
    praxis-parser/
    praxis-ast/
    praxis-hir/
    praxis-typeck/
    praxis-input-parser/
    praxis-mir/
    praxis-codegen-cranelift/
    praxis-runtime/
    praxis-stdlib/
    praxis-debugger/
    praxis-lsp/
    praxis-test-support/
  editors/
    vscode/
  tests/
    ui/
    parser/
    typecheck/
    run-pass/
    run-fault/
    input-parsers/
    aoc-corpus/
```

### 14.1 Crate responsibilities

| Crate | Responsibility |
|---|---|
| `praxis-source` | files, spans, line maps, source snapshots |
| `praxis-syntax` | token and syntax node definitions |
| `praxis-parser` | ordinary language parser and recovery |
| `praxis-ast` | typed syntax wrappers |
| `praxis-hir` | name resolution and HIR |
| `praxis-typeck` | type interning, inference, capability resolution |
| `praxis-input-parser` | parser-expression lexer, template parser, type synthesis, parser plans |
| `praxis-mir` | lowering, CFG, liveness, fault and GC analysis |
| `praxis-codegen-cranelift` | JIT module and ABI lowering |
| `praxis-runtime` | GC, collections, text, I/O, runtime ABI |
| `praxis-stdlib` | compiler-known functions and method catalog |
| `praxis-debugger` | crash snapshots and REPL |
| `praxis-lsp` | LSP transport and compiler queries |
| `praxis-cli` | commands and integration |

### 14.2 Shared compiler database

The CLI and LSP must share the same front-end query API.

Conceptual queries:

```text
source_text(file)
lex(file)
parse(file)
lower_ast(file)
module_scope(file)
resolve_name(position)
infer_function(function)
type_of(expression)
input_parser_at(position)
completion_context(position)
references(symbol)
```

Use a revisioned query cache. A library such as Salsa may be evaluated, but the architecture must not depend on undocumented behavior. A custom dependency-tracked cache is acceptable.

---

## 15. Language server

### 15.1 Process model

`praxis lsp` runs a JSON-RPC Language Server Protocol process over stdio.

The VS Code extension launches it and sends workspace configuration.

The server maintains:

- Open-document overlays.
- Source revisions.
- Parsed syntax trees.
- Per-function type-inference caches.
- Symbol indexes.
- Standard-library method metadata.

### 15.2 Required first-release features

#### Diagnostics

- Syntax errors with recovery.
- Name-resolution errors.
- Type errors.
- Exhaustiveness errors.
- Input-parser syntax and type errors.
- Unused binding warnings (`N011`), configured by naming and nothing else: `_` discards in every
  binding position, and a binding whose name begins with `_` is never warned about. There is no
  flag, setting or per-file switch, and no warning while the file has an error (ADR-167).

Diagnostics should update after a short debounce and must not require a full JIT compile.

#### Hover

Show:

- Inferred variable type.
- Function signature.
- Closure type when useful.
- Record fields.
- Method documentation.
- Input parser result type.

Example hover over `segments`:

```text
Vec[{
    x1: Int,
    y1: Int,
    x2: Int,
    y2: Int,
}]
```

A type variable is shown rather than hidden, and how it is spelled is the whole of what the surface is claiming. A variable some scheme quantifies prints as that scheme names it — `c` in `fn foo(c) { c() }` is `() -> T`, because `foo` is `forall T. (() -> T) -> T`. A variable no scheme quantifies prints `?T`. Every surface that shows a binding's type — hover, inlay hints, completion, signature help — asks the one question, so `?` means the same thing in all of them, and neither spelling can be written back into the source as an annotation.

#### Completion

Contexts:

- Lexical identifiers.
- Fields after `.`.
- Built-in methods based on receiver type.
- Enum cases in patterns.
- Named fields during record construction.
- Input parser constructors outside backticks.
- Capture atom types inside `{...}` in templates.
- Parser named arguments such as `skip`, `fill`, and `ragged`.

#### Signature help

Show signatures for functions and parser constructors:

```text
sections(parser) -> Vec[T]
sections(name: parser, ..., tail: repeated(parser)) -> record
lines(parser) -> Vec[T]
```

#### Navigation

- Go to definition.
- Find references.
- Document symbols.
- Workspace symbols.
- Rename local and top-level symbols.

#### Semantic tokens

Token classes should distinguish:

- Language keywords.
- Types.
- Functions and methods.
- Local variables.
- Record fields.
- Input parser constructors.
- Input template literal text.
- Input capture names.
- Input capture types.

#### Inlay hints

Optional inferred-type hints for:

- Function parameters.
- Bindings with non-obvious anonymous record types.
- Closure parameters.
- Input parser roots.

Keep hints off by default or conservative to avoid visual noise.

#### Formatting

Praxis has no formatter. The milestone skeleton was deleted rather than finished, and the server does not advertise `documentFormattingProvider` or its range and on-type variants, so `Format Document` leaves an editor doing whatever it would do by itself.

### 15.3 Input-parser editor support

The language server must understand whether a cursor is:

- Outside a `read` or `parse` parser expression.
- In parser-expression mode.
- In a backtick template.
- Inside a capture.
- Inside an atomic parser name.

Provide specialized diagnostics such as:

```text
unknown parser constructor `line`
did you mean `lines`?
```

and:

```text
mixed named and anonymous captures are not allowed
```

Hovering a parser expression should show its synthesized result type.

### 15.4 VS Code extension

The extension should be intentionally thin.

Responsibilities:

- Register `.px` files.
- Provide language configuration for comments, brackets, and indentation.
- Launch `praxis lsp`.
- Restart the server after binary updates.
- Expose commands:
  - `Praxis: Run File`
  - `Praxis: Check File`
  - `Praxis: Restart Language Server`
- Provide a TextMate grammar as fallback highlighting before semantic tokens arrive.
- Display debugger output in an integrated terminal.

Do not implement parsing or type logic in TypeScript.

### 15.5 LSP performance targets

These are engineering targets, not hard language semantics:

- Syntax diagnostics for a typical AoC file should feel immediate.
- Local type diagnostics should update without checking unrelated functions.
- Completion should use cached receiver types.
- The LSP must remain responsive when the JIT runtime is not available.

---

## 16. Standard library organization

### 16.1 Prelude

Automatically available:

```text
out dbg panic assert
abs sign min max clamp gcd lcm
pi e
Vec Deque Map Set Counter MinHeap MaxHeap Grid BitSet
Option Some None
bfs bfs_distance bfs_path
dfs dfs_distance dfs_path
dijkstra dijkstra_distance dijkstra_path
a_star_distance a_star_path
flood_fill
```

The graph names are four search families and one naming rule — bare name for the
whole walk, `_distance` for the number, `_path` for the route — set out with
their schemes in §6.5. A\* has no bare form, and `flood_fill` takes no goal so it
has neither suffixed one.

### 16.2 Method catalog

Maintain one machine-readable method catalog consumed by:

- Type checker.
- HIR lowering.
- Code generation.
- Documentation generator.
- Language server completion and hover.

Suggested fields:

```text
receiver pattern
method name
parameter type pattern
result type pattern
purity/fault flags
allocation flag
runtime symbol or intrinsic lowering
documentation
stability status
```

Avoid duplicating method signatures across crates.

### 16.3 Formatting

All built-in values support debugger formatting. User-visible `out` formatting is structural and deterministic.

A debugger `locals` row cuts a long value at an element boundary to fit its one line; `p` and `heap` print a value whole, and `heap` adds only its type.

---

## 17. Testing strategy

### 17.1 Test categories

#### Lexer and parser tests

- Golden syntax trees.
- Error recovery.
- Unicode and escape handling.
- Backtick template boundaries.

#### Type-checker tests

- Inference snapshots.
- Capability failures.
- Anonymous record unification.
- Closure captures.
- Recursive functions.
- Exhaustiveness.

#### Input-parser tests

- Every parser constructor.
- Nested result types.
- Exact source spans.
- Whitespace behavior.
- Heterogeneous sections.
- Partial-value capture on faults.
- Representative AoC formats.

#### MIR and codegen tests

- MIR snapshots.
- Primitive arithmetic.
- Branches and loops.
- Calls and recursion.
- Fault edges.
- GC root liveness.

#### Runtime tests

- Vector reallocation.
- Map/set hashing and equality.
- GC tracing and sweep.
- Text slicing.
- Fault translation without panic escape.

#### Debugger tests

- Frame snapshots.
- Local value formatting.
- Expression evaluation.
- Restart and reload.
- Noninteractive fault output.

#### LSP tests

- Diagnostics after incremental edits.
- Completion snapshots.
- Hover types.
- Rename safety.
- Input-template semantic tokens.

### 17.2 UI test format

Use source files with expected annotations or separate `.stderr` snapshots:

```text
tests/ui/type-mismatch.px
tests/ui/type-mismatch.stderr
```

Provide a bless mode for intentional diagnostic updates.

### 17.3 AoC corpus

Create a legal, local corpus of handcrafted format-equivalent fixtures rather than copying proprietary puzzle text wholesale.

Cover at least:

- One integer per line.
- Two whitespace-separated columns.
- CSV integers.
- Fixed textual templates.
- Blank-line groups.
- Header plus repeated sections.
- Grid.
- Ragged grid plus command stream.
- Fixed-width diagram plus commands.
- Repeated labeled blocks.
- Nested list values.
- Token scan inside noisy text.
- Boolean gate lines.

Every fixture must include:

- Parser expression.
- Expected synthesized type.
- Expected parsed value.
- At least one failing input and expected diagnostic.

### 17.4 Fuzzing

Fuzz targets:

- Ordinary lexer/parser.
- Input-parser expression parser.
- Template parser.
- Type inference unification.
- Runtime collection wrapper boundaries.
- Formatter idempotence.

The compiler must never crash or hang on malformed source. It should produce diagnostics or a controlled internal-error report.

---

## 18. Performance strategy

### 18.1 First priorities

Optimize compilation latency before peak execution speed.

Initial optimization passes:

- Constant folding.
- Dead-block removal.
- Simple copy propagation.
- Inlining of tiny intrinsic wrappers.
- Sequence pipeline fusion.
- Obvious bounds-check elimination.
- Escape analysis for small closure environments.

### 18.2 Allocation strategy

Start with the normative all-object representation for every scalar and composite value. Optimize only after profiling, and preserve the uniform language-level reference semantics.

Potential later optimizations:

- Tagged or interned small scalar objects.
- Allocation elimination for non-escaping temporary scalar results.
- Specialized backing storage hidden behind the same collection ABI.
- Stack promotion of non-escaping objects with debugger-safe materialization.
- Arena allocation for parser-generated short-lived objects.
- Generational GC.
- Inline small text slices.

### 18.3 Benchmark suites

Maintain separate benchmarks for:

- Front-end latency.
- Input parsing throughput.
- JIT code generation.
- Integer loops.
- Grid traversal.
- Hash-map-heavy workloads.
- Sequence pipelines.
- GC stress.
- LSP incremental updates.

---

## 19. Milestone plan

Each milestone is a gate. Do not begin large work from a later milestone until the current gate passes its acceptance suite. Small preparatory interfaces are allowed when they reduce rework.

### Milestone 0: Workspace and contracts

**Deliverables**

- Cargo workspace and crate skeletons.
- CI for formatting, linting, tests, and documentation.
- Source span and diagnostic data structures.
- Runtime ABI design document encoded as Rust types.
- Method catalog schema.
- Test harness with snapshot support.

**Acceptance criteria**

- `cargo test --workspace` passes.
- A dummy `.px` file can be loaded and diagnosed through the CLI.
- CI rejects formatting and clippy regressions.
- No crate dependency cycles.

### Milestone 1: Lossless syntax and basic parser

**Deliverables**

- Lexer.
- Lossless syntax tree.
- Parser for literals, bindings, blocks, calls, functions, arithmetic, `if`, `while`, and `out` calls.
- Error recovery sufficient for LSP use.
- Basic formatter skeleton.

**Acceptance criteria**

- Golden syntax tests cover valid and invalid files.
- Parser produces multiple diagnostics from one malformed file.
- Formatter is idempotent on milestone syntax.
- No panic on fuzzed token streams.

### Milestone 2: Name resolution and core type inference

**Deliverables**

- Scopes and symbol IDs.
- Built-in static types.
- Function inference.
- Tuples.
- `var`, assignment, and Rust-style shadowing.
- Basic method catalog lookup.
- User-facing type diagnostics.

**Acceptance criteria**

- Infer non-recursive function parameters and return values from use.
- Accept `var a = 4; var a = "Foo"` and resolve each occurrence to the correct symbol.
- Resolve a shadowing initializer against the previous binding.
- Reject cross-type `var` reassignment.
- Hover query returns the inferred type and symbol identity for each shadowed occurrence.

### Milestone 3: Uniform object heap and collector

**Deliverables**

- `GcRef` and object header representation.
- Type descriptors for `Unit`, `Bool`, `Int`, `Byte`, `Char`, and `Text`.
- Precise non-moving mark-and-sweep collector.
- Root-frame API and runtime context.
- Immortal singleton support for `Unit` and booleans.
- Allocation and payload access helpers.

**Acceptance criteria**

- Every runtime value in interpreter/runtime tests is a `GcRef`.
- Scalar allocation, tracing, formatting, equality, and collection work correctly.
- GC stress tests preserve nested references.
- No source-language storage slot or public runtime wrapper uses an unboxed scalar ABI.

### Milestone 4: Cranelift JIT core and fault protocol

**Deliverables**

- MIR for object-based control flow.
- Cranelift lowering.
- Uniform `fn(RuntimeContext*, GcRef...) -> GcRef` calling convention.
- JIT symbol registration and generated top-level entry point.
- Boxed arithmetic, comparison, branching, loops, and function calls.
- Pending-fault state, generated checks, and source maps.

**Acceptance criteria**

- Execute boxed integer arithmetic, branches, loops, and recursive function calls.
- No object files or linker invocation.
- Overflow and division-by-zero return to the host without Rust unwinding.
- Named locals are available as `GcRef` values in fault snapshots.

### Milestone 5: Text, Vec, bindings, and debug metadata

**Deliverables**

- Immutable `Text` and source slices.
- Rust-backed `Vec<GcRef>`.
- Basic collection methods and structural formatting.
- GC-managed cells for captured `var` bindings.
- Debug frame registration with shadowed-symbol metadata.

**Acceptance criteria**

- Vector growth and nested vectors survive collection.
- Object mutation through a binding, reassignment, and closure-shared cells follow the specified semantics.
- Shadowed locals are distinguishable in debugger frames by source name and symbol ID.
- Missing/index faults preserve collection locals in snapshots.

### Milestone 6: Input parser v1 and `read`

**Deliverables**

- Prefix `read parser_expression` syntax.
- `parse(text, parser_expression)` syntax.
- Lazy process-input source buffering.
- Parser-expression lexer and parser.
- Backtick template parser.
- Atomic parsers: `int`, `char`, `word`, `text`, `rest`, `digit`.
- Constructors: `lines`, `sections`, `csv`, `ws`, `sep`, `grid`.
- Compile-time result-type synthesis.
- Source-aware input faults.

**Acceptance criteria**

- Parse all simple corpus fixtures without user string manipulation.
- Bind `read` results with `var`.
- Multiple `read` expressions deterministically parse the same complete source buffer.
- Hover over a `read` result binding displays the synthesized nested type.
- Whitespace outside backticks never affects parsing.
- Parse mismatch enters the fault pipeline with input and parser spans.

### Milestone 7: Records, enums, pattern matching, and closures

**Deliverables**

- Nominal records and enums.
- Anonymous structural records from parser expressions.
- Pattern matching and exhaustiveness.
- Closures and GC environments.
- Structural equality and hashing descriptors.
- Monomorphized inferred polymorphism.

**Acceptance criteria**

- Store parser-generated records in vectors and maps.
- Use tuples and records as set/map keys.
- Compile closure pipelines with captured values.
- Reject non-exhaustive matches.

### Milestone 8: Full collection set and sequence pipelines

**Deliverables**

- `Map`, `Set`, `Counter`, `Deque`, heaps, `BitSet`, complete `Grid`.
- Closed method catalog.
- Lazy internal sequence representation.
- Pipeline lowering and basic fusion.
- Graph algorithms.

**Acceptance criteria**

- Solve representative grid, BFS, Dijkstra, counting, and frequency fixtures.
- Counter missing values behave as zero.
- `min=` and `max=` map updates work.
- Method completion data is generated from the same catalog used by the compiler.

### Milestone 9: Input parser v2

**Deliverables**

- Named heterogeneous `sections`.
- `repeated` tail sections.
- `block`.
- `matrix` or finalized grid-matrix design.
- `optional`.
- `choice` generated enums.
- `scan`.
- Ragged grids.
- Fixed-width diagram helper if corpus evidence still justifies it.

**Acceptance criteria**

- Parse bingo-style input.
- Parse almanac-style repeated mapping sections.
- Parse repeated labeled blocks.
- Parse grid plus folded command stream.
- Parse noisy embedded instructions.
- Every complex fixture has a useful failure diagnostic and partial parse state.

### Milestone 10: Crash debugger REPL

**Deliverables**

- Terminal crash REPL.
- Stack/frame navigation.
- Local display.
- Read-only expression evaluator through JIT.
- Input/parser context commands.
- Restart and reload.
- Noninteractive fallback behavior.

**Acceptance criteria**

- Inspect scalar-object, text, record, vector, map, and grid locals.
- Evaluate expressions using selected-frame locals.
- Reload after editing and rerun with identical input.
- GC retains all objects reachable from snapshots.
- No command can mutate or resume a faulted state in v1.

### Milestone 11: Language server MVP and VS Code extension

**Deliverables**

- `praxis lsp` process.
- Document synchronization and incremental source revisions.
- Diagnostics.
- Hover.
- Completion, including receiver methods.
- Signature help.
- Go-to-definition.
- Document symbols.
- Semantic tokens.
- Thin VS Code extension.

**Acceptance criteria**

- Editing a typical puzzle file updates diagnostics without running JIT code.
- Typing `grid.` suggests valid grid methods with signatures.
- Hovering a parser expression or `read` result displays its inferred result type.
- Input parser constructors and capture types receive distinct semantic highlighting.
- VS Code run/check commands invoke the local Praxis binary.

### Milestone 12: LSP completeness and formatter

**Deliverables**

- Find references.
- Rename.
- Workspace symbols.
- Inlay hints.
- Stable formatter.
- Code actions for common mistakes.
- Method and parser documentation in hover.

**Acceptance criteria**

- Rename updates all valid references and rejects unsafe collisions.
- Formatter preserves template semantics byte-for-byte except documented escape normalization.
- Code actions can fix misspelled parser constructors and add missing match arms.

### Milestone 13: Corpus validation and performance hardening

**Deliverables**

- Broad format-equivalent AoC corpus.
- Benchmark suite.
- Compilation and runtime profiling.
- Iterator fusion improvements.
- GC and collection tuning.
- Diagnostic polish.

**Acceptance criteria**

- Representative puzzles from many years require no manual line splitting for normal parsing.
- Typical programs use few or no type annotations.
- No known compiler crashes in fuzz and corpus tests.
- Watch mode supports repeated compile-run cycles without unbounded generation or heap growth.

### Milestone 14: Release packaging

**Deliverables**

- Versioned CLI release.
- VS Code extension package.
- Installation documentation.
- Language reference.
- Input parser reference.
- Runtime/debugger guide.
- Examples repository.

**Acceptance criteria**

- Clean install on supported platforms.
- VS Code discovers and starts the language server.
- Example suite passes from installed artifacts.
- Release checklist and compatibility notes are complete.

---

## 20. Coding-agent execution rules

A coding agent implementing this design should follow these rules:

1. Treat this document as the current contract. Record deliberate deviations in `docs/decisions/` before implementing them.
2. Keep the compiler front end independent from Cranelift and the runtime.
3. Never duplicate type or method knowledge between compiler and LSP.
4. Never expose Rust `Vec`, `HashMap`, or other layout assumptions to generated code.
5. Never allow a Rust panic to unwind through JIT-generated frames.
6. Keep source spans on all syntax, HIR, parser-expression, and diagnostic nodes.
7. Add snapshot tests with each diagnostic or syntax feature.
8. Add a run-pass and run-fault test with each code-generation feature.
9. Add a language-server test with each new completion-visible method.
10. Prefer simple closed implementations over extensible user-facing mechanisms.
11. Do not optimize representation before a benchmark identifies a bottleneck.
12. Do not advance a milestone while its acceptance criteria are failing.

### 20.1 Definition of done for a feature

A feature is done only when it has:

- Syntax or API documentation.
- Front-end tests.
- Type-checker tests where applicable.
- Runtime or codegen tests where applicable.
- Diagnostics for invalid use.
- LSP metadata when user-facing.
- No new unhandled panic path.
- Formatter coverage if syntax changes.

### 20.2 Pull request sizing

Prefer vertical slices that demonstrate one behavior end to end. Example:

```text
parse Vec.push call
-> resolve method
-> type-check argument
-> lower to MIR
-> emit runtime call
-> execute test
-> expose completion and hover
```

Avoid large horizontal changes that add many AST nodes without executable or diagnosable behavior.

---

## 21. Open design decisions

These items are intentionally deferred and should be decided through small prototypes:

1. Whether `Matrix[T]` exists separately from `Grid[T]`.
2. Whether `GcRef` remains a raw non-null pointer or later adopts an internal tagged-pointer optimization without changing semantics.
3. Whether anonymous records canonicalize field order or preserve order in identity.
4. Whether general recursive functions require complete signatures or only one anchor annotation.
5. Whether parser templates permit multiline content in v1.
6. Whether exact ordinary spaces inside templates need a shorter escape than `\x20`.
7. Whether the LSP query engine uses Salsa or a custom revision cache.
8. Whether debugger expression functions can allocate freely or use a separate temporary heap generation.
9. Whether any specialized collection backing stores are justified after profiling while retaining the uniform object ABI.
10. Which operating systems are required for the first packaged release.

None of these decisions should block milestones 0 through 5.

---

## Appendix A: Input parser grammar sketch

This is illustrative EBNF, not the final parser source.

```text
read_expr       := "read" parser_expr
parse_expr      := "parse" "(" expression "," parser_expr ")"

parser_root     := parser_expr EOF

parser_expr     := atom
                 | template
                 | call

atom            := IDENT

template        := BACKTICK template_part* BACKTICK

template_part   := template_literal
                 | capture

capture         := "{" IDENT ":" parser_expr "}"
                 | "{" parser_expr "}"

call            := IDENT "(" arguments? ")"

arguments       := argument ("," argument)* ","?

argument        := parser_expr
                 | IDENT ":" parser_expr

// Parser-expression whitespace and comments are ignored.
// Template bytes are handled by the template lexer.
```

Static validation distinguishes parser names, capture types, named arguments, and generated-result field collisions. The ordinary language parser recognizes `read` as a prefix expression and delegates the following token range to the parser-expression grammar.

---

## Appendix B: Runtime ABI sketch

```rust
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct GcRef(*mut GcHeader);

#[repr(C)]
pub struct RuntimeContext {
    pub heap: *mut Heap,
    pub pending_fault: *mut Fault,
    pub debug_top: *mut DebugFrame,
    pub input_source: GcRef,
    pub current_generation: u64,
    // Additional private fields.
}

// Generated-language ABI:
// fn(ctx: *mut RuntimeContext, args: GcRef...) -> GcRef

#[no_mangle]
pub extern "C" fn praxis_int_add(
    ctx: *mut RuntimeContext,
    left: GcRef,
    right: GcRef,
) -> GcRef;

#[no_mangle]
pub extern "C" fn praxis_vec_new(
    ctx: *mut RuntimeContext,
    element_type: *const TypeDescriptor,
) -> GcRef;

#[no_mangle]
pub extern "C" fn praxis_vec_push(
    ctx: *mut RuntimeContext,
    vec: GcRef,
    value: GcRef,
) -> GcRef;

#[no_mangle]
pub extern "C" fn praxis_vec_get(
    ctx: *mut RuntimeContext,
    vec: GcRef,
    index: GcRef,
) -> GcRef;
```

All arguments and return values are object references. Wrappers validate descriptors where required, set `pending_fault` on failure, and return a valid sentinel object such as `Unit` when control must unwind through generated fault checks.

## Appendix C: Input examples

### C.1 One number per line

```praxis
var values = read lines(int)
```

### C.2 Two columns

```praxis
var rows = read lines(`{left:int} {right:int}`)
```

### C.3 CSV program

```praxis
var program = read csv(int)
```

### C.4 Blank-line groups

```praxis
var groups = read sections(lines(int))
```

### C.5 Rules and updates

```praxis
var data = read sections(
    rules: lines(`{before:int}|{after:int}`),
    updates: lines(csv(int)),
)
```

### C.6 Bingo

```praxis
var bingo = read sections(
    draws: csv(int),
    boards: repeated(matrix(int)),
)
```

### C.7 Grid and commands

```praxis
var data = read sections(
    map: grid(char),
    moves: chars(one_of("^v<>"), skip: whitespace),
)
```

### C.8 Repeated map sections

```praxis
var almanac = read sections(
    seeds: block(`seeds: {values:ws(int)}`),
    maps: repeated(block(
        `{source:word}-to-{destination:word} map:`,
        ranges: lines(`{destination:int} {source:int} {length:int}`),
    )),
)
```

### C.9 Noisy instruction scanning

```praxis
var instructions = read scan(choice(
    Multiply: `mul({left:int},{right:int})`,
    Enable: `do()`,
    Disable: `don't()`,
))
```

---

## Appendix D: First end-to-end demo target

The first public demo should support this program:

```praxis
var pairs = read lines(`{left:int} {right:int}`)

var left = pairs.map(|p| p.left).sorted()
var right = pairs.map(|p| p.right).sorted()

var distance = left
    .zip(right)
    .map(|(a, b)| abs(a - b))
    .sum()

var counts = right.frequencies()
var similarity = left
    .map(|value| value * counts[value])
    .sum()

out(distance)
out(similarity)
```

This demo forces the implementation to integrate:

- Input parsers.
- Anonymous records.
- Vectors.
- Closures.
- Sorting.
- Zip and map pipelines.
- Counter/map lookup.
- Integer arithmetic.
- Output.
- Type hints in the LSP.
- Runtime faults and debug state if input or indexing fails.

It is a better integration target than isolated language syntax because it represents the intended daily workflow.
