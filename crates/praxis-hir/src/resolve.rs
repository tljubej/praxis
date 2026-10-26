//! Name resolution: walk the typed syntax tree, build the scope tree, mint a
//! [`SymbolId`] per declaration, and resolve every name reference to its symbol
//! (§13.3).
//!
//! Shadowing (§4.2/§5.3): a `var` declaration's *initializer* is resolved in the
//! preceding environment, and only then does the new symbol enter scope. So
//! `var a = a + 1` resolves the right-hand `a` to the *previous* binding, then
//! introduces the new one. Each shadowing declaration gets a fresh
//! [`SymbolId`].
//!
//! This module does NOT infer types — it only resolves names and produces the
//! symbol table + reference map that inference consumes. Type annotations are
//! validated for *known-ness* (`N002`) but not checked against use.
//!
//! **Two-pass:** resolution runs in two phases so that top-level type names
//! (`struct`/`enum`/`fn`) are visible *before* any type annotation is checked.
//! Pass 1 (`register_top_level`) seeds all top-level names; pass 2
//! (`resolve_top_stmt`) resolves bodies and annotations. Type names are found
//! by scope lookup, so a user `struct`/`enum` registers the same way a builtin
//! does.

use std::collections::{HashMap, HashSet};

use praxis_ast::{
    ArgList, AssignStmt, AstNode, BinExpr, BlockExpr, BreakExpr, CallExpr, ContinueExpr,
    ElseBranch, EnumItem, Expr, ExprStmt, FieldExpr, FnItem, ForExpr, IfExpr, LoopExpr, Param,
    ParamList, PlaceAssignStmt, RecordLitExpr, ReturnExpr, SourceFile, StructItem, VarStmt,
    WhileExpr,
};
use praxis_source::{Diagnostic, FileId, FileSpan, Span};
use praxis_syntax::{SyntaxKind, span_bridge::range_to_span};
use rowan::{NodeOrToken, TextRange};

use crate::diagnostics::{
    duplicate_declaration, function_reads_outer_binding, name_is_not_a_type, nested_declaration,
    nested_function, prelude_name_rebound, unknown_type, unresolved_name,
};
use crate::name_table::NameTable;
use crate::scope::{ScopeId, ScopeTree};
use crate::symbol::{Symbol, SymbolId, SymbolKind};

/// A name reference resolved at a source range. Inference later attaches the
/// inferred type to each.
#[derive(Clone, Debug)]
pub struct NameRef {
    pub symbol: SymbolId,
    pub range: TextRange,
}

/// The scope id active when a name reference was resolved. Needed by inference
/// to know the binding level at which to instantiate the symbol's scheme.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedRef {
    pub symbol: SymbolId,
    pub scope: ScopeId,
    pub range: TextRange,
}

/// The result of name resolution: the symbol table, the scope tree, the resolved
/// references, and any `N0xx` diagnostics. Type inference consumes and extends
/// this.
#[derive(Clone, Debug, Default)]
pub struct NameResolution {
    pub names: NameTable,
    pub scopes: ScopeTree,
    /// Each name *reference*, keyed by its source range. A reference that failed
    /// to resolve is simply absent (its diagnostic is in `diagnostics`).
    pub refs: HashMap<TextRange, ResolvedRef>,
    /// Each *declaration* site, keyed by the name token's source range → the
    /// [`SymbolId`] it mints. This lets inference attach the inferred scheme to
    /// the exact symbol even when the same name is shadowed (where a scope lookup
    /// would resolve to the wrong/latest binding).
    pub decls: HashMap<TextRange, SymbolId>,
    /// Each name written in *type position*, keyed by its source range → the
    /// type symbol it resolved to. Kept apart from [`refs`](Self::refs) because
    /// it is not a value reference: nothing instantiates a scheme for it and
    /// hover has nothing to say about it. Inference reads it so an annotation
    /// resolves through the symbol resolution chose, rather than through a
    /// second scope lookup that could choose a different one.
    pub type_refs: HashMap<TextRange, SymbolId>,
    /// The references in [`refs`](Self::refs) that are the **target of a write**
    /// to the name itself — `x = …`, `x += …`, `x min= …` — and not a read. A
    /// binding every one of whose references is in here is assigned and never
    /// read, which is `N011` (ADR-167). A place base (`v[i] = …`, `p.f = …`) is
    /// not a write to the name, and is not in here.
    pub writes: std::collections::HashSet<TextRange>,
    pub diagnostics: Vec<Diagnostic>,
}

impl NameResolution {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

/// Resolve names in `file`'s parsed tree. Seeds the prelude (the built-in
/// functions and the type-name set) into the root scope first, then runs the
/// two-pass resolution: pass 1 registers all top-level names so forward
/// references work; pass 2 resolves bodies and annotations.
#[must_use]
pub fn resolve(file: FileId, root: &SourceFile) -> NameResolution {
    let mut r = Resolver::new(file);
    let root_scope = r.out.scopes.root();
    r.seed_prelude(root_scope);
    // Pass 1: register all top-level declaration names (`fn`, `struct`, `enum`)
    // so they are visible before any annotation is checked.
    for stmt in root.stmts() {
        r.register_top_level(root_scope, &stmt);
    }
    // Pass 2: resolve bodies and annotations.
    for stmt in root.stmts() {
        r.resolve_top_stmt(root_scope, &stmt);
    }
    // Pass 2 answered *whether* each `N007` is a mistake; the call graph it just
    // finished building answers *what to advise*, so the wording is settled here.
    r.finish_captures();
    r.out
}

/// The `fn` whose body resolution is currently inside.
#[derive(Clone, Debug)]
struct FnBoundary {
    /// The body scope. A read of a binding declared outside it is `N007`.
    scope: ScopeId,
    /// The function's name, as the message spells it. Empty for a `fn` with no
    /// name token, which the parser has already reported.
    name: String,
    /// The function's own symbol, when pass 1 registered one. `None` for a `fn`
    /// with no name token and for one `N004` left unregistered — both keep the
    /// unconditional wording, because a second confident claim about a
    /// declaration that is already wrong would be noise.
    symbol: Option<SymbolId>,
}

/// An `N007` whose *advice* is not decidable yet.
///
/// The report itself is pushed at the use site, in source order; only the
/// wording waits. See [`Resolver::reject_outer_binding`] for why.
struct PendingCapture {
    /// Where in `out.diagnostics` the placeholder sits. Nothing ever removes
    /// from that vector, so the index stays valid to the end of resolution.
    index: usize,
    at: FileSpan,
    name: String,
    func: String,
    symbol: Option<SymbolId>,
}

struct Resolver {
    file: FileId,
    out: NameResolution,
    /// The innermost enclosing **`fn` body**, when resolution is inside one.
    ///
    /// A `fn` body's scope is a child of the scope around it, so a lookup walks
    /// straight out of the function and finds whatever the file declared — which
    /// is right for another `fn`, a `struct` and a builtin, and wrong for a
    /// binding, because a `fn` does not capture. This is the boundary that makes
    /// the difference askable.
    ///
    /// A **closure** body opens no boundary of its own: a closure does capture,
    /// so the question is always about the nearest enclosing `fn`. A closure at
    /// the top level therefore has none, which is why `var offset = 10` and
    /// `v.map(|x| x + offset)` is fine.
    fn_boundary: Option<FnBoundary>,
    /// Which `fn` names which, filled as pass 2 walks bodies. The whole of it is
    /// recorded by `record_call_edge`, off the single funnel every name
    /// reference goes through, so a call, a forward reference and a `fn` used as
    /// a value are all edges without any of their sites knowing about it.
    ///
    /// Its only reader is `finish_captures`, asking whether a function reaches
    /// itself — which is `N006`'s question about type declarations, one level
    /// down (see `decl::self_referring`).
    calls: HashMap<SymbolId, HashSet<SymbolId>>,
    /// The `N007`s whose wording waits on `calls` being complete.
    pending_captures: Vec<PendingCapture>,
    /// Every name the prelude seeds into the root scope, and the kind it seeds
    /// it as — what [`bind_local`](Self::bind_local) refuses (ADR-186).
    ///
    /// Kept apart from the root scope rather than read back out of it, because
    /// the root scope is where a top-level `var` binds too: once `var abs` has
    /// been refused and bound, the scope's `abs` is the program's, and a second
    /// `var abs` asking the scope would find a binding rather than the prelude.
    prelude: HashMap<String, SymbolKind>,
}

impl Resolver {
    fn new(file: FileId) -> Self {
        Resolver {
            file,
            out: NameResolution::default(),
            fn_boundary: None,
            calls: HashMap::new(),
            pending_captures: Vec::new(),
            prelude: HashMap::new(),
        }
    }

    fn file_span(&self, span: Span) -> FileSpan {
        FileSpan::new(self.file, span)
    }

    // --- symbol + scope helpers --------------------------------------------

    fn mint(
        &mut self,
        kind: SymbolKind,
        name: impl Into<String>,
        span: Option<FileSpan>,
    ) -> SymbolId {
        self.out.names.insert(Symbol {
            id: SymbolId(0), // placeholder; NameTable::insert assigns the real id
            name: name.into(),
            kind,
            decl: span,
            // Nothing has been seen writing it yet. `resolve_assign` flips this
            // when it reaches an assignment whose target name resolves here.
            reassigned: false,
            scheme: None,
            // Filled in after inference, once there are schemes to read them
            // off; see `name_enclosing_binders`.
            enclosing_binders: Vec::new(),
        })
    }

    fn bind(
        &mut self,
        scope: ScopeId,
        kind: SymbolKind,
        name: String,
        range: TextRange,
    ) -> SymbolId {
        let span = range_to_span(range);
        let id = self.mint(kind, name.clone(), Some(self.file_span(span)));
        self.out.scopes.bind(scope, name, id);
        // Record the declaration so inference can attach a scheme to exactly
        // this symbol (not whatever a name lookup would find under shadowing).
        self.out.decls.insert(range, id);
        id
    }

    /// Bind a name the program declares **locally** — a `var`, a `fn` or
    /// closure parameter, a `for` variable, a name a pattern introduces — and
    /// refuse it with `N004` when the prelude declares that name (ADR-186).
    ///
    /// A top-level `fn` of a prelude name was always `N004`, because the prelude
    /// is the root scope and a `fn` is declared there. A local is declared in a
    /// scope of its own, so it used to shadow the prelude name instead — and MIR,
    /// which dispatched calls by spelling, then called the prelude's function
    /// rather than the binding. The two declaration forms now agree.
    ///
    /// The binding is still made. The rest of the file resolves the name to the
    /// binding it wrote, so one mistake is one error and not a cascade of type
    /// errors about a prelude function nobody meant to call.
    fn bind_local(
        &mut self,
        scope: ScopeId,
        kind: SymbolKind,
        name: String,
        range: TextRange,
    ) -> SymbolId {
        if self.prelude.contains_key(&name) {
            let at = self.file_span(range_to_span(range));
            self.out.diagnostics.push(prelude_name_rebound(at, &name));
        }
        self.bind(scope, kind, name, range)
    }

    fn lookup(&self, scope: ScopeId, name: &str) -> Option<SymbolId> {
        self.out.scopes.lookup(scope, name)
    }

    fn record_ref(&mut self, scope: ScopeId, symbol: SymbolId, range: TextRange) {
        self.out.refs.insert(
            range,
            ResolvedRef {
                symbol,
                scope,
                range,
            },
        );
    }

    /// Whether `item` is a direct child of the source file, which is the only
    /// place a `fn` may be declared. Asking the tree rather than "did pass 1
    /// declare it?" keeps this answer independent of the duplicate-`fn` case,
    /// which also leaves a `fn` undeclared.
    fn is_top_level(&self, item: &FnItem) -> bool {
        self.is_node_top_level(item.syntax())
    }

    /// Whether `node` is a direct child of the source file — the only place a
    /// declaration may appear (§4.5, §4.6).
    ///
    /// The same question for a `struct`/`enum` as [`is_top_level`](Self::is_top_level)
    /// asks for a `fn`, and asked once so the three answers cannot diverge.
    fn is_node_top_level(&self, node: &praxis_syntax::SyntaxNode) -> bool {
        node.parent()
            .is_some_and(|p| p.kind() == SyntaxKind::SOURCE_FILE)
    }

    /// Record an unresolved name reference and emit `N001`.
    ///
    /// With a fix when one of the names actually in scope is a near miss
    /// (ADR-132) — the most common mistake in the language, and the one the
    /// resolver is uniquely placed to answer: it is holding the scope chain at
    /// the moment the lookup fails.
    ///
    /// A **retired keyword** at the head of a statement is `N009` instead, and
    /// is not offered the near-miss list: see [`Self::retired_keyword`].
    fn unresolved(&mut self, scope: ScopeId, tok: &praxis_syntax::SyntaxToken, name: &str) {
        let range = tok.text_range();
        let span = range_to_span(range);
        if let Some(diag) = self.retired_keyword(tok, name) {
            self.out.diagnostics.push(diag);
            return;
        }
        let mut diag = unresolved_name(self.file_span(span), name);
        let visible = self.out.scopes.visible_names(scope);
        if let Some(near) = praxis_source::nearest(name, visible.iter().copied()) {
            diag = diag.with_did_you_mean(self.file_span(span), near);
        }
        self.out.diagnostics.push(diag);
    }

    /// `N009` — a keyword the language retired, written where a statement
    /// starts.
    ///
    /// `let` is the whole table so far. It bound values until ADR-125 replaced
    /// it with `var`, and every document written before then opens with one, so
    /// it is the first thing a reader of an old example hits.
    ///
    /// A retired keyword is **not** offered `N001`'s near-miss spelling list: it
    /// is not a typo, and the fix for it is exact. (The near-miss budget is
    /// `max(1, len/3)`, so for a three-character word like `let` it would
    /// happily suggest `Set`.)
    ///
    /// **Only at the head of a statement**, which is the condition that keeps
    /// `let` a legal identifier: `var let = 5` declares it, `out(let)` reads it,
    /// and neither is a binding anyone meant to write with `let`. That is also
    /// why this is here and not in the lexer — a lexer that knows the word knows
    /// it everywhere.
    fn retired_keyword(
        &self,
        tok: &praxis_syntax::SyntaxToken,
        name: &str,
    ) -> Option<praxis_source::Diagnostic> {
        /// Each retired keyword and what replaced it.
        const RETIRED: &[(&str, &str)] = &[("let", "var")];

        let (_, replacement) = RETIRED.iter().find(|(old, _)| *old == name)?;
        let start = tok.text_range().start();
        if !tok
            .parent_ancestors()
            .any(|n| n.kind() == SyntaxKind::EXPR_STMT && n.text_range().start() == start)
        {
            return None;
        }
        let span = self.file_span(range_to_span(tok.text_range()));
        Some(
            praxis_source::Diagnostic::new(
                praxis_source::Severity::Error,
                praxis_source::DiagCode::RetiredKeyword,
                format!("`{name}` is not a keyword; a binding is written with `{replacement}`"),
                span,
            )
            .with_suggestion(
                span,
                *replacement,
                format!("replace it with `{replacement}`"),
            ),
        )
    }

    // --- prelude (§16.1) ----------------------------------------------------

    /// Seed the root scope with the prelude's function names and the built-in
    /// type names (the latter as builtin symbols, so `check_type_annotation`
    /// validates a type annotation through an ordinary scope lookup).
    fn seed_prelude(&mut self, root: ScopeId) {
        for entry in praxis_stdlib::PRELUDE {
            // `Some`/`None` are `Option`'s variants, declared here rather than
            // by an `enum` item. They get the same kind a user-declared variant
            // does, so lowering's "is this a constructor" question has one
            // answer for both.
            let kind = if entry.is_variant_ctor {
                SymbolKind::EnumVariant
            } else {
                SymbolKind::Builtin
            };
            let id = self.mint(kind, entry.name, None);
            self.out.scopes.bind(root, entry.name, id);
            self.prelude.insert(entry.name.to_string(), kind);
        }
        self.seed_type_names(root);
    }

    /// Seed the built-in scalar type names as `BuiltinType` symbols.
    ///
    /// The names come from `praxis_stdlib::BUILTIN_TYPES` rather than from a
    /// constant here, for the reason `seed_prelude` reads `PRELUDE`: the editor
    /// describes each of these names, and a second list would be free to bind a
    /// type the stdlib table cannot describe. The reserved-but-unimplemented
    /// `UInt` (§4.3) is absent from that table, so it is still `N002 unknown
    /// type` in an annotation — as `Byte` is, which is no type at all (ADR-166).
    ///
    /// A row that is **not** `seeded` is skipped: `Range` is a compiler-owned
    /// type constructor that `check_type_annotation` accepts without a lookup,
    /// and binding it here would make the *value* `Range()` resolve to a name
    /// rather than raise `N001`.
    fn seed_type_names(&mut self, root: ScopeId) {
        for ty in praxis_stdlib::BUILTIN_TYPES.iter().filter(|t| t.seeded) {
            let id = self.mint(SymbolKind::BuiltinType, ty.name.to_string(), None);
            self.out.scopes.bind(root, ty.name.to_string(), id);
            self.prelude
                .insert(ty.name.to_string(), SymbolKind::BuiltinType);
        }
    }

    // --- pass 1: top-level name registration --------------------------------

    /// Register a top-level declaration's *name* without resolving its body.
    /// This is pass 1 of the two-pass resolution: it makes `fn`, `struct` and
    /// `enum` names visible before any type annotation is checked or any body is
    /// resolved, so forward references and mutual recursion work.
    ///
    /// A `var` is deliberately **not** registered here: it follows lexical
    /// order, because its shadowing semantics require the initializer to
    /// resolve in the *preceding* environment (§5.3), which pre-registering
    /// would break.
    fn register_top_level(&mut self, scope: ScopeId, node: &praxis_syntax::SyntaxNode) {
        if let Some(fn_) = FnItem::cast(node.clone())
            && let Some(name_tok) = fn_.name()
        {
            // A second `fn` of the same name is a redeclaration, not a
            // shadow: both would reach the backend and be emitted under one
            // JIT symbol. Report it and keep the first, so the rest of the
            // file still resolves against something.
            if self.out.scopes.is_bound_here(scope, name_tok.text()) {
                let span = range_to_span(name_tok.text_range());
                let at = self.file_span(span);
                self.out
                    .diagnostics
                    .push(duplicate_declaration(at, name_tok.text()));
            } else {
                self.bind(
                    scope,
                    SymbolKind::Fn,
                    name_tok.text().to_string(),
                    name_tok.text_range(),
                );
            }
        }
        // Struct type names, so they are visible as type annotations before any
        // body resolves.
        if let Some(struct_) = StructItem::cast(node.clone())
            && let Some(name_tok) = struct_.name()
        {
            self.bind(
                scope,
                SymbolKind::Struct,
                name_tok.text().to_string(),
                name_tok.text_range(),
            );
        }
        // Enum type names, plus each variant's constructor name.
        if let Some(enum_) = EnumItem::cast(node.clone()) {
            if let Some(name_tok) = enum_.name() {
                self.bind(
                    scope,
                    SymbolKind::Enum,
                    name_tok.text().to_string(),
                    name_tok.text_range(),
                );
            }
            // Each variant is also a constructor name in scope (§4.6):
            // `Empty`, `Number(5)`, etc. are bare names the user writes.
            for v in enum_.variants() {
                if let Some(vname_tok) = v.name() {
                    self.bind(
                        scope,
                        SymbolKind::EnumVariant,
                        vname_tok.text().to_string(),
                        vname_tok.text_range(),
                    );
                }
            }
        }
    }

    // --- pass 2: top-level statements --------------------------------------

    fn resolve_top_stmt(&mut self, scope: ScopeId, node: &praxis_syntax::SyntaxNode) {
        // A `:bp` standing where a statement does (§9.8) is a stop and nothing
        // else; only its condition has names in it.
        if let Some(marker) = praxis_ast::Breakpoint::cast(node.clone()) {
            self.resolve_breakpoint(scope, &marker);
            return;
        }
        if let Some(var_) = VarStmt::cast(node.clone()) {
            self.resolve_var(scope, &var_);
        } else if let Some(fn_) = FnItem::cast(node.clone()) {
            self.resolve_fn(scope, &fn_);
        } else if let Some(struct_) = StructItem::cast(node.clone()) {
            self.resolve_struct(scope, &struct_);
        } else if let Some(enum_) = EnumItem::cast(node.clone()) {
            self.resolve_enum(scope, &enum_);
        } else if let Some(assign) = AssignStmt::cast(node.clone()) {
            self.resolve_assign(scope, &assign);
        } else if let Some(assign) = PlaceAssignStmt::cast(node.clone()) {
            // `m[key] = v`. Both sides are expressions here — the target names
            // no binding of its own, so there is nothing to bind and nothing to
            // declare, only names to resolve.
            for e in [assign.target(), assign.value()].into_iter().flatten() {
                self.resolve_expr(scope, &e);
            }
            // …**except** when the target is a bare name, which happens for one
            // shape: `x min= v` (ADR-161). That is a write, and a write is what
            // [`Symbol::reassigned`] means — so it is marked here for
            // `resolve_assign`'s reasons and with its consequences. Missing it
            // is not a missing diagnostic: `reassigned` decides whether a
            // capture is [`CaptureKind::ByCell`], so a closure would take an
            // unboxed copy and `var best = 0; var f = |n| { best max= n }` would
            // update a value nothing can read; and it decides generalization, so
            // the binding would stay polymorphic across a write.
            //
            // It reads the *statement*, not the operator, on purpose: every
            // spelling whose target can be a bare name is an update today, and a
            // future one that is not would still be a write.
            if let Some(praxis_ast::Expr::Path(path)) = assign.target() {
                self.mark_reassigned(scope, path.name());
            }
        } else if let Some(expr) = ExprStmt::cast(node.clone())
            && let Some(e) = expr.expr()
        {
            self.resolve_expr(scope, &e);
        }
        // The trailing marker's condition resolves **after** the statement it
        // marks, in the same scope, which is the order the stop happens in:
        // `var d = dist(p) :bp d > 100` names the binding the `var` just made.
        if let Some(marker) = praxis_ast::breakpoint_marker(node) {
            self.resolve_breakpoint(scope, &marker);
        }
    }

    /// A `:bp` marker's condition, in the scope the marker stands in. The marker
    /// itself binds nothing and reads nothing, so this is the whole of it.
    fn resolve_breakpoint(&mut self, scope: ScopeId, marker: &praxis_ast::Breakpoint) {
        if let Some(cond) = marker.cond() {
            self.resolve_expr(scope, &cond);
        }
    }

    /// Report a `struct`/`enum` declared inside a function body.
    ///
    /// `register_top_level` walks the source file's own statements, so a nested
    /// declaration is never registered: it has no symbol and no type. Without
    /// this report, using it would be an `N001` about a name declared two lines
    /// above, and not using it would be silence.
    ///
    /// `N005` is the code a nested `fn` uses and this is the same mistake, so
    /// it is the same code (ADR-051). The report is at the declaration; a *use*
    /// still reports its own `N001`, exactly as it does for a nested `fn`,
    /// because the name is genuinely not bound and suppressing that would need
    /// a symbol the pass deliberately does not mint.
    fn reject_nested_type_decl(
        &mut self,
        node: &praxis_syntax::SyntaxNode,
        name: Option<praxis_syntax::SyntaxToken>,
    ) {
        if self.is_node_top_level(node) {
            return;
        }
        if let Some(name_tok) = name {
            let span = range_to_span(name_tok.text_range());
            let at = self.file_span(span);
            self.out
                .diagnostics
                .push(nested_declaration(at, name_tok.text()));
        }
    }

    /// Resolve a `struct Name { field: Type, … }` declaration (§4.5). The name
    /// was already registered in pass 1; here we validate the field types.
    fn resolve_struct(&mut self, scope: ScopeId, item: &StructItem) {
        self.reject_nested_type_decl(item.syntax(), item.name());
        if let Some(fields) = item.field_list() {
            for f in fields.fields() {
                if let Some(ty) = f.ty() {
                    self.check_type_annotation(scope, &ty);
                }
            }
        }
    }

    /// Resolve an `enum Name { Variant, Variant(Type), … }` declaration (§4.6).
    /// The name + variant constructors were registered in pass 1; here we
    /// validate the variant payload types.
    fn resolve_enum(&mut self, scope: ScopeId, item: &EnumItem) {
        self.reject_nested_type_decl(item.syntax(), item.name());
        for v in item.variants() {
            if let Some(payload_types) = v.payload_types() {
                for ty in payload_types {
                    self.check_type_annotation(scope, &ty);
                }
            }
        }
    }

    fn resolve_var(&mut self, scope: ScopeId, stmt: &VarStmt) {
        // The initializer resolves in the PRECEDING environment (shadowing rule):
        // `var a = 4` then `var a = a + 1` reads the first `a`.
        if let Some(ty) = stmt.ty() {
            self.check_type_annotation(scope, &ty);
        }
        if let Some(init) = stmt.init() {
            self.resolve_expr(scope, &init);
        }
        // Only now does the new binding enter scope.
        if let Some(name_tok) = stmt.name() {
            self.bind_local(
                scope,
                SymbolKind::Var,
                name_tok.text().to_string(),
                name_tok.text_range(),
            );
        } else {
            // Malformed `var` (no name) — the parser already diagnosed it.
        }
    }

    fn resolve_fn(&mut self, scope: ScopeId, item: &FnItem) {
        // Only a top-level `fn` was registered in pass 1. One inside a block is
        // parsed but never declared, and inference cannot proceed without a
        // declaration. Report it here — where the nesting is visible — and carry
        // on resolving the body, so the rest of the file still reports.
        if !self.is_top_level(item)
            && let Some(name_tok) = item.name()
        {
            let span = range_to_span(name_tok.text_range());
            let at = self.file_span(span);
            self.out
                .diagnostics
                .push(nested_function(at, name_tok.text()));
        }
        // A function's name was registered in pass 1 (`register_top_level`) so
        // it is visible for forward references and mutual recursion. Reuse that
        // symbol rather than re-binding (which would create a duplicate).
        let fn_symbol = if let Some(name_tok) = item.name() {
            self.out.decls.get(&name_tok.text_range()).copied()
        } else {
            None
        };
        // Validate annotations on params and return type.
        if let Some(pl) = item.param_list() {
            for p in pl.params() {
                if let Some(ty) = p.ty() {
                    self.check_type_annotation(scope, &ty);
                }
            }
        }
        if let Some(ret) = item.return_type() {
            self.check_type_annotation(scope, &ret);
        }
        // Body scope: params are bound here, and the fn name is reachable (for
        // recursion) via the enclosing scope.
        let body_scope = self.out.scopes.push_child(scope);
        if let Some(pl) = item.param_list() {
            self.bind_params(body_scope, &pl);
        }
        if let Some(body) = item.body() {
            // Everything in the body is inside this function's boundary. Saved
            // and restored rather than set and cleared: a nested `fn` is already
            // `N005` above, but it is still *resolved*, and leaving the boundary
            // cleared afterwards would silence every reference in the rest of
            // the outer body.
            let outer = self.fn_boundary.replace(FnBoundary {
                scope: body_scope,
                name: item
                    .name()
                    .map_or_else(String::new, |t| t.text().to_string()),
                symbol: fn_symbol,
            });
            self.resolve_block_inner(body_scope, &body);
            self.fn_boundary = outer;
        }
    }

    fn bind_params(&mut self, scope: ScopeId, pl: &ParamList) {
        for p in pl.params() {
            self.bind_param(scope, &p);
        }
    }

    /// Bind whatever a parameter introduces.
    ///
    /// A name — a `fn` parameter, or a closure parameter whose pattern is a bare
    /// name — is one `Param` symbol. A closure parameter that **destructures**
    /// introduces the pattern's own names *and* a slot symbol for the argument
    /// itself, because the lowered closure still takes one value per parameter and
    /// something has to hold it before the pattern takes it apart. The slot is
    /// declared at the pattern node's range and never bound into a scope: no source
    /// name reaches it, and lowering finds it by range.
    fn bind_param(&mut self, scope: ScopeId, p: &Param) {
        if let Some(name_tok) = p.name() {
            self.bind_local(
                scope,
                SymbolKind::Param,
                name_tok.text().to_string(),
                name_tok.text_range(),
            );
            return;
        }
        // A **wildcard** parameter. `_` binds nothing — ADR-049 D7, and no scope
        // entry is made here — but it is still a parameter, and it gets the same
        // anonymous slot symbol a destructuring one gets: with no declaration
        // `lower_param` drops the parameter, and every parameter after it takes
        // the wrong argument. Both spellings arrive here, `fn g(_, b)` and
        // `|_, b|`.
        if let Some(tok) = p.wildcard() {
            let range = tok.text_range();
            let span = range_to_span(range);
            let id = self.mint(
                SymbolKind::Param,
                "_".to_string(),
                Some(self.file_span(span)),
            );
            self.out.decls.insert(range, id);
            return;
        }
        let Some(pat) = p.pattern() else { return };
        let range = pat.syntax().text_range();
        let span = range_to_span(range);
        let id = self.mint(
            SymbolKind::Param,
            pat.syntax().text().to_string(),
            Some(self.file_span(span)),
        );
        self.out.decls.insert(range, id);
        self.resolve_pattern_bindings(scope, &pat);
    }

    /// `name = expr` / `name += expr` (§4.2).
    ///
    /// The lhs name is a *reference*, not a declaration — and it is the one
    /// reference that **writes**, so this is where [`Symbol::reassigned`] is
    /// set (ADR-125). It has to be here rather than in a later pass because
    /// under shadowing the target is decided by scope, not by spelling:
    /// `var a = 1; a = 2; var a = "s"` writes the *first* `a`, and only the
    /// walk that has the scope at that point can say so.
    fn resolve_assign(&mut self, scope: ScopeId, stmt: &AssignStmt) {
        self.mark_reassigned(scope, stmt.name());
        if let Some(value) = stmt.value() {
            self.resolve_expr(scope, &value);
        }
    }

    /// Record that `name_tok` names the target of a write.
    ///
    /// One function, because there are two statements that write a bare name —
    /// `x = 1` (an [`AssignStmt`]) and `x min= 1` (a `PlaceAssignStmt` whose
    /// target is a `Path`, ADR-161) — and what the flag *causes* is far from
    /// the flag: an unboxed closure capture and an over-general scheme. Two
    /// copies of this would be two places for the second statement to be
    /// forgotten in.
    fn mark_reassigned(&mut self, scope: ScopeId, name_tok: Option<praxis_syntax::SyntaxToken>) {
        if let Some(name_tok) = name_tok
            && let Some(symbol) = self.resolve_name_ref(scope, &name_tok)
            && let Some(sym) = self.out.names.get_mut(symbol)
        {
            sym.reassigned = true;
            self.out.writes.insert(name_tok.text_range());
        }
    }

    // --- expressions -------------------------------------------------------

    fn resolve_expr(&mut self, scope: ScopeId, expr: &Expr) {
        match expr {
            Expr::Literal(_) => {}
            // A hole holds a full expression, and its names are resolved on
            // exactly the same terms as any other (§8.1, ADR-147). This one arm
            // is what gives `"{x}"` an `N001` when `x` does not exist, a
            // go-to-definition when it does, and — through the `refs` map this
            // pass fills — a closure capture when the hole is in a closure body.
            Expr::Interp(i) => {
                for part in i.parts() {
                    if let praxis_ast::InterpPart::Hole(hole) = part {
                        self.resolve_expr(scope, &hole);
                    }
                }
            }
            Expr::Path(p) => {
                if let Some(name_tok) = p.name() {
                    self.resolve_name_ref(scope, &name_tok);
                }
            }
            Expr::Bin(b) => self.resolve_bin(scope, b),
            Expr::Range(r) => {
                let (start, end) = r.bounds();
                for bound in [start, end].into_iter().flatten() {
                    self.resolve_expr(scope, &bound);
                }
            }
            Expr::Unary(u) => {
                if let Some(operand) = u.operand() {
                    self.resolve_expr(scope, &operand);
                }
            }
            Expr::Paren(p) => {
                if let Some(inner) = p.expr() {
                    self.resolve_expr(scope, &inner);
                }
            }
            Expr::Tuple(t) => {
                for el in t.elements() {
                    self.resolve_expr(scope, &el);
                }
            }
            Expr::List(l) => {
                for el in l.elements() {
                    self.resolve_expr(scope, &el);
                }
            }
            Expr::Block(b) => self.resolve_block(scope, b),
            Expr::If(i) => self.resolve_if(scope, i),
            Expr::While(w) => self.resolve_while(scope, w),
            Expr::For(f) => self.resolve_for(scope, f),
            Expr::Loop(l) => self.resolve_loop(scope, l),
            Expr::Break(b) => self.resolve_break(scope, b),
            Expr::Continue(c) => self.resolve_continue(scope, c),
            Expr::Return(r) => self.resolve_return(scope, r),
            Expr::Call(c) => self.resolve_call(scope, c),
            Expr::MethodCall(m) => {
                // Resolve names in the receiver and the arguments. Method names
                // themselves are resolved against the catalog during inference,
                // not name resolution (they are not scope bindings).
                if let Some(receiver) = m.receiver() {
                    self.resolve_expr(scope, &receiver);
                }
                if let Some(args) = m.arg_list() {
                    for arg in args.args() {
                        self.resolve_expr(scope, &arg);
                    }
                }
            }
            Expr::Error(_) => {}
            // `parser_expr` has no ordinary names to resolve; `parse`'s text
            // argument does.
            Expr::Read(_) => {}
            Expr::Parse(p) => {
                if let Some(text_expr) = p.text_expr() {
                    self.resolve_expr(scope, &text_expr);
                }
            }
            // A record literal: resolve the struct name (a type reference) and
            // each field initializer.
            Expr::RecordLit(r) => self.resolve_record_lit(scope, r),
            // Field access: resolve the receiver. The field name is not a scope
            // binding; it is resolved against the struct type during inference.
            Expr::FieldGet(f) => self.resolve_field_get(scope, f),
            // A tuple index names nothing, so only the receiver is resolved.
            Expr::TupleIndex(t) => {
                if let Some(receiver) = t.receiver() {
                    self.resolve_expr(scope, &receiver);
                }
            }
            // A subscript: the receiver and every index are ordinary
            // expressions. What the brackets *select* is resolved against the
            // catalog during inference, the way a method name is.
            Expr::Index(i) => {
                if let Some(receiver) = i.receiver() {
                    self.resolve_expr(scope, &receiver);
                }
                for index in i.indices() {
                    self.resolve_expr(scope, &index);
                }
            }
            // A match: resolve the scrutinee and each arm's body. Pattern
            // variable bindings enter a child scope.
            Expr::Match(m) => self.resolve_match(scope, m),
            // A closure: params bind in a child scope; the body resolves there
            // (capturing outer-scope names through the scope chain).
            Expr::Closure(c) => self.resolve_closure(scope, c),
        }
    }

    /// Resolve a `|params| expr` closure (§4.10). Params bind in a child scope;
    /// the body resolves in that scope. Outer names are captured automatically
    /// through the scope chain (a free var in the body resolves to an enclosing
    /// binding).
    fn resolve_closure(&mut self, scope: ScopeId, c: &praxis_ast::ClosureExpr) {
        let body_scope = self.out.scopes.push_child(scope);
        for p in c.params() {
            // A closure parameter may be annotated (`|x: Int| …`), and the
            // annotation is checked in the *enclosing* scope — the parameter
            // names are not visible to each other's types.
            if let Some(ty) = p.ty() {
                self.check_type_annotation(scope, &ty);
            }
            self.bind_param(body_scope, &p);
        }
        if let Some(body) = c.body() {
            self.resolve_expr(body_scope, &body);
        }
    }

    /// Resolve a `match scrutinee { pattern => body, … }` expression (§4.6).
    fn resolve_match(&mut self, scope: ScopeId, m: &praxis_ast::MatchExpr) {
        // Resolve the scrutinee.
        if let Some(scrutinee) = m.scrutinee() {
            self.resolve_expr(scope, &scrutinee);
        }
        // Each arm opens a child scope for its pattern bindings.
        for arm in m.arms() {
            let arm_scope = self.out.scopes.push_child(scope);
            if let Some(pat) = arm.pattern() {
                self.resolve_pattern_bindings(arm_scope, &pat);
            }
            // A guard sees the pattern's bindings and nothing the next arm
            // binds (ADR-176).
            if let Some(guard) = arm.guard() {
                self.resolve_expr(arm_scope, &guard);
            }
            if let Some(body) = arm.body() {
                self.resolve_expr(arm_scope, &body);
            }
        }
    }

    /// Bind any variable names introduced by a pattern in `scope` (§4.6).
    /// A `Name(x)` pattern introduces a binding `x`; a `Variant(Sub)`, a tuple
    /// and a record recurse into their sub-patterns.
    fn resolve_pattern_bindings(&mut self, scope: ScopeId, pat: &praxis_ast::Pattern) {
        match pat.kind() {
            praxis_ast::PatternKind::Wildcard
            | praxis_ast::PatternKind::Literal
            | praxis_ast::PatternKind::Error => {}
            praxis_ast::PatternKind::Name(name) => {
                if let Some(tok) = pat.name_token() {
                    // A bare `None` is the prelude's variant, matched rather
                    // than bound — inference reads a bare name that names a
                    // variant of the scrutinee's enum as that variant — so it is
                    // not a binding that reuses a prelude name.
                    if self.prelude.get(&name) == Some(&SymbolKind::EnumVariant) {
                        self.bind(scope, SymbolKind::Var, name, tok.text_range());
                    } else {
                        self.bind_local(scope, SymbolKind::Var, name, tok.text_range());
                    }
                }
            }
            // `(a, b)` — every element is a pattern of its own.
            praxis_ast::PatternKind::Tuple => {
                for sub in pat.sub_patterns() {
                    self.resolve_pattern_bindings(scope, &sub);
                }
            }
            // `P { x, y: p }` — the head is a *type* name, so it resolves like a
            // record literal's head and an undefined one is `N001`. A punned
            // field binds the field's own name; an explicit one recurses.
            //
            // A headless `{ x, y }` (ADR-091) has no head token to resolve, and
            // that is all this arm has to know about it: `name_token()` answers
            // `None`, the fields bind exactly as they do under a head, and the
            // record itself comes from the scrutinee at inference.
            praxis_ast::PatternKind::Record(_) => {
                if let Some(tok) = pat.name_token() {
                    self.resolve_name_ref(scope, &tok);
                }
                for field in pat.fields() {
                    let Some(name_tok) = field.name() else {
                        continue;
                    };
                    match field.pattern() {
                        Some(sub) => self.resolve_pattern_bindings(scope, &sub),
                        None => {
                            self.bind_local(
                                scope,
                                SymbolKind::Var,
                                name_tok.text().to_string(),
                                name_tok.text_range(),
                            );
                        }
                    }
                }
            }
            praxis_ast::PatternKind::Variant(name) => {
                // The constructor is a *reference*, not a binding. Record it
                // when it resolves so inference can reach the variant through
                // its symbol rather than by looking the text up again. A name
                // that resolves to nothing is left alone here: naming a variant
                // the scrutinee's type does not have is a type error (`Y122`),
                // not an unresolved name.
                if let Some(tok) = pat.name_token()
                    && let Some(symbol) = self.lookup(scope, &name)
                {
                    self.record_ref(scope, symbol, tok.text_range());
                }
                for sub in pat.sub_patterns() {
                    self.resolve_pattern_bindings(scope, &sub);
                }
            }
        }
    }

    /// Resolve names inside a record literal `Name { field: expr, … }`.
    fn resolve_record_lit(&mut self, scope: ScopeId, r: &RecordLitExpr) {
        // The struct name is a type reference — look it up so inference knows
        // which struct. It resolves like any other name.
        if let Some(name) = r.name()
            && let Some(tok) = name.name()
        {
            self.resolve_name_ref(scope, &tok);
        }
        if let Some(fields) = r.field_list() {
            for f in fields.fields() {
                match f.expr() {
                    // Explicit field: `{ x: expr }` — resolve the expression.
                    Some(e) => self.resolve_expr(scope, &e),
                    // Punned field: `{ x }` — resolve the field name as a
                    // reference to the binding `x` (like a PathExpr).
                    None => {
                        if let Some(name_tok) = f.name() {
                            self.resolve_name_ref(scope, &name_tok);
                        }
                    }
                }
            }
        }
    }

    /// Resolve names inside a field access `receiver.field`.
    fn resolve_field_get(&mut self, scope: ScopeId, f: &FieldExpr) {
        if let Some(receiver) = f.receiver() {
            self.resolve_expr(scope, &receiver);
        }
    }

    fn resolve_bin(&mut self, scope: ScopeId, b: &BinExpr) {
        let (lhs, rhs) = b.operands();
        if let Some(l) = lhs {
            self.resolve_expr(scope, &l);
        }
        if let Some(r) = rhs {
            self.resolve_expr(scope, &r);
        }
    }

    fn resolve_block(&mut self, scope: ScopeId, block: &BlockExpr) {
        // A block opens a new child scope for its locals.
        let inner = self.out.scopes.push_child(scope);
        self.resolve_block_inner(inner, block);
    }

    fn resolve_block_inner(&mut self, scope: ScopeId, block: &BlockExpr) {
        for child in block.stmts() {
            self.resolve_top_stmt(scope, &child);
        }
    }

    fn resolve_if(&mut self, scope: ScopeId, i: &IfExpr) {
        if let Some(cond) = i.cond() {
            self.resolve_expr(scope, &cond);
        }
        // Each branch is its own block (own scope).
        if let Some(then_b) = i.then_branch() {
            self.resolve_block(scope, &then_b);
        }
        if let Some(else_b) = i.else_branch() {
            self.resolve_else(scope, &else_b);
        }
    }

    fn resolve_else(&mut self, scope: ScopeId, e: &ElseBranch) {
        if let Some(body) = e.body() {
            match body {
                Expr::Block(b) => self.resolve_block(scope, &b),
                other => {
                    // `else if` — the nested if shares the else's scope chain.
                    let inner = self.out.scopes.push_child(scope);
                    self.resolve_expr(inner, &other);
                }
            }
        }
    }

    fn resolve_while(&mut self, scope: ScopeId, w: &WhileExpr) {
        if let Some(cond) = w.cond() {
            self.resolve_expr(scope, &cond);
        }
        if let Some(body) = w.body() {
            self.resolve_block(scope, &body);
        }
    }

    /// `for binding in iter { body }` (§4.11). The iterator resolves in the
    /// current scope; the binding is declared in a child scope that wraps the
    /// body (so the loop variable is visible only inside the body).
    fn resolve_for(&mut self, scope: ScopeId, f: &ForExpr) {
        if let Some(iter) = f.iter() {
            self.resolve_expr(scope, &iter);
        }
        let body_scope = self.out.scopes.push_child(scope);
        // The binding is a pattern, so it declares whatever names it holds —
        // one for `for x in …`, two for `for (k, v) in …` — through the same
        // walk a match arm's pattern goes through.
        if let Some(pat) = f.binding() {
            self.resolve_pattern_bindings(body_scope, &pat);
        }
        if let Some(body) = f.body() {
            self.resolve_block_inner(body_scope, &body);
        }
    }

    fn resolve_loop(&mut self, scope: ScopeId, l: &LoopExpr) {
        if let Some(body) = l.body() {
            self.resolve_block(scope, &body);
        }
    }

    fn resolve_break(&mut self, scope: ScopeId, b: &BreakExpr) {
        if let Some(v) = b.value() {
            self.resolve_expr(scope, &v);
        }
    }

    fn resolve_continue(&mut self, _scope: ScopeId, _c: &ContinueExpr) {
        // `continue` has no subexpressions or names.
    }

    fn resolve_return(&mut self, scope: ScopeId, r: &ReturnExpr) {
        if let Some(v) = r.value() {
            self.resolve_expr(scope, &v);
        }
    }

    fn resolve_call(&mut self, scope: ScopeId, c: &CallExpr) {
        // The callee is a name reference (named call `f(args)`), or — for a
        // postfix call on an arbitrary expression (`expr(args)`, §4.10) — an
        // expression callee (e.g. `fs.get(0)` in `fs.get(0)(100)`, or a paren'd
        // closure `(|x| x)(14)`). Resolve whichever is present; the expression
        // callee must be resolved so its nested bindings (closure params,
        // captures) are declared.
        if let Some(callee) = c.callee() {
            if let Some(name_tok) = callee.name() {
                self.resolve_name_ref(scope, &name_tok);
            }
        } else if let Some(callee_expr) = c.callee_expr() {
            self.resolve_expr(scope, &callee_expr);
        }
        // Written type arguments are type annotations, so they are checked like
        // any other: `Counter[Nope]()` is `N002` and `Counter[x]()` is `N003`,
        // at the annotation, before inference has an opinion about the call.
        if let Some(type_args) = c.type_args() {
            for ty in type_args.args() {
                self.check_type_annotation(scope, &ty);
            }
        }
        if let Some(args) = c.arg_list() {
            self.resolve_args(scope, &args);
        }
    }

    fn resolve_args(&mut self, scope: ScopeId, args: &ArgList) {
        for arg in args.args() {
            self.resolve_expr(scope, &arg);
        }
    }

    // --- name references ---------------------------------------------------

    /// Resolve one name *reference* and record it. Returns the declaration the
    /// name reached, or `None` when nothing is in scope under that spelling
    /// (which is reported as `N001` here, so callers need not).
    fn resolve_name_ref(
        &mut self,
        scope: ScopeId,
        tok: &praxis_syntax::SyntaxToken,
    ) -> Option<SymbolId> {
        let range = tok.text_range();
        let name = tok.text().to_string();
        match self.out.scopes.lookup_binding(scope, &name) {
            Some((symbol, bound_in)) => {
                self.reject_outer_binding(&name, symbol, bound_in, range);
                self.record_ref(scope, symbol, range);
                self.record_call_edge(symbol);
                Some(symbol)
            }
            None => {
                self.unresolved(scope, tok, &name);
                None
            }
        }
    }

    /// Report a `fn` body naming a binding declared outside it (ADR-068).
    ///
    /// Only *bindings* cross badly: a `var` or another function's
    /// parameter is a local of the function that declared it, and a `fn` body has
    /// no slot for one. Every other kind is fine by construction — another `fn`,
    /// a `struct`, an `enum`, a variant constructor and the prelude's builtins
    /// are all reachable from anywhere, which is what makes this a check on the
    /// symbol's *kind* and not on where it was declared alone.
    ///
    /// The reference is still recorded afterwards, deliberately: inference then
    /// types the body as written and reports nothing further, which is `N004`'s
    /// no-cascade rule. One report per use site is the whole answer.
    ///
    /// *Whether* to report is decided here; *what to advise* is not, because the
    /// advice depends on whether the function is recursive and the rest of its
    /// body — and, under mutual recursion, another function entirely — has not
    /// been walked yet. So the unconditional wording is pushed as a placeholder,
    /// in source order, and `finish_captures` rewrites it in place once the call
    /// graph is complete. Deferring the *push* instead would move every `N007`
    /// to the end of `NameResolution::diagnostics`, which is a source-order
    /// contract other code reads.
    fn reject_outer_binding(
        &mut self,
        name: &str,
        symbol: SymbolId,
        bound_in: ScopeId,
        range: TextRange,
    ) {
        let Some(boundary) = self.fn_boundary.clone() else {
            return;
        };
        if self.out.scopes.is_within(bound_in, boundary.scope) {
            return;
        }
        let is_binding = self
            .out
            .names
            .get(symbol)
            .is_some_and(|s| matches!(s.kind, SymbolKind::Var | SymbolKind::Param));
        if !is_binding {
            return;
        }
        let at = self.file_span(range_to_span(range));
        let index = self.out.diagnostics.len();
        self.out
            .diagnostics
            .push(function_reads_outer_binding(at, name, &boundary.name, None));
        self.pending_captures.push(PendingCapture {
            index,
            at,
            name: name.to_string(),
            func: boundary.name,
            symbol: boundary.symbol,
        });
    }

    /// Record that the `fn` being walked names `target`, when `target` is itself
    /// a `fn`.
    ///
    /// Over-approximate on purpose: it fires on *any* reference to a function
    /// symbol, not only on a callee position, because a `fn` name in value
    /// position is a closure over it (ADR-061) and `fn f() { [1].map(f) }` is as
    /// recursive as a direct call. The cost is that passing `f` to a helper that
    /// never invokes it also counts, which changes nothing but which of two true
    /// sentences `N007` prints.
    fn record_call_edge(&mut self, target: SymbolId) {
        let Some(from) = self.fn_boundary.as_ref().and_then(|b| b.symbol) else {
            return;
        };
        let is_fn = self
            .out
            .names
            .get(target)
            .is_some_and(|s| s.kind == SymbolKind::Fn);
        if is_fn {
            self.calls.entry(from).or_default().insert(target);
        }
    }

    /// Settle the wording of every deferred `N007` now that the call graph is
    /// complete: a recursive `fn` is not told to use a closure, because `N001`
    /// forbids a closure naming itself.
    fn finish_captures(&mut self) {
        for pending in std::mem::take(&mut self.pending_captures) {
            let Some(symbol) = pending.symbol else {
                continue;
            };
            let Some(through) = recursion_through(symbol, &self.calls) else {
                continue;
            };
            let through: Vec<String> = through
                .into_iter()
                .filter_map(|s| self.out.names.get(s).map(|sym| sym.name.clone()))
                .collect();
            self.out.diagnostics[pending.index] = function_reads_outer_binding(
                pending.at,
                &pending.name,
                &pending.func,
                Some(&through),
            );
        }
    }

    // --- type annotations --------------------------------------------------

    /// Walk a type annotation, record which type symbol each name denotes, and
    /// emit `N002` for a name that is not a known type. Structural type nodes
    /// (tuples, function types) are recursed into; the leaves are the `Ident`
    /// names.
    ///
    /// Recording is the point: the symbol is decided *here*, once, and
    /// inference reads the answer out of `type_refs` rather than repeating the
    /// lookup against a scope of its own.
    fn check_type_annotation(&mut self, scope: ScopeId, ty: &praxis_ast::TypeRef) {
        let syntax = ty.syntax();
        // A record type's field names (ADR-187) are names of *fields*, not of
        // types: the `lo` in `{ lo: Int }` is looked up nowhere, as the `lo` in
        // a `struct` body is not. Only the field's type is. Nor is a name the
        // parser could not place: it has reported the member already, and a
        // second report about a type nobody wrote would be the cascade.
        for tok in syntax.descendants_with_tokens().filter_map(|e| match e {
            NodeOrToken::Token(t)
                if t.kind() == SyntaxKind::Ident
                    && !matches!(
                        t.parent().map(|p| p.kind()),
                        Some(SyntaxKind::FIELD | SyntaxKind::PARSE_ERROR)
                    ) =>
            {
                Some(t)
            }
            _ => None,
        }) {
            let name = tok.text();
            // Collection constructors and `Option` are compiler-owned type
            // names with no scope symbol; inference turns them into types.
            if crate::decl::is_type_ctor_name(name) {
                continue;
            }
            let symbol = self.lookup(scope, name);
            let kind = symbol.and_then(|s| self.out.names.get(s)).map(|s| s.kind);
            let span = range_to_span(tok.text_range());
            match (symbol, kind) {
                // A type name: record which symbol it is, once, here.
                (Some(symbol), Some(kind)) if kind.is_type() => {
                    self.out.type_refs.insert(tok.text_range(), symbol);
                }
                // A name that resolves to a *value* is not a type. Reporting it
                // as unknown would be a lie — it is known, and it is the wrong
                // sort of thing.
                (Some(_), _) => {
                    let at = self.file_span(span);
                    self.out.diagnostics.push(name_is_not_a_type(at, name));
                }
                (None, _) => {
                    self.out
                        .diagnostics
                        .push(unknown_type(self.file_span(span), name));
                }
            }
        }
    }
}

/// Whether `start` reaches **itself** over `calls`, and if so which of its own
/// direct callees the cycle runs through.
///
/// `Some(vec![])` is direct self-recursion — `fact` calling `fact` — and
/// `Some(["pong"])` is a mutual pair, which is exactly the `through` a message
/// wants to name. `None` is a function that is not recursive at all, including
/// one that merely *calls* a recursive function: one edge out is not a cycle.
///
/// This is `decl.rs::self_referring`'s search at the value level — a plain
/// depth-first reachability per node, which is the clearest way to say "reaches
/// itself", on a graph with one node per `fn` in the file. The result is sorted
/// because `calls`' values are a `HashSet`: without it a three-way cycle would
/// word itself differently run to run, and a book example's expected output
/// would flap.
fn recursion_through(
    start: SymbolId,
    calls: &HashMap<SymbolId, HashSet<SymbolId>>,
) -> Option<Vec<SymbolId>> {
    let reaches = |target: SymbolId| {
        let mut seen: HashSet<SymbolId> = HashSet::new();
        let mut stack: Vec<SymbolId> = vec![target];
        while let Some(node) = stack.pop() {
            for next in calls.get(&node).into_iter().flatten() {
                if *next == start {
                    return true;
                }
                if seen.insert(*next) {
                    stack.push(*next);
                }
            }
        }
        false
    };
    let direct = calls.get(&start)?;
    if !direct.contains(&start) && !direct.iter().any(|s| reaches(*s)) {
        return None;
    }
    let mut through: Vec<SymbolId> = direct
        .iter()
        .copied()
        .filter(|s| *s != start && reaches(*s))
        .collect();
    // Declaration order, which for top-level `fn`s is the order the file wrote
    // them.
    through.sort_unstable_by_key(|s| s.0);
    Some(through)
}
