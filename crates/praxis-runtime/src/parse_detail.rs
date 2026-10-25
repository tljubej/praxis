//! Rich parse-failure detail (§7.11).
//!
//! A parse mismatch (§7.11) is signalled as [`crate::FaultKind::ParseFailed`],
//! but the fault kind alone carries no detail. The crash debugger and the
//! noninteractive fallback need the *structured* information §7.11 lists:
//!
//! ```text
//! input span          — where in the input the mismatch occurred
//! parser span         — the source span of the failing parser expression
//! expected description — what the parser expected (e.g. "int", "literal ':'")
//! actual preview      — a bounded slice of the input around the mismatch
//! parser path         — the active input parser path (reserved)
//! partial root value  — best-effort deepest successfully-built sub-value
//! ```
//!
//! This module owns those fields. The [`ParseDetail`] lives on the [`Runtime`]
//! (its address is installed on every [`crate::RuntimeContext`] at
//! `parse_detail`), and the parser interpreter writes a [`ParseFail`] into it
//! on every mismatch. The deepest (most specific) failure wins: an inner
//! capture failure (`expected "int"` at offset 12) is more useful than the
//! outer constructor's generic failure, so we keep the failure with the
//! furthest input offset seen.
//!
//! The detail is **host-managed**: generated code never reads or writes it. It
//! is appended at the end of `RuntimeContext` so existing field offsets read by
//! JIT code are unchanged (§11.6 ABI stability).

use crate::gc::GcRef;

/// A single parse mismatch (§7.11), carrying structured detail for the crash
/// debugger and the noninteractive fallback.
///
/// Constructed by the parser interpreter at each failure site via
/// [`ParseFail::here`]; the [`ParseDetail`] slot keeps the most specific one.
#[derive(Clone, Debug)]
pub struct ParseFail {
    /// Where the mismatch is: in the input, or in a ragged grid's `fill:`.
    pub site: FailSite,
    /// What the parser expected, as a short human description (`"int"`,
    /// `"literal ':'"`, `"section header"`, ``"6 sections for `shapes`"``, …).
    /// A `String` rather than a `&'static str` precisely so a description can
    /// name the thing that came up short.
    pub expected: String,
    /// The source span of the failing parser expression (byte offsets into the
    /// program source): the innermost plan node whose own rule broke, written by
    /// the interpreter's `walk` as the failure comes back through it. `None`
    /// only for a plan that carries no spans — one assembled by hand in a test —
    /// and the renderer then falls back to `<unknown parser>`.
    pub parser_span: Option<(u32, u32)>,
    /// The best-effort partial root value built before the failure (the deepest
    /// successfully-assembled sub-value), or `None` when no partial value was
    /// available. The collector retains it because the runtime roots
    /// [`ParseDetail`] (see [`crate::ParseDetail`]).
    pub partial: Option<GcRef>,
}

/// Where a parse mismatch is — one of two places, and never both.
///
/// Almost every mismatch is in the input. The one that is not is a ragged
/// `grid`'s `fill:`, a literal of the *program's* that the cell parser reads
/// on its own buffer: an offset into it rendered as an input offset pointed at
/// a perfectly good input byte (handover 33, item 2). The compiler refuses a
/// fill an atomic cell parser cannot read, so this site is reached only by a
/// cell parser the compiler cannot judge — and it says so instead of pointing
/// into the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailSite {
    /// `[start, end)` byte offsets into the input buffer. `end` may equal
    /// `start` for a zero-width expectation (e.g. "expected a digit, found
    /// end-of-input").
    Input { start: usize, end: usize },
    /// A ragged grid's `fill:` value, which the cell parser could not read.
    Fill { text: String },
}

impl ParseFail {
    /// Construct a failure at `offset` (zero-width) expecting `expected`.
    /// Convenience for the common "found X, expected Y at this point" case.
    pub fn here(offset: usize, expected: impl Into<String>) -> Self {
        ParseFail {
            site: FailSite::Input {
                start: offset,
                end: offset,
            },
            expected: expected.into(),
            parser_span: None,
            partial: None,
        }
    }

    /// With a width: the mismatch span is `[offset, offset + len)`.
    pub fn at(offset: usize, len: usize, expected: impl Into<String>) -> Self {
        ParseFail {
            site: FailSite::Input {
                start: offset,
                end: offset + len,
            },
            expected: expected.into(),
            parser_span: None,
            partial: None,
        }
    }

    /// A ragged grid's `fill:` that its cell parser could not read: what the
    /// cell parser expected, against the fill's own text and no input offset.
    pub fn fill(text: impl Into<String>, expected: impl Into<String>) -> Self {
        ParseFail {
            site: FailSite::Fill { text: text.into() },
            expected: expected.into(),
            parser_span: None,
            partial: None,
        }
    }

    /// `[start, end)` into the input, or `None` for a failure that is not in
    /// the input at all.
    pub fn input_span(&self) -> Option<(usize, usize)> {
        match self.site {
            FailSite::Input { start, end } => Some((start, end)),
            FailSite::Fill { .. } => None,
        }
    }

    /// Whether this failure is more specific than `other` — the rule that
    /// picks the one §7.11's detail reports. In the input, the deeper offset is
    /// the more specific: it is where parsing actually broke. A fill failure
    /// outranks every input failure, because it is the program's mistake and
    /// no input could have avoided it. A tie keeps `other`.
    pub fn outranks(&self, other: &ParseFail) -> bool {
        let rank = |f: &ParseFail| match f.site {
            FailSite::Fill { .. } => (true, 0),
            FailSite::Input { start, .. } => (false, start),
        };
        rank(self) > rank(other)
    }

    /// Attach the source span of the failing parser expression.
    #[must_use]
    pub fn with_parser_span(mut self, span: Option<(u32, u32)>) -> Self {
        self.parser_span = span;
        self
    }

    /// Attach the best-effort partial root value.
    #[must_use]
    pub fn with_partial(mut self, partial: Option<GcRef>) -> Self {
        self.partial = partial;
        self
    }
}

/// The runtime-owned slot that holds the richest parse failure seen during the
/// last `run_plan`, plus a bounded preview of the input around it.
///
/// Lives on [`crate::Runtime`] (so its address is stable) and is exposed to
/// generated code only as an opaque pointer field on
/// [`crate::RuntimeContext`]; the host (CLI / debugger) reads it after a
/// `FaultKind::ParseFailed`.
#[derive(Debug, Default)]
pub struct ParseDetail {
    /// The richest failure, when one occurred this run.
    pub fail: Option<ParseFail>,
    /// A bounded UTF-8-lossy preview of the input bytes around the failure
    /// offset (set by the runtime when the failure is recorded, so the debugger
    /// does not need to re-read the input buffer). Empty until populated.
    pub actual_preview: String,
}

impl ParseDetail {
    /// A fresh, clear detail slot.
    pub fn new() -> Self {
        ParseDetail::default()
    }

    /// Clear any recorded failure. Called at the start of each `run_plan` so a
    /// stale detail from a prior parse does not leak into the next.
    pub fn clear(&mut self) {
        self.fail = None;
        self.actual_preview.clear();
    }

    /// True iff a parse failure was recorded.
    pub fn is_set(&self) -> bool {
        self.fail.is_some()
    }

    /// Consider recording `fail`. The **deepest** failure wins: we keep the one
    /// whose input offset is furthest into the buffer, since that is the most
    /// specific point at which parsing actually broke. Ties keep the first
    /// (earliest-recorded) failure, which is the innermost in source order.
    pub fn consider(&mut self, fail: ParseFail, input: &[u8]) {
        let wins = match &self.fail {
            None => true,
            // Strictly: a tie (same offset) keeps the existing failure, which
            // is the innermost in recording order.
            Some(existing) => fail.outranks(existing),
        };
        if wins {
            // A fill failure has no input to preview: the fill is the program's.
            self.actual_preview = match fail.input_span() {
                Some((start, _)) => preview_around(input, start),
                None => String::new(),
            };
            self.fail = Some(fail);
        }
    }
}

/// The number of bytes of context shown on each side of the failure offset in
/// the [`ParseDetail::actual_preview`]. Kept small so the preview is a useful
/// one-line glance for the debugger, not a buffer dump.
const PREVIEW_RADIUS: usize = 24;

/// Build a bounded, UTF-8-lossy, single-line preview of `input` around `offset`.
/// Newlines are rendered as `⏎` so the preview stays on one line.
fn preview_around(input: &[u8], offset: usize) -> String {
    // `start` is clamped to `end`, not merely to the radius. An offset past the
    // end of the buffer gives `start > end`, and `&input[start..end]` panics on
    // an inverted range — inside `extern "C"`, where the ABI guard turns a panic
    // into an internal fault rather than the preview a total function gives
    // (ADR-080). A ragged grid's fill used to reach here with an offset into its
    // own buffer; it is a `FailSite::Fill` now and is never previewed, but the
    // clamp keeps this function total whatever a caller passes.
    let end = (offset + PREVIEW_RADIUS).min(input.len());
    let start = offset.saturating_sub(PREVIEW_RADIUS).min(end);
    let slice = &input[start..end];
    let lossy = String::from_utf8_lossy(slice);
    let mut out = String::with_capacity(lossy.len());
    for ch in lossy.chars() {
        if ch == '\n' || ch == '\r' {
            out.push('⏎');
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failure offset past the end of the buffer must not make the preview
    /// slice an inverted range: `start = offset - 24` and
    /// `end = min(offset + 24, len)`, so without the clamp of `start` to `end`
    /// any offset more than 24 bytes past the end panics in `&input[start..end]`.
    #[test]
    fn a_failure_offset_past_the_buffer_previews_rather_than_panicking() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(10_000, "int"), b"short");
        assert!(d.is_set());
        assert_eq!(
            d.actual_preview, "",
            "there is nothing within 24 bytes of an offset past the end, and nothing is a preview"
        );
    }

    #[test]
    fn first_failure_sets_detail() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(5, "int"), b"abc123");
        assert!(d.is_set());
        assert_eq!(d.fail.as_ref().unwrap().input_span(), Some((5, 5)));
        assert_eq!(d.fail.as_ref().unwrap().expected, "int");
    }

    #[test]
    fn deeper_failure_wins() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(3, "outer"), b"abcdef");
        d.consider(ParseFail::here(10, "inner"), b"abcdef");
        // The offset-10 failure is deeper → it wins.
        assert_eq!(d.fail.as_ref().unwrap().expected, "inner");
        assert_eq!(d.fail.as_ref().unwrap().input_span(), Some((10, 10)));
    }

    #[test]
    fn shallower_failure_loses() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(20, "deep"), b"abcdef");
        d.consider(ParseFail::here(5, "shallow"), b"abcdef");
        // The offset-20 failure stays; the offset-5 one is less specific.
        assert_eq!(d.fail.as_ref().unwrap().expected, "deep");
    }

    #[test]
    fn tie_keeps_first() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(8, "first"), b"abcdef");
        d.consider(ParseFail::here(8, "second"), b"abcdef");
        assert_eq!(d.fail.as_ref().unwrap().expected, "first");
    }

    /// A fill failure is the program's mistake, so it outranks any input
    /// failure whatever its offset, has no input span, and previews nothing —
    /// the input is not where the problem is.
    #[test]
    fn a_fill_failure_outranks_the_input_and_previews_nothing() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(20, "int"), b"0123456789012345678901234");
        d.consider(ParseFail::fill("x", "digit"), b"0123456789012345678901234");
        let fail = d.fail.as_ref().unwrap();
        assert_eq!(fail.site, FailSite::Fill { text: "x".into() });
        assert_eq!(fail.input_span(), None);
        assert_eq!(fail.expected, "digit");
        assert!(d.actual_preview.is_empty(), "{:?}", d.actual_preview);
        // …and an input failure does not displace it.
        d.consider(ParseFail::here(24, "int"), b"0123456789012345678901234");
        assert_eq!(d.fail.as_ref().unwrap().expected, "digit");
    }

    #[test]
    fn clear_resets() {
        let mut d = ParseDetail::new();
        d.consider(ParseFail::here(3, "int"), b"abc");
        d.clear();
        assert!(!d.is_set());
        assert!(d.actual_preview.is_empty());
    }

    #[test]
    fn preview_is_single_line_and_bounded() {
        let input = b"aaaa\nbbbb\ncccc\ndddd\neeee";
        let preview = preview_around(input, 12);
        assert!(!preview.contains('\n'));
        assert!(!preview.contains('\r'));
        assert!(preview.contains('⏎'));
        // Bounded: at most 2 * PREVIEW_RADIUS characters (plus replacement chars).
        assert!(preview.chars().count() <= 2 * PREVIEW_RADIUS + 4);
    }

    #[test]
    fn preview_at_buffer_start() {
        let preview = preview_around(b"hello world", 0);
        assert!(preview.starts_with("hello"));
    }

    #[test]
    fn preview_at_buffer_end() {
        let preview = preview_around(b"hello world", 11);
        assert!(preview.ends_with("world"));
    }
}
