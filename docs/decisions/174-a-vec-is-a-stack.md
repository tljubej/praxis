# ADR-174: A `Vec` is a stack, and its two reads differ only in what they change

**Date:** 2026-10-26 · **Status:** accepted

## Context

collections.md said a `Vec` had "no `contains`, `pop`, `insert`, `remove`,
`first` or `last`", and listed `pop` among the absences "a reader coming from
Python or Rust will look for". So a stack was a `Deque` used from one end, and
`v[v.len() - 1]` was how a program looked at its top.
[Handover 33](../handovers/33-what-the-docs-pass-left.md) item 23 asked for
`pop` and `last`, both faulting on empty, and marked it as reversing a choice
the book states. The user said yes to reversing it, choosing both rows
faulting over `last` answering an `Option`, `pop` alone, or neither.

## Decision

### 1. `pop()` removes and answers the last element; `last()` answers it

`Vec[T].pop() -> T` is impure; `Vec[T].last() -> T` is pure. They are the only
two rows a stack needs that `push` and `is_empty` do not already give, and the
catalog says so: they differ in exactly the purity column.

That column is visible from a program. The crash debugger's `p` refuses an
impure call, so `p stack.last()` answers and `p stack.pop()` is refused — the
distinction `MinHeap.peek` and `pop` already draw.

### 2. Both fault `EmptyCollection` on an empty vector

As `Deque.pop_back`, `MinHeap.peek` and `min()` do, and for enums.md's reason:
a stack is popped after it is checked, so an empty one is a mistake in the
program rather than domain-level absence, and an `Option` would put an unwrap at
every call site for a case the caller has already ruled out. A program that does
want absence has `is_empty()`.

### 3. `first`, `insert` and `remove` stay out

`v[0]` is the first element, and an empty vector's `v[0]` already faults.
`insert` and `remove` at an index are linear-time shuffles that the handover did
not ask for and that no puzzle shape forced; a `Deque` covers the front. They
remain `Y110`.

### 4. Popping during a `for` over the vector ends the loop

A `for` over a `Vec` indexes it in place and re-reads its length every step
(ADR-066), and every read is bounds-checked. So a `pop` in the body shortens
the walk rather than letting it read a slot the pop gave up. This is the same
fact that makes a `push` in the body visible to the loop, stated for the
other direction, and it needed no change.

## Consequences

- Two wrappers, `Faults` and not `Allocates`: they hand back an element that
  was already in the heap, and a pop keeps the spine's capacity, so no growth
  is charged or refunded.
- collections.md's Vec table gains both rows and a "A `Vec` is a stack"
  section; the absence sentences lose `pop` and `last`. `contains` stays absent
  until item 22's ADR.
- The catalog grows by two rows.

**The gates.** `jit::pop_removes_the_last_element_and_last_reads_it_in_place`,
`pop_and_last_on_an_empty_vec_fault_empty_collection`,
`a_vec_popped_inside_its_own_loop_ends_the_loop` and
`a_vec_is_a_stack_of_any_element_type` all failed before this change.
`runtime::abi::pop_shortens_and_last_does_not_and_both_fault_when_empty` is the
wrapper half, and `builtins::a_stacks_two_reads_differ_only_in_purity` pins
decision 1's column and decision 3's absences. The book's
`collections/vec-stack-debugger` session is decision 1 as a reader sees it, and
`tests/aoc-corpus/adr174_vec_as_a_stack.px` runs AoC 2022 day 5's crane.
