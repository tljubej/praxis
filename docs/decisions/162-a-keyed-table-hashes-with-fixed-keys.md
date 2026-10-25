# ADR-162: A keyed table hashes with fixed keys, so a lookup answers the same way on every run

**Date:** 2026-10-25 · **Status:** accepted

## Context

`Map`, `Set` and `Counter` are std's `HashMap`/`HashSet` keyed by `DynamicKey`,
and the graph helpers' visited sets and cost tables are the same. All of them
used the default hasher, `RandomState`, which seeds every table with fresh
random keys. `DynamicKey`'s own `Hash` is a deterministic structural hash; the
seed entered only through the table.

Every program-visible *order* was already independent of that seed: iteration,
printing and `keys()`/`values()` sort by the key's own order (ADR-138), and
`unique` and `frequencies` keep first-occurrence order. One answer was not.

```praxis
struct Point { x: Int, y: Int }

var p = Point { x: 1, y: 2 }
var seen = Set()
seen.insert(p)
p.x = 99
out(seen.contains(p))
```

A record is accepted as a key and a record field is assignable — the one hole
in the mutable-key rule (`Y014`), which [collections.md](../book/src/language/collections.md)
documents. After the field store, `contains(p)` hashes `{ x: 99, y: 2 }`, and
it finds the stored entry exactly when that new hash happens to probe the
entry's slot with a matching tag — about one table in 128 for a one-entry
table. Which tables those are was the seed's choice, so the same program
printed `false` on most runs and `true` on a few: 4 in 300 in
[handover 33](../handovers/33-what-the-docs-pass-left.md) item 1, and the
book's `record-key-mutation` example failed `book-verify` about one run in
seventy-five until `f2ae255` stopped asking the question. The book promises in
two places that a program's answer never depends on a hash table's seed.

## Decision

**Every table keyed by a `DynamicKey` hashes with SipHash under fixed keys.**
`praxis_runtime::dynamic_key` names the hasher once —
`KeyHasher = BuildHasherDefault<DefaultHasher>` — and two aliases over it,
`KeyMap<V>` and `KeySet`, which are the only table types the runtime keys by a
Praxis value: the three collections' payloads, the graph helpers' `Seen`, cost
and parent tables, and the side tables `unique` and `frequencies` build.

The aliases are what make a seeded table hard to build by accident:
`HashMap::new()` and `HashSet::new()` exist only for `RandomState`, so a field
or local of type `KeyMap`/`KeySet` cannot be initialized with them and has to
be written `KeyMap::default()`.

The mutated-key lookup is still **wrong** — no structural hash can find a key
that changed after it was stored, and refusing the field store is a language
decision this record does not make — but it is now **reproducibly** wrong,
which is what the determinism promise needs. With these keys the example above
prints `false`, as the book now says.

HashDoS, which the random seed defends against, is outside this language's
threat model: the input is the user's own puzzle file. `DefaultHasher`'s
algorithm is not guaranteed across Rust releases, so "the same answer every
run" means every run of one build; across toolchains it is the iteration
*order* that has to stay stable, and that never depended on the table.

## Cost

Measured with `benchmarks/ab.py`, paired, A,B,B,A, arm A this tree with
`KeyHasher` set back to `RandomState` and arm B this tree:

| pass | `hashwork` | `bfs` | controls (`collatz`, `primes`) |
|---|---|---|---|
| [1](../../benchmarks/ab-ADR162.json) | +5.1% ± 9.6% | +4.1% ± 11.9% | +0.2%, +0.4% |
| [2](../../benchmarks/ab-ADR162-pass2.json) | +0.2% ± 2.3% | −3.3% ± 9.7% | +0.6%, +0.9% |

(Positive means arm B, fixed keys, is faster; the bar is the scaled MAD of the
paired ratios.) **The clock cannot tell the two apart.** No delta resolves in
either pass, and `bfs` does not even keep its sign between them. That is the
expected answer rather than a disappointing one: `RandomState` and
`BuildHasherDefault<DefaultHasher>` run the *same* SipHash-1-3 over the same
bytes, and differ only in where a table gets its keys — a thread-local read
per table against a constant — and in `RandomState`'s two words per table.
There is no instruction-count tool on this machine (`perf` and `valgrind` are
absent), so the count `ab.py` asks for in place of an unresolved ratio is not
here; the argument that the hashing work is identical stands in for it.

Both passes ran with `--max-load 1.5`, and both JSON files carry that caveat.
On this Linux machine the measurement's own single-threaded runs lift the
1-minute load past 0.5 within half a minute, and the gate is re-asked after
every benchmark, so seven attempts at the default ceiling were voided by the
sweep itself after its first long benchmark — one after `vm`, six after
`hashwork` — each with no competing process, and each `hashwork` row within 2%
of even. The load was identified — the
measurement plus an idle desktop — and steady, which is the case the flag
exists for.

## Consequences

- The `Map`/`Set`/`Counter` payloads shrink by `RandomState`'s two words.
  Generated code reads none of those payloads (`RUNTIME_ABI_VERSION`'s doc lists
  what it reads), so no ABI bump is owed.
- `record-key-mutation.px` asks `seen.contains(p)` again, and collections.md's
  "one hole" paragraph and iteration-order sentence say the stronger thing they
  said before `f2ae255`.
- Gate: `maps::tests::a_mutated_record_key_is_found_or_not_the_same_way_on_every_run`
  — 400 fresh runtimes, each asking a `Set`, a `Map` and a `Counter` about a
  mutated record key, all required to agree (and to answer `false`). On a
  seeded hasher it disagrees with probability above 1 − 10⁻⁴; it failed 20 runs
  out of 20 before the change.
