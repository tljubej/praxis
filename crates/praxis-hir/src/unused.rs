//! `N011`: a binding nothing reads (§15.2, ADR-167).
//!
//! # The rule
//!
//! A **binding** is what ADR-125 says it is — a `var`, a function or closure
//! parameter, a `for` variable, or a name a pattern introduces. A `fn`, a
//! `struct`, an `enum` and a variant are declarations and are never warned
//! about (`N010`'s line: a declaration is not a binding).
//!
//! It is **unused** when nothing reads it. Every expression that names it reads
//! it — inside a closure, in an interpolation hole, as a receiver, in a `:bp`
//! condition — and so does writing *through* it (`v[i] = x`, `p.f = x`), which
//! changes something the program can see. What does not count is writing the
//! **name**: `x = …`, `x += …` and `x min= …` are the references in
//! [`Analysis::writes`], and a binding whose only references are those is
//! *assigned and never read*. Each binding is judged by its own symbol, so a
//! shadowed name is two bindings, and dead code still reads — there is no
//! reachability analysis.
//!
//! # How it is silenced
//!
//! By naming, and only by naming: there is no switch. `_` already discards in
//! every binding position, and a name that begins with `_` is a binding the
//! program may read and is never warned about — for a parameter a signature must
//! have, or a value kept only to be seen in the debugger.
//!
//! # Not while the file has errors
//!
//! A parse error can swallow the very expression that reads a binding, so a
//! file with an error under-counts reads, and the warning would be wrong exactly
//! when the file is half-edited. [`unused_bindings`] answers nothing until there
//! are no errors, from the parser or from analysis.

use praxis_source::{DiagCode, Diagnostic, FileId, FileSpan, Severity, Span};
use praxis_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};
use rowan::{NodeOrToken, TextRange, TextSize};

use crate::Analysis;
use crate::symbol::SymbolKind;

/// The `N011` warnings for `analysis`, built from `root` — none at all if
/// `earlier` (the parser's diagnostics) or the analysis holds an error.
///
/// One function for every front end — `praxis check` and the editor through
/// the query layer, `praxis run` through its own pipeline — so the rule above,
/// the error gate included, is stated once.
#[must_use]
pub fn unused_bindings(
    file: FileId,
    root: &SyntaxNode,
    analysis: &Analysis,
    earlier: &[Diagnostic],
) -> Vec<Diagnostic> {
    if earlier
        .iter()
        .chain(&analysis.diagnostics)
        .any(Diagnostic::is_error)
    {
        return Vec::new();
    }
    let read: std::collections::HashSet<_> = analysis
        .refs
        .iter()
        .filter(|(range, _)| !analysis.writes.contains(range))
        .map(|(_, r)| r.symbol)
        .collect();
    let mut out = Vec::new();
    for symbol in analysis.names.all() {
        if !matches!(symbol.kind, SymbolKind::Var | SymbolKind::Param)
            || symbol.name.starts_with('_')
            || read.contains(&symbol.id)
        {
            continue;
        }
        let Some(decl) = symbol.decl else {
            continue;
        };
        // A bare name in a pattern is a binding *or* a payload-less variant,
        // and resolution binds it either way; the scrutinee's type decides,
        // and inference gave the name that type. `None => 0` names a variant
        // and binds nothing — `pattern.rs` reads it so, and so does this.
        if names_its_own_variant(analysis, symbol) {
            continue;
        }
        let range = TextRange::new(
            TextSize::from(decl.span.start().to_u32()),
            TextSize::from(decl.span.end().to_u32()),
        );
        let Some(token) = root.covering_element(range).into_token() else {
            continue;
        };
        out.push(warning(file, &token, &symbol.name, symbol.reassigned));
    }
    praxis_source::diagnostic::sort_by_position(&mut out);
    out
}

/// Whether `symbol` — a bare pattern name — is really a payload-less variant of
/// the enum it was matched against: its type is an enum with a variant of its
/// name. The same question `PatternBuilder::build` asks of the scrutinee.
fn names_its_own_variant(analysis: &Analysis, symbol: &crate::Symbol) -> bool {
    let Some(scheme) = &symbol.scheme else {
        return false;
    };
    let ty = analysis.db.follow(scheme.body());
    match analysis.db.data(ty) {
        praxis_typeck::TypeData::Enum { def, .. } => {
            analysis.db.enum_def(*def).variant(&symbol.name).is_some()
        }
        _ => false,
    }
}

/// The warning for the binding declared at `token`, with the fix its position
/// takes.
fn warning(file: FileId, token: &SyntaxToken, name: &str, written: bool) -> Diagnostic {
    let at = |range: TextRange| {
        FileSpan::new(
            file,
            Span::new(u32::from(range.start()), u32::from(range.end())),
        )
    };
    let message = if written {
        format!("`{name}` is assigned but never read")
    } else {
        format!("`{name}` is never read")
    };
    let diagnostic = Diagnostic::new(
        Severity::Warning,
        DiagCode::UnusedBinding,
        message,
        at(token.text_range()),
    );
    // A binding that is also assigned is renamed in every assignment too, and a
    // fix is one edit, so it gets the advice and not the edit.
    if written {
        return diagnostic.with_help(
            at(token.text_range()),
            format!("rename it and its assignments to `_{name}`, or remove them"),
        );
    }
    match token.parent().map(|p| p.kind()) {
        // `var x = …` and `fn f(x)`: the binder is the statement's or the
        // parameter's own token. A name keeps the place readable.
        Some(SyntaxKind::VAR_STMT | SyntaxKind::PARAM) => diagnostic.with_suggestion(
            at(token.text_range()),
            format!("_{name}"),
            format!("if it is meant to be unused, name it `_{name}`"),
        ),
        // A pattern — a match arm, a `for`, a closure parameter, a destructuring
        // — discards with `_`.
        Some(SyntaxKind::PATTERN) => diagnostic.with_suggestion(
            at(token.text_range()),
            "_",
            "if the value is not needed, match it with `_`",
        ),
        // `P { x, y }`: a punned field is its own binder, and a record pattern
        // need not name every field.
        Some(SyntaxKind::PATTERN_FIELD) => match token.parent().and_then(|f| field_removal(&f)) {
            Some(range) => diagnostic.with_suggestion(
                at(range),
                "",
                format!("if the field is not needed, leave `{name}` out of the pattern"),
            ),
            None => diagnostic,
        },
        _ => diagnostic,
    }
}

/// The text to delete to drop `field` from its record pattern: the field and
/// the comma that separates it from a neighbour — the one before it, else the
/// one after — or, for the only field, everything between the braces.
fn field_removal(field: &SyntaxNode) -> Option<TextRange> {
    let meaningful = |e: &NodeOrToken<SyntaxNode, SyntaxToken>| !e.kind().is_trivia();
    let mut before = field
        .siblings_with_tokens(rowan::Direction::Prev)
        .skip(1)
        .filter(meaningful);
    let mut after = field
        .siblings_with_tokens(rowan::Direction::Next)
        .skip(1)
        .filter(meaningful);
    let (prev, next) = (before.next()?, after.next()?);
    if prev.kind() == SyntaxKind::COMMA {
        return Some(TextRange::new(
            prev.text_range().start(),
            field.text_range().end(),
        ));
    }
    if next.kind() == SyntaxKind::COMMA {
        let following = after.next()?;
        return Some(TextRange::new(
            field.text_range().start(),
            following.text_range().start(),
        ));
    }
    // The only field: `P { y }` becomes `P {}`, which names no field.
    Some(TextRange::new(
        prev.text_range().end(),
        next.text_range().start(),
    ))
}
