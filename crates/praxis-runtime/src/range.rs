//! `Range` (§4.11, ADR-059, ADR-185).
//!
//! `a..b` is the integers from `a` up to but not including `b`; `a..=b` includes
//! `b`. Both forms build the *same* payload — an inclusiveness flag would be a
//! second way to spell one set of values, so the constructor normalizes `..=`
//! into its half-open equivalent and the payload holds only what it iterates.
//!
//! The half-open equivalent of `a..=Int::MAX` ends at `2^63`, past every `Int`,
//! so the exclusive end is an [`End`]: an `Int`, or [`End::PastMax`]. That is
//! every end a range can have and nothing else, so `..=Int::MAX` holds
//! `Int::MAX` without a second spelling of any range (ADR-185).
//!
//! A descending range is **empty**, not a countdown. `for i in 5..0` runs zero
//! times, matching Python and Rust; a range that silently reversed direction
//! would compute a different loop than the one that was written half the time it
//! appeared. `RangeVal::new` is where that is decided, once: an `end` below
//! `start` is stored *as* `start`, so `len` is a subtraction and cannot be
//! negative.
//!
//! Nothing in the payload is owned, nothing is traced, and the bounds are
//! immutable once built — which is what makes a `Range` hashable and usable as a
//! `Map` key (ADR-057 D4: the rule is mutability).

use std::fmt::Write as _;

use crate::descriptor::{
    BuiltinTypeId, DynamicHasher, FormatSink, Payload, Tracer, TypeDescriptor,
};

/// A range's exclusive end (ADR-185): the first integer past the last member.
///
/// That integer is an `Int` for every range but the ones that reach `Int::MAX`,
/// whose exclusive end is `2^63`. The two cases are exactly the ends a range
/// can have — a wider integer would also hold ends no range has — and the
/// derived order is the order of the integers they stand for: every `Before`
/// is below `PastMax`.
#[repr(C, u8)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum End {
    /// The range stops before this `Int`, which it does not contain.
    Before(i64),
    /// The range runs through `Int::MAX`: its exclusive end is past every `Int`.
    PastMax,
}

impl End {
    /// The integer this end stands for, which for [`End::PastMax`] is `2^63`.
    #[must_use]
    pub const fn as_i128(self) -> i128 {
        match self {
            End::Before(end) => end as i128,
            End::PastMax => i64::MAX as i128 + 1,
        }
    }
}

/// The `Range` payload: a half-open `[start, end)` interval over `Int`.
///
/// The invariant `end >= start` is established by [`RangeVal::new`] and
/// [`RangeVal::new_inclusive`], and there is no other constructor and no
/// mutator, so an "inverted" range — one whose length would be negative — is
/// unrepresentable. An end past every `Int` is above every `start`, so a range
/// that reaches `Int::MAX` is never empty.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RangeVal {
    start: i64,
    /// Exclusive. Always `>= start`.
    end: End,
}

impl RangeVal {
    /// The half-open range `start..end`, normalizing a descending range to the
    /// empty range at `start`.
    ///
    /// The end is an `Int` the range excludes, so it is always
    /// [`End::Before`]: `a..Int::MAX` stops before `Int::MAX`, as `..` says.
    #[must_use]
    pub const fn new(start: i64, end: i64) -> RangeVal {
        RangeVal {
            start,
            end: End::Before(if end < start { start } else { end }),
        }
    }

    /// The inclusive range `start..=end`.
    ///
    /// Its half-open equivalent ends at `end + 1`, which is an `Int` for every
    /// `end` but `Int::MAX`. That one's exclusive end is [`End::PastMax`], so
    /// `..=Int::MAX` holds `Int::MAX` — it neither faults nor saturates into a
    /// range that excludes the member it was written to include (ADR-185).
    #[must_use]
    pub const fn new_inclusive(start: i64, end: i64) -> RangeVal {
        match end.checked_add(1) {
            Some(exclusive) => RangeVal::new(start, exclusive),
            None => RangeVal {
                start,
                end: End::PastMax,
            },
        }
    }

    /// The lower bound (inclusive).
    #[must_use]
    pub const fn start(&self) -> i64 {
        self.start
    }

    /// The upper bound (exclusive).
    #[must_use]
    pub const fn end(&self) -> End {
        self.end
    }

    /// How many integers the range contains.
    ///
    /// `end - start` in `i128`: the count does not fit an `i64` for the widest
    /// ranges (`Int::MIN..Int::MAX` holds `2^64 - 1` integers, and
    /// `Int::MIN..=Int::MAX` holds `2^64`), and a wrapping subtraction here
    /// would report a *negative* length for them — a `for` loop that ran zero
    /// times over every integer.
    #[must_use]
    pub const fn len(&self) -> i128 {
        self.end.as_i128() - self.start as i128
    }

    /// Whether the range contains no integers.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether `value` is one of the integers the range walks (ADR-173) — the
    /// same half-open test [`len`](Self::len) and [`get`](Self::get) answer, so
    /// `contains` and a `for` loop cannot disagree about a member.
    #[must_use]
    pub const fn contains(&self, value: i64) -> bool {
        self.start <= value && (value as i128) < self.end.as_i128()
    }

    /// The `index`-th integer, or `None` if `index` is outside the range.
    ///
    /// The addition is done in `i128` and checked on the way back, so a
    /// nonsensical index cannot wrap into a value the range does not contain.
    #[must_use]
    pub fn get(&self, index: i64) -> Option<i64> {
        if index < 0 || i128::from(index) >= self.len() {
            return None;
        }
        i64::try_from(self.start as i128 + i128::from(index)).ok()
    }
}

unsafe fn range_trace(_payload: *mut u8, _tracer: &mut dyn Tracer) {
    // A Range holds its two bounds and no references; nothing to trace.
}

unsafe fn range_drop(_payload: *mut u8) {
    // `RangeVal` is `Copy` and owns no heap bytes; nothing to release.
}

/// Render a range in its half-open form. `..=` is *not* recovered: the payload
/// is normalized, so `1..=4` and `1..5` are the same range and print the same —
/// which is the point of normalizing.
///
/// A range whose end is past every `Int` has no half-open form a program can
/// write, so it prints as the one spelling it does have, `start..=Int::MAX`
/// (ADR-185). That is still one printing per value: no `Before` end prints with
/// `..=`, and no `PastMax` one without it.
unsafe fn range_format(payload: *const u8, out: &mut FormatSink<'_>) {
    // SAFETY: caller guarantees `payload` points at an initialized RangeVal.
    let r = unsafe { &*(payload as *const RangeVal) };
    let _ = match r.end {
        End::Before(end) => write!(out, "{}..{end}", r.start),
        End::PastMax => write!(out, "{}..={}", r.start, i64::MAX),
    };
}

unsafe fn range_equals(a: *const u8, b: *const u8) -> bool {
    // SAFETY: caller guarantees both pointers point at initialized RangeVals.
    let ra = unsafe { &*(a as *const RangeVal) };
    let rb = unsafe { &*(b as *const RangeVal) };
    ra == rb
}

unsafe fn range_hash(payload: *const u8, hasher: &mut dyn DynamicHasher) {
    // SAFETY: caller guarantees `payload` points at an initialized RangeVal.
    let r = unsafe { &*(payload as *const RangeVal) };
    hasher.write_bytes(&r.start.to_le_bytes());
    // The integer the end stands for, so the two cases cannot hash alike.
    hasher.write_bytes(&r.end.as_i128().to_le_bytes());
}

unsafe fn range_compare(a: *const u8, b: *const u8) -> std::cmp::Ordering {
    // SAFETY: caller guarantees both pointers point at initialized RangeVals.
    let ra = unsafe { &*(a as *const RangeVal) };
    let rb = unsafe { &*(b as *const RangeVal) };
    // Start then end, over the *normalized* payload — so `1..=4` and `1..5`
    // compare `Equal` for the same reason `range_equals` calls them equal: they
    // are one value, and an order that disagreed with equality would not be one.
    // `End`'s derived order is the order of the integers it stands for.
    (ra.start, ra.end).cmp(&(rb.start, rb.end))
}

/// Descriptor for `Range` (§4.11). Equatable and hashable over its two bounds,
/// and orderable over them too — a `Range` can be a `Map` key (its bounds
/// cannot change after it is stored), so a container has to be able to put one
/// in a deterministic sequence (ADR-138). `a..b < c..d` in source is still
/// Y006; that is `capability::supports_ord`'s question.
pub static RANGE: TypeDescriptor = TypeDescriptor::builtin::<RangeVal>(
    BuiltinTypeId::Range,
    "Range",
    range_trace,
    range_drop,
    range_format,
    Some(range_equals),
    Some(range_hash),
    Some(range_compare),
);

/// `Range`'s payload handle: the two-bound value, not a scalar.
pub static RANGE_PAYLOAD: Payload<RangeVal> = Payload::new(&RANGE);

#[cfg(test)]
mod tests {
    use super::*;

    /// A descending range is empty, not a countdown (ADR-059 D3). The decision
    /// lives in the constructor, so there is no path that produces a range whose
    /// length is negative — which is what a `for` loop reads.
    #[test]
    fn a_descending_range_is_empty_and_cannot_be_built_inverted() {
        let down = RangeVal::new(5, 0);
        assert!(down.is_empty());
        assert_eq!(down.len(), 0);
        assert_eq!(down.get(0), None);
        // The normalization is to `start`, so the range is empty *at* 5 rather
        // than being silently widened.
        assert_eq!(down.start(), 5);
        assert_eq!(down.end(), End::Before(5));

        // …and every range's length is non-negative, including the widest one
        // that exists, whose `i64` subtraction would wrap.
        assert_eq!(RangeVal::new(i64::MIN, i64::MAX).len(), u64::MAX as i128);
        assert!(RangeVal::new(i64::MAX, i64::MIN).is_empty());
        // The inclusive widest is one wider still: every `Int`, `2^64` of them.
        assert_eq!(
            RangeVal::new_inclusive(i64::MIN, i64::MAX).len(),
            u64::MAX as i128 + 1
        );
        // A descending inclusive range is empty at its start, like a half-open one.
        assert_eq!(RangeVal::new_inclusive(5, 0), down);
    }

    /// `..` excludes its end and `..=` includes it — the only difference between
    /// the two forms, and it is resolved at construction so nothing downstream
    /// has to remember which was written.
    #[test]
    fn inclusive_and_half_open_differ_by_exactly_one_element() {
        let half = RangeVal::new(1, 5);
        let incl = RangeVal::new_inclusive(1, 5);
        assert_eq!(half.len(), 4);
        assert_eq!(incl.len(), 5);
        assert_eq!(half.get(3), Some(4));
        assert_eq!(half.get(4), None);
        assert_eq!(incl.get(4), Some(5));
        assert_eq!(incl.get(5), None);
        // `1..=4` and `1..5` are the same range, which is what normalizing buys.
        assert_eq!(RangeVal::new_inclusive(1, 4), half);
        // An empty inclusive range is one whose end is below its start.
        assert!(RangeVal::new_inclusive(5, 4).is_empty());
        assert_eq!(RangeVal::new_inclusive(5, 5).len(), 1);
    }

    /// **ADR-185.** `..=Int::MAX` has no exclusive end inside `Int`, and it
    /// neither faults nor saturates: its end is past every `Int`, so `Int::MAX`
    /// is its last member — walked, counted and contained.
    #[test]
    fn an_inclusive_range_to_the_last_int_keeps_that_int() {
        let r = RangeVal::new_inclusive(i64::MAX - 2, i64::MAX);
        assert_eq!(r.len(), 3);
        assert_eq!(r.get(0), Some(i64::MAX - 2));
        assert_eq!(r.get(1), Some(i64::MAX - 1));
        assert_eq!(r.get(2), Some(i64::MAX));
        assert_eq!(r.get(3), None);
        assert!(r.contains(i64::MAX));
        assert!(!r.contains(i64::MAX - 3));
        assert!(!r.is_empty());

        // The one-member range at the top, and the widest ones that reach it.
        let top = RangeVal::new_inclusive(i64::MAX, i64::MAX);
        assert_eq!(top.len(), 1);
        assert_eq!(top.get(0), Some(i64::MAX));
        assert!(top.contains(i64::MAX));
        assert_eq!(RangeVal::new_inclusive(0, i64::MAX).len(), 1i128 << 63);
        assert_eq!(RangeVal::new_inclusive(1, i64::MAX).len(), i64::MAX as i128);
        assert_eq!(
            RangeVal::new_inclusive(0, i64::MAX).get(i64::MAX),
            Some(i64::MAX)
        );
    }

    /// **ADR-185.** The end is an `Int` exactly when the range stops before
    /// `Int::MAX`'s successor would be needed: `..` never reaches past every
    /// `Int`, and `..=` does only at `Int::MAX`.
    #[test]
    fn only_an_inclusive_range_to_the_last_int_ends_past_every_int() {
        assert_eq!(RangeVal::new_inclusive(0, i64::MAX).end(), End::PastMax);
        assert_eq!(
            RangeVal::new_inclusive(i64::MIN, i64::MAX).end(),
            End::PastMax
        );
        assert_eq!(
            RangeVal::new_inclusive(0, i64::MAX - 1).end(),
            End::Before(i64::MAX)
        );
        assert_eq!(RangeVal::new(0, i64::MAX).end(), End::Before(i64::MAX));
        assert_eq!(
            RangeVal::new(i64::MAX, i64::MAX).end(),
            End::Before(i64::MAX)
        );
        assert!(RangeVal::new(i64::MAX, i64::MAX).is_empty());
        // The ends stand for the integers they say, and order the same way.
        assert_eq!(End::PastMax.as_i128(), 1i128 << 63);
        assert_eq!(End::Before(-7).as_i128(), -7);
        assert!(End::Before(i64::MAX) < End::PastMax);
        assert!(End::Before(i64::MIN) < End::Before(0));
    }

    /// **ADR-185.** One set of members, one value: the spellings that name the
    /// same integers build equal ranges that hash alike, and the ones that differ
    /// by `Int::MAX` alone are two values.
    #[test]
    fn one_set_of_members_has_one_representation() {
        let hash = |r: &RangeVal| {
            let mut h = crate::descriptor::StructHasher::new();
            // SAFETY: `r` is an initialized RangeVal.
            unsafe { range_hash((r as *const RangeVal).cast(), &mut h) };
            h.finish()
        };
        let eq = |a: &RangeVal, b: &RangeVal| unsafe {
            range_equals((a as *const RangeVal).cast(), (b as *const RangeVal).cast())
        };
        let top = i64::MAX;
        let same = [
            (RangeVal::new_inclusive(1, 4), RangeVal::new(1, 5)),
            (
                RangeVal::new_inclusive(top - 2, top),
                RangeVal::new_inclusive(top - 2, top),
            ),
            (
                RangeVal::new_inclusive(top - 1, top - 1),
                RangeVal::new(top - 1, top),
            ),
        ];
        for (a, b) in same {
            assert!(eq(&a, &b), "{a:?} == {b:?}");
            assert_eq!(hash(&a), hash(&b), "{a:?} hashes as {b:?}");
        }
        let differ = [
            (
                RangeVal::new_inclusive(top - 2, top),
                RangeVal::new(top - 2, top),
            ),
            (RangeVal::new_inclusive(top, top), RangeVal::new(top, top)),
            (
                RangeVal::new_inclusive(0, top),
                RangeVal::new_inclusive(1, top),
            ),
        ];
        for (a, b) in differ {
            assert!(!eq(&a, &b), "{a:?} != {b:?}");
            assert_ne!(hash(&a), hash(&b), "{a:?} hashes apart from {b:?}");
        }
    }

    /// **ADR-185.** A range prints in its half-open form unless no `Int` spells
    /// its end; then it prints with `..=` and `Int::MAX`, the one way a program
    /// writes it.
    #[test]
    fn a_range_past_every_int_prints_as_it_is_written() {
        let show = |r: RangeVal| {
            let mut s = String::new();
            // SAFETY: `r` is an initialized RangeVal.
            unsafe {
                range_format(
                    (&r as *const RangeVal).cast(),
                    &mut FormatSink::display(&mut s),
                )
            };
            s
        };
        assert_eq!(show(RangeVal::new_inclusive(1, 4)), "1..5");
        assert_eq!(show(RangeVal::new(5, 0)), "5..5");
        assert_eq!(
            show(RangeVal::new(i64::MAX - 2, i64::MAX)),
            "9223372036854775805..9223372036854775807"
        );
        assert_eq!(
            show(RangeVal::new_inclusive(i64::MAX - 2, i64::MAX - 1)),
            "9223372036854775805..9223372036854775807"
        );
        assert_eq!(
            show(RangeVal::new_inclusive(i64::MAX - 2, i64::MAX)),
            "9223372036854775805..=9223372036854775807"
        );
        assert_eq!(
            show(RangeVal::new_inclusive(i64::MIN, i64::MAX)),
            "-9223372036854775808..=9223372036854775807"
        );
    }

    /// **ADR-173.** `contains` is the membership `get` walks, for every range
    /// shape — empty, descending, one wide, inclusive, and the two at the ends
    /// of `Int` — so a `contains` and a `for` loop cannot disagree.
    #[test]
    fn contains_is_exactly_what_get_walks() {
        let ranges = [
            RangeVal::new(0, 10),
            RangeVal::new(5, 0),
            RangeVal::new(3, 3),
            RangeVal::new(-4, 2),
            RangeVal::new_inclusive(0, 0),
            RangeVal::new_inclusive(-2, 2),
            RangeVal::new_inclusive(i64::MAX - 2, i64::MAX),
            RangeVal::new_inclusive(i64::MAX, i64::MAX),
            RangeVal::new(i64::MAX - 2, i64::MAX),
            RangeVal::new(i64::MAX, i64::MAX),
            RangeVal::new(i64::MIN, i64::MIN + 3),
            RangeVal::new_inclusive(i64::MIN, i64::MIN + 2),
        ];
        for r in ranges {
            let walked: Vec<i64> = (0..).map_while(|i| r.get(i)).take(64).collect();
            let above = i64::try_from(r.end().as_i128() + 2).unwrap_or(i64::MAX);
            let probes = [r.start().saturating_sub(2), above];
            for x in probes[0]..=probes[1] {
                assert_eq!(r.contains(x), walked.contains(&x), "{r:?} contains {x}");
            }
        }
    }

    /// An index outside the range has no element, and the arithmetic that
    /// answers so cannot wrap.
    #[test]
    fn an_out_of_range_index_has_no_element() {
        let r = RangeVal::new(-3, 3);
        assert_eq!(r.len(), 6);
        assert_eq!(r.get(0), Some(-3));
        assert_eq!(r.get(5), Some(2));
        assert_eq!(r.get(6), None);
        assert_eq!(r.get(-1), None);
        assert_eq!(r.get(i64::MAX), None);
    }

    /// A `Range` is equatable and hashable over its bounds, which is what makes
    /// it a legal `Map` key: the bounds cannot change after it is stored
    /// (ADR-057 D4 — the rule is mutability, not container-ness).
    #[test]
    fn range_descriptor_reports_its_capabilities() {
        assert!(RANGE.is_equatable() && RANGE.is_hashable());
        assert_eq!(RANGE.name, "Range");
        // Being a key is what makes the container order necessary (ADR-138).
        assert!(RANGE.is_orderable());
    }

    /// The container order is start-then-end, and it agrees with equality —
    /// including across the two spellings the constructor normalizes into one.
    #[test]
    fn range_compare_is_start_then_end_and_agrees_with_equality() {
        let cmp = |a: &RangeVal, b: &RangeVal| unsafe {
            range_compare((a as *const RangeVal).cast(), (b as *const RangeVal).cast())
        };
        let (a, b, c) = (
            RangeVal::new(1, 4),
            RangeVal::new(1, 5),
            RangeVal::new(2, 3),
        );
        assert_eq!(cmp(&a, &b), std::cmp::Ordering::Less);
        assert_eq!(cmp(&b, &c), std::cmp::Ordering::Less);
        assert_eq!(cmp(&c, &a), std::cmp::Ordering::Greater);
        // An end past every `Int` is above every end that is one (ADR-185), so
        // `..=Int::MAX` sorts after `..Int::MAX` from the same start.
        let top = i64::MAX;
        assert_eq!(
            cmp(&RangeVal::new(0, top), &RangeVal::new_inclusive(0, top)),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            cmp(
                &RangeVal::new_inclusive(0, top),
                &RangeVal::new_inclusive(0, top)
            ),
            std::cmp::Ordering::Equal
        );
        assert_eq!(
            cmp(&RangeVal::new_inclusive(0, top), &RangeVal::new(1, 2)),
            std::cmp::Ordering::Less
        );
        // `1..=4` normalizes to `1..5` (ADR-059), so it is not a third value.
        assert_eq!(
            cmp(&RangeVal::new_inclusive(1, 4), &b),
            std::cmp::Ordering::Equal
        );
    }
}
