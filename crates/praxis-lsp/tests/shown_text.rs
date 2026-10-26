//! The documentation the editor shows is written for the person reading it.
//!
//! Hover, completion and signature help show five tables' descriptions
//! verbatim: the method catalog's rows, the prelude's names, the built-in
//! types, and the input parser's atomics and constructors. A reference into
//! the project's own records — an ADR number, a `§` of the design document, a
//! design-decision tag like `(D1)` — is useless there: the reader cannot follow
//! it from the editor, and it says nothing about the thing hovered. Those
//! references belong in the Rust doc comment above the row, where the people
//! who can follow them read.

use praxis_input_parser::ast::{AtomicKind, Constructor};

/// The first internal reference in `text`, if it has one: `ADR-<n>`, a `§`, or
/// a design-decision tag `D<n>` standing as a word of its own.
fn internal_reference(text: &str) -> Option<String> {
    if let Some(at) = text.find('§') {
        let rest: String = text[at..].chars().take(8).collect();
        return Some(rest);
    }
    if let Some(at) = text.find("ADR-")
        && text[at + 4..].starts_with(|c: char| c.is_ascii_digit())
    {
        return Some(text[at..].chars().take(7).collect());
    }
    let bytes = text.as_bytes();
    for (i, _) in text.match_indices('D') {
        let before_is_word =
            i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        let digits = text[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
        let after = i + 1 + digits;
        let after_is_word =
            after < bytes.len() && (bytes[after].is_ascii_alphanumeric() || bytes[after] == b'_');
        if !before_is_word && digits > 0 && !after_is_word {
            return Some(text[i..after].to_string());
        }
    }
    None
}

/// The predicate itself: what it catches, and what it leaves alone.
#[test]
fn an_internal_reference_is_an_adr_a_section_or_a_decision_tag() {
    for text in [
        "Format as Text (ADR-143).",
        "Faults on an empty sequence (D1).",
        "See §4.7.",
        "ADR-057 D4 says so.",
        "D12 alone",
    ] {
        assert!(internal_reference(text).is_some(), "{text}");
    }
    for text in [
        "A 2D grid.",
        "The `D` in DFS.",
        "ADR- and nothing after",
        "Dijkstra's D-ary heap",
        "x_D1 is an identifier",
        "Width D10x",
    ] {
        assert_eq!(internal_reference(text), None, "{text}");
    }
}

/// **Handover 34 item 6.** No description the editor shows carries an
/// internal reference.
#[test]
fn nothing_the_editor_shows_carries_an_internal_reference() {
    let catalog = praxis_stdlib::builtin_catalog();
    let mut shown: Vec<(String, &'static str)> = Vec::new();
    for e in catalog.entries() {
        shown.push((format!("method `{}.{}`", e.receiver, e.name), e.doc));
    }
    for e in praxis_stdlib::PRELUDE {
        shown.push((format!("prelude `{}`", e.name), e.doc));
    }
    for t in praxis_stdlib::BUILTIN_TYPES {
        shown.push((format!("type `{}`", t.name), t.doc));
    }
    for a in AtomicKind::ALL {
        shown.push((format!("atomic `{}`", a.keyword()), a.doc()));
    }
    for c in Constructor::ALL {
        shown.push((format!("constructor `{}`", c.keyword()), c.doc()));
    }
    // A floor, so a sweep over nothing cannot pass. It is the actual count:
    // raise it when a row lands.
    assert!(shown.len() >= 254, "swept {} descriptions", shown.len());
    let offenders: Vec<String> = shown
        .iter()
        .filter_map(|(what, doc)| {
            internal_reference(doc).map(|r| format!("{what}: `{r}` in {doc:?}"))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "{} description(s) the editor shows carry an internal reference:\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}
