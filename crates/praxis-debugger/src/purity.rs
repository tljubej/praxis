//! The read-only gate for `p EXPR` / `type EXPR` (§9.5, §19.10).
//!
//! §9.5: "`p EXPR` […] Mutating expressions are rejected in the initial
//! debugger. This prevents changes to a state that cannot safely resume." And
//! §19.10's fifth acceptance criterion: "No command can mutate or resume a
//! faulted state in v1."
//!
//! This module implements that gate as a tree-walk over the typed expression
//! the `p EXPR` evaluator builds. It rejects any node that could mutate state,
//! consume input, diverge, or run code it cannot see. The accepted set is the
//! pure, terminating, read-only fragment of the expression language:
//!
//! - `Lit`, `Path` — values and local reads (the snapshot's locals).
//! - `Bin`, `Unary`, `Paren` — arithmetic/logic (may *fault* — overflow/div0
//!   — but never mutates; a fault is reported, not a mutation).
//! - `If`, `Block`, `Tuple`, `FieldGet`, `TupleIndex`, `Match`, `RecordLit`,
//!   `EnumVariant` — pure structure.
//! - `Range`, `ListLit`, `Interp` — they allocate, but the only object each
//!   touches is the one it just made.
//! - `MethodCall` — only when the catalog tagged it `Pure` (`v.len()`,
//!   `v.get(i)`, `text.len()`, …); impure methods (`v.push`, `v.set`) reject.
//! - `Call` — only to a prelude function that writes nothing it is given: the
//!   numeric helpers, `pi` and `e`, the collection constructors and the graph
//!   helpers ([`read_only_prelude`]).
//! - `Closure` — a literal, walked like any block: its body is in the
//!   expression, so the gate can see everything it would do.
//!
//! **What the gate cannot see, it refuses**, and that is a closure *value*: a
//! local that holds one, or anything else of function type that is not a
//! literal written in the expression. Its body is the program's, compiled
//! elsewhere, and it may write a binding it captured. So a call through one is
//! refused, and so is passing one to a method or a helper that would call it —
//! `p xs.map(f)` runs `f` exactly as `p f(1)` does. A function value is also
//! refused as the *result*: it has no readable form.
//!
//! Rejected besides: `out`/`dbg` (they write output), `panic`/`assert` (they
//! stop the program), `Read`/`Parse` (consume input + can fault on the cursor),
//! `FnValue` (a bare `fn` name — no readable form), and the diverging nodes
//! (`While`/`For`/`Loop`/`Break`/`Continue`/`Return` — they don't yield a value
//! in this context).
//!
//! The synthesized module declares no user `fn`, so a call to one never gets
//! here: it is `not defined` before the gate runs.
//!
//! Assignment is statement-only in Praxis (it cannot appear inside an
//! expression), so the expression walk never meets one; the *block* walk is
//! where an assignment in a `p` expression's block — or in a closure literal's
//! body — is rejected.

use praxis_stdlib::Purity;

use praxis_hir::capture::CaptureKind;
use praxis_hir::{NameTable, SymbolId, SymbolKind, TypedBlock, TypedExpr};
use praxis_typeck::{Type, TypeData, TypeDb};

/// What the gate needs from the module the expression was built in: which
/// symbol a call names, and which types are functions.
pub struct Module<'a> {
    pub names: &'a NameTable,
    pub db: &'a TypeDb,
}

impl Module<'_> {
    fn kind(&self, symbol: SymbolId) -> Option<SymbolKind> {
        self.names.get(symbol).map(|s| s.kind)
    }

    fn is_function(&self, ty: Type) -> bool {
        matches!(self.db.data(self.db.follow(ty)), TypeData::Func { .. })
    }
}

/// Check that `expr` (and every sub-expression) is read-only / pure / non-
/// diverging. Returns `Ok(())` if the whole tree is acceptable for `p EXPR`,
/// or `Err(reason)` describing the first rejecting node found.
///
/// The walk is structural and conservative: anything not explicitly accepted
/// is rejected. This is the safest default for a read-only evaluator.
pub fn assert_read_only(expr: &TypedExpr, module: &Module<'_>) -> Result<(), String> {
    if module.is_function(praxis_hir::expr_ty(expr)) {
        return Err(
            "a function value has no readable form — `p` prints values, so call it on one"
                .to_string(),
        );
    }
    walk_expr(expr, module)
}

/// Whether a call to the prelude function `name` is read-only, and why not when
/// it is not.
///
/// An **accept list**, so a prelude name added later is refused until someone
/// says it is safe. What the accepted ones share is that they write nothing they
/// are given: the numeric helpers and `pi`/`e` take and answer `Int`s and
/// `Float`s, a constructor answers a collection it just made — a list literal's
/// kind of read-only — and a graph helper builds its answer from the closures it
/// is handed, which [`walk_args`] requires to be literals the gate has walked.
fn read_only_prelude(name: &str) -> Result<(), String> {
    let accepted = praxis_stdlib::numeric_helper(name).is_some()
        || praxis_stdlib::graph_helper(name).is_some()
        || praxis_typeck::CollectionCtor::from_name(name).is_some()
        || matches!(name, "pi" | "e");
    match name {
        _ if accepted => Ok(()),
        "out" => Err("`out` writes to standard output — `p` prints the value itself".to_string()),
        "dbg" => Err("`dbg` writes to standard error — `p` prints the value itself".to_string()),
        "panic" | "assert" => Err(format!(
            "`{name}` stops the program — `p` evaluates a value against the stopped one"
        )),
        _ => Err(format!(
            "`{name}` is not a prelude function `p` knows to be read-only"
        )),
    }
}

/// The arguments of a call or a method call. A function-typed argument is
/// something the callee will *run*, so it must be a closure literal the gate
/// can walk; a closure value from anywhere else is the program's code, and the
/// gate cannot see what it does.
fn walk_args(args: &[TypedExpr], callee: &str, module: &Module<'_>) -> Result<(), String> {
    for arg in args {
        let mut bare = arg;
        while let TypedExpr::Paren {
            inner: Some(inner), ..
        } = bare
        {
            bare = inner;
        }
        if module.is_function(praxis_hir::expr_ty(arg))
            && !matches!(bare, TypedExpr::Closure { .. })
        {
            return Err(format!(
                "`{callee}` would call a closure value, and `p` cannot see what that closure \
                 does — write the closure out at the call"
            ));
        }
        walk_expr(arg, module)?;
    }
    Ok(())
}

fn walk_expr(e: &TypedExpr, module: &Module<'_>) -> Result<(), String> {
    match e {
        // --- Accepted leaves ---
        TypedExpr::Lit { .. } | TypedExpr::Path { .. } => Ok(()),

        // --- Accepted recursion (pure structure) ---
        TypedExpr::Bin { lhs, rhs, .. } => {
            walk_expr(lhs, module)?;
            walk_expr(rhs, module)
        }
        // A range allocates but mutates nothing, so `p 0..n` is read-only in the
        // sense §9.5 means: no command can change what the program computed.
        TypedExpr::Range { start, end, .. } => {
            walk_expr(start, module)?;
            walk_expr(end, module)
        }
        TypedExpr::Unary { operand, .. } => walk_expr(operand, module),
        TypedExpr::Paren { inner, .. } => {
            if let Some(inner) = inner {
                walk_expr(inner, module)
            } else {
                Ok(())
            }
        }
        TypedExpr::Block(b) => walk_block(b, module),
        TypedExpr::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            walk_expr(cond, module)?;
            walk_block(then_block, module)?;
            if let Some(eb) = else_block.as_deref() {
                walk_block(eb, module)?;
            }
            Ok(())
        }
        TypedExpr::Tuple { elements, .. } => {
            for el in elements {
                walk_expr(el, module)?;
            }
            Ok(())
        }
        // A list literal allocates a `Vec` and pushes into it, and both halves
        // are the expression's own: the only object either touches is the one
        // this node just made. That is the same read-only-ness `Range` has —
        // allocating is not mutating in the sense §9.5 means — and it is why the
        // `push`es here are not the `Impure` method-call rejection below. A
        // literal whose *elements* mutate is still rejected, by the recursion.
        TypedExpr::ListLit { elements, .. } => {
            for el in elements {
                walk_expr(el, module)?;
            }
            Ok(())
        }
        TypedExpr::RecordLit { fields, .. } => {
            for (_, init) in fields {
                walk_expr(init, module)?;
            }
            Ok(())
        }
        // An interpolated literal allocates a `Text` and renders each hole
        // through the value's `format` callback (§8.1, ADR-147). Both halves are
        // `Range`'s and `ListLit`'s kind of read-only: the only object either
        // touches is the one this node just made, and `format` is the same
        // callback the debugger's own renderer already calls on every value it
        // prints. A hole whose *expression* mutates is still rejected, by the
        // recursion.
        TypedExpr::Interp { parts, .. } => {
            for (_, hole) in parts {
                walk_expr(hole, module)?;
            }
            Ok(())
        }
        TypedExpr::FieldGet { receiver, .. } => walk_expr(receiver, module),
        // Reading a tuple element allocates nothing and mutates nothing, exactly
        // as reading a record field does.
        TypedExpr::TupleIndex { receiver, .. } => walk_expr(receiver, module),
        TypedExpr::EnumVariant { args, .. } => {
            for a in args {
                walk_expr(a, module)?;
            }
            Ok(())
        }
        TypedExpr::Match {
            scrutinee, arms, ..
        } => {
            walk_expr(scrutinee, module)?;
            for arm in arms {
                // A guard is code `p` would run too (ADR-176).
                if let Some(guard) = &arm.guard {
                    walk_expr(guard, module)?;
                }
                walk_expr(&arm.body, module)?;
            }
            Ok(())
        }
        TypedExpr::MethodCall {
            receiver,
            args,
            purity,
            name,
            ..
        } => {
            // The gate: only Pure methods pass. Impure methods (push/set/…)
            // mutate the receiver or allocate visibly.
            if *purity == Purity::Impure {
                return Err(format!(
                    "method `{name}` is impure (may mutate state) — `p` rejects mutating expressions"
                ));
            }
            walk_expr(receiver, module)?;
            walk_args(args, name, module)
        }
        // A call is read-only when it names a prelude function that writes
        // nothing it is given and its arguments are. Anything else it can name
        // here is a binding holding a closure — the synthesized module declares
        // no `fn` but `__p_expr` itself — and that closure's body is the
        // program's.
        TypedExpr::Call {
            callee,
            callee_name,
            args,
            callee_expr,
            ..
        } => {
            if callee_expr.is_some() {
                return Err(
                    "this calls a closure value, and `p` cannot see what that closure does"
                        .to_string(),
                );
            }
            match module.kind(*callee) {
                Some(SymbolKind::Builtin) => read_only_prelude(callee_name)?,
                Some(SymbolKind::Var | SymbolKind::Param) => {
                    return Err(format!(
                        "`{callee_name}` holds a closure, and `p` cannot see what calling it \
                         would do"
                    ));
                }
                _ => {
                    return Err(format!(
                        "`{callee_name}` is a function, and `p` cannot see what calling it \
                         would do"
                    ));
                }
            }
            walk_args(args, callee_name, module)
        }
        // A literal's body is in the expression, so the gate walks it like any
        // block: an assignment there — to a captured binding or a local of its
        // own — or an impure method is refused like one anywhere else. A
        // capture held in a shared cell is one something writes, so it is
        // refused by name even before the write is found.
        TypedExpr::Closure { body, captures, .. } => {
            if let Some(written) = captures.iter().find(|c| c.kind == CaptureKind::ByCell) {
                return Err(format!(
                    "the closure captures `{}`, which is assigned — `p` rejects mutating \
                     expressions",
                    written.name
                ));
            }
            walk_block(body, module)
        }

        // --- Rejected: input consumption, divergence, function values ---
        TypedExpr::Read { .. } => {
            Err("`read` consumes input and may fault — `p` rejects it".to_string())
        }
        TypedExpr::Parse { .. } => {
            Err("`parse` consumes input and may fault — `p` rejects it".to_string())
        }
        // A bare `fn` name captures nothing and mutates nothing — but `p double`
        // would allocate a closure whose adapter the crash generation has no
        // code for, and the value is not something the user can do anything with
        // in a read-only prompt. Rejected with every other function value that
        // is not a literal the gate walked (`assert_read_only`, `walk_args`).
        TypedExpr::FnValue { .. } => {
            Err("a function value has no readable form — `p` rejects it".to_string())
        }
        TypedExpr::While { .. } => {
            Err("`while` diverges — `p` evaluates a single value".to_string())
        }
        TypedExpr::For { .. } => Err("`for` diverges — `p` evaluates a single value".to_string()),
        TypedExpr::Loop { .. } => Err("`loop` diverges — `p` evaluates a single value".to_string()),
        TypedExpr::Break { .. } => {
            Err("`break` diverges — `p` evaluates a single value".to_string())
        }
        TypedExpr::Continue { .. } => {
            Err("`continue` diverges — `p` evaluates a single value".to_string())
        }
        TypedExpr::Return { .. } => {
            Err("`return` diverges — `p` evaluates a single value".to_string())
        }
    }
}

/// Walk a block's statements + tail. Statement-level `Var`/`Assign` can appear
/// inside a `Block` or `If` arm; `Assign`, `IndexAssign` and `FieldAssign` are
/// mutations and must reject.
///
/// A `var` **declaration** is not one of them. `var` is the one binding form
/// (ADR-125), not an announcement of intent to mutate, so refusing it would
/// refuse every `p` expression that names an intermediate value. Declaring a
/// fresh local mutates nothing; the write that would is
/// [`Assign`](praxis_hir::TypedStmt::Assign), and that is rejected on its own
/// account two arms down.
fn walk_block(b: &TypedBlock, module: &Module<'_>) -> Result<(), String> {
    for stmt in &b.stmts {
        use praxis_hir::TypedStmt;
        match stmt {
            TypedStmt::Var { init, .. } => walk_expr(init, module)?,
            TypedStmt::Assign { .. } => {
                return Err("assignment mutates — `p` rejects mutating expressions".to_string());
            }
            // `m[key] = v` mutates the collection, which is a stronger reason to
            // reject than a local assignment's: the write outlives the
            // expression (ADR-034).
            TypedStmt::IndexAssign { .. } => {
                return Err(
                    "an indexed assignment mutates a collection — `p` rejects mutating \
                     expressions"
                        .to_string(),
                );
            }
            // `p.x = 5` mutates the record, and for the same reason: the write
            // outlives the expression, so a faulted state the user is inspecting
            // would not be the one it faulted in.
            TypedStmt::FieldAssign { .. } => {
                return Err(
                    "a field assignment mutates a record — `p` rejects mutating expressions"
                        .to_string(),
                );
            }
            TypedStmt::Expr(e) => walk_expr(e, module)?,
            // A `:bp` in a `p` expression would stop the debugger inside its own
            // evaluation — a stop whose frame chain is the synthetic function
            // (DBG-05), not the program's. Rejected as the mutation of the
            // *session* it is, and the message says so rather than talking about
            // purity, because the expression really is pure.
            TypedStmt::Breakpoint(_) => {
                return Err(
                    "a `:bp` marker stops a running program — `p` evaluates an expression \
                     against a snapshot, so there is nothing here to stop"
                        .to_string(),
                );
            }
        }
    }
    if !b.tail_bps.is_empty() {
        return Err(
            "a `:bp` marker stops a running program — `p` evaluates an expression against \
             a snapshot, so there is nothing here to stop"
                .to_string(),
        );
    }
    walk_expr(&b.tail, module)
}

#[cfg(test)]
mod tests {
    use super::*;
    use praxis_hir::{BinOp, Lit, TypedExpr};
    use praxis_stdlib::Purity;
    use praxis_typeck::TypeData;

    /// Build a minimal `TypeDb` + helpers to mint typed exprs for the walk.
    fn mk_db() -> praxis_typeck::TypeDb {
        praxis_typeck::TypeDb::new()
    }

    /// The gate over `e`, in a module with no symbols: enough for every node
    /// these tests build, none of which is a call.
    fn check(db: &praxis_typeck::TypeDb, e: &TypedExpr) -> Result<(), String> {
        let names = praxis_hir::NameTable::default();
        assert_read_only(e, &Module { names: &names, db })
    }

    fn lit_int(db: &mut praxis_typeck::TypeDb) -> TypedExpr {
        TypedExpr::Lit {
            value: Lit::Int(1),
            ty: db.int(),
            span: (0, 0),
        }
    }

    fn bin_int(db: &mut praxis_typeck::TypeDb, lhs: TypedExpr, rhs: TypedExpr) -> TypedExpr {
        TypedExpr::Bin {
            op: BinOp::Add,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
            ty: db.int(),
            span: (0, 0),
        }
    }

    #[test]
    fn accepts_lit_and_path() {
        let mut db = mk_db();
        let one = lit_int(&mut db);
        assert!(check(&db, &one).is_ok());
        let path = TypedExpr::Path {
            symbol: praxis_hir::SymbolId(0),
            ty: db.int(),
            span: (0, 0),
        };
        assert!(check(&db, &path).is_ok());
    }

    #[test]
    fn accepts_pure_arithmetic() {
        let mut db = mk_db();
        let one = lit_int(&mut db);
        let two = TypedExpr::Lit {
            value: Lit::Int(2),
            ty: db.int(),
            span: (0, 0),
        };
        let expr = bin_int(&mut db, one, two);
        assert!(check(&db, &expr).is_ok());
    }

    #[test]
    fn rejects_impure_method_call() {
        let mut db = mk_db();
        let receiver = TypedExpr::Path {
            symbol: praxis_hir::SymbolId(0),
            ty: db.int(),
            span: (0, 0),
        };
        let arg = lit_int(&mut db);
        let call = TypedExpr::MethodCall {
            receiver: Box::new(receiver),
            name: "push".to_string(),
            lowering_symbol: Some(praxis_stdlib::abi::RuntimeSymbol::VecPush),
            receiver_is_iterable: false,
            args: vec![arg],
            purity: Purity::Impure,
            ty: db.unit(),
            span: (0, 0),
        };
        let err = check(&db, &call).unwrap_err();
        assert!(err.contains("impure"), "{err}");
        assert!(err.contains("push"), "{err}");
    }

    /// **ADR-176.** A match guard is code `p` would run, so an impure call in a
    /// guard is refused exactly as one in the arm's body is — and a pure guard
    /// passes.
    #[test]
    fn rejects_an_impure_call_in_a_match_guard() {
        let mut db = mk_db();
        let receiver = TypedExpr::Path {
            symbol: praxis_hir::SymbolId(0),
            ty: db.int(),
            span: (0, 0),
        };
        let arg = lit_int(&mut db);
        let push = TypedExpr::MethodCall {
            receiver: Box::new(receiver),
            name: "push".to_string(),
            lowering_symbol: Some(praxis_stdlib::abi::RuntimeSymbol::VecPush),
            receiver_is_iterable: false,
            args: vec![arg],
            purity: Purity::Impure,
            ty: db.unit(),
            span: (0, 0),
        };
        let matched = |guard: TypedExpr, db: &mut praxis_typeck::TypeDb| TypedExpr::Match {
            scrutinee: Box::new(lit_int(db)),
            arms: vec![praxis_hir::TypedMatchArm {
                pattern: praxis_hir::TypedPattern::Wildcard,
                guard: Some(guard),
                body: lit_int(db),
            }],
            ty: db.int(),
            span: (0, 0),
        };
        let impure = matched(push, &mut db);
        let err = check(&db, &impure).unwrap_err();
        assert!(err.contains("push"), "{err}");
        let pure_guard = TypedExpr::Lit {
            value: Lit::Bool(true),
            ty: db.bool(),
            span: (0, 0),
        };
        let pure = matched(pure_guard, &mut db);
        assert!(check(&db, &pure).is_ok());
    }

    #[test]
    fn accepts_pure_method_call() {
        let mut db = mk_db();
        let receiver = TypedExpr::Path {
            symbol: praxis_hir::SymbolId(0),
            ty: db.int(),
            span: (0, 0),
        };
        let call = TypedExpr::MethodCall {
            receiver: Box::new(receiver),
            name: "len".to_string(),
            lowering_symbol: Some(praxis_stdlib::abi::RuntimeSymbol::VecLen),
            receiver_is_iterable: false,
            args: vec![],
            purity: Purity::Pure,
            ty: db.int(),
            span: (0, 0),
        };
        assert!(check(&db, &call).is_ok());
    }

    /// `p [1, 2]` is read-only: the `Vec` it builds and the pushes that fill it
    /// are both the expression's own, so nothing the program computed changes.
    ///
    /// The pushes are the reason this needs saying — `push` is the catalog's
    /// canonical `Impure` row, and the rejection above is what a literal *looks*
    /// like from the runtime's side.
    #[test]
    fn accepts_a_list_literal_and_still_rejects_an_impure_element() {
        let mut db = mk_db();
        let int = db.int();
        let vec_int = db.vec(int);
        let elements = vec![lit_int(&mut db), lit_int(&mut db)];
        let list = TypedExpr::ListLit {
            elements,
            ty: vec_int,
            span: (0, 0),
        };
        assert!(check(&db, &list).is_ok());
        // The empty one too.
        assert!(
            check(
                &db,
                &TypedExpr::ListLit {
                    elements: vec![],
                    ty: vec_int,
                    span: (0, 0),
                }
            )
            .is_ok()
        );

        // …and an element that mutates is still rejected, by the recursion.
        let receiver = TypedExpr::Path {
            symbol: praxis_hir::SymbolId(0),
            ty: db.int(),
            span: (0, 0),
        };
        let impure = TypedExpr::MethodCall {
            receiver: Box::new(receiver),
            name: "push".to_string(),
            lowering_symbol: Some(praxis_stdlib::abi::RuntimeSymbol::VecPush),
            receiver_is_iterable: false,
            args: vec![lit_int(&mut db)],
            purity: Purity::Impure,
            ty: db.unit(),
            span: (0, 0),
        };
        let err = check(
            &db,
            &TypedExpr::ListLit {
                elements: vec![impure],
                ty: vec_int,
                span: (0, 0),
            },
        )
        .unwrap_err();
        assert!(err.contains("impure"), "{err}");
    }

    #[test]
    fn rejects_impure_method_inside_pure_arithmetic() {
        // `1 + v.push(2)` — the impure call is nested; the walk must find it.
        let mut db = mk_db();
        let one = lit_int(&mut db);
        let receiver = TypedExpr::Path {
            symbol: praxis_hir::SymbolId(0),
            ty: db.int(),
            span: (0, 0),
        };
        let impure = TypedExpr::MethodCall {
            receiver: Box::new(receiver),
            name: "push".to_string(),
            lowering_symbol: Some(praxis_stdlib::abi::RuntimeSymbol::VecPush),
            receiver_is_iterable: false,
            args: vec![lit_int(&mut db)],
            purity: Purity::Impure,
            ty: db.unit(),
            span: (0, 0),
        };
        let expr = bin_int(&mut db, one, impure);
        assert!(check(&db, &expr).is_err());
    }

    #[test]
    fn rejects_read_and_parse() {
        let mut db = mk_db();
        // Any real plan id will do — the gate rejects the *node*, not the plan.
        // `PlanId` is a `NonZeroU32`, so `0` is not spellable here: the HIR's
        // failure sentinel cannot name the first plan a program registers.
        let plan = praxis_hir::PlanId::from_raw(1).expect("1 is a plan id");
        let read = TypedExpr::Read {
            plan,
            ty: db.int(),
            span: (0, 0),
        };
        assert!(check(&db, &read).unwrap_err().contains("read"));
        let parse = TypedExpr::Parse {
            text: Box::new(lit_int(&mut db)),
            plan,
            ty: db.int(),
            span: (0, 0),
        };
        assert!(check(&db, &parse).unwrap_err().contains("parse"));
    }

    #[test]
    fn rejects_diverging_nodes() {
        let mut db = mk_db();
        // Build a few diverging-shape exprs with minimal fields; the walk
        // rejects on the variant before inspecting fields.
        let ty = db.int();
        let loop_ = TypedExpr::Loop {
            body: Box::new(praxis_hir::TypedBlock {
                stmts: vec![],
                tail: TypedExpr::Lit {
                    value: Lit::Int(0),
                    ty,
                    span: (0, 0),
                },
                ty,
                tail_bps: Vec::new(),
            }),
            ty,
            span: (0, 0),
        };
        assert!(check(&db, &loop_).unwrap_err().contains("loop"));
    }

    #[test]
    fn type_data_scalar_int_round_trips() {
        // The TypeDb renders Int as "Int" — the printer the evaluator uses to
        // synthesize param annotations.
        let mut db = mk_db();
        let i = db.int();
        assert!(matches!(db.data(db.follow(i)), TypeData::Scalar(_)));
        assert_eq!(db.render(i), "Int");
    }
}
