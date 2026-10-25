//! `N011`, the unused-binding warning (§15.2, ADR-167): which bindings it names,
//! which it leaves alone, when it says nothing, and the fix it offers for each
//! position.

use praxis_source::{DiagCode, Diagnostic, Severity, SourceMap};

use crate::unused_bindings;

/// The `N011` warnings for `src`, after asserting the file has no error and the
/// warnings are warnings.
fn unused(src: &str) -> Vec<Diagnostic> {
    let map = SourceMap::new();
    let file = map.intern("u.px", src);
    let parsed = praxis_parser::parse(file, src);
    let analysis = crate::analyze_root(file, &parsed.tree);
    assert!(
        parsed
            .diagnostics
            .iter()
            .chain(&analysis.diagnostics)
            .all(|d| !d.is_error()),
        "the fixture has an error:\n{src}\n{:?}",
        analysis.diagnostics
    );
    let found = unused_bindings(file, &parsed.tree, &analysis, &parsed.diagnostics);
    for d in &found {
        assert_eq!(d.kind(), DiagCode::UnusedBinding);
        assert_eq!(d.severity(), Severity::Warning);
    }
    found
}

/// The names `src`'s warnings are about, in source order.
fn names(src: &str) -> Vec<String> {
    unused(src)
        .iter()
        .map(|d| {
            d.message()
                .split('`')
                .nth(1)
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

/// Every binding form is a binding: a `var`, a `fn` parameter, a closure
/// parameter, a `for` variable, a match arm's name, a destructuring, a record
/// pattern's punned field and an explicit field's sub-pattern.
#[test]
fn every_binding_form_is_warned_about_when_nothing_reads_it() {
    for (src, name) in [
        ("var a = 1\n", "a"),
        ("fn f(a) { 1 }\nout(f(1))\n", "a"),
        ("var g = |a| 1\nout(g(1))\n", "a"),
        ("for a in [1] { out(1) }\n", "a"),
        ("out(match Some(1) { Some(a) => 1, None => 0 })\n", "a"),
        ("for (a, b) in [(1, 2)] { out(b) }\n", "a"),
        (
            "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x, y } => x })\n",
            "y",
        ),
        (
            "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x, y: q } => x })\n",
            "q",
        ),
    ] {
        assert_eq!(names(src), [name], "{src}");
    }
}

/// Everything that names a binding reads it — and writing *through* it is
/// using it, because that changes what the program can see.
#[test]
fn every_kind_of_read_counts() {
    for src in [
        "var a = 1\nout(a)\n",
        "var a = 1\nvar f = || a\nout(f())\n",
        "var a = 1\nout(\"{a}\")\n",
        "var v = [1]\nout(v.len())\n",
        "var v = [0]\nv[0] = 5\n",
        "var v = [0]\nv[0] += 5\n",
        "var m = Map()\nm[\"k\"] max= 3\n",
        "struct P { x: Int }\nvar p = P { x: 1 }\np.x = 2\n",
        "var a = 1\nvar b = 2 :bp a > 0\nout(b)\n",
        "fn f(n) { if n > 0 { return 1 }\n n }\nout(f(1))\n",
    ] {
        assert_eq!(names(src), Vec::<String>::new(), "{src}");
    }
}

/// Writing the *name* is not reading it: a binding that is only ever assigned
/// — plainly, compoundly, or by `min=`/`max=` — is assigned and never read.
#[test]
fn writing_the_name_is_not_reading_it() {
    for src in [
        "var a = 1\na = 2\n",
        "var a = 0\nfor x in [1] { a += x }\n",
        "var a = 0\na min= 3\n",
    ] {
        let found = unused(src);
        assert_eq!(found.len(), 1, "{src}\n{found:?}");
        assert_eq!(
            found[0].message(),
            "`a` is assigned but never read",
            "{src}"
        );
        // The fix would have to touch every assignment, and a fix is one edit.
        assert!(
            found[0]
                .suggestions()
                .iter()
                .all(|s| s.replacement.is_none()),
            "{src}: advice, not an edit"
        );
    }
    // …and the plain case says the plain thing.
    assert_eq!(unused("var a = 1\n")[0].message(), "`a` is never read");
}

/// Naming is the whole of the configuration: `_` discards, and a name that
/// begins with `_` is a binding that is never warned about — read or not.
#[test]
fn an_underscore_name_opts_out_and_is_the_only_switch() {
    for src in [
        "var _ = 1\n",
        "var _a = 1\n",
        "var _a = 1\nout(_a)\n",
        "fn f(_, _b) { 1 }\nout(f(1, 2))\n",
        "var g = |_| 1\nout(g(1))\n",
        "for _ in 0..2 { out(1) }\n",
        "out(match Some(1) { Some(_) => 1, None => 0 })\n",
        "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x } => x })\n",
        "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x, y: _ } => x })\n",
    ] {
        assert_eq!(names(src), Vec::<String>::new(), "{src}");
    }
}

/// A shadowed name is two bindings, each judged by its own symbol; and a bare
/// name that is a payload-less variant of the matched enum is not a binding at
/// all — `None => 0` binds nothing.
#[test]
fn shadowing_and_payload_less_variants_are_judged_correctly() {
    assert_eq!(
        names("var a = 1\nvar a = a + 1\nout(a)\n"),
        Vec::<String>::new()
    );
    assert_eq!(names("var a = 1\nvar a = 2\nout(a)\n"), ["a"]);
    assert_eq!(
        names("enum T { A, B }\nfn f(t: T) -> Int { match t { A => 1, B => 2 } }\nout(f(A))\n"),
        Vec::<String>::new()
    );
    // A misspelt variant *is* a binding, and this is the warning that says so.
    assert_eq!(
        names("enum T { A, B }\nfn f(t: T) -> Int { match t { A => 1, Bb => 2 } }\nout(f(A))\n"),
        ["Bb"]
    );
}

/// A file with an error says nothing about unused bindings: a parse error can
/// swallow the very expression that reads one.
#[test]
fn a_file_with_an_error_gets_no_unused_warning() {
    let map = SourceMap::new();
    for src in ["var a = 1\nout(a +)\n", "var a = 1\nvar b: Int = \"t\"\n"] {
        let file = map.intern("e.px", src);
        let parsed = praxis_parser::parse(file, src);
        let analysis = crate::analyze_root(file, &parsed.tree);
        assert!(
            parsed
                .diagnostics
                .iter()
                .chain(&analysis.diagnostics)
                .any(Diagnostic::is_error),
            "the fixture has an error: {src}"
        );
        assert!(
            unused_bindings(file, &parsed.tree, &analysis, &parsed.diagnostics).is_empty(),
            "{src}"
        );
    }
}

/// The fix each position takes, applied: a `var` or a parameter is renamed
/// `_name`, a pattern name becomes `_`, and a punned field leaves the pattern —
/// with its comma, from the front, the middle, the end, or as the only field.
#[test]
fn each_position_offers_the_fix_its_syntax_takes() {
    for (src, fixed) in [
        ("var a = 1\n", "var _a = 1\n"),
        ("fn f(a) { 1 }\nout(f(1))\n", "fn f(_a) { 1 }\nout(f(1))\n"),
        ("var g = |a| 1\nout(g(1))\n", "var g = |_| 1\nout(g(1))\n"),
        ("for a in [1] { out(1) }\n", "for _ in [1] { out(1) }\n"),
        (
            "out(match Some(1) { Some(a) => 1, None => 0 })\n",
            "out(match Some(1) { Some(_) => 1, None => 0 })\n",
        ),
        (
            "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x, y } => x })\n",
            "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x } => x })\n",
        ),
        (
            "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { y, x } => x })\n",
            "struct P { x: Int, y: Int }\nvar p = P { x: 1, y: 2 }\nout(match p { P { x } => x })\n",
        ),
        (
            "struct P { x: Int, y: Int, z: Int }\nvar p = P { x: 1, y: 2, z: 3 }\nout(match p { P { x, y, z } => x + z })\n",
            "struct P { x: Int, y: Int, z: Int }\nvar p = P { x: 1, y: 2, z: 3 }\nout(match p { P { x, z } => x + z })\n",
        ),
        (
            "struct P { x: Int }\nvar p = P { x: 1 }\nout(match p { P { x } => 0 })\n",
            "struct P { x: Int }\nvar p = P { x: 1 }\nout(match p { P {} => 0 })\n",
        ),
    ] {
        let found = unused(src);
        assert_eq!(found.len(), 1, "{src}\n{found:?}");
        let fix = &found[0].suggestions()[0];
        let replacement = fix
            .replacement
            .as_deref()
            .expect("a machine-applicable fix");
        let mut edited = src.to_string();
        edited.replace_range(
            fix.span.span.start().to_usize()..fix.span.span.end().to_usize(),
            replacement,
        );
        assert_eq!(edited, fixed, "{src}");
        assert!(unused(&edited).is_empty(), "the fix silences it:\n{edited}");
    }
}
