//! Integration test for the `praxis check` command: a `.px` file is loaded and
//! diagnosed through the CLI.

use std::path::PathBuf;
use std::process::Command;

mod common;

use common::{bin_path, fixture};

#[test]
fn clean_file_exits_zero() {
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("clean.px"))
        .output()
        .expect("failed to run praxis");
    assert!(
        output.status.success(),
        "clean file should exit 0\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    // No error summary line on a clean check.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("error(s)"),
        "clean file should report no errors, got: {stderr}"
    );
}

#[test]
fn bad_byte_file_exits_nonzero_with_diagnostic() {
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("bad_byte.px"))
        .output()
        .expect("failed to run praxis");
    let code = output
        .status
        .code()
        .expect("process was terminated by signal");
    assert_eq!(code, 1, "file with a lex error should exit 1");

    // The rendered path is absolute (derived from CARGO_MANIFEST_DIR), so we
    // assert on the path-stable fragments of the diagnostic rather than
    // snapshotting the whole stderr.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error[T003]"), "missing code: {stderr}");
    assert!(
        stderr.contains("unexpected character"),
        "missing message: {stderr}"
    );
    assert!(
        stderr.contains("bad_byte.px:4:"),
        "missing location: {stderr}"
    );
    assert!(
        stderr.contains("var first = @"),
        "missing source line: {stderr}"
    );
    assert!(stderr.contains("^"), "missing caret: {stderr}");
    assert!(stderr.contains("2 error(s)"), "missing summary: {stderr}");
}

#[test]
fn parse_error_file_reports_multiple_diagnostics() {
    // The parser produces multiple diagnostics from one malformed file and the
    // CLI surfaces them end to end.
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("parse_error.px"))
        .output()
        .expect("failed to run praxis");
    let code = output
        .status
        .code()
        .expect("process was terminated by signal");
    assert_eq!(code, 1, "file with parse errors should exit 1");

    let stderr = String::from_utf8_lossy(&output.stderr);
    // At least two distinct P0xx parse diagnostics.
    let p001_count = stderr.matches("error[P001]").count();
    assert!(
        p001_count >= 2,
        "expected >=2 parse diagnostics, got {p001_count}: {stderr}"
    );
}

#[test]
fn type_error_file_reports_y001() {
    // Cross-type `var` reassignment is rejected end to end through
    // `praxis check`, surfacing a Y001 type diagnostic.
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("type_error.px"))
        .output()
        .expect("failed to run praxis");
    let code = output
        .status
        .code()
        .expect("process was terminated by signal");
    assert_eq!(code, 1, "file with a type error should exit 1");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error[Y001]"),
        "missing Y001 code: {stderr}"
    );
    assert!(
        stderr.contains("expected Int, found Text"),
        "missing type-mismatch message: {stderr}"
    );
}

#[test]
fn missing_file_exits_two() {
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("does_not_exist.px"))
        .output()
        .expect("failed to run praxis");
    let code = output
        .status
        .code()
        .expect("process was terminated by signal");
    assert_eq!(code, 2, "missing file should exit 2 (usage error)");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("failed to read source file"),
        "missing file should explain itself, got: {stderr}"
    );
}

/// **The command surface is `run`, `check` and `lsp`, and nothing else.**
///
/// A name the CLI does not have is rejected by clap — exit 2, and a message
/// that names it — rather than accepted and quietly doing nothing. `watch` and
/// `repl` are the two names a reader of an older write-up is likeliest to try,
/// so they are the two this pins.
#[test]
fn a_subcommand_the_cli_does_not_have_is_rejected() {
    for args in [vec!["watch", "prog.px"], vec!["repl"]] {
        let output = Command::new(bin_path())
            .args(&args)
            .output()
            .expect("failed to run praxis");
        let code = output
            .status
            .code()
            .expect("process was terminated by signal");
        let stderr = String::from_utf8_lossy(&output.stderr);
        let invocation = args.join(" ");
        assert_eq!(code, 2, "`praxis {invocation}` should exit 2: {stderr}");
        assert!(
            stderr.contains("unrecognized subcommand"),
            "`praxis {invocation}` should say the subcommand is unrecognized, got: {stderr}"
        );
    }
}

/// **An unterminated template reports once, and about itself.**
///
/// Under D10 a backtick inside a capture opens a template of its own, so a
/// capture with no closing brace — `` read `{int` `` — makes the run
/// non-terminating and the token runs to the end of the file. `T002` is the
/// truthful report of that.
///
/// What must not follow is a *second* diagnostic about the token's interior.
/// There is no interior: the token has no closing backtick, so handing the
/// capture-body scanner the whole token would fabricate a nested template the
/// file does not contain, at an offset where nothing is.
///
/// The scanner's own `unterminated_capture_errors` cannot see this: it calls
/// `scan_template` directly and never goes through the lexer. This test is the
/// user-facing path.
#[test]
fn an_unterminated_template_does_not_also_report_a_fabricated_interior() {
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("unterminated_template.px"))
        .output()
        .expect("failed to run praxis");
    assert_eq!(
        output.status.code().expect("terminated by signal"),
        1,
        "an unterminated template must fail the check"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error[T002]") && stderr.contains("unterminated backtick template"),
        "the truthful report is missing: {stderr}"
    );
    assert!(
        !stderr.contains("nested template"),
        "reported a nested template the source does not contain: {stderr}"
    );
    assert!(
        !stderr.contains("error[I030]"),
        "reported about an interior the token does not have: {stderr}"
    );
}

/// **D18 / ADR-094.** An unterminated template names its own line, and is the
/// *only* thing reported.
///
/// An unbounded token would run to EOF: `T002`'s caret would cover the rest of
/// the file, the `}` closing the enclosing block would be swallowed inside it
/// and produce a `P001` for a block that never closed, and a `Y001` would
/// follow that — one typo, three errors, two of them about damage the first
/// caused.
///
/// **The count is the assertion**, not "it reports `T002`": what this pins is
/// that nothing else is reported and that the caret is one line.
#[test]
fn an_unterminated_template_names_its_own_line_and_nothing_else() {
    let output = Command::new(bin_path())
        .arg("check")
        .arg(fixture("unterminated_template.px"))
        .output()
        .expect("failed to run praxis");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        stderr.contains("praxis: 1 error(s)"),
        "one typo is one error (ADR-094): {stderr}"
    );
    for cascade in ["error[P001]", "error[Y001]", "error[I000]", "error[Y023]"] {
        assert!(
            !stderr.contains(cascade),
            "{cascade} is damage the unterminated token used to cause: {stderr}"
        );
    }

    // The caret spans the template, not the rest of the file: an underline that
    // reached EOF would be far longer than the line that carries it.
    let caret = stderr
        .lines()
        .find(|l| l.contains('^'))
        .expect("the report draws a caret");
    let width = caret.chars().filter(|c| *c == '^').count();
    assert!(
        (1..=40).contains(&width),
        "the caret must cover the template, not the file: {width} carets in {caret:?}"
    );
}

/// `--help` is user-facing text, and it names nothing only the implementers can
/// read.
///
/// A clap doc comment *is* the help page, so a spec reference or a milestone
/// marker written there reaches the user, who has no idea what `§7.1` is and no
/// way to find out from there. Such notes belong in a plain `//` comment beside
/// the doc comment, where clap cannot reach them.
///
/// Every help page, not just the root: flags carry these markers too, and clap
/// prints those under `run --help`.
#[test]
fn no_help_page_leaks_an_implementation_marker() {
    for args in [
        vec!["--help"],
        vec!["run", "--help"],
        vec!["check", "--help"],
        vec!["lsp", "--help"],
    ] {
        let out = Command::new(bin_path())
            .args(&args)
            .output()
            .expect("failed to run praxis");
        let help = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        for marker in ["§", "Milestone", "(M1", "M6)", "M10)", "M11)"] {
            assert!(
                !help.contains(marker),
                "`praxis {}` prints `{marker}`:\n{help}",
                args.join(" ")
            );
        }
    }
}

/// A scratch directory this **process** owns, for the tests below that write a
/// source file for the binary to read. `run.rs`'s helper, for its reason: two
/// concurrent `cargo test` processes share `/tmp`, and a fixed name in it means
/// one rewrites a file the other is checking.
fn scratch_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("check-tests-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create this process's scratch directory");
    dir
}

/// `praxis check` over `src`, returning (exit code, stderr).
fn check_source(name: &str, src: &str) -> (i32, String) {
    let path = scratch_dir().join(name);
    std::fs::write(&path, src).expect("write the source");
    let out = Command::new(bin_path())
        .arg("check")
        .arg(&path)
        .arg("--color")
        .arg("never")
        .output()
        .expect("failed to run praxis");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// **Gate 3 at the CLI**, which is where a user meets it (ADR-141).
///
/// `"##"[0]` is a well-typed program that quietly means `#` and `""[0]` is an
/// index fault at run time. Both mistakes become lexical, with a code and a
/// caret over the literal — and `'##'` carries the rewrite the author meant.
#[test]
fn a_char_literal_that_is_not_one_character_is_reported_at_the_literal() {
    let (code, stderr) = check_source("char_len.px", "var two = '##'\nvar none = ''\n");
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("error[T007]"), "{stderr}");
    assert!(
        stderr.contains("a character literal holds exactly one character"),
        "{stderr}"
    );
    assert!(
        stderr.contains("empty character literal"),
        "the two messages are distinct: {stderr}"
    );
    assert!(
        stderr.contains("^^^^"),
        "the caret covers the whole literal: {stderr}"
    );
    // The machine-applicable fix (ADR-132).
    assert!(stderr.contains("\"##\""), "{stderr}");
    assert!(stderr.contains("2 error(s)"), "{stderr}");
}

/// **The readability half, and the one a user actually notices.** An
/// unterminated character literal reports once — a lexer that treated `'` as an
/// unknown character instead would turn one typo into a cascade of `P001`,
/// `P002` and `N001` reports about the text between the quotes.
#[test]
fn an_unterminated_char_literal_does_not_cascade() {
    let (code, stderr) = check_source("char_unterminated.px", "var c = 'a\nout(c)\n");
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("error[T006]"), "{stderr}");
    assert!(
        stderr.contains("unterminated character literal"),
        "{stderr}"
    );
    assert!(stderr.contains("1 error(s)"), "exactly one: {stderr}");
    for cascade in ["P001", "P002", "T003", "N001"] {
        assert!(
            !stderr.contains(cascade),
            "a `{cascade}` cascade is back: {stderr}"
        );
    }
}

/// The escape set is a text literal's plus `\'`, and a `\u{…}` is refused here
/// exactly as it is inside `"…"` — one language, one escape table.
#[test]
fn a_char_literals_escapes_are_a_text_literals() {
    let (code, stderr) = check_source(
        "char_escapes.px",
        "var a = '\\n'\nvar b = '\\''\nvar c = '\\\\'\nout(a)\nout(b)\nout(c)\n",
    );
    assert_eq!(code, 0, "{stderr}");

    let (code, stderr) = check_source("char_bad_escape.px", "var a = '\\u{41}'\n");
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("error[T005]"), "{stderr}");
    assert!(
        stderr.contains("invalid escape in character literal"),
        "{stderr}"
    );
}

/// `enum E { A() }` is one `P001` at the parentheses, with their deletion as
/// the fix, and nothing else: the variant is still payload-less, so a program
/// that uses it as `A` reports only the declaration. The same parentheses in a
/// pattern are `Y124`, counted as the zero they are.
#[test]
fn empty_parentheses_in_an_enum_declaration_are_one_report_with_a_fix() {
    let (code, stderr) = check_source("enum_empty_parens.px", "enum E { A(), B(Int) }\nout(A)\n");
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains(
            "error[P001]: a variant with no payload is declared without parentheses: `A`, not `A()`"
        ),
        "{stderr}"
    );
    assert!(
        stderr.contains("help: remove the empty parentheses"),
        "{stderr}"
    );
    assert!(
        stderr.contains("1 error(s)"),
        "one report, no cascade: {stderr}"
    );

    let (code, stderr) = check_source(
        "enum_empty_parens_pattern.px",
        "enum E { A, B(Int) }\nout(match A { A() => 1, B() => 2 })\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains("`A` in `E` holds no value, so it is matched as `A`, not `A()`"),
        "{stderr}"
    );
    assert!(
        stderr.contains("`B` in `E` holds 1 value(s), but this pattern names 0"),
        "the count is zero, not one: {stderr}"
    );
    assert!(
        stderr.contains("      B(_)"),
        "the fix names the slot: {stderr}"
    );
    assert!(
        stderr.contains("2 error(s)"),
        "no parse errors beside them: {stderr}"
    );
}

/// One unsupported pattern is **one** diagnostic: a `-1` was seventeen (ten
/// `P001`s and seven `P002`s) and a guard ten, which buried the one line that
/// said what happened. Each shape is reported once and the rest of the match
/// is checked as written — on one line or across several.
#[test]
fn an_unsupported_pattern_is_one_diagnostic() {
    for (name, src, want) in [
        (
            "neg_pattern.px",
            "var n = 1\nout(match n { - 1 => 0, _ => 1 })\n",
            "a negative literal pattern is written `-1`, with no space",
        ),
        (
            "interp_pattern.px",
            "var s = \"a\"\nvar x = 1\nout(match s { \"{x}\" => 1, _ => 2 })\n",
            "an interpolated text literal is not a pattern",
        ),
    ] {
        let (code, stderr) = check_source(name, src);
        assert_eq!(code, 1, "{stderr}");
        assert!(stderr.contains(want), "{stderr}");
        assert!(
            stderr.contains("praxis: 1 error(s)"),
            "exactly one: {stderr}"
        );
    }

    // Both shapes in one newline-separated match: two reports, one each.
    let (code, stderr) = check_source(
        "two_unsupported_patterns.px",
        "var n = 1\nvar s = \"a\"\nout(match n {\n    1 => 10\n    - 1 => 20\n    _ => 0\n})\n\
         out(match s { \"{n}\" => 1, _ => 2 })\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("praxis: 2 error(s)"), "{stderr}");
}

/// **ADR-176.** A guard is an arm's condition, not an unsupported pattern: a
/// guarded match checks clean, a guard that is not a `Bool` is the type
/// error, and a match covered only by a guarded arm is not covered.
#[test]
fn a_match_guard_checks_as_the_arms_condition() {
    let (code, stderr) = check_source(
        "guard_ok.px",
        "var n = 1\nout(match n { a if a > 0 => 1, _ => 0 })\n",
    );
    assert_eq!(code, 0, "{stderr}");
    let (code, stderr) = check_source(
        "guard_not_bool.px",
        "var n = 1\nout(match n { a if a + 1 => 1, _ => 0 })\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("error[Y001]"), "{stderr}");
    let (code, stderr) = check_source(
        "guard_not_covering.px",
        "var n = 1\nout(match n { a if a > 0 => 1 })\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("error[Y120]"), "{stderr}");
}

/// Assigning to a `fn` name was accepted and **discarded**: the program
/// type-checked, ran, and printed `10` as if the statement were not there.
/// It is `N010` now, with the remedy in the message.
#[test]
fn assigning_to_a_fn_name_is_refused() {
    let (code, stderr) = check_source(
        "fn_assign.px",
        "fn double(n) { n * 2 }\ndouble = |n| n * 3\nout(double(5))\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains(
            "error[N010]: `double` is a function, not a binding, so it cannot be assigned; \
             a `var` holding a closure can be"
        ),
        "{stderr}"
    );
    assert!(
        stderr.contains("fn_assign.px:2:1"),
        "the caret is the target: {stderr}"
    );
    assert!(stderr.contains("praxis: 1 error(s)"), "{stderr}");
}

/// A ragged grid's `fill:` its atomic cell parser cannot read is a compile
/// error at the fill. It was a run-time fault that blamed byte 0 of the
/// **input** — a good digit — for a mistake in the program's own literal.
#[test]
fn an_unreadable_grid_fill_is_refused_at_compile_time() {
    for (name, src, cell, fill, col) in [
        (
            "fill_digit.px",
            "var g = parse(\"12\\n3\\n\", grid(digit, ragged, fill: \"x\"))\nout(g)\n",
            "digit",
            "\"x\"",
            "1:46",
        ),
        (
            "fill_int.px",
            "var g = parse(\"12\\n3\\n\", grid(int, ragged, fill: \"a\"))\nout(g)\n",
            "int",
            "\"a\"",
            "1:44",
        ),
    ] {
        let (code, stderr) = check_source(name, src);
        assert_eq!(code, 1, "{stderr}");
        assert!(
            stderr.contains(&format!(
                "error[I014]: the cell parser `{cell}` cannot read `fill:` {fill}"
            )),
            "{stderr}"
        );
        assert!(
            stderr.contains(&format!("{name}:{col}")),
            "the caret is the fill: {stderr}"
        );
        assert!(stderr.contains("praxis: 1 error(s)"), "{stderr}");
    }
}

/// **Handover 33 item 10, ADR-165 — the language's first warning.** A line
/// beginning with an operator after an expression that ends in a block is one
/// expression, which the author of this program did not mean: it prints `0`,
/// not `-1`. It stays legal, so `check` reports it and **exits 0**, and `run`
/// reports it on stderr and runs the program — its stdout is the program's
/// alone.
#[test]
fn an_operator_beginning_a_line_after_a_block_is_a_warning_that_does_not_stop_the_run() {
    let src = "fn f(n) {\n    if n > 0 { 1 } else { 2 }\n    -1\n}\nout(f(5))\n";
    let (code, stderr) = check_source("operator_after_block.px", src);
    assert_eq!(code, 0, "a warning does not fail `check`: {stderr}");
    assert!(
        stderr.contains(
            "warning[P003]: this `-` continues the `if` above it, so the two lines are one \
             expression"
        ),
        "{stderr}"
    );
    assert!(
        stderr.contains("help: if this line starts a statement of its own, end the one above with `;`\n      if n > 0 { 1 } else { 2 };"),
        "{stderr}"
    );
    assert!(
        stderr.contains("help: if it is one expression, write it on one line\n      if n > 0 { 1 } else { 2 } -1"),
        "{stderr}"
    );
    assert!(stderr.ends_with("praxis: 1 warning(s)\n"), "{stderr}");

    let out = Command::new(bin_path())
        .args(["run", "--color", "never", "--debug", "never"])
        .arg(scratch_dir().join("operator_after_block.px"))
        .output()
        .expect("failed to run praxis");
    let run_stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "a warning does not stop `run`: {run_stderr}"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "0\n",
        "the program ran, as written"
    );
    assert!(
        run_stderr.contains("warning[P003]"),
        "and said so: {run_stderr}"
    );

    // The `;` fix is the reading the author meant.
    let (code, stderr) = check_source(
        "operator_after_block_fixed.px",
        "fn f(n) {\n    if n > 0 { 1 } else { 2 };\n    -1\n}\nout(f(5))\n",
    );
    assert_eq!(
        (code, stderr.as_str()),
        (0, ""),
        "no warning once the statement is ended"
    );

    // Beside an error, both are counted, and the error is what fails the run.
    let (code, stderr) = check_source(
        "operator_after_for.px",
        "fn h(xs) {\n    for x in xs { out(x) }\n    -1\n}\nout(h([7]))\n",
    );
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("error[Y001]"), "{stderr}");
    assert!(
        stderr.contains("warning[P003]: this `-` continues the `for` above it"),
        "{stderr}"
    );
    assert!(
        stderr.ends_with("praxis: 1 error(s), 1 warning(s)\n"),
        "{stderr}"
    );
}

/// **Handover 33 item 11, ADR-166.** The `byte` atomic reads an `Int`, as
/// `uint` does: its `0..=255` is the parse rule, not a type. So a `byte` can be
/// annotated `Int`, added to, summed and compared with an `Int` — every one of
/// which was a type error while it produced a `Byte`, a type a program could
/// print, compare and store and do nothing else with — and `256` is still not
/// one.
#[test]
fn a_byte_is_an_int_whose_range_is_the_parse_rule() {
    let src = "var b: Int = parse(\"200\", byte)\nout(b + 56)\nvar bs = parse(\"1,2,255\", \
               csv(byte))\nout(bs.sum())\nout(bs.max() == 255)\n";
    let (code, stderr) = check_source("byte_is_int.px", src);
    assert_eq!((code, stderr.as_str()), (0, ""), "a `byte` is an `Int`");
    let out = Command::new(bin_path())
        .args(["run", "--color", "never", "--debug", "never"])
        .arg(scratch_dir().join("byte_is_int.px"))
        .output()
        .expect("failed to run praxis");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "256\n258\ntrue\n");

    let (code, _) = check_source("byte_out_of_range.px", "out(parse(\"256\", byte))\n");
    assert_eq!(
        code, 0,
        "out of range is the input's problem, not the program's"
    );
    let out = Command::new(bin_path())
        .args(["run", "--color", "never", "--debug", "never"])
        .arg(scratch_dir().join("byte_out_of_range.px"))
        .output()
        .expect("failed to run praxis");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("expected byte"), "{stderr}");
}

/// **Handover 33 item 12, ADR-167 — the unused-binding warning.** A binding
/// nothing reads is `N011`, a warning: `check` reports it and exits 0, `run`
/// reports it and runs. Naming is the only switch — `_` and `_name` say nothing
/// — and a file that has an error says nothing about unused bindings until the
/// error is fixed.
#[test]
fn an_unused_binding_is_a_warning_silenced_only_by_naming() {
    let src = "var total = 0\nfor x in [1, 2] { total += x }\nvar name = \"x\"\nout(1)\n";
    let (code, stderr) = check_source("unused_binding.px", src);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stderr.contains("warning[N011]: `total` is assigned but never read"),
        "{stderr}"
    );
    assert!(
        stderr.contains("warning[N011]: `name` is never read\n"),
        "{stderr}"
    );
    assert!(
        stderr.contains("help: if it is meant to be unused, name it `_name`\n      _name"),
        "{stderr}"
    );
    assert!(stderr.ends_with("praxis: 2 warning(s)\n"), "{stderr}");
    let out = Command::new(bin_path())
        .args(["run", "--color", "never", "--debug", "never"])
        .arg(scratch_dir().join("unused_binding.px"))
        .output()
        .expect("failed to run praxis");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "1\n",
        "the program ran"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("warning[N011]"));

    // Named out of it, there is nothing to say.
    let (code, stderr) = check_source(
        "unused_binding_named.px",
        "var _total = 0\nfor _ in [1, 2] { _total += 1 }\nvar _ = \"x\"\nout(1)\n",
    );
    assert_eq!((code, stderr.as_str()), (0, ""));

    // An error first, and only the error.
    let (code, stderr) = check_source(
        "unused_binding_with_error.px",
        "var name = \"x\"\nvar n: Int = \"t\"\n",
    );
    assert_eq!(code, 1);
    assert!(!stderr.contains("N011"), "{stderr}");
}

/// The caret line under the first diagnostic in `stderr`: the first line that
/// holds a `^`, gutter and all.
fn caret_line(stderr: &str) -> &str {
    stderr
        .lines()
        .find(|l| l.contains('^'))
        .unwrap_or_else(|| panic!("no caret line:\n{stderr}"))
}

/// **A malformed call inside a template capture is underlined whole**, exactly
/// as the same call written outside a template is.
///
/// The scanner's error carried the call's span, but the diagnostic was built
/// from its start alone and underlined one character. The caret is the call's
/// own extent, shifted onto the source — and the escape, the capture name and
/// the unknown parser are underlined by the text they quote, for the same
/// reason.
#[test]
fn a_malformed_call_in_a_capture_is_underlined_by_its_whole_extent() {
    for (name, src, caret) in [
        // The call, from its name to its closing parenthesis.
        (
            "capture_call_shape.px",
            "var xs = read `{v:lines(int, int)}`\nout(xs)\n",
            "^^^^^^^^^^^^^^^ `lines` expects 1 argument, got 2",
        ),
        (
            "capture_call_shape_choice.px",
            "var xs = read `x {v:choice(int)}`\nout(xs)\n",
            "^^^^^^^^^^^ `choice` expects at least 1 named argument(s), got 0",
        ),
        // Nested in another call, and inside a nested template: the extent is
        // still the inner call's, wherever it sits.
        (
            "capture_call_shape_nested.px",
            "var xs = read `{v:lines(csv(int, int))}`\nout(xs)\n",
            "^^^^^^^^^^^^^ `csv` expects 1 argument, got 2",
        ),
        (
            "capture_call_shape_in_template.px",
            "var xs = read `{v:lines(`a {w:csv(int, int)}`)}`\nout(xs)\n",
            "^^^^^^^^^^^^^ `csv` expects 1 argument, got 2",
        ),
        // A `repeated` marker's call, and its count.
        (
            "capture_repeated_count.px",
            "var xs = read `{v:sections(a: repeated(int, int))}`\nout(xs)\n",
            "^^^^^^^^^^^^^^^^^^ `repeated` argument 2 is a parser",
        ),
        // The text an error quotes is the text it underlines.
        (
            "capture_bad_escape.px",
            "var xs = read `{v:int} \\q`\nout(xs)\n",
            "^^ invalid escape `\\q` at byte 8",
        ),
        (
            "capture_bad_name.px",
            "var xs = read `{9v:int}`\nout(xs)\n",
            "^^ `9v` at byte 1 is not a capture name",
        ),
        (
            "capture_unknown_parser.px",
            "var xs = read `{v:integr}`\nout(xs)\n",
            "^^^^^^ unknown parser `integr`",
        ),
    ] {
        let (code, stderr) = check_source(name, src);
        assert_eq!(code, 1, "{stderr}");
        let line = caret_line(&stderr);
        assert!(
            line.trim_start_matches([' ', '|']).starts_with(caret),
            "{name}: the caret is `{caret}`:\n{stderr}"
        );
        assert!(stderr.contains("praxis: 1 error(s)"), "{name}:\n{stderr}");
    }
}

/// **A binding cannot reuse a prelude name** (handover 34 item 2, ADR-186): a
/// `var`, a `fn` or closure parameter, a `for` variable and a name a pattern
/// binds are `N004`, as a top-level `fn` of the same name already was. Each
/// program is exactly one error per binding, under the binding's name.
///
/// Before this, the `var` was accepted and the call `abs(3)` ran the prelude's
/// `abs` — the program's closure never ran, and nothing said so.
#[test]
fn a_binding_that_reuses_a_prelude_name_is_refused() {
    for (name, src, refused) in [
        (
            "prelude_var_closure.px",
            "var abs = |n| n * 2\nout(abs(3))\nvar min = |a, b| a + b\nout(min(4, 5))\n",
            &["abs", "min"][..],
        ),
        (
            "prelude_var_value.px",
            "var max = 10\nout(max + 1)\n",
            &["max"],
        ),
        ("prelude_var_constant.px", "var e = 5\nout(e)\n", &["e"]),
        (
            "prelude_fn_param.px",
            "fn grow(sign) { sign + 1 }\nout(grow(1))\n",
            &["sign"],
        ),
        (
            "prelude_closure_param.px",
            "out([1, 2].map(|gcd| gcd * 2))\n",
            &["gcd"],
        ),
        (
            "prelude_for_var.px",
            "for clamp in [1, 2] { out(clamp) }\n",
            &["clamp"],
        ),
        (
            "prelude_pattern_name.px",
            "for (lcm, _rest) in [(1, 2)] { out(lcm) }\nmatch 3 {\n    out => dbg(out)\n}\n",
            &["lcm", "out"],
        ),
        (
            "prelude_punned_field.px",
            "match { dbg: 1 } {\n    { dbg } => out(dbg)\n}\n",
            &["dbg"],
        ),
        // Every kind of prelude name: a collection, a graph helper, a type and
        // `Option`'s variants are as reserved as a numeric helper.
        (
            "prelude_other_kinds.px",
            "var Vec = 1\nvar bfs = 2\nvar Int = 3\nvar Some = 4\nout(Vec + bfs + Int + Some)\n",
            &["Vec", "bfs", "Int", "Some"],
        ),
    ] {
        let (code, stderr) = check_source(name, src);
        assert_eq!(code, 1, "{name}:\n{stderr}");
        for binding in refused {
            assert!(
                stderr.contains(&format!(
                    "error[N004]: `{binding}` is already declared by the prelude"
                )),
                "{name}: `{binding}` is refused:\n{stderr}"
            );
        }
        assert!(
            stderr.contains(&format!("praxis: {} error(s)", refused.len())),
            "{name}: one error per binding, nothing else:\n{stderr}"
        );
    }

    // Not refused: a name the prelude does not declare, one marked unused, a
    // binding that shadows the program's *own* declaration, and a bare `None` in
    // a pattern — which names the variant rather than binding anything.
    for (name, src) in [
        (
            "prelude_near_names.px",
            "var abss = 1\nvar _abs = 2\nout(abss)\n",
        ),
        (
            "prelude_own_fn_shadowed.px",
            "fn twice(n) { n * 2 }\nvar twice = 3\nout(twice)\n",
        ),
        (
            "prelude_variant_pattern.px",
            "var o: Option[Int] = None\nmatch o {\n    Some(x) => out(x),\n    None => out(0),\n}\n",
        ),
    ] {
        let (code, stderr) = check_source(name, src);
        assert_eq!((code, stderr.as_str()), (0, ""), "{name}");
    }

    // A top-level `fn` keeps the report it always had.
    let (code, stderr) = check_source("prelude_fn.px", "fn abs(n) { n }\nout(abs(1))\n");
    assert_eq!(code, 1);
    assert!(
        stderr.contains("error[N004]: `abs` is already declared in this scope"),
        "{stderr}"
    );
}

/// **A record type is writable in an annotation** (handover 34 item 4,
/// ADR-187). The handover's program was twenty-six errors — a `P001` at the
/// `{`, then the lost signature's cascade. It is none now, and it runs: the
/// literal written in the other field order is the same type (ADR-152).
#[test]
fn a_record_type_in_an_annotation_checks_clean_and_runs() {
    let src = "fn f(p: { lo: Int, hi: Int }) -> Bool {\n    p.lo < p.hi\n}\n\
               out(f({ lo: 1, hi: 2 }))\nout(f({ hi: 1, lo: 2 }))\n";
    let (code, stderr) = check_source("record_type_param.px", src);
    assert_eq!((code, stderr.as_str()), (0, ""), "{stderr}");
    let out = Command::new(bin_path())
        .args(["run", "--color", "never", "--debug", "never"])
        .arg(scratch_dir().join("record_type_param.px"))
        .output()
        .expect("failed to run praxis");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "true\nfalse\n");

    // A mistake in a record type is one error, at the mistake, and the rest
    // of the signature still holds.
    let (code, stderr) = check_source(
        "record_type_bad_field.px",
        "fn f(p: { lo: Itn, hi: Int }) -> Int {\n    p.hi\n}\nout(f({ lo: 1, hi: 2 }))\n",
    );
    assert_eq!(code, 1);
    assert!(
        stderr.contains("error[N002]: unknown type `Itn`"),
        "{stderr}"
    );
    assert!(stderr.contains("praxis: 1 error(s)"), "{stderr}");
}
