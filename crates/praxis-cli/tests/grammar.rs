//! Drift gates: the TextMate grammar is checked against the compiler that owns
//! each of its word lists.
//!
//! A grammar's keyword list is a **copy** of the lexer's, and no compiler checks
//! it. Every word added later is a chance for the two to diverge silently, and
//! the divergence fails two ways.
//!
//! The quiet one is a word that stops being coloured. Nobody files it, and no
//! other test catches it.
//!
//! The loud one is worse, because it is not loud until much later: an escape the
//! grammar paints valid that the compiler refuses tells a reader a program
//! compiles when `praxis check` reports on it. That is not a hypothetical. This
//! grammar painted every `\xHH` as a valid template escape while
//! `praxis-input-parser` accepted only `\x20` — §7.2's exact-space — so `\x41`
//! looked correct in the editor and checked as `I030`. Gate 11 exists because of
//! it, and gates 9, 10 and 12 because the same argument covers every other list
//! nothing was sweeping.
//!
//! So the grammar is read **at test time** rather than quoted here — the
//! `design_doc.rs` precedent applied to a second file: a test that quotes a file
//! can drift from it, a test that reads it cannot. The same rule applies to
//! what it is checked *against*. Where there is an `ALL`-swept closed table
//! (`SyntaxKind`'s keywords, `AtomicKind::ALL`, `Constructor::ALL`,
//! `SkipPolicy::ALL`) the gate loops over it; where there is not, the gate runs
//! the compiler's own function — `decode_escape` decodes and `scan_template`
//! scans — rather than restating what it would have said.
//!
//! **One thing here is unfalsifiable, and it is the approximation the fallback
//! layer is allowed:** which identifiers are types. A capitalized name reads as
//! a type to a regex, so an enum variant and `Vec()` are painted as types where
//! the server says `enumMember` and `function`. No gate can close that, because
//! the grammar is not wrong so much as unable to know; the semantic layer
//! corrects it, and the disagreement resolves toward the compiler.
//!
//! **This adds no Node toolchain to CI.** `just ci` is the whole gate (ADR-002)
//! and a second toolchain in it is a cost the project does not pay.

use std::path::PathBuf;

mod common;

use common::bin_path;

/// The VS Code extension's directory.
fn editor_dir() -> PathBuf {
    common::workspace_root().join("editors/vscode")
}

fn read(relative: &str) -> String {
    let path = editor_dir().join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("the extension ships `{}`: {e}", path.display()))
}

fn grammar() -> serde_json::Value {
    serde_json::from_str(&read("syntaxes/praxis.tmLanguage.json"))
        .expect("the grammar is well-formed JSON")
}

fn manifest() -> serde_json::Value {
    serde_json::from_str(&read("package.json")).expect("the manifest is well-formed JSON")
}

/// The `match`/`begin` regex of a named rule in the grammar's repository.
fn rule_pattern(grammar: &serde_json::Value, rule: &str) -> String {
    let entry = &grammar["repository"][rule];
    assert!(
        !entry.is_null(),
        "the grammar has no `{rule}` rule; the gate below cannot check what is not there"
    );
    entry["match"]
        .as_str()
        .or_else(|| entry["begin"].as_str())
        .unwrap_or_else(|| panic!("`{rule}` has neither a `match` nor a `begin`"))
        .to_string()
}

/// The whole alternatives of the first `(a|b|c)` group in `pattern`.
///
/// Exact rather than a substring search, and that is the point: `int` must not
/// be satisfied by the `int` inside `identifier`, and `word` must not be
/// satisfied by a rule that happens to contain the letters. A gate that can be
/// satisfied by an accident is not a gate —
/// `the_alternation_reader_rejects_a_word_that_is_only_a_substring` below is the
/// proof that this one cannot.
fn alternatives(pattern: &str) -> Vec<String> {
    let start = match pattern.find('(') {
        Some(i) => i + 1,
        None => return Vec::new(),
    };
    let end = match pattern[start..].find(')') {
        Some(i) => start + i,
        None => return Vec::new(),
    };
    pattern[start..end]
        .split('|')
        .map(|alt| alt.trim().trim_start_matches("?:").to_string())
        .collect()
}

/// Whether `pattern`'s alternation offers `word` as a whole alternative.
fn offers(pattern: &str, word: &str) -> bool {
    alternatives(pattern).iter().any(|alt| alt == word)
}

/// The alternation reader is exact: a word that is only a **substring** of an
/// alternative is not offered.
///
/// Without this, `offers` could be satisfied by an accident of spelling — `int`
/// by the `int` inside `identifier`, `word` by any rule containing the letters —
/// and the four gates below would pass while the grammar was missing entries.
#[test]
fn the_alternation_reader_rejects_a_word_that_is_only_a_substring() {
    let pattern = r"\b(int|uint|identifier|word)\b";
    assert!(offers(pattern, "int"));
    assert!(offers(pattern, "identifier"));
    assert!(!offers(pattern, "ident"), "a prefix is not an alternative");
    assert!(!offers(pattern, "or"), "an infix is not an alternative");
    assert!(!offers(pattern, "rest"), "an absent word is absent");
}

/// …and the gates read the real patterns, which really do contain every entry —
/// so a gate that passes is passing on the grammar and not on an empty list.
#[test]
fn the_grammar_patterns_are_alternations_the_reader_can_see() {
    let grammar = grammar();
    for (rule, expected_at_least) in [("keywords", 17), ("capture-type", 10), ("parser-call", 14)] {
        let alts = alternatives(&rule_pattern(&grammar, rule));
        assert!(
            alts.len() >= expected_at_least,
            "`{rule}` reads as {} alternatives, expected at least {expected_at_least}: {alts:?}",
            alts.len()
        );
    }
}

/// **Gate 1.** Every keyword in `SyntaxKind`'s table appears in the grammar's
/// keyword pattern.
///
/// The source list is swept out of the kind space rather than written down
/// twice — a keyword added to `keyword_text` joins it by construction, and this
/// gate then requires the grammar to learn it too.
#[test]
fn every_keyword_is_in_the_grammars_keyword_pattern() {
    let grammar = grammar();
    let pattern = rule_pattern(&grammar, "keywords");
    let keywords = praxis_syntax::SyntaxKind::all_keyword_texts();
    assert!(
        keywords.len() >= 17,
        "the sweep found only {} keywords, which means it is not sweeping",
        keywords.len()
    );
    for keyword in keywords {
        assert!(
            offers(&pattern, keyword),
            "`{keyword}` is a Praxis keyword and the grammar's keyword pattern does not \
             offer it — a word that quietly stops being coloured is the failure this \
             gate exists for.\npattern: {pattern}"
        );
    }
}

/// **Gate 2.** Every capture-type atomic appears in the capture-type pattern.
#[test]
fn every_atomic_is_in_the_grammars_capture_type_pattern() {
    let grammar = grammar();
    let pattern = rule_pattern(&grammar, "capture-type");
    for atomic in praxis_input_parser::AtomicKind::ALL {
        assert!(
            offers(&pattern, atomic.keyword()),
            "`{}` is a capture-type atomic and the capture-type pattern does not offer it\npattern: {pattern}",
            atomic.keyword()
        );
    }
}

/// **Gate 3.** Every parser constructor appears in the constructor pattern.
#[test]
fn every_constructor_is_in_the_grammars_constructor_pattern() {
    let grammar = grammar();
    let pattern = rule_pattern(&grammar, "parser-call");
    for ctor in praxis_input_parser::Constructor::ALL {
        assert!(
            offers(&pattern, ctor.keyword()),
            "`{}` is a parser constructor and the constructor pattern does not offer it\npattern: {pattern}",
            ctor.keyword()
        );
    }
}

/// **Gate 4 — the two highlighting layers agree, enforced instead of documented.**
///
/// Every custom semantic token type in the server's legend has a
/// `semanticTokenScopes` entry, **and** that entry's scope is one the grammar
/// also emits. Without the second half the two layers would still be free to
/// paint the same construct two different colours, and the token would change
/// colour as the server attached.
#[test]
fn every_custom_semantic_token_maps_to_a_scope_the_grammar_emits() {
    let manifest = manifest();
    let grammar_text = read("syntaxes/praxis.tmLanguage.json");

    let mapping = manifest["contributes"]["semanticTokenScopes"]
        .as_array()
        .expect("the manifest contributes semanticTokenScopes");
    let praxis = mapping
        .iter()
        .find(|entry| entry["language"] == "praxis")
        .expect("a mapping for the `praxis` language");
    let scopes = praxis["scopes"]
        .as_object()
        .expect("the mapping is an object of token type → scopes");

    for token_type in praxis_lsp::semantic::CUSTOM_TOKEN_TYPES {
        let entry = scopes.get(*token_type).unwrap_or_else(|| {
            panic!(
                "the server's legend has the custom token type `{token_type}` and the \
                 extension maps no scope onto it: a theme would colour it as nothing, \
                 which the two layers must never do"
            )
        });
        let list = entry
            .as_array()
            .unwrap_or_else(|| panic!("`{token_type}`'s mapping must be an array of scopes"));
        assert!(
            !list.is_empty(),
            "`{token_type}` maps to an empty scope list"
        );
        for scope in list {
            let scope = scope.as_str().expect("a scope is a string");
            assert!(
                grammar_text.contains(scope),
                "`{token_type}` maps to `{scope}`, which the grammar never emits — the two \
                 layers would paint the same construct differently and the colour would \
                 change as the server attached"
            );
        }
    }
}

/// The legend's four custom types are the four parser classes, so gate 4 above
/// is checking the right set rather than an empty one.
#[test]
fn the_custom_token_types_are_the_four_parser_classes() {
    assert_eq!(
        praxis_lsp::semantic::CUSTOM_TOKEN_TYPES,
        &[
            "parserConstructor",
            "parserTemplateText",
            "parserCaptureName",
            "parserCaptureType",
        ]
    );
    for name in praxis_lsp::semantic::CUSTOM_TOKEN_TYPES {
        assert!(
            praxis_lsp::semantic::TOKEN_TYPES.contains(name),
            "`{name}` must also be in the advertised legend"
        );
    }
}

/// **The extension invokes subcommands the CLI actually has.**
///
/// The extension's commands run the local Praxis binary, and the way that
/// breaks silently is the CLI renaming a subcommand or a flag. `argv.ts` is
/// read as text — no Node toolchain — and every literal it names is checked
/// against `praxis --help`'s own surface.
#[test]
fn the_extensions_argv_names_only_subcommands_the_cli_has() {
    let argv_ts = read("src/argv.ts");
    let cli_help = String::from_utf8(
        std::process::Command::new(bin_path())
            .arg("--help")
            .output()
            .expect("the binary runs")
            .stdout,
    )
    .expect("help is UTF-8");

    // The subcommands the extension's type declares.
    for subcommand in ["run", "check", "lsp"] {
        assert!(
            argv_ts.contains(&format!("\"{subcommand}\"")),
            "`argv.ts` should name the `{subcommand}` subcommand"
        );
        assert!(
            cli_help.contains(subcommand),
            "`argv.ts` invokes `praxis {subcommand}`, which `praxis --help` does not list"
        );
    }

    // …and the one flag it passes.
    assert!(
        argv_ts.contains("\"--input\""),
        "`argv.ts` passes `--input`"
    );
    let run_help = String::from_utf8(
        std::process::Command::new(bin_path())
            .args(["run", "--help"])
            .output()
            .expect("the binary runs")
            .stdout,
    )
    .expect("help is UTF-8");
    assert!(
        run_help.contains("--input"),
        "`argv.ts` passes `--input` to `praxis run`, which does not take it"
    );
}

/// The extension declares its three commands, and the language it contributes
/// is the one the server's document selector answers for.
#[test]
fn the_extension_contributes_its_commands_and_the_px_language() {
    let manifest = manifest();
    let commands: Vec<&str> = manifest["contributes"]["commands"]
        .as_array()
        .expect("commands")
        .iter()
        .map(|c| c["command"].as_str().expect("a command id"))
        .collect();
    assert_eq!(
        commands,
        vec!["praxis.runFile", "praxis.checkFile", "praxis.restartServer"],
        "the extension contributes exactly the commands the CLI can serve"
    );

    let languages = manifest["contributes"]["languages"]
        .as_array()
        .expect("languages");
    let praxis = languages
        .iter()
        .find(|l| l["id"] == "praxis")
        .expect("the `praxis` language");
    let extensions: Vec<&str> = praxis["extensions"]
        .as_array()
        .expect("extensions")
        .iter()
        .map(|e| e.as_str().expect("a string"))
        .collect();
    assert_eq!(extensions, vec![".px"]);

    let grammars = manifest["contributes"]["grammars"]
        .as_array()
        .expect("grammars");
    assert_eq!(grammars[0]["scopeName"], "source.praxis");
    assert_eq!(
        grammars[0]["path"], "./syntaxes/praxis.tmLanguage.json",
        "the grammar the gates above read is the one the extension ships"
    );
}

/// **Gate 6.** The `:bp` breakpoint marker is coloured, and by a rule of
/// its own.
///
/// It is not in `SyntaxKind`'s keyword table — `bp` is an ordinary identifier
/// and the marker is decided by adjacency at a statement's end, exactly as
/// `min=` is — so Gate 1's sweep cannot reach it. This is the same shape of
/// check applied to the one word that sweep will never see: a marker that
/// quietly stops being coloured is a marker a reader stops noticing in a diff,
/// which is precisely the thing you must notice before committing it.
#[test]
fn the_breakpoint_marker_has_a_rule_of_its_own() {
    let grammar = grammar();
    let pattern = rule_pattern(&grammar, "breakpoint-marker");
    assert!(
        pattern.contains(":bp"),
        "the marker's rule must spell the marker: {pattern}"
    );
    // …and the rule is actually reached: a repository entry no `patterns` entry
    // includes is a rule the renderer never runs.
    let included = grammar["patterns"]
        .as_array()
        .expect("the grammar's top-level patterns are a list")
        .iter()
        .any(|p| p["include"].as_str() == Some("#breakpoint-marker"));
    assert!(included, "the rule is in the repository but never included");
}

/// **Gate 7.** The extension's version tracks the compiler's minor.
///
/// The extension is a launcher for a *particular* toolchain: everything the
/// editor knows arrives from `praxis lsp`, so an extension a user installs from
/// the Marketplace has to speak to the compiler `cargo install praxis-cli` gives
/// them. `0.2.x` of the extension therefore belongs to `0.2.x` of the workspace.
///
/// Nothing else notices when they part. The extension is not in the cargo
/// workspace, `just ci` builds no TypeScript, and the number is one nobody reads
/// until it is on a registry that never reissues it — which is exactly how this
/// manifest sat at `0.1.0` through a `0.2.0` release.
///
/// **The patch is deliberately free.** An extension-only fix — a wrong message,
/// a bad default — ships as `0.2.1` without republishing fifteen crates to move
/// a number nothing in them changed.
#[test]
fn the_extensions_version_tracks_the_compilers_minor() {
    let manifest = manifest();
    let extension = manifest["version"]
        .as_str()
        .expect("the manifest carries a version");
    let compiler = env!("CARGO_PKG_VERSION");

    let minor = |v: &str| {
        let mut parts = v.split('.');
        let major = parts.next().unwrap_or_default().to_string();
        let minor = parts.next().unwrap_or_default().to_string();
        (major, minor)
    };

    assert_eq!(
        minor(extension),
        minor(compiler),
        "the extension is {extension} and the compiler is {compiler}; the extension's \
         major.minor tracks the compiler's, because it is a launcher for this toolchain \
         and a user installs the two together. Set `editors/vscode/package.json`'s \
         version, and its `package-lock.json`'s, to {compiler}. The patch is free — \
         an extension-only fix may move it alone."
    );
}

/// …and the lockfile carries the same number, because `npm` writes it there too
/// and a `.vsix` is packaged from a tree `npm ci` installed.
#[test]
fn the_extensions_lockfile_agrees_with_its_manifest() {
    let manifest = manifest();
    let lock: serde_json::Value =
        serde_json::from_str(&read("package-lock.json")).expect("the lockfile is well-formed JSON");

    assert_eq!(
        lock["version"], manifest["version"],
        "`package-lock.json`'s version is stale; `npm install --package-lock-only` in \
         editors/vscode rewrites it"
    );
    assert_eq!(
        lock["packages"][""]["version"], manifest["version"],
        "the lockfile's root package version is stale; \
         `npm install --package-lock-only` in editors/vscode rewrites it"
    );
}

// ---------------------------------------------------------------------------
// Gates 9–12: the word lists that are *not* closed tables.
//
// Gates 1–3 sweep `SyntaxKind`, `AtomicKind` and `Constructor`, and everything
// they cover is safe. Four other lists in this grammar are copies of the
// compiler's that nothing checked — the skip policies, `grid`'s bare flag, and
// the two escape tables — and the failure they produce is worse than an
// uncoloured word: an escape the grammar paints valid tells a reader a program
// compiles when the compiler refuses it. That is not hypothetical. This
// grammar painted every `\xHH` as a valid template escape while
// `praxis-input-parser` accepted only `\x20`, so `\x41` looked correct and
// checked as `I030`.
//
// So these gates ask the compiler rather than restating it: the scanner scans,
// `decode_escape` decodes, and `from_keyword` parses.
// ---------------------------------------------------------------------------

/// The characters in a `[...]` class of a grammar pattern, with the class's
/// own backslash escaping undone. `"\\\\[nrt0\\\\\"`{}]"` reads as
/// `n r t 0 \ " ` { }`.
fn class_members(pattern: &str) -> Vec<char> {
    let start = pattern
        .find('[')
        .expect("the pattern has a character class")
        + 1;
    let end = start
        + pattern[start..]
            .find(']')
            .expect("the character class closes");
    let mut out = Vec::new();
    let mut chars = pattern[start..end].chars();
    while let Some(c) = chars.next() {
        // Inside a JSON-encoded regex a class member is written `\\` for one
        // backslash; both layers of escaping are already gone by the time
        // serde_json has parsed the file, leaving a regex-level `\x`.
        if c == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The escape characters a literal rule offers, read from the sub-rule that
/// paints `constant.character.escape.praxis` inside it.
///
/// Found by scope rather than by position: `strings` also carries an
/// interpolation rule and an `invalid.illegal.escape` fallback, and an index
/// into that list is a gate that silently starts reading a different rule the
/// day one is inserted.
fn escape_class(grammar: &serde_json::Value, rule: &str) -> Vec<char> {
    let entry = &grammar["repository"][rule];
    let nested = entry["patterns"]
        .as_array()
        .unwrap_or_else(|| panic!("`{rule}` has nested patterns"));
    let escape = nested
        .iter()
        .find(|p| p["name"].as_str() == Some("constant.character.escape.praxis"))
        .unwrap_or_else(|| panic!("`{rule}` paints its escapes"));
    class_members(escape["match"].as_str().expect("the escape rule matches"))
}

/// **Gate 9.** The text literal's escape table is `decode_escape`'s, plus the
/// backtick.
///
/// `is_valid_escape` in `crates/praxis-parser/src/lex.rs` is
/// `decode_escape(c).is_some() || c == '`'`, so the domain is swept here rather
/// than listed. Both directions: an escape the lexer takes must be coloured,
/// and an escape it refuses must not be — `\x41` painted as valid is a program
/// a reader believes compiles.
#[test]
fn the_text_literals_escape_class_is_the_lexers() {
    let grammar = grammar();
    let offered: std::collections::BTreeSet<char> =
        escape_class(&grammar, "strings").into_iter().collect();

    let accepted: std::collections::BTreeSet<char> = (0u8..128)
        .map(char::from)
        .filter(|c| praxis_syntax::literal::decode_escape(*c).is_some() || *c == '`')
        .collect();

    assert_eq!(
        offered, accepted,
        "the grammar's text-literal escape class and the lexer's table disagree; \
         an escape the grammar paints and the lexer refuses tells a reader a program \
         compiles when `praxis check` reports T005"
    );
}

/// **Gate 10.** The character literal's table is the text literal's plus `'`.
#[test]
fn the_char_literals_escape_class_is_the_text_literals_plus_the_quote() {
    let grammar = grammar();
    let text: std::collections::BTreeSet<char> =
        escape_class(&grammar, "strings").into_iter().collect();
    let chars: std::collections::BTreeSet<char> =
        escape_class(&grammar, "chars").into_iter().collect();

    let mut expected = text.clone();
    expected.insert('\'');
    assert_eq!(
        chars, expected,
        "`is_valid_char_escape` is the text literal's set plus `\\'`, and is defined in \
         terms of it rather than listed again (ADR-141) — the grammar's two classes \
         must stand in the same relation"
    );
}

/// **Gate 11.** Every escape the template rule paints is one `scan_template`
/// accepts, and every near miss it refuses is one the rule leaves alone.
///
/// The scanner is *run*, not quoted. `\x20` is the only hex escape the language
/// has — §7.2's exact-space — and a two-hex-digit class in the grammar made
/// `\x41` look like an escape in a program that reports `I030`.
#[test]
fn the_template_escapes_are_the_ones_the_scanner_accepts() {
    let grammar = grammar();
    let pattern = rule_pattern(&grammar, "template-escape");

    // The grammar's own alternation, as the escape text each branch paints.
    // `s[*+]` is two escapes and the trailing class is one each.
    let mut offered: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for alt in alternatives(&pattern) {
        match alt.as_str() {
            "s[*+]" => {
                offered.insert("s*".into());
                offered.insert("s+".into());
            }
            other if other.starts_with('[') => {
                for c in class_members(other) {
                    offered.insert(c.to_string());
                }
            }
            other => {
                offered.insert(other.to_string());
            }
        }
    }
    assert!(
        offered.len() >= 5,
        "the template-escape rule reads as {offered:?}, which is not an alternation this \
         gate can see"
    );

    // Whether the scanner takes `\<seq>` as an escape, asked of the scanner.
    let accepted = |seq: &str| praxis_input_parser::scan_template(&format!("a\\{seq}b")).is_ok();

    for seq in &offered {
        assert!(
            accepted(seq),
            "the grammar paints `\\{seq}` as a valid template escape and `scan_template` \
             refuses it — a reader is told a program compiles when it reports I030"
        );
    }

    // The other direction: every escape the scanner takes is one the grammar
    // paints, so an escape added to the language and not to the grammar —
    // ADR-171's `\{` and `\}` were the last — shows as an error-coloured
    // backslash in an editor for a program that compiles.
    for seq in ["n", "t", "`", "\\", "x20", "s*", "s+", "{", "}"] {
        assert!(accepted(seq), "`scan_template` refuses `\\{seq}`");
        assert!(
            offered.contains(seq),
            "`scan_template` accepts `\\{seq}` and the grammar does not paint it"
        );
    }

    // …and the near misses that a wider pattern would wrongly have claimed.
    // Every `\xHH` other than `\x20`, and the escapes the *text* literal has
    // that a template does not.
    for seq in ["x00", "x41", "xff", "x2A", "r", "0", "\"", "s"] {
        assert!(
            !accepted(seq),
            "`scan_template` accepts `\\{seq}`; this gate's expectations are stale"
        );
        assert!(
            !offered.contains(seq),
            "the grammar offers `\\{seq}` and `scan_template` refuses it"
        );
    }
}

/// **Gate 12.** The parser flags are every `skip:` policy and every
/// constructor's bare flag, and nothing else.
///
/// `SkipPolicy` has no inverse of `from_keyword`, so the sweep runs the other
/// way: every word the grammar offers must parse as a policy or be a
/// constructor's `flag_arg`, and the policies those words parse to must cover
/// `SkipPolicy::ALL`. A policy added to the language and not to the grammar
/// fails the cover; a word in the grammar that is not one fails the first half.
#[test]
fn the_parser_flags_are_the_skip_policies_and_the_constructor_flags() {
    use praxis_input_parser::{Constructor, SkipPolicy};

    let grammar = grammar();
    let offered = alternatives(&rule_pattern(&grammar, "parser-flags"));
    assert!(
        offered.len() >= 4,
        "the parser-flags rule reads as {offered:?}, which is not an alternation"
    );

    let flags: Vec<&'static str> = Constructor::ALL
        .iter()
        .filter_map(|c| c.flag_arg())
        .collect();
    assert!(!flags.is_empty(), "some constructor takes a bare flag");

    let mut covered: Vec<SkipPolicy> = Vec::new();
    for word in &offered {
        match SkipPolicy::from_keyword(word) {
            Some(policy) => covered.push(policy),
            None => assert!(
                flags.contains(&word.as_str()),
                "the grammar colours `{word}` as a parser flag, and it is neither a \
                 `skip:` policy nor any constructor's bare flag"
            ),
        }
    }

    for policy in SkipPolicy::ALL {
        assert!(
            covered.contains(policy),
            "`{policy:?}` is a `skip:` policy the grammar's flag pattern does not offer: \
             {offered:?}"
        );
    }
    for flag in flags {
        assert!(
            offered.iter().any(|w| w == flag),
            "`{flag}` is a constructor's bare flag and the grammar's flag pattern does \
             not offer it: {offered:?}"
        );
    }
}

/// The prose a user installs from: the two READMEs a user reads first, the
/// extension's developer notes, and every chapter of the book.
fn prose() -> Vec<PathBuf> {
    let root = common::workspace_root();
    let mut files = vec![
        root.join("README.md"),
        root.join("editors/vscode/README.md"),
        root.join("editors/vscode/DEVELOPING.md"),
    ];
    let book = root.join("docs/book/src");
    let mut stack = vec![book];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("the book's source is readable") {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
                files.push(path);
            }
        }
    }
    files
}

/// **Gate 13.** Every extension id the documentation advertises is this
/// manifest's.
///
/// `publisher.name` is the extension's permanent identity: the Marketplace
/// rejects an upload whose publisher does not exist, and a reader who runs
/// `code --install-extension <wrong id>` gets a refusal that looks like the
/// extension not existing. The two are written in different places — the
/// manifest, and half a dozen sentences and URLs across the book and the
/// READMEs — and nothing connected them, so this manifest said `praxis-lang`
/// while the account that owns the publisher is `tljubej`, and every install
/// line in the book named a publisher there was none of.
///
/// The id is read from the manifest and the prose is searched for the three
/// shapes it appears in, rather than the id being spelled here: a gate that
/// quotes the answer drifts with it.
#[test]
fn the_docs_advertise_the_extension_id_the_manifest_carries() {
    let manifest = manifest();
    let publisher = manifest["publisher"].as_str().expect("a publisher");
    let name = manifest["name"].as_str().expect("a name");
    let id = format!("{publisher}.{name}");

    let files = prose();

    // The three shapes an id is written in, and how much of what follows the
    // marker is the id.
    let checks: [(&str, String); 3] = [
        ("itemName=", id.clone()),
        ("open-vsx.org/extension/", format!("{publisher}/{name}")),
        ("--install-extension ", id.clone()),
    ];

    let mut seen = 0usize;
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        for (marker, expected) in &checks {
            for (offset, _) in text.match_indices(marker) {
                let rest = &text[offset + marker.len()..];
                let argument: String = rest
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != ')' && *c != '`')
                    .collect();
                // `--install-extension` also takes a path to a local `.vsix`,
                // which is a file and not an id.
                if marker == &"--install-extension "
                    && (argument.contains('/') || argument.ends_with(".vsix"))
                {
                    continue;
                }
                seen += 1;
                assert_eq!(
                    &argument,
                    expected,
                    "{} advertises `{marker}{argument}`, and the manifest's identity is \
                     `{id}` — a reader who runs that gets a refusal that reads like the \
                     extension not existing",
                    path.display()
                );
            }
        }
    }

    assert!(
        seen >= 6,
        "the gate found only {seen} advertised ids, which means it is not finding them; \
         the book and the READMEs each name the extension more than once"
    );
}

/// The `X.Y.Z` at the start of `text`, if it starts with one: three runs of
/// digits joined by two dots, and no fourth.
fn leading_version(text: &str) -> Option<&str> {
    let mut end = 0;
    for part in 0..3 {
        if part > 0 {
            if !text[end..].starts_with('.') {
                return None;
            }
            end += 1;
        }
        let digits = text[end..].bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        end += digits;
    }
    // The digits ran out, so only a fourth part can disqualify it: `0.3.0.1` is
    // not `0.3.0` followed by `.1`.
    let fourth = text[end..]
        .strip_prefix('.')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    (!fourth).then(|| &text[..end])
}

/// The version reader takes exactly a three-part version and nothing longer.
#[test]
fn the_version_reader_takes_three_parts_and_no_more() {
    assert_eq!(leading_version("0.3.0\n"), Some("0.3.0"));
    assert_eq!(leading_version("12.40.7.vsix"), Some("12.40.7"));
    assert_eq!(leading_version("0.3.0`"), Some("0.3.0"));
    assert_eq!(leading_version("0.3"), None, "two parts are not a version");
    assert_eq!(
        leading_version("0.3.x"),
        None,
        "a wildcard is not a version"
    );
    assert_eq!(
        leading_version("0.3.0.1"),
        None,
        "four parts are not a version"
    );
    assert_eq!(leading_version("v0.3.0"), None);
}

/// **Gate 14.** Every release number the documentation prints is this
/// release's.
///
/// `scripts/set-version.sh` moves the sixteen versions in `Cargo.toml` and
/// nothing else, and the prose carries the number too: the install chapter's
/// `praxis --version` transcript, the `.vsix` a local install names, and the
/// "`X.Y.x` of the extension is for `X.Y.x` of the toolchain" sentences. At
/// `0.3.0` every one of them still said `0.2`, a release behind. A test catches
/// what a rewrite in the script would, and also a number typed by hand.
///
/// Three shapes, each against the number it is a copy of: `praxis X.Y.Z` is the
/// compiler's `--version`; `praxis-X.Y.Z.vsix` is the extension's own version,
/// whose patch is free; and `X.Y.x` names a minor, which the two share.
#[test]
fn the_docs_print_the_version_this_release_carries() {
    let compiler = env!("CARGO_PKG_VERSION");
    let manifest = manifest();
    let extension = manifest["version"]
        .as_str()
        .expect("the manifest carries a version");
    let minor = compiler
        .rsplit_once('.')
        .map(|(minor, _)| format!("{minor}.x"))
        .expect("a three-part version");

    let mut seen = 0usize;
    for path in prose() {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut check = |shape: &str, found: &str, expected: &str| {
            seen += 1;
            assert_eq!(
                found,
                expected,
                "{} prints the {shape} `{found}`, and this release is `{expected}`; \
                 `scripts/set-version.sh` does not move the docs, so set it by hand",
                path.display()
            );
        };

        for (offset, _) in text.match_indices("praxis ") {
            if let Some(found) = leading_version(&text[offset + "praxis ".len()..]) {
                check("compiler version", found, compiler);
            }
        }
        for (offset, _) in text.match_indices("praxis-") {
            let rest = &text[offset + "praxis-".len()..];
            if let Some(found) = leading_version(rest)
                && rest[found.len()..].starts_with(".vsix")
            {
                check("extension package", found, extension);
            }
        }
        // `0.3.x` of the extension, or of the toolchain: two parts and a
        // wildcard, then (past an optional backtick) ` of the `.
        for (offset, _) in text.match_indices(".x") {
            let before = &text[..offset];
            let start = before
                .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
                .map_or(0, |i| i + 1);
            let found = &text[start..offset + ".x".len()];
            let after = text[offset + ".x".len()..].trim_start_matches('`');
            if found.split('.').count() == 3
                && found.split('.').take(2).all(|p| !p.is_empty())
                && after.starts_with(" of the ")
            {
                check("minor", found, &minor);
            }
        }
    }

    assert!(
        seen >= 5,
        "the gate found only {seen} version strings, which means it is not finding them; \
         the install chapter alone prints three"
    );
}
