//! What an atomic reads (§7.4), once, for the two places that ask.
//!
//! The runtime interpreter reads atomics out of the input. The compiler reads
//! them out of one literal of the program's own: a ragged `grid`'s `fill:`,
//! which the cell parser has to be able to read and which is known before the
//! program runs (handover 33, item 2). Two copies of "what is an `int`" would be
//! two answers to it, so the scanners live here, below both, and
//! [`AtomicKind::read`] is the whole rule — the runtime allocates a value from
//! its answer, and the compiler only asks whether there is one.
//!
//! Everything here is a pure function of bytes: no runtime, no allocation, no
//! positions beyond the slice it was handed.

use crate::ast::AtomicKind;

/// What an atomic read at the start of a slice: where its value begins (after
/// the horizontal space the numeric atomics skip), how long the value is, and
/// the value itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtomicRead<'a> {
    /// Bytes skipped before the value — leading horizontal whitespace, for the
    /// atomics that skip it, and zero for `char`, `text` and `rest`.
    pub start: usize,
    /// The value's own length in bytes.
    pub len: usize,
    /// The value, already checked: an `int` that overflows, a `byte` above 255
    /// and a lone `-` are misses, not reads.
    pub value: AtomicValue<'a>,
}

/// An atomic's value, before anything allocates it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AtomicValue<'a> {
    /// `int`, `uint`, `digit`, `byte`.
    Int(i64),
    /// `float`.
    Float(f64),
    /// `char`.
    Char(char),
    /// `word`, `identifier`, `text`, `rest` — a slice of what was read.
    Text(&'a str),
}

/// Where an atomic failed: the offset its value would have begun at, and how
/// much of the slice the failure covers (zero for "nothing there").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtomicMiss {
    /// Bytes skipped before the failure, as [`AtomicRead::start`].
    pub start: usize,
    /// The width of what the atomic looked at and refused.
    pub len: usize,
}

impl AtomicKind {
    /// Read this atomic at the start of `bytes`, the way the runtime reads it
    /// at the cursor: the numeric atomics, `word` and `identifier` skip
    /// leading horizontal space first; `char` reads the scalar *at* the cursor,
    /// space included; `text` and `rest` take everything they were given.
    ///
    /// # Errors
    /// [`AtomicMiss`] when the atomic does not match there.
    pub fn read(self, bytes: &[u8]) -> Result<AtomicRead<'_>, AtomicMiss> {
        let start = horizontal_ws_run(bytes);
        let s = &bytes[start..];
        let miss = |len| Err(AtomicMiss { start, len });
        let read = |len, value| Ok(AtomicRead { start, len, value });
        match self {
            AtomicKind::Int => {
                let (digits, len) = take_int_run(s);
                if digits.is_empty() {
                    return miss(0);
                }
                match digits.parse::<i64>() {
                    Ok(v) => read(len, AtomicValue::Int(v)),
                    Err(_) => miss(len),
                }
            }
            AtomicKind::UInt => {
                // §7.4's `uint`: its type is `Int`, and the non-negativity is
                // this rule — a leading `-` is a mismatch, not a value.
                if s.first() == Some(&b'-') {
                    return miss(1);
                }
                let (digits, len) = take_int_run(s);
                if digits.is_empty() {
                    return miss(0);
                }
                match digits.parse::<i64>() {
                    Ok(v) => read(len, AtomicValue::Int(v)),
                    Err(_) => miss(len),
                }
            }
            AtomicKind::Digit => match s.first() {
                None => miss(0),
                Some(b) if !b.is_ascii_digit() => miss(1),
                Some(b) => read(1, AtomicValue::Int(i64::from(b - b'0'))),
            },
            AtomicKind::Float => {
                let (text, len) = take_float_run(s);
                if text.is_empty() {
                    return miss(0);
                }
                match text.parse::<f64>() {
                    Ok(v) => read(len, AtomicValue::Float(v)),
                    Err(_) => miss(len),
                }
            }
            AtomicKind::Byte => {
                // A decimal integer in `0..=255`, not a raw input byte. The range
                // is the parse rule; the value is an `Int` (ADR-166).
                let (digits, len) = take_int_run(s);
                if digits.is_empty() {
                    return miss(0);
                }
                match digits.parse::<u8>() {
                    Ok(v) => read(len, AtomicValue::Int(i64::from(v))),
                    Err(_) => miss(len),
                }
            }
            // ADR-172: an unsigned run of the base's digits. A sign is a
            // miss — `-` is not a digit, so the run is empty — and so is a run
            // past `Int`'s range.
            AtomicKind::Hex | AtomicKind::Bin => {
                let radix = if self == AtomicKind::Hex { 16 } else { 2 };
                let (digits, len) = take_radix_run(s, radix, Sign::Refused);
                if digits.is_empty() {
                    return miss(0);
                }
                match i64::from_str_radix(digits, radix) {
                    Ok(v) => read(len, AtomicValue::Int(v)),
                    Err(_) => miss(len),
                }
            }
            AtomicKind::Word => {
                let (word, len) = take_word_run(s);
                if word.is_empty() {
                    return miss(0);
                }
                read(len, AtomicValue::Text(word))
            }
            AtomicKind::Identifier => {
                let len = take_ident_run(s);
                if len == 0 {
                    return miss(0);
                }
                match std::str::from_utf8(&s[..len]) {
                    Ok(text) => read(len, AtomicValue::Text(text)),
                    Err(_) => miss(len),
                }
            }
            // **A space is a character**, so `char` reads the scalar at the
            // cursor and does not trim: a `grid` column is positional, and a
            // trim would shift a cell into the space's slot.
            AtomicKind::Char => {
                let at_cursor = utf8_prefix(bytes);
                match at_cursor.chars().next() {
                    Some(ch) => Ok(AtomicRead {
                        start: 0,
                        len: ch.len_utf8(),
                        value: AtomicValue::Char(ch),
                    }),
                    None => Err(AtomicMiss { start: 0, len: 0 }),
                }
            }
            // `text`/`rest` take the whole slice they were handed — the
            // caller's region — leading whitespace included.
            AtomicKind::Text | AtomicKind::Rest => match std::str::from_utf8(bytes) {
                Ok(text) => Ok(AtomicRead {
                    start: 0,
                    len: bytes.len(),
                    value: AtomicValue::Text(text),
                }),
                Err(_) => Err(AtomicMiss {
                    start: 0,
                    len: bytes.len(),
                }),
            },
        }
    }

    /// Whether this atomic reads **all** of `text` — the bound rule a bounded
    /// construct applies (§7.5): what the atomic leaves must be whitespace.
    ///
    /// This is the question a ragged `grid`'s `fill:` has to answer, and the
    /// answer the runtime gives when it reads the fill.
    ///
    /// # Errors
    /// [`ShortRead`]: whether the atomic read nothing, or only part.
    pub fn reads_all_of(self, text: &str) -> Result<(), ShortRead> {
        match self.read(text.as_bytes()) {
            Err(_) => Err(ShortRead::Nothing),
            Ok(read)
                if text[read.start + read.len..]
                    .chars()
                    .all(char::is_whitespace) =>
            {
                Ok(())
            }
            Ok(_) => Err(ShortRead::Part),
        }
    }
}

/// Why an atomic did not read all of a text — the two failures the runtime's
/// bound rule tells apart, as the atomic's own mismatch and as `the rest of …`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortRead {
    /// Nothing at the start of the text is this atomic.
    Nothing,
    /// The atomic read a value and left something that is not whitespace.
    Part,
}

/// The longest valid UTF-8 prefix of `bytes`. A bad byte ends the run rather
/// than failing it, which is how every scanner here treats one.
fn utf8_prefix(bytes: &[u8]) -> &str {
    match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default(),
    }
}

/// Take a run of integer characters (optional `-` + digits), returning the text
/// and the byte length consumed.
///
/// Public for the runtime's `Text.int()` (ADR-136), which is the second caller
/// and the reason this is a shared function rather than a local one:
/// `parse(t, int)` and `t.int()` are two spellings of "read a number out of
/// text", and a program that gets different answers from them has found a
/// defect in one of us. The method requires the run to cover the *whole*
/// trimmed text; the atomic stops where the run stops and hands the rest to the
/// template.
pub fn take_int_run(bytes: &[u8]) -> (&str, usize) {
    let mut end = 0;
    if end < bytes.len() && bytes[end] == b'-' {
        end += 1;
    }
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    // ASCII digits are valid UTF-8.
    let s = std::str::from_utf8(&bytes[..end]).unwrap_or("");
    (s, end)
}

/// Whether a radix run may begin with a `-` (ADR-172).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// `Text.int_radix`: an optional `-`, as `int` takes one.
    Allowed,
    /// The `hex` and `bin` atomics: digits only.
    Refused,
}

/// Take a run of base-`radix` integer characters — an optional `-` when `sign`
/// allows one, then digits of that base in either case — returning the text
/// and the byte length consumed (ADR-172).
///
/// The one rule for "a number in another base", shared by `Text.int_radix` and
/// the `hex` and `bin` atomics for [`take_int_run`]'s reason. No `+` and no
/// `0x`/`0b` prefix, as `int` takes neither.
///
/// # Panics
/// If `radix` is outside `2..=36`, which every caller has refused first.
#[must_use]
pub fn take_radix_run(bytes: &[u8], radix: u32, sign: Sign) -> (&str, usize) {
    assert!((2..=36).contains(&radix), "a radix is 2..=36, got {radix}");
    let mut end = 0;
    if sign == Sign::Allowed && bytes.first() == Some(&b'-') {
        end += 1;
    }
    while end < bytes.len() && char::from(bytes[end]).is_digit(radix) {
        end += 1;
    }
    // ASCII digits and letters are valid UTF-8.
    let s = std::str::from_utf8(&bytes[..end]).unwrap_or("");
    (s, end)
}

/// Take a run of decimal floating-point characters (optional `-`, digits, an
/// optional `.` and fraction, an optional `e±NN` exponent), returning the text
/// and the byte length consumed (§7.4 `float`).
///
/// Public for the runtime's `Text.float()`, for the reason [`take_int_run`]
/// gives.
///
/// Note that this accepts a leading `+` and [`take_int_run`] does not. That
/// asymmetry is §7.4's as implemented, and it is carried into the two methods
/// rather than papered over there: changing an atomic's accepted set is a
/// change to the input language, and it wants its own decision.
pub fn take_float_run(bytes: &[u8]) -> (&str, usize) {
    let mut end = 0;
    if end < bytes.len() && (bytes[end] == b'-' || bytes[end] == b'+') {
        end += 1;
    }
    let int_start = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    let mut saw_digit = end > int_start;
    if end < bytes.len() && bytes[end] == b'.' {
        let after_dot = end + 1;
        let mut frac = after_dot;
        while frac < bytes.len() && bytes[frac].is_ascii_digit() {
            frac += 1;
        }
        // A trailing `.` with no fraction is not part of the number: `1.` in
        // `1.` is a `1` followed by a literal `.` the template may need.
        if frac > after_dot {
            saw_digit = true;
            end = frac;
        }
    }
    if !saw_digit {
        return ("", 0);
    }
    // An exponent only counts if it is complete; `1e` is `1` followed by `e`.
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exp = end + 1;
        if exp < bytes.len() && (bytes[exp] == b'-' || bytes[exp] == b'+') {
            exp += 1;
        }
        let digits_start = exp;
        while exp < bytes.len() && bytes[exp].is_ascii_digit() {
            exp += 1;
        }
        if exp > digits_start {
            end = exp;
        }
    }
    // Every byte accepted above is ASCII.
    let s = std::str::from_utf8(&bytes[..end]).unwrap_or("");
    (s, end)
}

/// Take an identifier run under §4.1's **one** character class, returning the
/// byte length consumed (§7.4 `identifier`).
///
/// Zero if the run does not start one. Invalid UTF-8 simply ends the run —
/// `identifier` produces a source-slice `Text`, whose invariant is that its
/// bytes are valid UTF-8.
pub fn take_ident_run(bytes: &[u8]) -> usize {
    praxis_syntax::ident::ident_run_len(utf8_prefix(bytes))
}

/// Take a run of word characters (non-whitespace, non-delimiter).
pub fn take_word_run(bytes: &[u8]) -> (&str, usize) {
    let mut end = 0;
    while end < bytes.len()
        && !is_ws(bytes[end])
        && bytes[end] != b','
        && bytes[end] != b'\n'
        && bytes[end] != b'\r'
    {
        end += 1;
    }
    let s = std::str::from_utf8(&bytes[..end]).unwrap_or("");
    (s, end)
}

/// Horizontal whitespace: space and tab, and nothing else.
pub fn is_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// Length of the leading run of horizontal whitespace in `bytes`.
///
/// The one spelling of that run for the input language — the runtime's line
/// boundaries, `chars`'s whitespace skip, a capture's surrounding space, a
/// template's space run and every atomic's leading trim all ask here. They are
/// one lexical class, not five policies, and the policies differ only in what
/// they *do* with the count (advance a cursor, require it non-empty, slice at
/// it).
///
/// Byte-wise on purpose: space and tab are single-byte scalars and cannot occur
/// inside a multi-byte one, so scanning bytes can never land mid-scalar. Every
/// caller depends on that.
pub fn horizontal_ws_run(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|&&b| is_ws(b)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ragged-grid fills the handover names: the two a cell parser cannot
    /// read, and the two that are legal today and must stay so.
    #[test]
    fn a_fill_is_judged_by_its_cell_parsers_own_rule() {
        use ShortRead::{Nothing, Part};
        assert_eq!(AtomicKind::Digit.reads_all_of("x"), Err(Nothing));
        assert_eq!(AtomicKind::Int.reads_all_of("a"), Err(Nothing));
        assert_eq!(AtomicKind::Char.reads_all_of("0"), Ok(()));
        assert_eq!(AtomicKind::Int.reads_all_of("77"), Ok(()));
        // Something read, something left: the runtime's bound rule.
        assert_eq!(AtomicKind::Digit.reads_all_of("12"), Err(Part));
        assert_eq!(AtomicKind::Char.reads_all_of("ab"), Err(Part));
        // Surrounding space is the numeric atomics' to skip, and a char's to read.
        assert_eq!(AtomicKind::Int.reads_all_of(" 7 "), Ok(()));
        assert_eq!(AtomicKind::Char.reads_all_of(" "), Ok(()));
        // The value is checked, not only the shape.
        assert_eq!(AtomicKind::Byte.reads_all_of("256"), Err(Nothing));
        assert_eq!(AtomicKind::Int.reads_all_of("-"), Err(Nothing));
        assert_eq!(AtomicKind::UInt.reads_all_of("-1"), Err(Nothing));
        assert_eq!(
            AtomicKind::Int.reads_all_of("99999999999999999999"),
            Err(Nothing),
            "an overflowing int is a miss"
        );
        assert_eq!(AtomicKind::Float.reads_all_of("2.5"), Ok(()));
        assert_eq!(AtomicKind::Word.reads_all_of("ab,c"), Err(Part));
        assert_eq!(AtomicKind::Identifier.reads_all_of("9x"), Err(Nothing));
        assert_eq!(AtomicKind::Rest.reads_all_of("anything at all"), Ok(()));
    }

    /// **ADR-172.** A radix run is the base's digits in either case, after a
    /// `-` only where one is allowed — and nothing that merely looks like a
    /// number in that base: no `+`, no prefix, no digit past the base.
    #[test]
    fn a_radix_run_is_the_bases_digits_and_an_allowed_sign() {
        use Sign::{Allowed, Refused};
        for (text, radix, sign, want) in [
            ("ff ", 16, Refused, "ff"),
            ("FfG", 16, Refused, "Ff"),
            ("-ff", 16, Refused, ""),
            ("-ff", 16, Allowed, "-ff"),
            ("+1", 10, Allowed, ""),
            ("0x1f", 16, Allowed, "0"),
            ("10201", 2, Refused, "10"),
            ("zZ9", 36, Refused, "zZ9"),
            ("789", 8, Refused, "7"),
            ("", 2, Allowed, ""),
            ("-", 2, Allowed, "-"),
        ] {
            assert_eq!(
                take_radix_run(text.as_bytes(), radix, sign).0,
                want,
                "{text:?} in base {radix}"
            );
        }
    }

    /// **ADR-172.** `hex` and `bin` read an unsigned run as an `Int`, skip the
    /// horizontal space the numeric atomics skip, and miss on a sign or a run
    /// past `Int`'s range rather than wrapping it.
    #[test]
    fn hex_and_bin_read_an_unsigned_run_as_an_int() {
        use ShortRead::{Nothing, Part};
        assert_eq!(
            AtomicKind::Hex.read(b" 7fA;"),
            Ok(AtomicRead {
                start: 1,
                len: 3,
                value: AtomicValue::Int(0x7fa)
            })
        );
        assert_eq!(
            AtomicKind::Bin.read(b"1012"),
            Ok(AtomicRead {
                start: 0,
                len: 3,
                value: AtomicValue::Int(5)
            })
        );
        assert_eq!(AtomicKind::Hex.reads_all_of("7fffffffffffffff"), Ok(()));
        assert_eq!(
            AtomicKind::Hex.reads_all_of("8000000000000000"),
            Err(Nothing)
        );
        assert_eq!(AtomicKind::Bin.reads_all_of(&"1".repeat(63)), Ok(()));
        assert_eq!(AtomicKind::Bin.reads_all_of(&"1".repeat(64)), Err(Nothing));
        assert_eq!(AtomicKind::Hex.reads_all_of("-1"), Err(Nothing));
        assert_eq!(AtomicKind::Hex.reads_all_of("0x1"), Err(Part));
        assert_eq!(AtomicKind::Bin.reads_all_of("2"), Err(Nothing));
    }

    /// What `read` reports is where the runtime's value and failure land.
    #[test]
    fn a_read_reports_where_its_value_starts_and_ends() {
        assert_eq!(
            AtomicKind::Int.read(b"  -42abc"),
            Ok(AtomicRead {
                start: 2,
                len: 3,
                value: AtomicValue::Int(-42)
            })
        );
        assert_eq!(
            AtomicKind::Digit.read(b" x"),
            Err(AtomicMiss { start: 1, len: 1 })
        );
        assert_eq!(
            AtomicKind::Char.read(" é".as_bytes()),
            Ok(AtomicRead {
                start: 0,
                len: 1,
                value: AtomicValue::Char(' ')
            })
        );
        assert_eq!(
            AtomicKind::Char.read("éx".as_bytes()).map(|r| r.len),
            Ok(2),
            "a scalar, not a byte"
        );
        assert_eq!(
            AtomicKind::Char.read(b""),
            Err(AtomicMiss { start: 0, len: 0 })
        );
    }
}
