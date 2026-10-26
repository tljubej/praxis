//! The built-in method catalog (§16.2): one structured table of every built-in
//! method.
//!
//! This is the **single source of truth** the type checker, HIR lowering, and
//! code generator consume (rule 20.3). [`builtin_catalog`] returns a finalized,
//! duplicate-free [`MethodCatalog`]; the builder rejects any duplicate
//! `(receiver, name, arity)` triple so an accidental overload is impossible
//! ("make illegal states unrepresentable").

use crate::abi;
use crate::catalog::MethodCatalog;
use crate::type_pattern::{CollectionCtor, ScalarType};
use crate::{MethodEntry, MethodLowering, Purity, TypePattern};

/// The `Vec[T]` receiver pattern, used by every Vec method entry.
fn vec_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![TypePattern::var("T")],
    }
}

/// Build the finalized built-in method catalog.
///
/// # Panics
/// Panics if two entries share a `(receiver, name, arity)` triple — that is a
/// build-time catalog bug, never a user-facing condition.
#[must_use]
pub fn builtin_catalog() -> MethodCatalog {
    MethodCatalog::build()
        .entry(vec_push())
        .entry(vec_len())
        .entry(vec_get())
        .entry(vec_is_empty())
        .entry(vec_to_text())
        // A stack's two reads (ADR-174): `pop` mutates, `last` does not.
        .entry(vec_pop())
        .entry(vec_last())
        // Membership (ADR-173). Concrete rows on the three iterables that had
        // none: a generic `Iterable.contains` would shadow `Set`'s, `Map`'s and
        // `BitSet`'s, and `Map`'s asks about keys where a Map yields pairs.
        .entry(vec_contains())
        .entry(deque_contains())
        .entry(range_contains())
        .entry(deque_push_front())
        .entry(deque_push_back())
        .entry(deque_pop_front())
        .entry(deque_pop_back())
        .entry(deque_len())
        .entry(deque_get())
        .entry(deque_is_empty())
        // A rotation in place (ADR-184): one row, the sign is the direction.
        .entry(deque_rotate())
        .entry(map_insert())
        .entry(map_get())
        .entry(map_contains())
        .entry(map_remove())
        .entry(map_len())
        .entry(map_is_empty())
        .entry(set_insert())
        .entry(set_remove())
        .entry(set_contains())
        .entry(set_len())
        .entry(set_is_empty())
        // Set algebra (ADR-180): each answers a new set and changes neither.
        .entry(set_union())
        .entry(set_intersection())
        .entry(set_difference())
        .entry(counter_get())
        .entry(counter_inc())
        .entry(counter_len())
        .entry(counter_is_empty())
        // The largest counts, largest first (ADR-183).
        .entry(counter_most_common())
        .entry(max_heap_push())
        .entry(max_heap_pop())
        .entry(max_heap_peek())
        .entry(max_heap_len())
        .entry(max_heap_is_empty())
        .entry(min_heap_push())
        .entry(min_heap_pop())
        .entry(min_heap_peek())
        .entry(min_heap_len())
        .entry(min_heap_is_empty())
        .entry(bitset_insert())
        .entry(bitset_remove())
        .entry(bitset_contains())
        .entry(bitset_len())
        .entry(bitset_is_empty())
        .entry(grid_width())
        .entry(grid_height())
        .entry(grid_get())
        .entry(grid_set())
        .entry(grid_contains())
        .entry(grid_neighbors4())
        .entry(grid_neighbors8())
        .entry(grid_around4())
        .entry(grid_around8())
        .entry(grid_count4())
        .entry(grid_count8())
        .entry(grid_count4_where())
        .entry(grid_count8_where())
        .entry(grid_positions())
        .entry(grid_cells())
        .entry(grid_row())
        .entry(grid_column())
        .entry(grid_find())
        .entry(grid_find_all())
        .entry(grid_transpose())
        .entry(grid_rotate_left())
        .entry(grid_rotate_right())
        // Pipeline combinators (§6.3, ADR-127). Intrinsics the compiler fuses
        // into a single loop over the source. **One row apiece**, on the generic
        // `Iterable` receiver: `capability::iter_item` already answers "what can
        // I iterate and what does it yield" for eleven collections plus `Text`,
        // and the pipeline reads that rather than keeping a second, smaller
        // answer of its own.
        .entry(seq_map())
        .entry(seq_filter())
        .entry(seq_fold())
        .entry(seq_sum())
        .entry(seq_count())
        .entry(seq_count_if())
        // The barrier combinators (§6.3). Runtime symbols rather than
        // intrinsics — see the block comment above their definitions.
        .entry(seq_sorted())
        .entry(seq_sorted_by_key())
        .entry(seq_unique())
        .entry(seq_reversed())
        .entry(seq_frequencies())
        .entry(seq_join())
        // The two groupings (ADR-149). Barriers too, and the only rows whose
        // result nests a collection inside a collection.
        .entry(seq_chunks())
        .entry(seq_windows())
        // The two selections (ADR-178): every pair, and every k-subsequence.
        // Barriers on the groupings' model.
        .entry(seq_pairs())
        .entry(seq_combinations())
        // The remaining non-barrier combinators. Each is an intrinsic fused by
        // the MIR pipeline recognizer.
        .entry(seq_take())
        .entry(seq_skip())
        // Every n-th element (ADR-179): fused, like `skip`.
        .entry(seq_step_by())
        .entry(seq_take_while())
        .entry(seq_enumerate())
        .entry(seq_zip())
        .entry(seq_flat_map())
        .entry(seq_filter_map())
        .entry(seq_product())
        .entry(seq_min())
        .entry(seq_max())
        .entry(seq_min_by())
        .entry(seq_max_by())
        // By an extracted key (ADR-175): `sorted_by_key`'s closure, fused.
        .entry(seq_min_by_key())
        .entry(seq_max_by_key())
        .entry(seq_any())
        .entry(seq_all())
        .entry(seq_find())
        .entry(seq_position())
        .entry(seq_reduce())
        // The conversions (ADR-127 decision 4). Fused sinks, one per collection
        // with a constructor — a pipeline's currency is `Vec`, and a program
        // that wants a collection back says which one.
        .entry(seq_to_vec())
        .entry(seq_to_set())
        .entry(seq_to_map())
        .entry(seq_to_counter())
        .entry(seq_to_deque())
        .entry(seq_to_min_heap())
        .entry(seq_to_max_heap())
        .entry(seq_to_bitset())
        .entry(text_len())
        .entry(text_int())
        .entry(text_int_radix())
        .entry(text_float())
        .entry(text_is_empty())
        .entry(text_get())
        // The one row on an `Option` (ADR-181): a default for the absent case.
        .entry(option_unwrap_or())
        // Float methods (§4.12). Pure unary math, predicates, conversions, and
        // binary min/max — all lower to `praxis_float_*` runtime wrappers.
        .entry(float_abs())
        .entry(float_sqrt())
        .entry(float_floor())
        .entry(float_ceil())
        .entry(float_round())
        .entry(float_sign())
        .entry(float_to_int())
        .entry(float_to_text())
        .entry(float_is_nan())
        .entry(float_is_infinite())
        .entry(float_min())
        .entry(float_max())
        // The explicit Int→Float widening method (§4.12).
        .entry(int_to_float())
        // The Char/Int conversion pair (ADR-086), written as a pair for the
        // reason §4.12 writes Float.to_int/Int.to_float as one.
        .entry(char_to_int())
        .entry(int_to_char())
        // The other two thirds of the `to_text` family (ADR-143). `Float`'s row
        // is above; all three share one renderer with `out`.
        .entry(int_to_text())
        .entry(char_to_text())
        .entry(int_wrapping_add())
        .entry(int_saturating_add())
        .entry(int_checked_add())
        .entry(int_wrapping_sub())
        .entry(int_saturating_sub())
        .entry(int_checked_sub())
        .entry(int_wrapping_mul())
        .entry(int_saturating_mul())
        .entry(int_checked_mul())
        // The bit operations (ADR-169): methods rather than operators, so they
        // need no precedence and `|` stays the closure delimiter.
        .entry(int_bit_and())
        .entry(int_bit_or())
        .entry(int_bit_xor())
        .entry(int_shl())
        .entry(int_shr())
        // The euclidean remainder and the checked power (ADR-170).
        .entry(int_rem_euclid())
        .entry(int_pow())
        // Subscripts (§4.7/§6.2/§6.4). Six collections read; five of those six
        // also store — every one but the immutable `Text`. See the block comment
        // above `vec_index` for why these are catalog rows.
        .entry(vec_index())
        .entry(vec_index_set())
        .entry(deque_index())
        .entry(deque_index_set())
        .entry(text_index())
        .entry(map_index())
        .entry(map_index_set())
        .entry(counter_index())
        .entry(counter_index_set())
        .entry(grid_index())
        .entry(grid_index_set())
        // …and the updating stores §6.2 writes, on every receiver that has a
        // place to update (ADR-161). Two shapes, and the split is the receiver's
        // own answer about an absent index rather than a preference:
        //
        // * `Map` **inserts**. "An absent entry accepts the first value" is a
        //   semantics no read-modify-write over the rows above can express,
        //   because a subscript read of an absent key faults (§4.7).
        // * `Vec`, `Deque` and `Grid` **replace**, and an index that is not
        //   there faults exactly as their plain store's does. Nothing is
        //   inserted, because nothing in those three ever is.
        //
        // `Counter` has none: its absent keys read as zero rather than as
        // absent, so "keep the smaller" would have to mean something about that
        // zero, and §6.2 does not say what. `Text` has none because it has no
        // store at all.
        .entry(map_index_min())
        .entry(map_index_max())
        .entry(vec_index_min())
        .entry(vec_index_max())
        .entry(deque_index_min())
        .entry(deque_index_max())
        .entry(grid_index_min())
        .entry(grid_index_max())
        // Keyed enumeration: §3.3's `counts.values()`, plus the `Map` siblings.
        .entry(counter_keys())
        .entry(counter_values())
        .entry(map_keys())
        .entry(map_values())
        .finish()
        .expect("built-in catalog must be duplicate-free")
}

// --- Keyed enumeration -------------------------------------------------------
//
// Each answers a `Vec`, so every §6.3 pipeline combinator applies to the result.
// The order is fixed and deterministic (by the key's rendered form), so `keys()`
// and `values()` are index-aligned and a program's *answer* cannot depend on a
// `HashMap`'s per-process seed.

fn counter_keys() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "keys",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::var("T")],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterKeys),
        doc: "Every key, as a `Vec[T]`, ordered with `values()`.",
    }
}

fn counter_values() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "values",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::Scalar(ScalarType::Int)],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterValues),
        doc: "Every count, as a `Vec[Int]`, ordered with `keys()`.",
    }
}

fn map_keys() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "keys",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::var("K")],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapKeys),
        doc: "Every key, as a `Vec[K]`, ordered with `values()`.",
    }
}

fn map_values() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "values",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::var("V")],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapValues),
        doc: "Every value, as a `Vec[V]`, ordered with `keys()`.",
    }
}

// --- Subscript rows (§4.7/§6.2/§6.4) -----------------------------------------
//
// `m[key]`, `counts[key] += 1` and `grid[x, y]` dispatch through the catalog on
// the receiver's shape and the index count, which is what a method call already
// does. Their names — `[]`, `[]=` — are not identifiers, so no program can spell
// them; the subscript grammar is their only caller.
//
// Which collections index is a language decision and this table is where it is
// recorded. Six read: `Vec`, `Deque`, `Text`, `Map`, `Counter`, `Grid`. **Five
// store** — every reader but `Text`, which is immutable (§4.3), so `t[0] = c` is
// still the report `not_index_assignable` gives.
//
// The `Vec` and `Deque` stores go through `praxis_vec_set`/`praxis_deque_set`,
// and they **replace** and never append: `v[v.len()] = x` is `IndexOutOfBounds`
// rather than a push, so an off-by-one is reported instead of growing the
// vector (ADR-064).
//
// The read rows repeat their `get` sibling's symbol on purpose — except `Map`,
// whose two answers differ by design: `.get` returns Unit for an absent key and
// `map[key]` **faults** (§4.7), so it has its own wrapper.

fn vec_index() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: crate::catalog::INDEX_READ,
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecGet),
        doc: "`v[i]` — the element at `i`; faults if out of range.",
    }
}

fn vec_index_set() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: crate::catalog::INDEX_STORE,
        params: vec![TypePattern::Scalar(ScalarType::Int), TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecSet),
        doc: "`v[i] = value` — replace the element at `i`; faults if out of range \
              (it never appends — `push` is the spelling that grows a vector).",
    }
}

/// The `Vec[T]` receiver of `min=`/`max=`, whose element must be **orderable**
/// — [`map_of_k_ordered_value`]'s rule one receiver over.
fn vec_of_ordered_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![TypePattern::of_kind("T", crate::CapKind::Ord)],
    }
}

/// `v[i] min= candidate` — and [`vec_index_max`], its dual.
///
/// # An indexed receiver updates a place that is already there
///
/// The `Map` rows exist because a read-modify-write cannot say "an absent entry
/// accepts the first value". This one does not need that excuse and does not
/// get it: a `Vec` index is in range or it faults, so `v[i] min= x` *is*
/// `v[i] = min(v[i], x)` — with the receiver and the index lowered once, and
/// with the ordering taken from the element's own descriptor rather than from
/// the prelude's `Int`-only `min`. It is a row for the same reason the plain
/// store is one (ADR-064): dispatch on the receiver's shape and its arity is
/// what a subscript *is* here.
fn vec_index_min() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_ordered_t(),
        name: crate::catalog::INDEX_STORE_MIN,
        params: vec![TypePattern::Scalar(ScalarType::Int), TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecUpdateMin),
        doc: "`v[i] min= candidate` — keep the smaller of the element and the \
              candidate; faults if `i` is out of range. The element type must be \
              orderable.",
    }
}

fn vec_index_max() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_ordered_t(),
        name: crate::catalog::INDEX_STORE_MAX,
        params: vec![TypePattern::Scalar(ScalarType::Int), TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecUpdateMax),
        doc: "`v[i] max= candidate` — keep the larger of the element and the \
              candidate; faults if `i` is out of range. The element type must be \
              orderable.",
    }
}

fn deque_index() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: crate::catalog::INDEX_READ,
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeGet),
        doc: "`d[i]` — the element at `i` (0-based from the front); faults if out of range.",
    }
}

fn deque_index_set() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: crate::catalog::INDEX_STORE,
        params: vec![TypePattern::Scalar(ScalarType::Int), TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeSet),
        doc: "`d[i] = value` — replace the element at `i` (0-based from the front); \
              faults if out of range (it never inserts).",
    }
}

/// The `Deque[T]` receiver of `min=`/`max=`. See [`vec_of_ordered_t`].
fn deque_of_ordered_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Deque,
        args: vec![TypePattern::of_kind("T", crate::CapKind::Ord)],
    }
}

/// `d[i] min= candidate` — and [`deque_index_max`], its dual. See
/// [`vec_index_min`] for why an indexed receiver's updating store faults where
/// the `Map` one inserts.
fn deque_index_min() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_ordered_t(),
        name: crate::catalog::INDEX_STORE_MIN,
        params: vec![TypePattern::Scalar(ScalarType::Int), TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeUpdateMin),
        doc: "`d[i] min= candidate` — keep the smaller of the element (0-based \
              from the front) and the candidate; faults if `i` is out of range. \
              The element type must be orderable.",
    }
}

fn deque_index_max() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_ordered_t(),
        name: crate::catalog::INDEX_STORE_MAX,
        params: vec![TypePattern::Scalar(ScalarType::Int), TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeUpdateMax),
        doc: "`d[i] max= candidate` — keep the larger of the element (0-based \
              from the front) and the candidate; faults if `i` is out of range. \
              The element type must be orderable.",
    }
}

/// `t[i]`, which indexes by Unicode scalar value (ADR-086).
fn text_index() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: crate::catalog::INDEX_READ,
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Char),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextGet),
        doc: "`t[i]` — the `Char` at `i`, indexing by Unicode scalar value and not \
              by byte; faults if out of range.",
    }
}

/// `m[key]`, which faults on a missing key where `get` answers with absence
/// (§4.7).
fn map_index() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: crate::catalog::INDEX_READ,
        params: vec![TypePattern::var("K")],
        result: TypePattern::var("V"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapIndex),
        doc: "`m[key]` — the value for `key`; **faults** if absent (`.get` is the \
              spelling that answers with absence).",
    }
}

fn map_index_set() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: crate::catalog::INDEX_STORE,
        params: vec![TypePattern::var("K"), TypePattern::var("V")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapInsert),
        doc: "`m[key] = value` — set `key`, replacing any prior value.",
    }
}

/// The `Map[K, V]` receiver of `min=`/`max=`, whose value must be **orderable**.
///
/// Every type the language can compare with `<`, not `Int` alone: the wrappers
/// order through the value's own descriptor `compare` callback (ADR-045), which
/// is the callback `sorted` and a heap already order through. So
/// `earliest[stop] min= arrival` relaxes a `Map[Text, Float]` and
/// `first[word] min= line` keeps the lexicographically smallest `Text`.
///
/// # A capability bound asks where the scalar bound pinned, and the pinning was never the bound's
///
/// [`Bound::Kind`](crate::Bound::Kind) is discharged through the constraint
/// channel, so an unresolved value type is *deferred* rather than resolved,
/// where [`Bound::Is`](crate::Bound::Is) unified. That costs nothing here that
/// the row was relying on: `var d = Map()` followed by `d[k] min= 1` still ends
/// with `d: Map[?K, Int]`, because the value is the row's **`V` parameter** and
/// `infer_catalog_call` unifies each parameter with its argument as it goes.
/// What `Is(Int)` added on top of that was the *refusal* of every other value
/// type, and the refusal is the thing being widened.
fn map_of_k_ordered_value() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Map,
        args: vec![
            TypePattern::var("K"),
            TypePattern::of_kind("V", crate::CapKind::Ord),
        ],
    }
}

fn map_index_min() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_ordered_value(),
        name: crate::catalog::INDEX_STORE_MIN,
        params: vec![TypePattern::var("K"), TypePattern::var("V")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapUpdateMin),
        doc: "`d[key] min= candidate` — keep the smaller value; an absent entry \
              accepts the first value. The value type must be orderable.",
    }
}

fn map_index_max() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_ordered_value(),
        name: crate::catalog::INDEX_STORE_MAX,
        params: vec![TypePattern::var("K"), TypePattern::var("V")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapUpdateMax),
        doc: "`b[key] max= score` — keep the larger value; an absent entry accepts \
              the first value. The value type must be orderable.",
    }
}

fn counter_index() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: crate::catalog::INDEX_READ,
        params: vec![TypePattern::var("T")],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterGet),
        doc: "`c[key]` — the count for `key`, or zero if absent; never faults.",
    }
}

fn counter_index_set() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: crate::catalog::INDEX_STORE,
        params: vec![TypePattern::var("T"), TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterSet),
        doc: "`c[key] = n` — set the count for `key`.",
    }
}

fn grid_index() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: crate::catalog::INDEX_READ,
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
        ],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridGet),
        doc: "`grid[x, y]` — the cell at (x, y); faults if out of range.",
    }
}

fn grid_index_set() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: crate::catalog::INDEX_STORE,
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::var("T"),
        ],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridSet),
        doc: "`grid[x, y] = value` — set the cell at (x, y); faults if out of range.",
    }
}

/// The `Grid[T]` receiver of `min=`/`max=`. See [`vec_of_ordered_t`].
fn grid_of_ordered_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Grid,
        args: vec![TypePattern::of_kind("T", crate::CapKind::Ord)],
    }
}

/// `g[x, y] min= candidate` — and [`grid_index_max`], its dual.
///
/// The shape the operator is wanted for most often: a `Grid[Int]` of best costs,
/// already sized and already filled, relaxed cell by cell. See [`vec_index_min`]
/// for why an indexed receiver's updating store faults where the `Map` one
/// inserts.
fn grid_index_min() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_ordered_t(),
        name: crate::catalog::INDEX_STORE_MIN,
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::var("T"),
        ],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridUpdateMin),
        doc: "`grid[x, y] min= candidate` — keep the smaller of the cell and the \
              candidate; faults if (x, y) is out of range. The cell type must be \
              orderable.",
    }
}

fn grid_index_max() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_ordered_t(),
        name: crate::catalog::INDEX_STORE_MAX,
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::var("T"),
        ],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridUpdateMax),
        doc: "`grid[x, y] max= candidate` — keep the larger of the cell and the \
              candidate; faults if (x, y) is out of range. The cell type must be \
              orderable.",
    }
}

// --- Text methods --------------------------------------------------------

fn text_receiver() -> TypePattern {
    TypePattern::Scalar(ScalarType::Text)
}

fn text_len() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextLen),
        doc: "Number of Unicode scalar values (chars) in the text.",
    }
}

/// `Text.int() -> Option[Int]` — the one text-to-number conversion (ADR-136).
///
/// It is what `Y001`'s help on `var count: Int = raw` points at ("this is
/// `Text`; `.int()` answers `Option[Int]`, so take it apart with `match` (or
/// use `read lines(int)`)").
///
/// `Option[Int]` rather than `Int`, for §4.7's reason and `Map.get`'s: a text
/// that is not a number is *absence*, not a fault. Input is routinely not what a
/// program hoped, and a panicking conversion would leave `"abc".int()` a crash
/// with no way to ask first.
fn text_int() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: "int",
        params: vec![],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextInt),
        doc: "The Int this text spells as `Some(n)`, or `None` if it spells none.",
    }
}

/// `Text.int_radix(r) -> Option[Int]` — [`text_int`] in base `r` (ADR-172),
/// sharing its digit rule with the `hex` and `bin` atomics.
fn text_int_radix() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: "int_radix",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextIntRadix),
        doc: "The Int this text spells in base `radix` as `Some(n)`, or `None`; faults \
              if `radix` is outside `2..=36`.",
    }
}

/// `Text.float() -> Option[Float]` — [`text_int`]'s twin (ADR-136).
///
/// Same shape and the same reason: a text that is not a number is *absence*, not
/// a fault. The accepted set is §7.4's `float` atomic over the whole trimmed
/// text, so `t.float()` and `parse(t, float)` cannot disagree — which means
/// `"inf"` and `"nan"` are `None`, because neither is a token the input parser
/// reads.
fn text_float() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: "float",
        params: vec![],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Float))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextFloat),
        doc: "The Float this text spells as `Some(x)`, or `None` if it spells none.",
    }
}

fn text_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextIsEmpty),
        doc: "True iff the text has no chars.",
    }
}

/// `t.get(i)`, the same row as `t[i]` and the same answer (ADR-086).
fn text_get() -> MethodEntry {
    MethodEntry {
        receiver: text_receiver(),
        name: "get",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Char),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextGet),
        doc: "The `Char` at `index`; faults if out of range. `t[index]` is the \
              same row and the same answer.",
    }
}

// ---- Float methods (§4.12) --------------------------------------------------
//
// All Float method entries share a Float receiver pattern. The pure unary math
// methods (`abs`/`sqrt`/`floor`/`ceil`/`round`/`sign`) and predicates never
// fault; `to_int` is the sole faulting method (NaN/inf/out-of-range). `min`/
// `max` take a Float argument. Conversions return Int/Text.

fn float_receiver() -> TypePattern {
    TypePattern::Scalar(ScalarType::Float)
}

fn float_abs() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "abs",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatAbs),
        doc: "Absolute value.",
    }
}

fn float_sqrt() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "sqrt",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatSqrt),
        doc: "Square root. Negative inputs yield NaN (IEEE-754).",
    }
}

fn float_floor() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "floor",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatFloor),
        doc: "Round toward negative infinity.",
    }
}

fn float_ceil() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "ceil",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatCeil),
        doc: "Round toward positive infinity.",
    }
}

fn float_round() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "round",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatRound),
        doc: "Round half away from zero.",
    }
}

fn float_sign() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "sign",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatSign),
        doc: "Sign as -1.0 / 0.0 / 1.0. NaN yields NaN.",
    }
}

fn float_to_int() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "to_int",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatToInt),
        doc: "Truncate toward zero to an Int. Faults on NaN, ±inf, or out of i64 range.",
    }
}

fn float_to_text() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "to_text",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Text),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatToText),
        doc: "Format as Text (shortest round-trip form; inf/-inf/NaN as literals).",
    }
}

fn float_is_nan() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "is_nan",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatIsNan),
        doc: "True iff NaN.",
    }
}

fn float_is_infinite() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "is_infinite",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatIsInfinite),
        doc: "True iff ±infinity.",
    }
}

fn float_min() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "min",
        params: vec![TypePattern::Scalar(ScalarType::Float)],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatMin),
        doc: "The smaller of two floats. If either is NaN, returns the other.",
    }
}

fn float_max() -> MethodEntry {
    MethodEntry {
        receiver: float_receiver(),
        name: "max",
        params: vec![TypePattern::Scalar(ScalarType::Float)],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::FloatMax),
        doc: "The larger of two floats. If either is NaN, returns the other.",
    }
}

/// The explicit `Int`→`Float` widening (§4.12).
fn int_to_float() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "to_float",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Float),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntToFloat),
        doc: "Widen to Float (the explicit Int→Float conversion).",
    }
}

// --- the `to_text` family (ADR-143) -----------------------------------------
//
// Three rows — `Int`, `Float`, `Char` — and the family is closed at three.
//
// **Each answers the characters `out` writes, by construction.** The wrapper
// behind each row calls the same `scalars::write_*` function the type
// descriptor's `format` callback calls, so there is one renderer per scalar with
// two callers rather than two renderers that have to be kept in agreement. A
// program that prints a value and a program that builds a `Text` from it
// disagreeing is the defect this shape makes unrepresentable; §4.12's
// shortest-round-trip rule for `Float` is the one that would have drifted first.
//
// **Deliberately absent, each for its own reason**, in the convention the Char
// conversion block below uses:
//
// - **`Bool.to_text()`.** No design-doc surface asks for one, and the catalog
//   invents no rows past what one asks for. `if b { "true" } else { "false" }`
//   says it, and says which spelling the program wanted.
// - **A universal `T.to_text()`.** That is §8.1 interpolation's question, not
//   this one: a hole that stringifies *any* value needs a rendering conversion
//   defined on every type, which is the implicit conversion to `Text` that
//   ADR-085 decision 2 refused for `+`. It wants its own decision.
//
// §8.1's interpolation itself stays specified and unimplemented. These rows make
// it cheaper rather than redundant — with `Int`, `Float`, `Char` and `Text` all
// covered, `"a{n}b"` can desugar to `"a" + n.to_text() + "b"` and needs no new
// runtime path.

/// The `to_text` family's `Int` row (ADR-143).
fn int_to_text() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "to_text",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Text),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntToText),
        doc: "Format as Text — the same digits `out` writes.",
    }
}

// --- Char conversions (ADR-086) ----------------------------------------------
//
// The `Char`/`Int` pair, written as a pair for the reason §4.12 writes
// `Float.to_int`/`Int.to_float` as one: a one-way conversion is a one-way door.
// With `to_int` alone a program could take a `Char` apart and never build one,
// so `Grid[Char]`, `Vec[Char]` and `Map[Char, _]` would stay write-only from the
// language's side.
//
// `to_int` is required and not a nicety. A text index answers a `Char`, and
// `capability::supports_numeric` excludes `Char` on purpose ("a `Char` is a
// scalar value and not an arithmetic one"), so `t[i] - 48`, `t[i] >= 97` and a
// `Map[Int, _]` keyed on a character are all spelled by inserting `.to_int()`.
//
// **Deliberately absent, each for its own reason** — the same convention the
// `_add` trio's comment below uses, so an omission is recorded where a reader
// looks for it rather than only in a commit message:
//
// - **`is_digit`, `is_alpha`, `to_upper`, `to_lower`.** No design-doc surface
//   asks for any of them and `to_int()` expresses every one.
// - **`Text.chars()`.** `for c in text` **is** the spelling (ADR-099): a `Text`
//   is iterable and yields the same `Char` `t[i]` answers, through the same
//   `praxis_text_len`/`praxis_text_get` pair. A `chars()` row would be a second
//   spelling for one question, which is what ADR-077 refused.

/// The widening half of the `Char`/`Int` pair (ADR-086).
fn char_to_int() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Char),
        name: "to_int",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CharToInt),
        doc: "The Unicode scalar value, as an `Int`. Never faults.",
    }
}

/// The `to_text` family's `Char` row (ADR-143).
fn char_to_text() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Char),
        name: "to_text",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Text),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CharToText),
        doc: "The one-character Text holding this scalar — the same character \
              `out` writes. Never faults.",
    }
}

/// The narrowing half of the `Char`/`Int` pair (ADR-086).
fn int_to_char() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "to_char",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Char),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntToChar),
        doc: "The `Char` with this Unicode scalar value; **faults** \
              (`InvalidChar`) if it is negative, above `0x10FFFF`, or a \
              surrogate. The narrowing half of the pair, as `Float.to_int` is.",
    }
}

// §4.12's explicit overflow alternatives — the way out of the checked default.
//
// **The family is three modes over three operators** — `wrapping_`,
// `saturating_`, `checked_` × `add`, `sub`, `mul`. §4.12 states that shape and
// both of its closures (no `_div`/`_rem`, no `_neg`/`_abs`) and is the only
// place the rule is written; `the_overflow_alternative_family_is_three_modes_over_three_operators`
// below is what enforces it against this table.

fn int_wrapping_add() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "wrapping_add",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntWrappingAdd),
        doc: "Add with two's-complement wraparound instead of a fault.",
    }
}

fn int_saturating_add() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "saturating_add",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntSaturatingAdd),
        doc: "Add, clamping to Int's ends instead of faulting.",
    }
}

fn int_checked_add() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "checked_add",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntCheckedAdd),
        doc: "Add, answering None where the checked `+` would fault.",
    }
}

fn int_wrapping_sub() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "wrapping_sub",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntWrappingSub),
        doc: "Subtract with two's-complement wraparound instead of a fault.",
    }
}

fn int_saturating_sub() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "saturating_sub",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntSaturatingSub),
        doc: "Subtract, clamping to Int's ends instead of faulting.",
    }
}

fn int_checked_sub() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "checked_sub",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntCheckedSub),
        doc: "Subtract, answering None where the checked `-` would fault.",
    }
}

fn int_wrapping_mul() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "wrapping_mul",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntWrappingMul),
        doc: "Multiply with two's-complement wraparound instead of a fault.",
    }
}

fn int_saturating_mul() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "saturating_mul",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntSaturatingMul),
        doc: "Multiply, clamping to Int's ends instead of faulting.",
    }
}

fn int_checked_mul() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name: "checked_mul",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::IntCheckedMul),
        doc: "Multiply, answering None where the checked `*` would fault.",
    }
}

/// One `Int` row taking one `Int` and answering an `Int`, which is the shape of
/// every row ADR-169 and ADR-170 add.
fn int_binary(name: &'static str, symbol: abi::RuntimeSymbol, doc: &'static str) -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Scalar(ScalarType::Int),
        name,
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(symbol),
        doc,
    }
}

fn int_bit_and() -> MethodEntry {
    int_binary(
        "bit_and",
        abi::RuntimeSymbol::IntBitAnd,
        "The bits set in both, reading each Int as its 64-bit two's-complement word.",
    )
}

fn int_bit_or() -> MethodEntry {
    int_binary(
        "bit_or",
        abi::RuntimeSymbol::IntBitOr,
        "The bits set in either, reading each Int as its 64-bit two's-complement word.",
    )
}

fn int_bit_xor() -> MethodEntry {
    int_binary(
        "bit_xor",
        abi::RuntimeSymbol::IntBitXor,
        "The bits set in exactly one; `x.bit_xor(-1)` is the complement.",
    )
}

fn int_shl() -> MethodEntry {
    int_binary(
        "shl",
        abi::RuntimeSymbol::IntShl,
        "The bits moved `n` places up, dropping those that pass bit 63; faults \
         (`IntOverflow`) if `n` is outside `0..=63`.",
    )
}

fn int_shr() -> MethodEntry {
    int_binary(
        "shr",
        abi::RuntimeSymbol::IntShr,
        "The bits moved `n` places down, copying the sign bit in, so it is the \
         floor of `x / 2^n`; faults (`IntOverflow`) if `n` is outside `0..=63`.",
    )
}

fn int_rem_euclid() -> MethodEntry {
    int_binary(
        "rem_euclid",
        abi::RuntimeSymbol::IntRemEuclid,
        "The remainder in `0..|m|`, whatever either sign is; faults \
         (`DivByZero`) if `m` is zero, as `%` does.",
    )
}

fn int_pow() -> MethodEntry {
    int_binary(
        "pow",
        abi::RuntimeSymbol::IntPow,
        "This Int to the power `e`, checked like `*`; faults (`IntOverflow`) past \
         Int's range and (`NoAnswer`) on a negative exponent.",
    )
}

fn vec_push() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "push",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecPush),
        doc: "Append a value to the end; returns Unit.",
    }
}

fn vec_len() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecLen),
        doc: "Number of elements in the vector.",
    }
}

fn vec_get() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "get",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecGet),
        doc: "The element at `index`; faults `IndexOutOfBounds` if out of range.",
    }
}

fn vec_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecIsEmpty),
        doc: "True iff the vector has no elements.",
    }
}

/// The `Vec[Char]` receiver pattern of `to_text` (ADR-144).
///
/// The element is a **bounded variable** rather than a literal `Char`, for
/// `map_of_k_int_value`'s reason: the bound pins an unresolved element type
/// instead of merely permitting it, so `var v = Vec()` followed by `v.to_text()`
/// gives `v` a `Char` element type, and `[1, 2].to_text()` reports `expected
/// Char, found Int` at the method name rather than "no method `to_text`".
fn vec_of_char() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![TypePattern::is_scalar("T", ScalarType::Char)],
    }
}

/// `chars.to_text()` — a sequence of `Char`s as one `Text` (ADR-144), which is
/// what renders `g.row(y)` back as the line it was read from.
///
/// **On `Vec[Char]` and not on the generic `Iterable` receiver**, which is the
/// one thing about this row a reader cannot re-derive. `Text` is one of the ten
/// pipeline receivers, so an `Iterable.to_text/0` row would sit at `(name,
/// arity)` beside every scalar `to_text` the catalog has and beside any future
/// `Text.to_text` — and `MethodCatalogBuilder::finish` answers
/// `AmbiguousWithIterable` to exactly that. A concrete `Vec` receiver is safe
/// against all of them, and a `Set[Char]` or a `Grid[Char]` row would be
/// answering a different question anyway: a sequence of characters becomes a
/// line because it has an *order*.
fn vec_to_text() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_char(),
        name: "to_text",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Text),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecToText),
        doc: "These Chars as one Text, with nothing between them.",
    }
}

// --- Deque methods (§6.1) ------------------------------------------------

/// The `Deque[T]` receiver pattern, used by every Deque method entry.
fn option_unwrap_or() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Option(Box::new(TypePattern::var("T"))),
        name: "unwrap_or",
        params: vec![TypePattern::var("T")],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::OptionUnwrapOr),
        doc: "The value inside a `Some`, or `default` for a `None`.",
    }
}

fn vec_pop() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "pop",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecPop),
        doc: "Remove and return the last element; faults if empty.",
    }
}

fn vec_last() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "last",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecLast),
        doc: "The last element, left in place; faults if empty.",
    }
}

fn vec_contains() -> MethodEntry {
    MethodEntry {
        receiver: vec_of_t(),
        name: "contains",
        params: vec![TypePattern::of_kind("T", crate::CapKind::Eq)],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecContains),
        doc: "True iff some element `==` `value`; a scan from the front.",
    }
}

fn deque_contains() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "contains",
        params: vec![TypePattern::of_kind("T", crate::CapKind::Eq)],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeContains),
        doc: "True iff some element `==` `value`; a scan from the front.",
    }
}

fn range_contains() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::Collection {
            ctor: CollectionCtor::Range,
            args: vec![],
        },
        name: "contains",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::RangeContains),
        doc: "True iff the integer is one the range walks; two comparisons, not a scan.",
    }
}

fn deque_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Deque,
        args: vec![TypePattern::var("T")],
    }
}

fn deque_push_front() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "push_front",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequePushFront),
        doc: "Prepend a value to the front; returns Unit.",
    }
}

fn deque_rotate() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "rotate",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeRotate),
        doc: "Move the back element to the front `n` times, or the front to the \
              back for a negative `n`, modulo the length; returns Unit.",
    }
}

fn deque_push_back() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "push_back",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequePushBack),
        doc: "Append a value to the back; returns Unit.",
    }
}

fn deque_pop_front() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "pop_front",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequePopFront),
        doc: "Remove and return the front element; faults if empty.",
    }
}

fn deque_pop_back() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "pop_back",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequePopBack),
        doc: "Remove and return the back element; faults if empty.",
    }
}

fn deque_len() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeLen),
        doc: "Number of elements in the deque.",
    }
}

fn deque_get() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "get",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeGet),
        doc: "The element at `index` (0-based from the front); faults if out of range.",
    }
}

fn deque_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: deque_of_t(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::DequeIsEmpty),
        doc: "True iff the deque has no elements.",
    }
}

// --- Map / Set / Counter methods (§6.1, §11.3) ---------------------------

/// The `Map[K, V]` receiver pattern: two type args (key, value).
fn map_of_k_v() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Map,
        args: vec![TypePattern::var("K"), TypePattern::var("V")],
    }
}

/// The `Set[T]` receiver pattern.
fn set_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Set,
        args: vec![TypePattern::var("T")],
    }
}

/// The `Counter[T]` receiver pattern (key type only; values are Int).
fn counter_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Counter,
        args: vec![TypePattern::var("T")],
    }
}

fn map_insert() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "insert",
        params: vec![TypePattern::var("K"), TypePattern::var("V")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapInsert),
        doc: "Set `key` to `value`, replacing any prior value; returns Unit.",
    }
}

fn map_get() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "get",
        params: vec![TypePattern::var("K")],
        // §5.7 writes this signature literally: `Map[K,V].get(K) -> Option[V]`.
        // §4.7: absence is `Option`, and `map[key]` is the assertion-like half
        // that faults.
        result: TypePattern::Option(Box::new(TypePattern::var("V"))),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapGet),
        doc: "The value for `key` as `Some(value)`, or `None` if absent.",
    }
}

fn map_contains() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "contains",
        params: vec![TypePattern::var("K")],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapContains),
        doc: "True iff `key` is present in the map.",
    }
}

fn map_remove() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "remove",
        params: vec![TypePattern::var("K")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapRemove),
        doc: "Remove `key` if present; returns Unit.",
    }
}

fn map_len() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapLen),
        doc: "Number of entries in the map.",
    }
}

fn map_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: map_of_k_v(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MapIsEmpty),
        doc: "True iff the map has no entries.",
    }
}

fn set_insert() -> MethodEntry {
    MethodEntry {
        receiver: set_of_t(),
        name: "insert",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::SetInsert),
        doc: "Add `value` to the set; returns Unit.",
    }
}

/// A `Set[T]` row taking another `Set[T]` and answering a new one — the shape
/// of all three set operations (ADR-180).
fn set_binary(name: &'static str, symbol: abi::RuntimeSymbol, doc: &'static str) -> MethodEntry {
    MethodEntry {
        receiver: set_of_t(),
        name,
        params: vec![set_of_t()],
        result: set_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(symbol),
        doc,
    }
}

fn set_union() -> MethodEntry {
    set_binary(
        "union",
        abi::RuntimeSymbol::SetUnion,
        "A new set of the members of either; neither set changes.",
    )
}

fn set_intersection() -> MethodEntry {
    set_binary(
        "intersection",
        abi::RuntimeSymbol::SetIntersection,
        "A new set of the members of both; neither set changes.",
    )
}

fn set_difference() -> MethodEntry {
    set_binary(
        "difference",
        abi::RuntimeSymbol::SetDifference,
        "A new set of this set's members that are not in `other`; neither set changes.",
    )
}

fn set_remove() -> MethodEntry {
    MethodEntry {
        receiver: set_of_t(),
        name: "remove",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::SetRemove),
        doc: "Remove `value` if present; returns Unit.",
    }
}

fn set_contains() -> MethodEntry {
    MethodEntry {
        receiver: set_of_t(),
        name: "contains",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::SetContains),
        doc: "True iff `value` is in the set.",
    }
}

fn set_len() -> MethodEntry {
    MethodEntry {
        receiver: set_of_t(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::SetLen),
        doc: "Number of elements in the set.",
    }
}

fn set_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: set_of_t(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::SetIsEmpty),
        doc: "True iff the set has no elements.",
    }
}

fn counter_get() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "get",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterGet),
        doc: "The count for `key`, or zero if absent (never faults).",
    }
}

fn counter_inc() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "inc",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterInc),
        doc: "Increment the count for `key` by one; returns Unit.",
    }
}

fn counter_most_common() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "most_common",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::Tuple(vec![
                TypePattern::var("T"),
                TypePattern::Scalar(ScalarType::Int),
            ])],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterMostCommon),
        doc: "The `n` largest counts as `(key, count)` pairs, largest first, ties by \
              the key's order; faults if `n` is negative.",
    }
}

fn counter_len() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterLen),
        doc: "Number of distinct keys in the counter.",
    }
}

fn counter_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: counter_of_t(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::CounterIsEmpty),
        doc: "True iff the counter has no keys.",
    }
}

// --- MinHeap[T] / MaxHeap[T] methods (§6.1) -----------------------------

fn min_heap_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::MinHeap,
        args: vec![TypePattern::var("T")],
    }
}

fn max_heap_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::MaxHeap,
        args: vec![TypePattern::var("T")],
    }
}

fn max_heap_push() -> MethodEntry {
    MethodEntry {
        receiver: max_heap_of_t(),
        name: "push",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MaxHeapPush),
        doc: "Push a value onto the max-heap; returns Unit.",
    }
}

fn max_heap_pop() -> MethodEntry {
    MethodEntry {
        receiver: max_heap_of_t(),
        name: "pop",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MaxHeapPop),
        doc: "Remove and return the largest element; faults if empty.",
    }
}

fn max_heap_peek() -> MethodEntry {
    MethodEntry {
        receiver: max_heap_of_t(),
        name: "peek",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MaxHeapPeek),
        doc: "The largest element without removing it; faults if empty.",
    }
}

fn max_heap_len() -> MethodEntry {
    MethodEntry {
        receiver: max_heap_of_t(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MaxHeapLen),
        doc: "Number of elements in the max-heap.",
    }
}

fn max_heap_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: max_heap_of_t(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MaxHeapIsEmpty),
        doc: "True iff the max-heap has no elements.",
    }
}

fn min_heap_push() -> MethodEntry {
    MethodEntry {
        receiver: min_heap_of_t(),
        name: "push",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MinHeapPush),
        doc: "Push a value onto the min-heap; returns Unit.",
    }
}

fn min_heap_pop() -> MethodEntry {
    MethodEntry {
        receiver: min_heap_of_t(),
        name: "pop",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MinHeapPop),
        doc: "Remove and return the smallest element; faults if empty.",
    }
}

fn min_heap_peek() -> MethodEntry {
    MethodEntry {
        receiver: min_heap_of_t(),
        name: "peek",
        params: vec![],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MinHeapPeek),
        doc: "The smallest element without removing it; faults if empty.",
    }
}

fn min_heap_len() -> MethodEntry {
    MethodEntry {
        receiver: min_heap_of_t(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MinHeapLen),
        doc: "Number of elements in the min-heap.",
    }
}

fn min_heap_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: min_heap_of_t(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::MinHeapIsEmpty),
        doc: "True iff the min-heap has no elements.",
    }
}

// --- BitSet methods (§6.1) ----------------------------------------------

/// The `BitSet` receiver pattern (nullary — no type args).
fn bitset_receiver() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::BitSet,
        args: vec![],
    }
}

fn bitset_insert() -> MethodEntry {
    MethodEntry {
        receiver: bitset_receiver(),
        name: "insert",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::BitsetInsert),
        doc: "Set the bit for a non-negative integer; returns Unit.",
    }
}

fn bitset_remove() -> MethodEntry {
    MethodEntry {
        receiver: bitset_receiver(),
        name: "remove",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::BitsetRemove),
        doc: "Clear the bit for an integer; returns Unit.",
    }
}

fn bitset_contains() -> MethodEntry {
    MethodEntry {
        receiver: bitset_receiver(),
        name: "contains",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        // The one `ScalarPrimitive` row in the catalog (ADR-118 decision 6):
        // `bs.contains(x)` lowers to `Inst::BitsetContains`, whose result is a
        // `Scalar(Bool)` and whose out-of-line form is this wrapper.
        lowering: MethodLowering::ScalarPrimitive(abi::RuntimeSymbol::BitsetContains),
        doc: "True iff the bit for the integer is set.",
    }
}

fn bitset_len() -> MethodEntry {
    MethodEntry {
        receiver: bitset_receiver(),
        name: "len",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::BitsetLen),
        doc: "Number of set bits (popcount).",
    }
}

fn bitset_is_empty() -> MethodEntry {
    MethodEntry {
        receiver: bitset_receiver(),
        name: "is_empty",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::BitsetIsEmpty),
        doc: "True iff no bits are set.",
    }
}

// --- Grid[T] methods (§6.4) ---------------------------------------------

/// The `Grid[T]` receiver pattern.
fn grid_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Grid,
        args: vec![TypePattern::var("T")],
    }
}

/// A `(x, y)` point: the `(Int, Int)` tuple shape returned by grid methods.
fn point_pattern() -> TypePattern {
    TypePattern::Tuple(vec![
        TypePattern::Scalar(ScalarType::Int),
        TypePattern::Scalar(ScalarType::Int),
    ])
}

fn grid_width() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "width",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridWidth),
        doc: "The number of columns.",
    }
}

fn grid_height() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "height",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridHeight),
        doc: "The number of rows.",
    }
}

fn grid_get() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "get",
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
        ],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridGet),
        doc: "The cell at (x, y); faults if out of range.",
    }
}

fn grid_set() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "set",
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::var("T"),
        ],
        result: TypePattern::Unit,
        purity: Purity::Impure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridSet),
        doc: "Set the cell at (x, y); faults if out of range.",
    }
}

fn grid_contains() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "contains",
        params: vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::Scalar(ScalarType::Int),
        ],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridContains),
        doc: "True iff (x, y) is within the grid.",
    }
}

fn grid_neighbors4() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "neighbors4",
        params: vec![point_pattern()],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![point_pattern()],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridNeighbors4),
        doc: "The 4 orthogonal in-bounds neighbors of a point, as a Vec of (x, y).",
    }
}

fn grid_neighbors8() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "neighbors8",
        params: vec![point_pattern()],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![point_pattern()],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridNeighbors8),
        doc: "The 8 in-bounds neighbors of a point, as a Vec of (x, y).",
    }
}

/// `Option[(Int, Int)]` — one direction of a neighbourhood record. `None` is a
/// direction that leaves the grid, which is exactly what a clipped `Vec`
/// cannot say.
fn maybe_point() -> TypePattern {
    TypePattern::Option(Box::new(point_pattern()))
}

/// `Around4 { up, left, right, down }` — the plus, read off the page with the
/// centre skipped (§6.4).
///
/// **The field order written here is the runtime's layout order.** A field read
/// compiles to a slot index taken from this list, and
/// `praxis_runtime::records::AROUND4_DIRECTIONS` is what the value is assembled
/// in; the record is nominal so ADR-152's canonicalization leaves both alone,
/// which means nothing derives one order from the other and the two are simply
/// required to agree. `around_schemas_match_the_catalog` is what holds them
/// together — a disagreement reads the wrong direction and says nothing.
fn around4_pattern() -> TypePattern {
    TypePattern::Record {
        name: "Around4",
        fields: vec![
            ("up", maybe_point()),
            ("left", maybe_point()),
            ("right", maybe_point()),
            ("down", maybe_point()),
        ],
    }
}

/// `Around8` — the eight cells of a 3×3 block in reading order, centre skipped.
/// See [`around4_pattern`] on why the order is load-bearing.
fn around8_pattern() -> TypePattern {
    TypePattern::Record {
        name: "Around8",
        fields: vec![
            ("up_left", maybe_point()),
            ("up", maybe_point()),
            ("up_right", maybe_point()),
            ("left", maybe_point()),
            ("right", maybe_point()),
            ("down_left", maybe_point()),
            ("down", maybe_point()),
            ("down_right", maybe_point()),
        ],
    }
}

/// `around4(p)` — the four orthogonal neighbours by name (§6.4).
///
/// **Not a replacement for `neighbors4`.** That row answers a `Vec` clipped to
/// what is in bounds, which is the shape a graph walk takes —
/// `bfs(start, |p| g.neighbors4(p))` is ADR-060's own spelling and the walk's
/// neighbours closure is typed `(T) -> Vec[T]`. What it cannot express is
/// *which* direction each neighbour was, and off the edge of the grid, that
/// there was a direction at all. Every field here is an `Option`, so both
/// survive.
fn grid_around4() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "around4",
        params: vec![point_pattern()],
        result: around4_pattern(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridAround4),
        doc: "The 4 orthogonal neighbors by name: { up, left, right, down }, \
              each Some((x, y)) or None off the grid.",
    }
}

/// `around8(p)` — all eight neighbours by name. See [`grid_around4`].
fn grid_around8() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "around8",
        params: vec![point_pattern()],
        result: around8_pattern(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridAround8),
        doc: "The 8 neighbors by name, in reading order: { up_left, up, up_right, \
              left, right, down_left, down, down_right }, each Some((x, y)) or None.",
    }
}

/// `count4(p, v)` — the orthogonal in-bounds neighbours holding `v`.
///
/// The receiver's `T` is unbounded, exactly as `find(T)` and `find_all(T)` are:
/// equality goes through the value's own descriptor callback at run time, and a
/// type without one answers "not equal" rather than being refused here. A
/// `CapKind` bound would refuse `Grid[T]` receivers that never call this.
fn grid_count4() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "count4",
        params: vec![point_pattern(), TypePattern::var("T")],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridCount4),
        doc: "How many of the 4 orthogonal neighbors hold `value`. \
              A neighbor off the grid has no cell and is not counted.",
    }
}

/// `count8(p, v)` — the eight in-bounds neighbours holding `v`. See
/// [`grid_count4`].
fn grid_count8() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "count8",
        params: vec![point_pattern(), TypePattern::var("T")],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridCount8),
        doc: "How many of the 8 neighbors hold `value`. \
              A neighbor off the grid has no cell and is not counted.",
    }
}

/// `count4_where(p, f)` — the orthogonal in-bounds neighbours whose cell `f`
/// accepts.
///
/// The predicate is never called for a direction that leaves the grid: there is
/// no cell to hand it, and inventing one would mean choosing a value the cell
/// type may not have.
fn grid_count4_where() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "count4_where",
        params: vec![
            point_pattern(),
            TypePattern::Function {
                params: vec![TypePattern::var("T")],
                result: Box::new(TypePattern::Scalar(ScalarType::Bool)),
            },
        ],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridCount4Where),
        doc: "How many of the 4 orthogonal neighbors hold a cell the closure accepts. \
              A neighbor off the grid has no cell, so the closure never sees one.",
    }
}

/// `count8_where(p, f)` — the eight in-bounds neighbours whose cell `f`
/// accepts. See [`grid_count4_where`].
fn grid_count8_where() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "count8_where",
        params: vec![
            point_pattern(),
            TypePattern::Function {
                params: vec![TypePattern::var("T")],
                result: Box::new(TypePattern::Scalar(ScalarType::Bool)),
            },
        ],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridCount8Where),
        doc: "How many of the 8 neighbors hold a cell the closure accepts. \
              A neighbor off the grid has no cell, so the closure never sees one.",
    }
}

fn grid_positions() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "positions",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![point_pattern()],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridPositions),
        doc: "All (x, y) positions in row-major order, as a Vec.",
    }
}

fn grid_cells() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "cells",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::var("T")],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridCells),
        doc: "All cells in row-major order, as a Vec.",
    }
}

fn grid_row() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "row",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::var("T")],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridRow),
        doc: "Row `y` as a Vec; faults if out of range.",
    }
}

fn grid_column() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "column",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::var("T")],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridColumn),
        doc: "Column `x` as a Vec; faults if out of range.",
    }
}

fn grid_find() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "find",
        params: vec![TypePattern::var("T")],
        // Absence is `Option`, not the Unit sentinel under a `(Int, Int)`
        // static type (§4.7). `find_all` needs no such thing — a `Vec` already
        // encodes "nothing matched" as emptiness.
        result: TypePattern::Option(Box::new(point_pattern())),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridFind),
        doc: "The first (x, y) whose cell equals `value` as `Some((x, y))`, or `None`.",
    }
}

fn grid_find_all() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "find_all",
        params: vec![TypePattern::var("T")],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![point_pattern()],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridFindAll),
        doc: "All (x, y) positions whose cell equals `value`, as a Vec.",
    }
}

fn grid_transpose() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "transpose",
        params: vec![],
        result: grid_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridTranspose),
        doc: "A transposed copy (rows ↔ columns).",
    }
}

fn grid_rotate_left() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "rotate_left",
        params: vec![],
        result: grid_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridRotateLeft),
        doc: "A copy rotated 90° counter-clockwise.",
    }
}

fn grid_rotate_right() -> MethodEntry {
    MethodEntry {
        receiver: grid_of_t(),
        name: "rotate_right",
        params: vec![],
        result: grid_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::GridRotateRight),
        doc: "A copy rotated 90° clockwise.",
    }
}

// --- Pipeline combinators (§6.3, ADR-127) ---------------------------------
// The functional-sequence pipeline: intrinsics the compiler fuses into a single
// loop over the source. Sinks (sum/count/fold) terminate, and a chain that ends
// without one materializes anyway (ADR-126).
//
// **A pipeline's receiver is anything a `for` loop can walk**, and it yields
// what the `for` loop's variable would bind (ADR-127 decision 1). One row per
// combinator, on `TypePattern::Iterable`, whose ten accepted receivers are
// `PIPELINE_RECEIVERS` plus `Text`.
//
// The receiver generalizes; **two parameters deliberately do not.** `zip`'s
// argument is a `Vec[U]` and `flat_map`'s closure answers one, because the fused
// loop indexes each of them with `praxis_vec_len`/`praxis_vec_get` directly and
// neither has an `IterPlan` in scope. `m.zip(s)` on a `Set` is a unification
// failure at the argument and the spelling is `m.zip(s.to_vec())`;
// `MethodCatalogBuilder::finish` refuses a row that generalizes either.

/// The generic pipeline receiver at an unconstrained item — `map`, `filter`,
/// `count` and the rest of the twenty-three fused rows.
fn iterable_of_t() -> TypePattern {
    TypePattern::iterable(TypePattern::var("T"))
}

/// `(T) -> U` — the shape of `map`'s closure argument.
fn t_to_u() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T")],
        result: Box::new(TypePattern::var("U")),
    }
}

/// `(T) -> Bool` — the shape of `filter`'s predicate.
fn t_to_bool() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T")],
        result: Box::new(TypePattern::Scalar(ScalarType::Bool)),
    }
}

/// `(T) -> Option[U]` — the shape of `filter_map`'s closure argument.
///
/// `Option[U]` and not `map`'s `(T) -> U`: with an unconstrained `U` there is
/// nothing at runtime that says "this element mapped to nothing", so no
/// filtering would be possible. `Option` (ADR-076) makes the distinction
/// representable — absence is a variant, so the drop test is a tag compare.
fn t_to_option_u() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T")],
        result: Box::new(TypePattern::Option(Box::new(TypePattern::var("U")))),
    }
}

/// `(Acc, T) -> Acc` — the shape of `fold`'s combining closure.
fn acc_t_to_acc() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("Acc"), TypePattern::var("T")],
        result: Box::new(TypePattern::var("Acc")),
    }
}

/// `(T, T) -> T` — the shape of `reduce`'s combining closure.
///
/// **`reduce` is `fold` without the seed**, so its accumulator *is* the element
/// type; there is no second variable for it to be. Sharing [`acc_t_to_acc`]
/// with `fold` would leave the closure's first parameter untied to the element,
/// so `["ab", "c"].reduce(|a, b| a.len())` would type-check with `a` unpinned —
/// the closure answering `Int` while `reduce` answers `Text`, a disagreement
/// MIR's pipeline recognizer then asserts on.
fn t_t_to_t() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T"), TypePattern::var("T")],
        result: Box::new(TypePattern::var("T")),
    }
}

fn seq_map() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "map",
        params: vec![t_to_u()],
        result: vec_of_u(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_map"),
        doc: "Apply a function to each element, collecting into a Vec.",
    }
}

/// `Vec[U]` — the result of a `map` (a fresh element variable U). The pipeline
/// is eager (ADR-028 decision 2): a stage materializes a `Vec`.
fn vec_of_u() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![TypePattern::var("U")],
    }
}

fn seq_filter() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "filter",
        params: vec![t_to_bool()],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_filter"),
        doc: "Keep elements satisfying a predicate, collecting into a Vec.",
    }
}

fn seq_fold() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "fold",
        params: vec![TypePattern::var("Acc"), acc_t_to_acc()],
        result: TypePattern::var("Acc"),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_fold"),
        doc: "Reduce elements left-to-right with an accumulator and combining closure.",
    }
}

fn seq_sum() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_int_elem(),
        name: "sum",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_sum"),
        doc: "Sum the (Int) elements.",
    }
}

fn seq_count() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "count",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_count"),
        doc: "Number of elements.",
    }
}

/// `v.count(pred)` — §6.3's `count` with a predicate, which is what §3.3 writes.
///
/// A second *arity* of one name, which the catalog's `(receiver, name, arity)`
/// key allows: `count()` is the element count and `count(pred)` the
/// matching-element count.
fn seq_count_if() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "count",
        params: vec![t_to_bool()],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_count"),
        doc: "Number of elements satisfying the predicate.",
    }
}

// **There is no `collect` row, and ADR-126 is why.** A chain that ends on a
// streaming stage already materializes: `recognize_pipeline` appends the
// `Collect` sink itself, so `v.map(f)` *is* a `Vec[U]`. This pipeline is eager
// (ADR-028 decision 2), so a `collect` row would name a step the compiler takes
// whether or not it is written.

// --- the barrier combinators (§6.3) ---------------------------------------
//
// A barrier needs the whole sequence before it can answer anything, so it
// cannot be fused into the loop feeding it. That makes it the opposite kind of
// row from everything above: a `RuntimeSymbol`, not an `Intrinsic`. That is the
// MIR fuser's guardrail and not a style preference — an `Intrinsic` with no
// `classify_link`/`classify_sink` arm is a row with no lowering at all, which
// `intrinsics_are_all_recognized_so_there_is_no_second_lowering` refuses.
//
// `recognize_pipeline` already ends a fused chain at an unclassified
// `MethodCall` and starts a fresh one from its result, which is exactly what a
// barrier means: `pairs.map(f).sorted()` fuses the map into a collect, calls the
// wrapper, and `sorted(…).zip(…)` starts again.
//
// **The receiver is `Iterable` like everything else (ADR-127 decision 3), and
// the lowering materializes it first.** A wrapper needs a real `VecPayload`, so
// `build::emit_iter_vec` puts the plan's snapshot — or, for a receiver with no
// snapshot symbol, a materializing walk — in front of the call. A `Vec[T]`
// receiver is the rejected alternative: it makes `set.map(f).sorted()` legal
// and `set.sorted()` a `Y110`, which is a rule nobody can hold in their head.
//
// **`reversed` is a barrier for the definition's own reason** (ADR-145): it
// cannot answer its first element until it has seen the last one. A
// `classify_link` arm would be classified on name and arity alone and applied
// wherever the name appears in a chain, and `v.filter(p).reversed()` does not
// know the filtered length up front — so a fused reverse would be unsound
// anywhere but immediately adjacent to the source. Walking `emit_iter_item` at
// `len - 1 - idx` for that source-adjacent case is a real optimization and a
// deliberate non-goal here: a row has exactly one `MethodLowering`, and the
// general case has to keep working.
//
// **`join` is one row, on the generic receiver, with its item bounded to
// `Text`** (ADR-144). The bound is on the item and not on a second row because
// two `Iterable` rows differing only in their item bound are not duplicates —
// `finish` accepts them, and dispatch would then resolve by insertion order,
// which is the precedence rule ADR-127 decision 6 refuses. A concrete
// `Vec[Char].join/1` beside the generic row is refused outright as
// `AmbiguousWithIterable`. So the sequence-of-`Char` case is a differently-named
// row — `Vec[Char].to_text()`, defined beside `vec_is_empty` — and a
// sequence-of-`Int` joins by rendering first: `ns.map(|n| n.to_text()).join(",")`.
//
// **`chunks` and `windows` answer `Vec[Vec[T]]`** (ADR-149). Their wrappers
// label the *outer* `Vec` with `collections::VEC` while the inner ones keep the
// element descriptor: `outer.push(inner)` builds a `Vec[Vec[T]]` and
// `adopt_or_reject` labels it `VEC`, so a wrapper answering anything else would
// disagree with `push`. Naming a label its receiver cannot supply is what
// `praxis_grid_positions` and three siblings do with `&tuples::TUPLE`.
//
// They are barriers for `reversed`'s reason and not for a new one: a grouping
// is a fact about positions in the whole sequence, so neither can answer its
// first group from one element. And they are the two rows in the catalog that
// fault on an *argument* — see [`seq_chunks`].

/// `sorted` — a new `Vec` in ascending order (§6.3).
///
/// The `Ord` bound is the row's own, and it has to be: the wrapper orders
/// through the element descriptor's `compare` callback, and
/// `require_collection_invariants` — which is where the language's other
/// ordering rule lives — is applied to the receiver *type*, where it would be
/// wrong. A `Vec` of unorderable things is a perfectly good `Vec` right up until
/// someone sorts it.
fn seq_sorted() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::of_kind("T", crate::CapKind::Ord)),
        name: "sorted",
        params: vec![],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecSorted),
        doc: "A new Vec holding these elements in ascending order.",
    }
}

/// `unique` — a new `Vec` with later duplicates dropped, in first-occurrence
/// order (§6.3).
///
/// `HashStable` and not `Hash`: sameness is decided by the descriptor's `hash`
/// and `equals`, so an element that can change after it has been seen would not
/// be recognized the second time (D4).
fn seq_unique() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::of_kind("T", crate::CapKind::HashStable)),
        name: "unique",
        params: vec![],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecUnique),
        doc: "A new Vec with duplicate elements removed, keeping first occurrences.",
    }
}

/// `reversed` — a new `Vec` holding these elements back to front (ADR-145).
///
/// **No capability bound at all**, and that is the row's own claim rather than
/// an omission: reversal reads no descriptor callback, so where `sorted` needs
/// `Ord` and `unique` needs `HashStable`, a `Vec` of closures reverses. The
/// wrapper cannot fail either, which is why its manifest row is `Allocates`.
///
/// It answers `Vec[T]` on every one of the ten receivers — including a `Range`,
/// so `for y in (0..n).reversed()` is the countdown. That does *not* reopen
/// ADR-059 decision 3: no descending `Range` value exists, `RangeVal::new` still
/// clamps, and a pipeline's currency is `Vec` (ADR-127 decision 6).
fn seq_reversed() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "reversed",
        params: vec![],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecReversed),
        doc: "A new Vec holding these elements in reverse order.",
    }
}

/// `Vec[Vec[T]]` — what `chunks` and `windows` answer (ADR-149).
///
/// The one result pattern in the catalog that nests a collection inside a
/// collection, and it is written once for both rows so the two cannot come to
/// disagree about their shape. `pattern_to_type` recurses, so nothing else is
/// needed to instantiate it.
fn vec_of_vec_of_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![vec_of_t()],
    }
}

/// `chunks(n)` — these elements in consecutive runs of `n`, the last short if
/// the length does not divide (ADR-149).
///
/// **No capability bound, for `reversed`'s reason**: a grouping reads no
/// descriptor callback — not `compare`, not `equals`, not `hash` — so a `Vec` of
/// closures chunks. What it *does* have that `reversed` has not is a fault, and
/// the fault is on the argument rather than on an element: `n <= 0` is refused
/// with `InvalidSize` before the receiver is walked. A run of zero elements is
/// not a short run, it is not a run — chunking any non-empty sequence into them
/// has no finite answer — and a negative one names nothing at all. That is the
/// row's whole faulting surface, which is why its manifest row is
/// `AllocatesAndFaults` and `reversed`'s is `Allocates`.
///
/// A *short last chunk* is not that fault and must not be confused with it:
/// `[1, 2, 3].chunks(2)` is `[[1, 2], [3]]`, because the question "which
/// consecutive runs of two are there" has an answer for a sequence of three and
/// the trailing element is part of it. `windows` is where a group that does not
/// fit is dropped instead, and the two differ there because they are asking
/// different questions.
fn seq_chunks() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "chunks",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: vec_of_vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecChunks),
        doc: "Consecutive non-overlapping runs of n; the last may be shorter. \
              Faults if n is not positive.",
    }
}

/// `windows(n)` — every consecutive run of exactly `n`, each starting one element
/// after the last (ADR-149).
///
/// Plural, like `chunks` beside it and like every other row that answers many
/// things — `frequencies`, `positions`, `cells`, `keys`, `items`. It is Rust's
/// spelling too, and it is what §6.3 and ADR-029 have called this row since
/// before it existed.
///
/// **A window that does not fit is dropped, and that is not the `chunks` fault
/// arriving late.** `[1, 2].windows(5)` is `[]`: "which runs of five are there"
/// is a perfectly good question about a sequence of two, and its answer is
/// none. What has no answer is a run of `n <= 0`, which is the same
/// `InvalidSize` [`seq_chunks`] raises and for the same reason.
fn seq_pairs() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "pairs",
        params: vec![],
        result: TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![TypePattern::Tuple(vec![
                TypePattern::var("T"),
                TypePattern::var("T"),
            ])],
        },
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecPairs),
        doc: "Every (v[i], v[j]) with i < j, in index order.",
    }
}

fn seq_combinations() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "combinations",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: vec_of_vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecCombinations),
        doc: "Every k-element subsequence, in index order; [[]] for k = 0, [] for k \
              past the length. Faults if k is negative.",
    }
}

fn seq_windows() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "windows",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: vec_of_vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecWindows),
        doc: "Every consecutive run of exactly n, sliding by one. Empty if n \
              exceeds the length; faults if n is not positive.",
    }
}

/// An iterable of `Text`s, spelled as a bounded variable for
/// [`iterable_of_int_elem`]'s reason: the row still *matches* a receiver whose
/// item is a `Char` and rejects it with `expected Text, found Char` at the
/// method name, rather than "no method `join` on this type".
fn iterable_of_text_elem() -> TypePattern {
    TypePattern::iterable(TypePattern::is_scalar("T", ScalarType::Text))
}

/// `join` — these `Text` elements concatenated with a separator between them
/// (ADR-144).
///
/// The separator is a required argument and not an optional one, because the
/// catalog has no optional arguments: a row is `(receiver, name, arity)`, and
/// `join()` beside `join(Text)` would be two rows for one question. `join("")`
/// is the no-separator spelling and says so where it is written.
///
/// **It renders nothing.** A `Vec[Int]` is a type error at the item, not a
/// sequence quietly stringified — which is what keeps `join` from being a back
/// door around ADR-143's decision about which types have a `to_text`. The
/// spelling is `ns.map(|n| n.to_text()).join(", ")`, and it says that it renders.
fn seq_join() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_text_elem(),
        name: "join",
        params: vec![TypePattern::Scalar(ScalarType::Text)],
        result: TypePattern::Scalar(ScalarType::Text),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecJoin),
        doc: "These Text items concatenated with `sep` between them.",
    }
}

/// `frequencies` — a `Counter[T]` of how often each element occurs (§6.3, §6.2).
///
/// The **first** catalog row whose result is a keyed collection, and the reason
/// `Bound::Kind` exists. `require_collection_invariants` asks the key rule of a
/// method's receiver only; here the receiver is an ordinary `Vec` that is
/// allowed to hold anything, and it is the *result* that has keys. So the bound
/// is written on the row, where `MethodCatalogBuilder::finish` will refuse it if
/// it ever contradicts another.
fn seq_frequencies() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::of_kind("T", crate::CapKind::HashStable)),
        name: "frequencies",
        params: vec![],
        result: counter_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecFrequencies),
        doc: "A Counter holding how many times each element occurs.",
    }
}

// --- the remaining non-barrier combinators (§6.3) -------------------------
// Each is an intrinsic lowered by the MIR fuser (`recognize_pipeline` +
// `lower_pipeline`) into a single fused loop, on the generic `Iterable`
// receiver like every other combinator (ADR-127 decision 1).

/// `(T, T) -> Bool` — the shape of `min_by`/`max_by`'s comparator ("less-than").
fn t_t_to_bool() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T"), TypePattern::var("T")],
        result: Box::new(TypePattern::Scalar(ScalarType::Bool)),
    }
}

/// `(T) -> Vec<U>` — the shape of `flat_map`'s closure.
fn t_to_vec_u() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T")],
        result: Box::new(vec_of_u()),
    }
}

// Streaming stages ---------------------------------------------------------

fn seq_take() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "take",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_take"),
        doc: "Keep at most the first n elements.",
    }
}

fn seq_skip() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "skip",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_skip"),
        doc: "Drop the first n elements.",
    }
}

fn seq_step_by() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "step_by",
        params: vec![TypePattern::Scalar(ScalarType::Int)],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_step_by"),
        doc: "Keep the elements at positions 0, n, 2n, …; faults if n is not positive.",
    }
}

fn seq_take_while() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "take_while",
        params: vec![t_to_bool()],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_take_while"),
        doc: "Keep elements until the predicate is false.",
    }
}

/// `Vec[(Int, T)]` — the index/element pairs `enumerate`'s fused loop builds.
fn vec_of_index_and_t() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![TypePattern::Tuple(vec![
            TypePattern::Scalar(ScalarType::Int),
            TypePattern::var("T"),
        ])],
    }
}

/// `Vec[(T, U)]` — what `zip` yields, pairing the receiver's element with the
/// argument sequence's. The two element types are independent.
fn vec_of_t_and_u() -> TypePattern {
    TypePattern::Collection {
        ctor: CollectionCtor::Vec,
        args: vec![TypePattern::Tuple(vec![
            TypePattern::var("T"),
            TypePattern::var("U"),
        ])],
    }
}

fn seq_enumerate() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "enumerate",
        params: vec![],
        result: vec_of_index_and_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_enumerate"),
        doc: "Pair each element with its index.",
    }
}

fn seq_zip() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "zip",
        params: vec![vec_of_u()],
        result: vec_of_t_and_u(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_zip"),
        doc: "Pair elements with another sequence, stopping at the shorter length.",
    }
}

fn seq_flat_map() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "flat_map",
        params: vec![t_to_vec_u()],
        result: vec_of_u(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_flat_map"),
        doc: "Map each element to a Vec and concatenate the results.",
    }
}

fn seq_filter_map() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "filter_map",
        params: vec![t_to_option_u()],
        result: vec_of_u(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_filter_map"),
        doc: "Map each element to an Option and keep the Some payloads.",
    }
}

// Aggregating sinks (scalar result) ---------------------------------------
//
// `sum`, `product`, `min` and `max` are **Int** operations. Each one lowers to
// an `ExtractScalar` at `ScalarKind::Int` followed by an `IntBinOp` or an
// `IntCmp`, and the row's own result says `Int`. The element bound therefore has
// to be `Int` and not `Numeric`: a `Numeric` bound would bless `Float`, and
// `Vec[Float].sum()` would reinterpret each float's bits as an integer and
// return nonsense. `Bool` is excluded for the same reason.
//
// The bound is discharged by unification, so an element type that is *not yet
// known* is pinned to `Int` rather than merely allowed: `v.map(f).sum()` pins the
// closure's result.

/// An iterable of `Int`s, spelled as a bounded variable so the entry still
/// *matches* a receiver whose item is `Bool` or `Float` and rejects it with
/// `expected Int, found …` instead of "no method `sum` on this type".
///
/// Written once for all ten receivers rather than once per receiver, which is
/// what keeps the bound from drifting between them (ADR-127 decision 1).
fn iterable_of_int_elem() -> TypePattern {
    TypePattern::iterable(TypePattern::is_scalar("T", ScalarType::Int))
}

fn seq_product() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_int_elem(),
        name: "product",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_product"),
        doc: "Multiply the (Int) elements.",
    }
}

/// An empty sequence's minimum faults rather than answering `Option`
/// (ADR-076 decision 2, the "D1" the repair plan named).
fn seq_min() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_int_elem(),
        name: "min",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_min"),
        doc: "Smallest (Int) element. Faults on an empty sequence.",
    }
}

/// An empty sequence's maximum faults, as its minimum does (ADR-076
/// decision 2).
fn seq_max() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_int_elem(),
        name: "max",
        params: vec![],
        result: TypePattern::Scalar(ScalarType::Int),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_max"),
        doc: "Largest (Int) element. Faults on an empty sequence.",
    }
}

fn seq_min_by() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "min_by",
        params: vec![t_t_to_bool()],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_min_by"),
        doc: "Smallest element per a (T,T)->Bool \"less-than\" comparator.",
    }
}

fn seq_max_by() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "max_by",
        params: vec![t_t_to_bool()],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_max_by"),
        doc: "Largest element per a (T,T)->Bool \"less-than\" comparator.",
    }
}

/// The `(T) -> K` closure a by-key row takes, `K` orderable — the shape
/// `sorted_by_key` takes too.
fn t_to_orderable_key() -> TypePattern {
    TypePattern::Function {
        params: vec![TypePattern::var("T")],
        result: Box::new(TypePattern::of_kind("K", crate::CapKind::Ord)),
    }
}

fn seq_min_by_key() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "min_by_key",
        params: vec![t_to_orderable_key()],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_min_by_key"),
        doc: "The element whose key is smallest, the first of a tie; faults on an \
              empty sequence.",
    }
}

fn seq_max_by_key() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "max_by_key",
        params: vec![t_to_orderable_key()],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_max_by_key"),
        doc: "The element whose key is largest, the first of a tie; faults on an \
              empty sequence.",
    }
}

fn seq_any() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "any",
        params: vec![t_to_bool()],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_any"),
        doc: "True if any element satisfies the predicate (short-circuits).",
    }
}

fn seq_all() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "all",
        params: vec![t_to_bool()],
        result: TypePattern::Scalar(ScalarType::Bool),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_all"),
        doc: "True if all elements satisfy the predicate (short-circuits).",
    }
}

fn seq_find() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "find",
        params: vec![t_to_bool()],
        result: TypePattern::Option(Box::new(TypePattern::var("T"))),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_find"),
        doc: "The first matching element, or None.",
    }
}

fn seq_position() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "position",
        params: vec![t_to_bool()],
        result: TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int))),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_position"),
        doc: "The index of the first matching element, or None.",
    }
}

fn seq_reduce() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "reduce",
        params: vec![t_t_to_t()],
        result: TypePattern::var("T"),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_reduce"),
        doc: "Reduce left-to-right, seeded with the first element.",
    }
}

/// `sorted_by_key(f)` — a new `Vec` ordered by the key `f` extracts (ADR-127
/// decision 5).
///
/// **A keyed collection cannot order its own items.** ADR-045 decided that no
/// composite is orderable, because MIR had one integer compare and `(1, 2) < (1,
/// 3)` would have compared two schema pointers — so the moment a pipeline's item
/// is a pair, which is the moment its source is a `Map` or a `Counter`, `sorted`
/// is unavailable and "the five most common values" has no spelling.
///
/// So the `Ord` bound is on the **extracted key** rather than on the element,
/// and the composite-ordering question ADR-045 deferred stays deferred.
///
/// A barrier like `sorted`, and for the same reason: it needs the whole sequence
/// before it can answer its first element. Its receiver is `Iterable`, so
/// `build::emit_iter_vec` materializes it in front of the wrapper.
fn seq_sorted_by_key() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "sorted_by_key",
        params: vec![TypePattern::Function {
            params: vec![TypePattern::var("T")],
            result: Box::new(TypePattern::of_kind("K", crate::CapKind::Ord)),
        }],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecSortedByKey),
        doc: "A new Vec ordered by the key the closure extracts.",
    }
}

// --- the conversions (ADR-127 decision 4) ---------------------------------
//
// **A pipeline's currency is `Vec`**: every streaming stage answers one,
// whatever the receiver was, and a program that wants a collection back says
// which one. `set.filter(p)` is a `Vec[T]`; `set.filter(p).to_set()` is a
// `Set[T]`. One sentence answers "what does `filter` return" for all ten
// receivers, and it is answerable without knowing which receiver you are on —
// which is what decision 6 declined `map_values` and the shape-preserving family
// to keep.
//
// Each is a **fused sink**, not a barrier: `Sink::CollectInto`'s accumulator is
// the target collection, so `v.map(f).to_set()` is one loop with no intermediate
// `Vec`. The per-element step is one wrapper that already exists.
//
// **The set is closed at "every collection with a constructor", and that is the
// point.** The ask named `Set`/`Map`/`Counter`; the last four are here because
// leaving them out is what creates an asymmetry decision 6 would then have to
// defend — `deque.filter(p)` answering a `Vec` with no way back to a `Deque`,
// and no way to build a heap from a sequence without a `while` loop. `Grid` is
// the one collection with no row: a grid needs a width, and a flat item sequence
// does not carry one.

/// `to_vec()` — the item sequence as a `Vec`.
///
/// **This is not `collect` coming back.** ADR-126 deleted `collect` because it
/// "named a step the compiler takes anyway" — a chain ending on a stage already
/// materializes. For nine of `to_vec`'s ten receivers it names a step the
/// compiler does **not** take: `s.to_vec()` is the only way to get a `Vec[T]` out
/// of a `Set`, and `m.to_vec()` the only way to get `Vec[(K, V)]` out of a `Map`,
/// where `keys()` and `values()` answer two aligned halves and nothing joins
/// them.
///
/// On a `Vec` receiver it degenerates to the identity, and it answers **the same
/// reference**, not a copy. That is the second half of ADR-126 decision 2 kept:
/// that decision declined to leave a shallow copy behind "under a name that does
/// not mention it", and this name does not mention one either.
fn seq_to_vec() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "to_vec",
        params: vec![],
        result: vec_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_vec"),
        doc: "The items as a Vec. On a Vec receiver this is the receiver itself.",
    }
}

/// `to_set()` — a `Set[T]`, duplicates dropped and no order kept.
///
/// `HashStable` for the reason every key rule is: an element that can change
/// after it is stored moves its own bucket without moving the entry, and cannot
/// be found again (D4). The bound is the row's own because
/// `require_collection_invariants` asks about the *receiver*, and here it is the
/// **result** that has the keys — the same shape `frequencies` established.
///
/// Not the same question as `unique()`, and the reason is worth writing next to
/// both: `unique` answers a `Vec` in first-occurrence order, and a `Set` has no
/// order to preserve.
fn seq_to_set() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::of_kind("T", crate::CapKind::HashStable)),
        name: "to_set",
        params: vec![],
        result: set_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_set"),
        doc: "A Set holding these items, duplicates dropped.",
    }
}

/// `to_map()` — a `Map[K, V]`, on a pipeline whose item is a pair.
///
/// **The receiver pattern says "a pair" rather than prose saying it**, so
/// `[1, 2].to_map()` is a unification failure at the method name — "expected
/// `(K, V)`, found `Int`" — and not a row that resolves and then faults. That is
/// the whole of why `TypePattern::Iterable` carries an item pattern at all.
///
/// Duplicate keys resolve last-wins, which is `insert`'s existing rule.
fn seq_to_map() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::Tuple(vec![
            TypePattern::of_kind("K", crate::CapKind::HashStable),
            TypePattern::var("V"),
        ])),
        name: "to_map",
        params: vec![],
        result: map_of_k_v(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_map"),
        doc: "A Map built from (key, value) pairs. Duplicate keys: last wins.",
    }
}

/// `to_counter()` — a `Counter[T]` from `(T, Int)` pairs, taking each pair's
/// count.
///
/// `frequencies()` is the other direction and neither expresses the other:
/// `v.frequencies()` *counts* occurrences of each element, `pairs.to_counter()`
/// *assigns* the count each pair carries. They are the two directions of one type
/// change, so both stay.
fn seq_to_counter() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::Tuple(vec![
            TypePattern::of_kind("T", crate::CapKind::HashStable),
            TypePattern::Scalar(ScalarType::Int),
        ])),
        name: "to_counter",
        params: vec![],
        result: counter_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_counter"),
        doc: "A Counter built from (key, count) pairs. Duplicate keys: last wins.",
    }
}

fn seq_to_deque() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_t(),
        name: "to_deque",
        params: vec![],
        result: deque_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_deque"),
        doc: "A Deque holding these items, in order.",
    }
}

/// `to_min_heap()` — and [`seq_to_max_heap`], its dual.
///
/// The `Ord` bound is on the row for `to_set`'s reason: the heap being built is
/// the *result*, and a heap orders its elements as it pushes them.
fn seq_to_min_heap() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::of_kind("T", crate::CapKind::Ord)),
        name: "to_min_heap",
        params: vec![],
        result: min_heap_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_min_heap"),
        doc: "A MinHeap holding these items.",
    }
}

fn seq_to_max_heap() -> MethodEntry {
    MethodEntry {
        receiver: TypePattern::iterable(TypePattern::of_kind("T", crate::CapKind::Ord)),
        name: "to_max_heap",
        params: vec![],
        result: max_heap_of_t(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_max_heap"),
        doc: "A MaxHeap holding these items.",
    }
}

/// `to_bitset()` — a `BitSet` of `Int` members.
///
/// The receiver says `Int` the way `to_map` says "a pair", so a non-`Int` item is
/// a type error at the method name. `praxis_bitset_insert` still faults on a
/// negative or oversized member, which is a *value* question no type can answer.
fn seq_to_bitset() -> MethodEntry {
    MethodEntry {
        receiver: iterable_of_int_elem(),
        name: "to_bitset",
        params: vec![],
        result: bitset_receiver(),
        purity: Purity::Pure,
        lowering: MethodLowering::Intrinsic("seq_to_bitset"),
        doc: "A BitSet holding these (Int) items. Faults on a negative or oversized member.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Every catalog row describes itself.** The `doc` field is what hover,
    /// completion and signature help put in front of a reader, so a row added
    /// with an empty or placeholder one ships a method the editor can name and
    /// cannot explain — and nothing else in the build would notice, because the
    /// field is a `&'static str` that `""` satisfies.
    ///
    /// The sentence rule is the half that catches a placeholder: `"TODO"` and
    /// `"len"` are both long enough to pass a length floor alone.
    #[test]
    fn every_catalog_row_documents_itself() {
        for e in builtin_catalog().entries() {
            let what = format!("{}.{}/{}", e.receiver, e.name, e.arity());
            assert!(e.doc.len() > 8, "{what} has no real documentation");
            assert!(
                e.doc.ends_with('.') || e.doc.ends_with(')'),
                "{what}'s doc is not a sentence: {:?}",
                e.doc
            );
            // A backtick opens a sentence too: the subscript rows lead with the
            // syntax they are about (`` `v[i]` — the element at `i` ``), which
            // is the clearest thing they could say and not a placeholder.
            assert!(
                e.doc
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase() || c == '`'),
                "{what}'s doc does not open a sentence: {:?}",
                e.doc
            );
        }
    }

    #[test]
    fn builtin_catalog_has_vec_methods() {
        let cat = builtin_catalog();
        assert!(cat.len() >= 4);
        let vec_pat = vec_of_t();
        let push_hits: Vec<_> = cat.by_receiver_and_name(&vec_pat, "push").collect();
        assert_eq!(push_hits.len(), 1);
        assert_eq!(
            push_hits[0].lowering,
            MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecPush)
        );
    }

    #[test]
    fn builtin_catalog_get_can_fault() {
        let cat = builtin_catalog();
        let vec_pat = vec_of_t();
        let get = cat
            .by_receiver_and_name(&vec_pat, "get")
            .next()
            .expect("vec.get exists");
        assert!(get.can_fault());
        // Derived from the manifest, not restated on the row:
        // `praxis_bitset_insert` raises `InvalidSize` for a member outside
        // `BitIndex`'s range, so `bitset.insert` can fault.
        let bitset_pat = bitset_receiver();
        let insert = cat
            .by_receiver_and_name(&bitset_pat, "insert")
            .next()
            .expect("bitset.insert exists");
        assert!(insert.can_fault());
    }

    /// A keyed collection can be enumerated, `count` has two arities, and every
    /// enumeration answers a `Vec` so §6.3 applies to it — which is what makes
    /// §3.3's `counts.values().count(|n| n >= 2)` spellable.
    ///
    /// The second arity is not a language decision: the catalog's key is
    /// `(receiver, name, arity)`, and `count` is the row that uses it.
    #[test]
    fn a_keyed_collection_enumerates_and_count_has_two_arities() {
        let cat = builtin_catalog();
        let map_pat = map_of_k_v();
        let counter_pat = counter_of_t();

        // Both collections enumerate both ways, and each answers a `Vec`.
        for (pat, what) in [(map_pat.clone(), "Map"), (counter_pat.clone(), "Counter")] {
            for name in ["keys", "values"] {
                let hits: Vec<_> = cat.by_receiver_and_name(&pat, name).collect();
                assert_eq!(hits.len(), 1, "{what}.{name}()");
                assert_eq!(hits[0].arity(), 0, "{what}.{name}() takes no arguments");
                assert!(
                    matches!(
                        hits[0].result,
                        TypePattern::Collection {
                            ctor: CollectionCtor::Vec,
                            ..
                        }
                    ),
                    "{what}.{name}() answers a Vec so every §6.3 combinator applies"
                );
            }
        }

        // A `Counter`'s values are its counts, whatever its key type is (§6.2),
        // where a `Map`'s are its value type. The two are not the same row written
        // twice.
        let counter_values = cat
            .by_receiver_and_name(&counter_pat, "values")
            .next()
            .expect("Counter.values");
        assert_eq!(
            counter_values.result,
            TypePattern::Collection {
                ctor: CollectionCtor::Vec,
                args: vec![TypePattern::Scalar(ScalarType::Int)]
            }
        );
        let map_values = cat
            .by_receiver_and_name(&map_pat, "values")
            .next()
            .expect("Map.values");
        assert_eq!(
            map_values.result,
            TypePattern::Collection {
                ctor: CollectionCtor::Vec,
                args: vec![TypePattern::var("V")]
            }
        );
        // …and `keys()` is the *key* type, which is what makes `m[ks[i]]` legal.
        let map_keys = cat
            .by_receiver_and_name(&map_pat, "keys")
            .next()
            .expect("Map.keys");
        assert_eq!(
            map_keys.result,
            TypePattern::Collection {
                ctor: CollectionCtor::Vec,
                args: vec![TypePattern::var("K")]
            }
        );

        // `count` at two arities — one pair of rows, on the generic receiver
        // every pipeline starts from (ADR-127).
        let arities: Vec<usize> = cat
            .by_receiver_and_name(&iterable_of_t(), "count")
            .map(|e| e.arity())
            .collect();
        assert_eq!(arities.len(), 2, "count has two rows");
        assert!(arities.contains(&0) && arities.contains(&1));
    }

    /// **ADR-127 decision 1.** Every §6.3 combinator is **one** row, on the
    /// generic pipeline receiver.
    ///
    /// The assertion is two-sided: each name is on `Iterable` and on nothing
    /// else, and no `Seq`-receiver row exists anywhere in the table — nothing
    /// produces or consumes a `Seq`, so a row on one would be unreachable.
    #[test]
    fn every_pipeline_combinator_is_one_row_on_the_generic_receiver() {
        let cat = builtin_catalog();
        // The twenty-three fused stages and sinks, six of the eight barriers
        // (`chunks` and `windows` are not listed), and the eight conversions.
        // `count` is here once and checked at both arities by
        // `a_keyed_collection_enumerates_and_count_has_two_arities`.
        //
        // `to_text` is deliberately *not* in this list: it has no generic row,
        // and the reason is written on `vec_to_text` (ADR-144).
        let combinators = [
            "map",
            "filter",
            "filter_map",
            "flat_map",
            "take",
            "skip",
            "step_by",
            "take_while",
            "enumerate",
            "zip",
            "fold",
            "reduce",
            "sum",
            "product",
            "count",
            "any",
            "all",
            "find",
            "position",
            "min",
            "max",
            "min_by",
            "max_by",
            "min_by_key",
            "max_by_key",
            "sorted",
            "sorted_by_key",
            "unique",
            "reversed",
            "frequencies",
            "join",
            "to_vec",
            "to_set",
            "to_map",
            "to_counter",
            "to_deque",
            "to_min_heap",
            "to_max_heap",
            "to_bitset",
        ];
        for name in combinators {
            let rows: Vec<_> = cat.entries().iter().filter(|e| e.name == name).collect();
            assert!(!rows.is_empty(), "`{name}` has no row at all");
            // One row per *arity*: `count()` is the element count and
            // `count(pred)` the matching-element count, which the catalog's key
            // allows. Two at one arity would be a duplicated surface.
            let mut generic: Vec<usize> = rows
                .iter()
                .filter(|e| matches!(e.receiver, TypePattern::Iterable { .. }))
                .map(|e| e.arity())
                .collect();
            assert!(!generic.is_empty(), "`{name}` has no generic row");
            let seen = generic.len();
            generic.sort_unstable();
            generic.dedup();
            assert_eq!(
                generic.len(),
                seen,
                "`{name}` has two generic rows at one arity — one receiver \
                 getting a feature ten should have"
            );
            // A row that shares the *name* must be on a receiver the generic one
            // does not accept, which the builder's collision check enforces and
            // this restates from the reader's side. `Grid[T].find(value)` is the
            // live example: §6.4's "where is this cell" is a different question
            // from §6.3's "which element matches", and they can coexist because a
            // `Grid` is not one of the ten.
            for row in rows {
                assert!(
                    matches!(row.receiver, TypePattern::Iterable { .. })
                        || !crate::is_pipeline_receiver(&row.receiver),
                    "`{name}` also has a row on {}, which the generic row \
                     accepts — both would match, and which one a call resolves \
                     to would be insertion order",
                    row.receiver
                );
            }
        }

        // `Grid[T].map` is the row §6.4 still owes, and the *absence* of a
        // generic row claiming the name is what leaves room for it. The builder's
        // collision check is the other half; this is the half that says the
        // exclusion was deliberate.
        assert!(
            !crate::PIPELINE_RECEIVERS.contains(&CollectionCtor::Grid),
            "a generic `map` would claim §6.4's name and answer a `Vec`"
        );

        // Nothing is registered on a `Seq`, which has no values.
        for e in cat.entries() {
            assert!(
                !matches!(
                    e.receiver,
                    TypePattern::Collection {
                        ctor: CollectionCtor::Seq,
                        ..
                    }
                ),
                "`{}` is still on a `Seq`, which has no values",
                e.name
            );
        }
    }

    /// **ADR-127 decision 4.** There is a conversion for every collection with a
    /// constructor, and exactly one collection with none.
    ///
    /// The set is closed at that boundary on purpose: the ask named
    /// `Set`/`Map`/`Counter`, and leaving the other four out is what would create
    /// the asymmetry decision 6 then has to defend — `deque.filter(p)` answering
    /// a `Vec` with no way back to a `Deque`. `Grid` is the exception because a
    /// grid needs a width and a flat item sequence does not carry one.
    #[test]
    fn a_conversion_exists_for_every_collection_that_can_be_constructed() {
        let cat = builtin_catalog();
        for (name, ctor) in [
            ("to_vec", CollectionCtor::Vec),
            ("to_set", CollectionCtor::Set),
            ("to_map", CollectionCtor::Map),
            ("to_counter", CollectionCtor::Counter),
            ("to_deque", CollectionCtor::Deque),
            ("to_min_heap", CollectionCtor::MinHeap),
            ("to_max_heap", CollectionCtor::MaxHeap),
            ("to_bitset", CollectionCtor::BitSet),
        ] {
            let row = cat
                .entries()
                .iter()
                .find(|e| e.name == name)
                .unwrap_or_else(|| panic!("`{name}` has no row"));
            assert_eq!(row.arity(), 0, "`{name}` takes no arguments");
            let built = match &row.result {
                TypePattern::Collection { ctor, .. } => *ctor,
                other => panic!("`{name}` answers {other}, not a collection"),
            };
            assert_eq!(built, ctor, "`{name}` builds the collection it names");
        }
        assert!(
            cat.entries().iter().all(|e| e.name != "to_grid"),
            "a grid needs a width, and an item sequence does not carry one"
        );

        // **The pair shape is in the receiver, not in prose.** That is what makes
        // `[1, 2].to_map()` "expected `(K, V)`, found `Int`" at the method name
        // rather than a row that resolves and then faults at runtime.
        for name in ["to_map", "to_counter"] {
            let row = cat.entries().iter().find(|e| e.name == name).unwrap();
            let TypePattern::Iterable { item } = &row.receiver else {
                panic!("`{name}` is not on the generic receiver")
            };
            assert!(
                matches!(**item, TypePattern::Tuple(ref els) if els.len() == 2),
                "`{name}` accepts a `Map` or a `Counter` by saying its item is a pair"
            );
        }
    }

    /// The subscript rows are the closed set the language documents, and their
    /// names cannot be written in source.
    ///
    /// Two properties in one test because they are both about the same decision.
    /// Which collections index is a *language* answer (§4.7/§6.2/§6.4), so a row
    /// added or dropped by accident should fail here rather than surface as a
    /// program that mysteriously compiles. And a row whose name is an identifier
    /// would be callable as `m.foo(k)`, which no design section describes.
    #[test]
    fn the_subscript_rows_are_a_closed_set_no_program_can_name() {
        let cat = builtin_catalog();
        let of = |ctor: CollectionCtor, args: usize| TypePattern::Collection {
            ctor,
            args: (0..args).map(|_| TypePattern::var("T")).collect(),
        };
        let map_pat = map_of_k_v();

        // Six read. `Text` is a scalar receiver, so it is spelled differently.
        for (pat, indices, what) in [
            (of(CollectionCtor::Vec, 1), 1, "Vec"),
            (of(CollectionCtor::Deque, 1), 1, "Deque"),
            (map_pat.clone(), 1, "Map"),
            (of(CollectionCtor::Counter, 1), 1, "Counter"),
            (of(CollectionCtor::Grid, 1), 2, "Grid"),
            (text_receiver(), 1, "Text"),
        ] {
            let hits: Vec<_> = cat
                .by_receiver_and_name(&pat, crate::catalog::INDEX_READ)
                .collect();
            assert_eq!(hits.len(), 1, "{what} reads through exactly one row");
            assert_eq!(hits[0].arity(), indices, "{what} indexes at {indices}");
        }

        // Five store — every reader but `Text`. The asymmetry the `Y020` message
        // has to describe is now `Text`'s alone: it reads a `Char` out and is
        // immutable (§4.3), so there is nothing to write back through.
        for (pat, args, what) in [
            (of(CollectionCtor::Vec, 1), 2, "Vec"),
            (of(CollectionCtor::Deque, 1), 2, "Deque"),
            (map_pat.clone(), 2, "Map"),
            (of(CollectionCtor::Counter, 1), 2, "Counter"),
            (of(CollectionCtor::Grid, 1), 3, "Grid"),
        ] {
            let hits: Vec<_> = cat
                .by_receiver_and_name(&pat, crate::catalog::INDEX_STORE)
                .collect();
            assert_eq!(hits.len(), 1, "{what} stores through exactly one row");
            assert_eq!(
                hits[0].arity(),
                args,
                "{what}'s store takes its indices and then the value"
            );
        }

        // Nothing else has either row.
        for (pat, what) in [
            (of(CollectionCtor::Set, 1), "Set"),
            (of(CollectionCtor::MinHeap, 1), "MinHeap"),
            (of(CollectionCtor::MaxHeap, 1), "MaxHeap"),
            (of(CollectionCtor::BitSet, 0), "BitSet"),
        ] {
            for name in [crate::catalog::INDEX_READ, crate::catalog::INDEX_STORE] {
                assert_eq!(
                    cat.by_receiver_and_name(&pat, name).count(),
                    0,
                    "{what} has no `{name}`"
                );
            }
        }
        assert_eq!(
            cat.by_receiver_and_name(&text_receiver(), crate::catalog::INDEX_STORE)
                .count(),
            0,
            "a `Text` is immutable: it reads through a subscript and has \
             no element store"
        );

        // A `Vec`/`Deque` store is a **replacement**, and the wrapper it names is
        // the assertion of that: `praxis_vec_set` faults on an index the vector
        // does not hold, where `praxis_vec_push` would have grown it. A row that
        // pointed at the push would spell `v[i] = x` and mean `v.push(x)`.
        for (pat, push, what) in [
            (of(CollectionCtor::Vec, 1), "push", "Vec"),
            (of(CollectionCtor::Deque, 1), "push_back", "Deque"),
        ] {
            let store = cat
                .by_receiver_and_name(&pat, crate::catalog::INDEX_STORE)
                .next()
                .unwrap_or_else(|| panic!("{what}'s store"));
            let appender = cat
                .by_receiver_and_name(&pat, push)
                .next()
                .unwrap_or_else(|| panic!("{what}.{push}"));
            assert_ne!(
                store.lowering, appender.lowering,
                "{what}'s store replaces; `{push}` appends"
            );
            assert!(
                store.can_fault(),
                "{what}'s store reports an index it does not hold"
            );
        }

        // A `Map`'s two reads are two *different* wrappers: §4.7 gives `.get` and
        // `map[key]` different answers about an absent key, so pointing both rows
        // at one wrapper would take the choice away from the user.
        let get = cat
            .by_receiver_and_name(&map_pat, "get")
            .next()
            .expect("Map.get");
        let index = cat
            .by_receiver_and_name(&map_pat, crate::catalog::INDEX_READ)
            .next()
            .expect("Map's subscript");
        assert_ne!(get.lowering, index.lowering);
        assert!(
            index.can_fault() && !get.can_fault(),
            "indexing faults where `.get` answers"
        );

        // The **updating** stores (ADR-161): four receivers, each at the same
        // arity as its own plain store, each pointing at a wrapper of its own —
        // a row that reused `MapInsert` would spell `min=` and mean `=`.
        //
        // Asked through `pattern_matches` rather than through
        // `by_receiver_and_name`, and that is not a stylistic choice. The
        // updating rows carry an `Ord` **bound** on the element where the plain
        // store's receiver does not, and `by_receiver_and_name` compares
        // receivers with `==`, so `Vec[T]` and `Vec[T: Ord]` are two different
        // patterns to it. Every "no other receiver has one" assertion below
        // would pass *vacuously* if it were asked that way. `pattern_matches` is
        // what dispatch itself uses, so this asks the question the compiler asks.
        let updating = |receiver: &TypePattern, name: &str| -> Vec<&MethodEntry> {
            cat.entries()
                .iter()
                .filter(|e| {
                    e.name == name && crate::type_pattern::pattern_matches(&e.receiver, receiver)
                })
                .collect()
        };
        for (name, what) in [
            (crate::catalog::INDEX_STORE_MIN, "min="),
            (crate::catalog::INDEX_STORE_MAX, "max="),
        ] {
            // The four that have one, with the arity and the bound each needs.
            for (pat, arity, var, who) in [
                (map_of_k_v(), 2, "V", "Map"),
                (of(CollectionCtor::Vec, 1), 2, "T", "Vec"),
                (of(CollectionCtor::Deque, 1), 2, "T", "Deque"),
                (of(CollectionCtor::Grid, 1), 3, "T", "Grid"),
            ] {
                let hits = updating(&pat, name);
                assert_eq!(hits.len(), 1, "`{what}` is one row on a {who}");
                assert_eq!(
                    hits[0].arity(),
                    arity,
                    "{who}'s `{what}` takes its indices and its value"
                );
                let plain_store = cat
                    .entries()
                    .iter()
                    .find(|e| {
                        e.name == crate::catalog::INDEX_STORE
                            && crate::type_pattern::pattern_matches(&e.receiver, &pat)
                    })
                    .unwrap_or_else(|| panic!("{who}'s store"));
                assert_ne!(
                    hits[0].lowering, plain_store.lowering,
                    "{who}'s `{what}` must not lower to its plain store"
                );
                // The bound is the **capability**, not a scalar. A row written
                // `Bound::Is(ScalarType::Int)` would still pass every assertion
                // around it while refusing a `Map[Text, Text]` or a `Vec[Text]`
                // — the wrappers order through the value's own `compare`
                // (ADR-045), so the rule is `SupportsOrd` and the row has to say
                // exactly that.
                assert_eq!(
                    hits[0].bounds(),
                    vec![(var, crate::Bound::Kind(crate::CapKind::Ord))],
                    "{who}'s `{what}` is bound to an order and to nothing narrower"
                );
            }
            // …and the receivers that have none, including the two that do have
            // a plain store. A `Counter`'s absent key reads as zero rather than
            // as absent, so "keep the smaller" would have to say something about
            // that zero which §6.2 does not; a `Text` is immutable.
            for (pat, other) in [
                (of(CollectionCtor::Counter, 1), "Counter"),
                (of(CollectionCtor::Set, 1), "Set"),
                (text_receiver(), "Text"),
                (of(CollectionCtor::MinHeap, 1), "MinHeap"),
                (of(CollectionCtor::BitSet, 0), "BitSet"),
            ] {
                assert!(updating(&pat, name).is_empty(), "{other} has no `{what}`");
            }
        }
        // Each receiver's two are different rows from each other, or one of them
        // computes the other's answer.
        for (pat, who) in [
            (map_of_k_v(), "Map"),
            (of(CollectionCtor::Vec, 1), "Vec"),
            (of(CollectionCtor::Deque, 1), "Deque"),
            (of(CollectionCtor::Grid, 1), "Grid"),
        ] {
            assert_ne!(
                updating(&pat, crate::catalog::INDEX_STORE_MIN)[0].lowering,
                updating(&pat, crate::catalog::INDEX_STORE_MAX)[0].lowering,
                "{who}'s `min=` and `max=` are two wrappers"
            );
        }

        // No subscript name is an identifier, so the subscript grammar is their
        // only caller: the parser accepts only an `Ident` after `.`.
        for name in [
            crate::catalog::INDEX_READ,
            crate::catalog::INDEX_STORE,
            crate::catalog::INDEX_STORE_MIN,
            crate::catalog::INDEX_STORE_MAX,
        ] {
            assert!(
                !name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphabetic() || c == '_'),
                "`{name}` must not be spellable as a method name"
            );
        }
    }

    /// Closed-catalog check: every §6.1 collection has at least the
    /// `len`/`is_empty` pair, plus its type-specific methods. This guards against
    /// an accidental catalog gap where a collection ships without its methods.
    #[test]
    fn catalog_covers_every_collection_kind() {
        let cat = builtin_catalog();
        // Each collection must have a `len` and `is_empty` method (or the
        // type-specific equivalent — heaps have len/is_empty; bitset has them too).
        for (ctor, name) in [
            (CollectionCtor::Vec, "Vec"),
            (CollectionCtor::Deque, "Deque"),
            (CollectionCtor::Set, "Set"),
            (CollectionCtor::Counter, "Counter"),
            (CollectionCtor::MinHeap, "MinHeap"),
            (CollectionCtor::MaxHeap, "MaxHeap"),
            (CollectionCtor::BitSet, "BitSet"),
        ] {
            let args: Vec<TypePattern> = match ctor.arity() {
                0 => Vec::new(),
                n => (0..n).map(|_| TypePattern::var("T")).collect(),
            };
            let pat = TypePattern::Collection { ctor, args };
            let len = cat.by_receiver_and_name(&pat, "len").count();
            let is_empty = cat.by_receiver_and_name(&pat, "is_empty").count();
            assert!(len >= 1, "{name} missing len method");
            assert!(is_empty >= 1, "{name} missing is_empty method");
        }
        // Map has two type args with distinct var names (K, V), so the loop's
        // `T`-repeated shape above does not describe it.
        let map_pat = map_of_k_v();
        assert!(cat.by_receiver_and_name(&map_pat, "len").count() >= 1);
        assert!(cat.by_receiver_and_name(&map_pat, "is_empty").count() >= 1);
        // Grid has width/height (its dimension methods).
        let grid_pat = grid_of_t();
        assert!(cat.by_receiver_and_name(&grid_pat, "width").count() >= 1);
        assert!(cat.by_receiver_and_name(&grid_pat, "neighbors4").count() >= 1);
    }

    /// **The neighbourhood record's field order is written down twice**, and
    /// the runtime holds the other copy.
    ///
    /// A field read compiles to a slot index taken from *this* list, so what
    /// this pins is the sequence itself: row order, spelling and arity.
    /// `praxis_runtime::records::tests::around_schemas_match_the_catalog` is
    /// the far end of the same assertion — it can see both lists at once, and
    /// this one is what tells an author editing the catalog that the order is
    /// not theirs alone to change.
    ///
    /// Every field is an `Option`: `None` is a direction that leaves the grid,
    /// which is the one thing `neighbors4`'s clipped `Vec` cannot say.
    #[test]
    fn the_neighbourhood_records_field_order_is_reading_order() {
        let cat = builtin_catalog();
        let grid_pat = grid_of_t();
        for (method, expected) in [
            ("around4", &["up", "left", "right", "down"][..]),
            (
                "around8",
                &[
                    "up_left",
                    "up",
                    "up_right",
                    "left",
                    "right",
                    "down_left",
                    "down",
                    "down_right",
                ][..],
            ),
        ] {
            let rows: Vec<_> = cat.by_receiver_and_name(&grid_pat, method).collect();
            assert_eq!(rows.len(), 1, "`Grid[T].{method}` is one row");
            let TypePattern::Record { name, fields } = &rows[0].result else {
                panic!("`Grid[T].{method}` answers a nominal record");
            };
            assert_eq!(
                *name,
                if method == "around4" {
                    "Around4"
                } else {
                    "Around8"
                }
            );
            let names: Vec<&str> = fields.iter().map(|(n, _)| *n).collect();
            assert_eq!(names, expected, "`{name}`'s fields are its slot order");
            for (fname, fpat) in fields {
                assert_eq!(
                    *fpat,
                    TypePattern::Option(Box::new(point_pattern())),
                    "`{name}.{fname}` is an Option[(Int, Int)]"
                );
            }
            // The display is the name alone — a nominal record *is* its name,
            // and that is what hover and completion read.
            assert_eq!(rows[0].result.to_string(), *name);
        }
    }

    /// **`neighbors4`/`neighbors8` are unchanged**, and that is a decision
    /// rather than an omission.
    ///
    /// The graph walks take a neighbours closure typed `(T) -> Vec[T]` —
    /// `bfs(start, |p| g.neighbors4(p))` is ADR-060's own spelling, and
    /// `docs/book/examples/grid-graphs/neighbours-must-be-a-vec.px` gates the
    /// refusal when it is not a `Vec`. Retyping these rows to the record would
    /// break every walk in the book; the record is an addition beside them.
    #[test]
    fn the_clipped_vec_rows_still_answer_a_vec() {
        let cat = builtin_catalog();
        let grid_pat = grid_of_t();
        let vec_of_points = TypePattern::Collection {
            ctor: CollectionCtor::Vec,
            args: vec![point_pattern()],
        };
        for method in ["neighbors4", "neighbors8"] {
            let rows: Vec<_> = cat.by_receiver_and_name(&grid_pat, method).collect();
            assert_eq!(rows.len(), 1);
            assert_eq!(
                rows[0].result, vec_of_points,
                "`{method}` answers the clipped Vec a graph walk consumes"
            );
        }
    }

    /// The four counts: two compare a value, two run a closure, all four answer
    /// an `Int`, and only the closure pair can fault.
    ///
    /// The effect is the assertion. `MethodEntry::can_fault` reads the manifest,
    /// and a `_where` row marked `Allocates` would emit no `CheckFault` — a
    /// predicate that divided by zero would set a fault nothing reads and hand
    /// the program a Unit sentinel typed as an `Int` (ADR-088). The
    /// value-comparing pair is the contrast: it calls nothing, so a declared
    /// fault there would be a dead check after every call.
    #[test]
    fn only_the_counts_that_run_a_closure_can_fault() {
        let cat = builtin_catalog();
        let grid_pat = grid_of_t();
        let predicate = TypePattern::Function {
            params: vec![TypePattern::var("T")],
            result: Box::new(TypePattern::Scalar(ScalarType::Bool)),
        };
        for (method, second, can_fault) in [
            ("count4", TypePattern::var("T"), false),
            ("count8", TypePattern::var("T"), false),
            ("count4_where", predicate.clone(), true),
            ("count8_where", predicate, true),
        ] {
            let rows: Vec<_> = cat.by_receiver_and_name(&grid_pat, method).collect();
            assert_eq!(rows.len(), 1, "`Grid[T].{method}` is one row");
            let row = rows[0];
            assert_eq!(
                row.params,
                vec![point_pattern(), second],
                "`{method}` takes the position and then what to count"
            );
            assert_eq!(row.result, TypePattern::Scalar(ScalarType::Int));
            assert_eq!(
                row.can_fault(),
                can_fault,
                "`{method}`: only a row that calls back into the program \
                 needs a fault check after it"
            );
        }
    }

    /// **A standing invariant.** Every catalog row that lowers to a runtime
    /// wrapper declares a `Unit` result if and only if that wrapper's manifest
    /// return is `AbiRet::GcUnit`.
    ///
    /// A value whose *static* type is `V` and whose *runtime descriptor* is
    /// `Unit` is the defect this rules out. The **absence of a third `AbiRet`
    /// arm** is the load-bearing part rather than this test: "may be Unit, may
    /// be a value" cannot be spelled, so an author reaching for a Unit sentinel
    /// has to write either `GcUnit` — which this test refuses beside a `V`
    /// result — or `Gc`, which is then a claim the wrapper must honour and which
    /// `absent_map_get_does_not_return_an_untyped_unit_sentinel` checks in the
    /// runtime.
    ///
    /// **What this does not prove**, stated plainly: the manifest row is
    /// hand-asserted, at exactly the trust level `Effect` already is, so what
    /// this catches is a *catalog row disagreeing with its manifest row*, not a
    /// manifest row that lies about its wrapper. Setting `map_get`'s result to
    /// `TypePattern::var("V")` and leaving `MapGet` at `-> Gc` passes here, and
    /// is caught in `praxis-runtime` instead.
    ///
    /// The sweep runs over *every* such row, faulting ones included. A faulting
    /// wrapper's Unit is the ABI's universal unwind answer, which is a different
    /// thing from its declared result — so the biconditional holds there too,
    /// and restricting the sweep would only make it weaker.
    #[test]
    fn a_non_faulting_row_with_a_value_result_cannot_answer_the_unit_sentinel() {
        let cat = builtin_catalog();
        let mut checked = 0;
        for entry in cat.entries() {
            // An intrinsic has no wrapper: it expands to MIR instructions whose
            // effects are their own (`MethodEntry::can_fault` says the same).
            let MethodLowering::RuntimeSymbol(sym) = entry.lowering else {
                continue;
            };
            checked += 1;
            let ret = sym.sig().ret;
            let result_is_unit = entry.result == TypePattern::Unit;
            match (ret, result_is_unit) {
                (abi::AbiRet::GcUnit, true) | (abi::AbiRet::Gc, false) => {}
                _ => panic!(
                    "{}.{} declares `{}` and lowers to `{}`, whose manifest return is \
                     {ret:?}. A wrapper answers either a value (`AbiRet::Gc`, \
                     non-`Unit` result) or nothing (`AbiRet::GcUnit`, `Unit` \
                     result); an answer that is sometimes absent is spelled \
                     `Option[T]`, never a Unit sentinel under a value type.",
                    entry.receiver,
                    entry.name,
                    entry.result,
                    sym.name(),
                ),
            }
        }
        // A guard against the sweep silently covering nothing — every row being
        // faulting, or `entries()` being empty, would otherwise pass.
        assert!(
            checked >= 40,
            "expected the sweep to reach most of the catalog, it reached {checked} rows"
        );
    }

    /// The sweep above skips [`MethodLowering::ScalarPrimitive`] rows, because
    /// its biconditional is about wrappers that answer a `GcRef` and those
    /// answer the scalar channel. This is their half of it (ADR-118 decision 6).
    ///
    /// **Skipping a row is how a sweep quietly stops covering anything**, so
    /// the arm that made them skippable owes this test the day it is added.
    /// What it rules out is the state that would matter: a row marked
    /// `ScalarPrimitive` while its wrapper still returns a `GcRef`, which MIR
    /// would take at its word and put a raw integer into a rootable slot. The
    /// complementary refusal is in `praxis-mir`'s `lower_scalar_primitive`,
    /// whose fallthrough is an ICE naming the symbol: a `-> RawI64` wrapper
    /// reachable from a method call with no instruction to produce it is a
    /// compiler bug, not a program's.
    #[test]
    fn a_scalar_primitive_row_answers_the_scalar_channel_and_a_scalar_type() {
        let cat = builtin_catalog();
        let mut rows = 0;
        for entry in cat.entries() {
            let MethodLowering::ScalarPrimitive(sym) = entry.lowering else {
                continue;
            };
            rows += 1;
            assert_eq!(
                sym.sig().ret,
                abi::AbiRet::RawI64,
                "{}.{} lowers as a scalar primitive, so `{}` must answer the \
                 scalar channel; a `-> Gc` row here is a box the caller would \
                 have to unwrap again, which is the whole thing this arm exists \
                 to remove",
                entry.receiver,
                entry.name,
                sym.name(),
            );
            assert!(
                matches!(entry.result, TypePattern::Scalar(_)),
                "{}.{} answers `{}`, which the scalar channel cannot carry",
                entry.receiver,
                entry.name,
                entry.result,
            );
            // A scalar primitive is not a safepoint in MIR, so a row that
            // allocates would be one the collector is never shown a frame at.
            assert!(
                !entry.allocates(),
                "{}.{} allocates, so it cannot be a non-safepoint instruction",
                entry.receiver,
                entry.name,
            );
        }
        assert_eq!(
            rows, 1,
            "`BitSet.contains` is the only scalar-primitive row today; a second \
             one wants an arm in `praxis-mir`'s `lower_scalar_primitive` before \
             this number moves"
        );
    }

    /// `Map.get` and `Grid.find` answer an `Option`, spelled out by name so an
    /// edit that puts either back to a bare value type fails here as well as
    /// through the sweep above.
    #[test]
    fn map_get_and_grid_find_answer_an_option() {
        let cat = builtin_catalog();
        let map_pat = map_of_k_v();
        let get = cat
            .by_receiver_and_name(&map_pat, "get")
            .next()
            .expect("map.get exists");
        assert_eq!(
            get.result,
            TypePattern::Option(Box::new(TypePattern::var("V"))),
            "§5.7 writes `Map[K,V].get(K) -> Option[V]`"
        );

        let grid_pat = grid_of_t();
        let find = cat
            .by_receiver_and_name(&grid_pat, "find")
            .next()
            .expect("grid.find exists");
        assert_eq!(find.result, TypePattern::Option(Box::new(point_pattern())));

        // …and `Counter.get` keeps its zero default, which is not absence at
        // all: §6.2 says a counter's absent values *read as zero*.
        let counter_pat = counter_of_t();
        let counter_get = cat
            .by_receiver_and_name(&counter_pat, "get")
            .next()
            .expect("counter.get exists");
        assert_eq!(
            counter_get.result,
            TypePattern::Scalar(ScalarType::Int),
            "§6.2: a Counter's absent values read as zero, deliberately"
        );
    }

    /// **ADR-136, the catalog half.** `Text.int()` and `Text.float()` exist and
    /// each answers an `Option`.
    ///
    /// `Y001`'s help on the most common mistake in a puzzle program points at
    /// `.int()`, so the row has to be here. Pure data, so this goes red on the
    /// catalog edit alone.
    ///
    /// The two are asserted together because the pair is the decision: a
    /// language with a text-to-`Int` conversion and no text-to-`Float` one is a
    /// language where "read a number out of text" has a different answer per
    /// type, which is the asymmetry `parse(t, int)`/`parse(t, float)` does not
    /// have.
    #[test]
    fn text_int_and_float_answer_options() {
        let cat = builtin_catalog();
        for (name, scalar) in [("int", ScalarType::Int), ("float", ScalarType::Float)] {
            let entry = cat
                .by_receiver_and_name(&TypePattern::Scalar(ScalarType::Text), name)
                .next()
                .unwrap_or_else(|| panic!("`Text.{name}()` exists"));
            assert_eq!(
                entry.result,
                TypePattern::Option(Box::new(TypePattern::Scalar(scalar))),
                "a text that is not a number is absence, not a fault (\u{00a7}4.7)"
            );
            assert!(entry.params.is_empty(), "`{name}` takes no arguments");
        }
    }

    /// **ADR-086, the catalog half.** `t[i]` and `t.get(i)` answer a `Char`.
    ///
    /// This is pure data, so it goes red on the catalog edit alone and stays red
    /// whatever the runtime does — which is what makes it the *catalog's* gate.
    /// Its runtime twin is `text_get_answers_a_char_object` in
    /// `praxis-runtime`'s `abi.rs`, and neither can see the other's half.
    #[test]
    fn the_two_text_reads_answer_a_char() {
        let cat = builtin_catalog();
        let text = text_receiver();

        for name in [crate::catalog::INDEX_READ, "get"] {
            let row = cat
                .by_receiver_and_name(&text, name)
                .next()
                .unwrap_or_else(|| panic!("Text.{name} exists"));
            assert_eq!(
                row.result,
                TypePattern::Scalar(ScalarType::Char),
                "ADR-086: `Text.{name}` answers a Char, not the char's scalar value"
            );
            // The two spellings are one answer, so they are one wrapper — unlike
            // `Map`, whose two reads are two wrappers on purpose (§4.7).
            assert_eq!(
                row.lowering,
                MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::TextGet),
                "`Text.{name}` lowers through the one text read"
            );
        }
    }

    /// **ADR-086, the conversion pair.** A one-way conversion would make
    /// `Grid[Char]`, `Vec[Char]` and `Map[Char, _]` write-only from the
    /// language's side, so the pair is asserted as a pair — the same shape
    /// §4.12 gives `Float.to_int`/`Int.to_float`.
    #[test]
    fn char_and_int_convert_both_ways() {
        let cat = builtin_catalog();

        let to_int = cat
            .by_receiver_and_name(&TypePattern::Scalar(ScalarType::Char), "to_int")
            .next()
            .expect("Char.to_int exists");
        assert_eq!(to_int.result, TypePattern::Scalar(ScalarType::Int));
        assert_eq!(to_int.purity, Purity::Pure);

        let to_char = cat
            .by_receiver_and_name(&TypePattern::Scalar(ScalarType::Int), "to_char")
            .next()
            .expect("Int.to_char exists");
        assert_eq!(to_char.result, TypePattern::Scalar(ScalarType::Char));

        // The narrowing direction is the one that can fail — `Int.to_char` is to
        // `Char.to_int` what `Float.to_int` is to `Int.to_float`. The manifest is
        // where that is enforced, so read it there rather than restating it.
        assert!(
            to_char.can_fault(),
            "not every Int is a Unicode scalar value, so the narrowing faults"
        );
        assert!(
            !to_int.can_fault(),
            "every Unicode scalar value fits an Int, so the widening cannot"
        );
    }

    /// **ADR-143.** The `to_text` family is `Int`, `Float` and `Char`, and it is
    /// closed at three.
    ///
    /// The closure is the half worth asserting: a reader arriving with a
    /// `Bool.to_text()` or a universal one should meet a failing test rather
    /// than an empty space. Adding either is a decision, not a completion.
    #[test]
    fn the_to_text_family_is_int_float_and_char() {
        let cat = builtin_catalog();
        for scalar in [ScalarType::Int, ScalarType::Float, ScalarType::Char] {
            let receiver = TypePattern::Scalar(scalar);
            let row = cat
                .by_receiver_and_name(&receiver, "to_text")
                .next()
                .unwrap_or_else(|| panic!("{scalar:?}.to_text exists"));
            assert_eq!(row.result, TypePattern::Scalar(ScalarType::Text));
            assert_eq!(row.purity, Purity::Pure);
            assert!(row.allocates(), "{scalar:?}.to_text answers a fresh Text");
            // Each renders a payload that was validated at construction, so
            // there is nothing left to fault on — and a faulting row would put a
            // `CheckFault` after every call site that can never fire.
            assert!(!row.can_fault(), "{scalar:?}.to_text cannot fail");
        }
        for scalar in [ScalarType::Bool, ScalarType::Text] {
            let receiver = TypePattern::Scalar(scalar);
            assert_eq!(
                cat.by_receiver_and_name(&receiver, "to_text").count(),
                0,
                "the `to_text` family is three scalars; {scalar:?} is not one of \
                 them, and a universal `to_text` is §8.1 interpolation's question"
            );
        }
    }

    /// **ADR-144.** `join` is one row on the generic receiver bounded to `Text`
    /// items; the sequence-of-`Char` case is `Vec[Char].to_text()` under a
    /// different name.
    ///
    /// The two negatives are the point. A concrete `Vec[Char].join/1` beside the
    /// generic row is refused by `finish` as `AmbiguousWithIterable`, and a
    /// second `Iterable` row differing only in its item bound would resolve by
    /// insertion order — so the surface has to be one `join` plus a different
    /// name.
    #[test]
    fn join_is_one_row_and_a_sequence_of_chars_has_its_own_name() {
        let cat = builtin_catalog();

        let join: Vec<_> = cat.entries().iter().filter(|e| e.name == "join").collect();
        assert_eq!(join.len(), 1, "`join` is one row");
        assert_eq!(join[0].receiver, iterable_of_text_elem());
        assert_eq!(join[0].params, vec![TypePattern::Scalar(ScalarType::Text)]);
        assert_eq!(join[0].result, TypePattern::Scalar(ScalarType::Text));

        // No `to_text` row generalizes. It cannot: `Text` is one of the ten
        // pipeline receivers, so an `Iterable.to_text/0` would shadow every
        // scalar row of ADR-143's family at once.
        assert!(
            !cat.entries()
                .iter()
                .any(|e| e.name == "to_text" && matches!(e.receiver, TypePattern::Iterable { .. })),
            "an `Iterable.to_text` would collide with the scalar `to_text` rows"
        );
        let chars_pat = vec_of_char();
        let chars = cat
            .by_receiver_and_name(&chars_pat, "to_text")
            .next()
            .expect("Vec[Char].to_text exists");
        assert_eq!(chars.result, TypePattern::Scalar(ScalarType::Text));
        assert!(chars.params.is_empty());
    }

    /// **ADR-145.** `reversed` carries no capability bound, and that is the
    /// row's claim rather than an oversight.
    ///
    /// `sorted` needs `Ord` because it calls `compare`, `unique` needs
    /// `HashStable` because it calls `hash` and `equals`. Reversal calls
    /// nothing, so a `Vec` of closures reverses — and a later edit that "tidies
    /// up" by giving it a bound to match its neighbours would take that away
    /// with no wrapper behaviour to justify it.
    #[test]
    fn reversed_is_a_barrier_with_no_bound_on_its_element() {
        let cat = builtin_catalog();
        let receiver = iterable_of_t();
        let row = cat
            .by_receiver_and_name(&receiver, "reversed")
            .next()
            .expect("Iterable.reversed exists");
        assert_eq!(row.result, vec_of_t());
        assert_eq!(row.purity, Purity::Pure);
        assert!(row.bounds().is_empty(), "reversal reads no callback");
        assert!(
            !row.can_fault(),
            "there is no element `reversed` can be handed that it cannot reverse"
        );
        assert!(
            matches!(
                row.lowering,
                MethodLowering::RuntimeSymbol(abi::RuntimeSymbol::VecReversed)
            ),
            "a barrier is a runtime call, not a fused stage: reversal cannot \
             answer its first element until it has seen the last"
        );
    }

    /// **ADR-149.** The two groupings are barriers that answer `Vec[Vec[T]]`,
    /// carry no capability bound, and fault.
    ///
    /// Three claims, each of which a later edit could undo for a plausible
    /// reason, so each is asserted rather than described:
    ///
    /// * **The nesting.** A row declaring `Vec[T]` would flatten the answer and
    ///   nothing in the row's own text would look wrong.
    /// * **The absent bound.** `sorted` and `unique` sit beside these with one
    ///   each, and a tidying edit that gave these one to match would take away
    ///   the `Vec` of closures that groups today — with no wrapper behaviour to
    ///   justify it, because a grouping calls no descriptor callback.
    /// * **The fault.** It is the one place these differ from `reversed`, and it
    ///   is what makes `chunks(0)` observable at all: MIR emits a `CheckFault`
    ///   after a call only when the wrapper declares one, so an `Allocates` row
    ///   here would set `InvalidSize` into a context nothing reads and hand the
    ///   program a Unit sentinel typed as a `Vec[Vec[T]]` (ADR-088).
    #[test]
    fn a_grouping_answers_a_nested_vec_with_no_bound_and_can_fault() {
        let cat = builtin_catalog();
        let receiver = iterable_of_t();
        for (name, symbol) in [
            ("chunks", abi::RuntimeSymbol::VecChunks),
            ("windows", abi::RuntimeSymbol::VecWindows),
        ] {
            let row = cat
                .by_receiver_and_name(&receiver, name)
                .next()
                .unwrap_or_else(|| panic!("Iterable.{name} exists"));
            assert_eq!(
                row.result,
                vec_of_vec_of_t(),
                "`{name}` groups without flattening"
            );
            assert_eq!(row.params, vec![TypePattern::Scalar(ScalarType::Int)]);
            assert_eq!(row.purity, Purity::Pure);
            assert!(
                row.bounds().is_empty(),
                "a grouping reads no descriptor callback ({name})"
            );
            assert!(
                row.can_fault(),
                "`{name}(0)` names no run, and the program has to be able to see that"
            );
            assert!(
                matches!(row.lowering, MethodLowering::RuntimeSymbol(s) if s == symbol),
                "a grouping is a barrier: it cannot answer its first group from \
                 one element ({name})"
            );
        }
    }

    /// §4.12's overflow alternatives are three modes over three operators, and
    /// the table says exactly that — no more and no fewer.
    ///
    /// This is the enforcement of a rule §4.12 states and nothing else should
    /// restate. It asserts the closures as well as the members, because the
    /// closures are the half a reader is most likely to undo by adding the
    /// "obviously missing" `checked_div` — which would contradict §4.12's own
    /// next sentence, "Division by zero always faults".
    ///
    /// It pins the *shape* of the family, not the behaviour of any row: the
    /// gates for the behaviour are in `jit.rs`, at the boundaries where the
    /// ordinary operator faults.
    #[test]
    fn the_overflow_alternative_family_is_three_modes_over_three_operators() {
        let cat = builtin_catalog();
        let int = TypePattern::Scalar(ScalarType::Int);

        for mode in ["wrapping", "saturating", "checked"] {
            for op in ["add", "sub", "mul"] {
                let name = format!("{mode}_{op}");
                let row = cat
                    .by_receiver_and_name(&int, &name)
                    .next()
                    .unwrap_or_else(|| panic!("§4.12's family includes `Int.{name}`"));
                assert_eq!(row.params, vec![TypePattern::Scalar(ScalarType::Int)]);
                // None of the nine may fault: that is what an *alternative* to a
                // faulting operator means, and ADR-088's verifier rule turns it
                // into "no `CheckFault` follows the call".
                assert!(!row.can_fault(), "`{name}` is an alternative to faulting");

                let want = if mode == "checked" {
                    TypePattern::Option(Box::new(TypePattern::Scalar(ScalarType::Int)))
                } else {
                    TypePattern::Scalar(ScalarType::Int)
                };
                assert_eq!(row.result, want, "`{name}`'s result");
            }
        }

        // The two closures §4.12 draws, asserted as absences.
        for absent in [
            "wrapping_div",
            "saturating_div",
            "checked_div",
            "wrapping_rem",
            "checked_rem",
            "wrapping_neg",
            "checked_neg",
            "saturating_abs",
        ] {
            assert!(
                cat.by_receiver_and_name(&int, absent).next().is_none(),
                "§4.12 closes the family before `{absent}`: division's escape \
                 hatch is closed by \"Division by zero always faults\", and \
                 `_neg`/`_abs` are spelled with `0.wrapping_sub(x)`"
            );
        }
    }

    /// **ADR-178.** `pairs` and `combinations` are barriers on the groupings'
    /// model: runtime rows on the generic receiver, no bound on the element,
    /// and both can fault — `combinations` on a negative size and both on an
    /// answer too large to build. `pairs` answers typed pairs, `combinations`
    /// nested `Vec`s.
    #[test]
    fn the_selections_are_unbounded_barriers_that_can_fault() {
        let cat = builtin_catalog();
        let receiver = iterable_of_t();
        for name in ["pairs", "combinations"] {
            let row = cat
                .by_receiver_and_name(&receiver, name)
                .next()
                .unwrap_or_else(|| panic!("Iterable.{name} exists"));
            assert!(matches!(row.lowering, MethodLowering::RuntimeSymbol(_)));
            assert!(row.bounds().is_empty(), "`{name}` asks nothing of T");
            assert!(row.can_fault(), "`{name}` can fault");
        }
        let pairs = cat.by_receiver_and_name(&receiver, "pairs").next().unwrap();
        assert_eq!(
            pairs.result,
            TypePattern::Collection {
                ctor: CollectionCtor::Vec,
                args: vec![TypePattern::Tuple(vec![
                    TypePattern::var("T"),
                    TypePattern::var("T"),
                ])],
            }
        );
        let combinations = cat
            .by_receiver_and_name(&receiver, "combinations")
            .next()
            .unwrap();
        assert_eq!(combinations.result, vec_of_vec_of_t());
    }

    /// **ADR-172.** `Text.int_radix` is `int()`'s row with a base: it takes an
    /// `Int`, answers an `Option[Int]`, and — unlike `int()` — can fault, on
    /// a base with no digit alphabet.
    #[test]
    fn int_radix_is_int_with_a_base_and_can_fault() {
        let cat = builtin_catalog();
        let text = TypePattern::Scalar(ScalarType::Text);
        let one = |name| {
            let rows: Vec<_> = cat.by_receiver_and_name(&text, name).collect();
            assert_eq!(rows.len(), 1, "one `Text.{name}`");
            (
                rows[0].result.clone(),
                rows[0].can_fault(),
                rows[0].params.clone(),
            )
        };
        let (int_result, int_faults, _) = one("int");
        let (radix_result, radix_faults, params) = one("int_radix");
        assert_eq!(radix_result, int_result, "the same answer type as `int()`");
        assert!(!int_faults && radix_faults, "only the base can fault");
        assert_eq!(params, vec![TypePattern::Scalar(ScalarType::Int)]);
    }

    /// **ADR-181.** `unwrap_or` is the only row on `Option[T]`: its default
    /// and its answer are the payload's type, it is pure, and it cannot fault
    /// or allocate. `unwrap`, `is_some` and `is_none` are not rows.
    #[test]
    fn an_option_has_one_row_and_it_is_unwrap_or() {
        let cat = builtin_catalog();
        let rows: Vec<_> = cat
            .entries()
            .iter()
            .filter(|e| matches!(e.receiver, TypePattern::Option(_)))
            .collect();
        assert_eq!(rows.len(), 1, "one row on Option");
        let row = rows[0];
        assert_eq!(row.name, "unwrap_or");
        assert_eq!(row.params, vec![TypePattern::var("T")]);
        assert_eq!(row.result, TypePattern::var("T"));
        assert_eq!(row.purity, Purity::Pure);
        assert!(!row.can_fault() && !row.allocates());
    }

    /// **ADR-183.** `Counter.most_common` takes a count and answers pairs of a
    /// key and its count; it is pure and can fault (a negative count).
    #[test]
    fn most_common_answers_key_count_pairs_and_can_fault() {
        let cat = builtin_catalog();
        let counter_t = counter_of_t();
        let rows: Vec<_> = cat
            .by_receiver_and_name(&counter_t, "most_common")
            .collect();
        assert_eq!(rows.len(), 1);
        let row = rows[0];
        assert_eq!(row.params, vec![TypePattern::Scalar(ScalarType::Int)]);
        assert_eq!(
            row.result,
            TypePattern::Collection {
                ctor: CollectionCtor::Vec,
                args: vec![TypePattern::Tuple(vec![
                    TypePattern::var("T"),
                    TypePattern::Scalar(ScalarType::Int),
                ])],
            }
        );
        assert_eq!(row.purity, Purity::Pure);
        assert!(row.can_fault() && row.allocates());
    }

    /// **ADR-184.** `Deque.rotate` is one mutating row whose sign is the
    /// direction; it cannot fault and allocates nothing. The direction-named
    /// pair is not on `Deque` — `Grid`'s `rotate_left`/`rotate_right` answer
    /// copies, and a mutating pair under the same names would blur that.
    #[test]
    fn a_deque_rotates_in_place_through_one_signed_row() {
        let cat = builtin_catalog();
        let deque_t = deque_of_t();
        let rows: Vec<_> = cat.by_receiver_and_name(&deque_t, "rotate").collect();
        assert_eq!(rows.len(), 1);
        let row = rows[0];
        assert_eq!(row.params, vec![TypePattern::Scalar(ScalarType::Int)]);
        assert_eq!(row.result, TypePattern::Unit);
        assert_eq!(row.purity, Purity::Impure);
        assert!(!row.can_fault() && !row.allocates());
        for absent in ["rotate_left", "rotate_right"] {
            assert!(cat.by_receiver_and_name(&deque_t, absent).next().is_none());
        }
    }

    /// **ADR-180.** The three set operations take a `Set[T]` of the receiver's
    /// own `T`, answer a new one, mutate nothing and cannot fault — and the
    /// operator spellings and `symmetric_difference` are not rows.
    #[test]
    fn set_algebra_is_three_pure_rows_from_two_sets_to_a_new_one() {
        let cat = builtin_catalog();
        let set_t = set_of_t();
        for name in ["union", "intersection", "difference"] {
            let rows: Vec<_> = cat.by_receiver_and_name(&set_t, name).collect();
            assert_eq!(rows.len(), 1, "one `Set.{name}`");
            let row = rows[0];
            assert_eq!(row.params, vec![set_of_t()], "`{name}` takes a Set[T]");
            assert_eq!(row.result, set_of_t(), "`{name}` answers a Set[T]");
            assert_eq!(row.purity, Purity::Pure, "`{name}` changes neither set");
            assert!(!row.can_fault() && row.allocates(), "`{name}`");
        }
        for absent in ["symmetric_difference", "is_subset", "extend"] {
            assert!(cat.by_receiver_and_name(&set_t, absent).next().is_none());
        }
        let bitset = bitset_receiver();
        assert!(cat.by_receiver_and_name(&bitset, "union").next().is_none());
    }

    /// **ADR-173.** Every collection that holds members, and `Range`, has a
    /// `contains/1`, and none of them is the generic pipeline receiver's.
    ///
    /// A generic `Iterable.contains` is the row a reader would add to save three
    /// — and the catalog refuses it beside `Set`'s, `Map`'s and `BitSet`'s
    /// (ADR-127 decision 1). The sequence rows ask for `==` on the element; the
    /// `Range` row takes an `Int` and needs nothing.
    #[test]
    fn membership_is_a_concrete_row_on_each_receiver_that_has_members() {
        use crate::CapKind;
        let cat = builtin_catalog();
        // The one `contains/1` on `receiver`: its parameters, and whether it can
        // fault or allocate.
        let one = |receiver: TypePattern| {
            let rows: Vec<_> = cat
                .by_receiver_and_name(&receiver, "contains")
                .filter(|e| e.arity() == 1)
                .map(|e| (e.params.clone(), e.can_fault(), e.allocates()))
                .collect();
            assert_eq!(rows.len(), 1, "one `{receiver}.contains/1`");
            rows.into_iter().next().unwrap()
        };
        for receiver in [vec_of_t(), deque_of_t()] {
            let (params, faults, allocates) = one(receiver);
            assert_eq!(params, vec![TypePattern::of_kind("T", CapKind::Eq)]);
            assert!(!faults && !allocates);
        }
        let (params, _, _) = one(TypePattern::Collection {
            ctor: CollectionCtor::Range,
            args: vec![],
        });
        assert_eq!(params, vec![TypePattern::Scalar(ScalarType::Int)]);
        for receiver in [set_of_t(), bitset_receiver()] {
            let _ = one(receiver);
        }
        assert!(
            cat.entries()
                .iter()
                .all(|e| !(e.name == "contains"
                    && matches!(e.receiver, TypePattern::Iterable { .. }))),
            "no generic `Iterable.contains`"
        );
    }

    /// **ADR-174.** A stack's two reads differ in exactly one column: `pop`
    /// mutates and `last` does not. Both answer the element type, both fault
    /// and neither allocates — and `first`, `insert` and `remove` are still not
    /// rows.
    ///
    /// The purity column is the one a copy-paste would get wrong, and it is
    /// visible from a program: the crash debugger's `p` reads it.
    #[test]
    fn a_stacks_two_reads_differ_only_in_purity() {
        let cat = builtin_catalog();
        let vec_t = vec_of_t();
        let row = |name| {
            let rows: Vec<_> = cat.by_receiver_and_name(&vec_t, name).collect();
            assert_eq!(rows.len(), 1, "one `Vec.{name}`");
            rows[0]
        };
        let (pop, last) = (row("pop"), row("last"));
        assert_eq!(pop.purity, Purity::Impure);
        assert_eq!(last.purity, Purity::Pure);
        for r in [pop, last] {
            assert!(r.params.is_empty(), "`{}` takes nothing", r.name);
            assert_eq!(r.result, TypePattern::var("T"), "`{}` answers T", r.name);
            assert!(r.can_fault(), "`{}` faults on an empty Vec", r.name);
            assert!(!r.allocates(), "`{}` hands back an element", r.name);
        }
        for absent in ["first", "insert", "remove"] {
            assert!(
                cat.by_receiver_and_name(&vec_t, absent).next().is_none(),
                "`Vec.{absent}` is not a row"
            );
        }
    }

    /// **ADR-169 and ADR-170.** The bit operations, the euclidean remainder and
    /// the power are seven pure `Int`-by-`Int` rows, and the operator spellings
    /// and the complement are absent.
    ///
    /// The absences are the half a reader is likeliest to "fix": `bit_not` is
    /// `bit_xor(-1)`, and a `checked_pow` would be a second answer to a question
    /// `pow` already answers by faulting.
    #[test]
    fn the_bit_and_power_rows_are_pure_int_by_int() {
        let cat = builtin_catalog();
        let int = TypePattern::Scalar(ScalarType::Int);
        for name in [
            "bit_and",
            "bit_or",
            "bit_xor",
            "shl",
            "shr",
            "rem_euclid",
            "pow",
        ] {
            let rows: Vec<_> = cat.by_receiver_and_name(&int, name).collect();
            assert_eq!(rows.len(), 1, "one `Int.{name}`");
            let row = rows[0];
            assert_eq!(row.params, vec![int.clone()], "`{name}`'s parameter");
            assert_eq!(row.result, int, "`{name}`'s result");
            assert_eq!(row.purity, Purity::Pure, "`{name}` mutates nothing");
        }
        for absent in ["bit_not", "checked_pow", "div_euclid", "count_ones"] {
            assert!(
                cat.by_receiver_and_name(&int, absent).next().is_none(),
                "`Int.{absent}` is not a row (ADR-169, ADR-170)"
            );
        }
    }
}
