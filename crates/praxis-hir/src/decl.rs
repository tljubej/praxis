//! The declaration pass and the sealed type environment.
//!
//! Two things happen before a single expression is inferred:
//!
//! 1. **Type declarations.** Every top-level `struct` and `enum` is registered
//!    in the [`TypeDb`], in *dependency order* rather than source order, and its
//!    [`Type`] is recorded against the symbol the resolver minted for its name.
//! 2. **Function signatures.** Every top-level `fn` gets a monomorphic
//!    placeholder variable, so a call to one declared later unifies against the
//!    same variable that declaration will resolve.
//!
//! Both land in a [`TypeEnv`] that is **sealed** — it has no mutator outside
//! this module — so "a type name the resolver accepted, with no `Type`" is not
//! a state expression inference can observe. Inferring in source order would
//! reach it: `fn bad(p: Point)` above `struct Point { … }` would read a symbol
//! whose scheme is still `None`, degrade the annotation to a fresh variable,
//! and check nothing.
//!
//! Resolving an annotation to a [`Type`] also lives here, in [`Annotations`],
//! because the declaration pass and inference must do it the same way: a name
//! in type position resolves through the symbol the *resolver* bound it to
//! (`type_refs`), not through a scope lookup at the point of use. That is what
//! makes a user `enum` reachable at all: a lookup keyed on `SymbolKind::Struct`
//! answers `None` for everything else, and the `enum` annotation degrades to a
//! fresh variable.

use std::collections::{HashMap, HashSet};

use praxis_ast::{AstNode, EnumItem, FnItem, SourceFile, StructItem, TypeRef};
use praxis_source::{Diagnostic, FileId, FileSpan};
use praxis_syntax::{SyntaxKind, SyntaxNode, SyntaxToken, span_bridge::range_to_span};
use praxis_typeck::{
    CollectionArgs, CollectionCtor, EnumVariantDef, FieldSet, ScalarType, Scheme, Type, TypeDb,
    VariantSet,
};
use rowan::TextRange;

use crate::name_table::NameTable;
use crate::symbol::SymbolId;

/// The type of every name that denotes a type, and the signature placeholder of
/// every function in the declaration group.
///
/// Sealed: [`declare`] is the only constructor and there is no way to add an
/// entry from outside this module, so inference reads a total environment or a
/// definite absence — never a half-built one.
#[derive(Debug, Default)]
pub(crate) struct TypeEnv {
    types: HashMap<SymbolId, Type>,
    signatures: HashMap<SymbolId, Type>,
}

impl TypeEnv {
    /// The type a `struct`/`enum` name denotes, if `symbol` is one.
    pub(crate) fn ty(&self, symbol: SymbolId) -> Option<Type> {
        self.types.get(&symbol).copied()
    }

    /// The signature placeholder of a function in this declaration group.
    pub(crate) fn signature(&self, symbol: SymbolId) -> Option<Type> {
        self.signatures.get(&symbol).copied()
    }
}

/// Run the declaration pass over `root` and return the sealed environment.
///
/// `decls` and `type_refs` come from name resolution: the first says which
/// symbol a declaration site minted, the second which symbol a name *in type
/// position* resolved to.
pub(crate) fn declare(
    file: FileId,
    root: &SourceFile,
    decls: &HashMap<TextRange, SymbolId>,
    type_refs: &HashMap<TextRange, SymbolId>,
    db: &mut TypeDb,
    names: &mut NameTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeEnv {
    let mut pass = Declare {
        file,
        db,
        names,
        decls,
        type_refs,
        diagnostics,
        env: TypeEnv::default(),
    };
    pass.declare_types(root);
    pass.declare_signatures(root);
    pass.env
}

/// One type declaration, paired with the symbol its name minted.
struct TypeDecl {
    symbol: SymbolId,
    item: TypeItem,
}

enum TypeItem {
    Struct(StructItem),
    Enum(EnumItem),
}

impl TypeItem {
    fn syntax(&self) -> &SyntaxNode {
        match self {
            TypeItem::Struct(s) => s.syntax(),
            TypeItem::Enum(e) => e.syntax(),
        }
    }
}

struct Declare<'a> {
    file: FileId,
    db: &'a mut TypeDb,
    names: &'a mut NameTable,
    decls: &'a HashMap<TextRange, SymbolId>,
    type_refs: &'a HashMap<TextRange, SymbolId>,
    diagnostics: &'a mut Vec<Diagnostic>,
    env: TypeEnv,
}

impl Declare<'_> {
    fn file_span(&self, range: TextRange) -> FileSpan {
        FileSpan::new(self.file, range_to_span(range))
    }

    fn annotations(&mut self) -> Annotations<'_> {
        Annotations {
            file: self.file,
            db: self.db,
            env: &self.env,
            type_refs: self.type_refs,
            diagnostics: self.diagnostics,
        }
    }

    /// Register every top-level type declaration, a declaration whose
    /// dependencies are all registered first.
    ///
    /// Source order is not dependency order: resolution is two-pass precisely
    /// so a `struct` name is visible above its declaration, which means a pass
    /// registering in source order can resolve a name whose type does not exist
    /// yet.
    ///
    /// # A declaration that never becomes ready is recursive, and is reported
    ///
    /// **ADR-063.** The loop below stalls when every remaining declaration waits
    /// on another remaining one, which means at least one of them reaches
    /// *itself*: `struct Node { next: Node }`, or `struct A { b: B }` /
    /// `struct B { a: A }`. Recursive types are a language feature this compiler
    /// does not have (ADR-052), and declaring the stalled remainder anyway would
    /// fall back to a **fresh type variable** per recursive member — which
    /// unifies with everything, so `struct Node { next: Node, value: Int }`
    /// would accept `Node { next: 7, value: 1 }` and run it.
    ///
    /// The cycle members are reported (`N006`) and then registered with what is
    /// known, which is still a fresh variable: the declaration has been reported,
    /// and a second report per use of it would be a cascade. The loop then
    /// **resumes**, because a declaration that was only waiting *behind* a cycle
    /// is not itself recursive and must still get a real type — `struct C { a: A }`
    /// written above a recursive `A`/`B` pair is an ordinary declaration.
    fn declare_types(&mut self, root: &SourceFile) {
        let mut pending: Vec<TypeDecl> = root
            .stmts()
            .filter_map(|node| {
                let item = if let Some(s) = StructItem::cast(node.clone()) {
                    TypeItem::Struct(s)
                } else {
                    TypeItem::Enum(EnumItem::cast(node)?)
                };
                let name = match &item {
                    TypeItem::Struct(s) => s.name(),
                    TypeItem::Enum(e) => e.name(),
                }?;
                let symbol = self.decls.get(&name.text_range()).copied()?;
                Some(TypeDecl { symbol, item })
            })
            .collect();
        let mut undeclared: HashSet<SymbolId> = pending.iter().map(|d| d.symbol).collect();
        loop {
            // Everything whose dependencies are all in, in dependency order.
            while let Some(i) = pending
                .iter()
                .position(|d| !mentions(d, &undeclared, self.type_refs))
            {
                let decl = pending.remove(i);
                undeclared.remove(&decl.symbol);
                self.declare_one(&decl);
            }
            if pending.is_empty() {
                return;
            }
            // Stalled. Every remaining declaration mentions another remaining
            // one, so following mentions from any of them stays inside a finite
            // set and must revisit a node: there is a cycle, and `recursive` is
            // never empty here. It is computed rather than asserted so a future
            // change to `mentions` cannot turn a wrong answer into an infinite
            // loop; if it ever *is* empty, the fallback declares the remainder
            // and the pass still terminates.
            let recursive = self_referring(&pending, self.type_refs);
            if recursive.is_empty() {
                for decl in std::mem::take(&mut pending) {
                    self.declare_one(&decl);
                }
                return;
            }
            let cycle: HashSet<SymbolId> = recursive.iter().map(|&i| pending[i].symbol).collect();
            // Back to front, so the earlier indices stay valid.
            for i in recursive.into_iter().rev() {
                let decl = pending.remove(i);
                self.report_recursive(&decl, &cycle);
                undeclared.remove(&decl.symbol);
                self.declare_one(&decl);
            }
        }
    }

    /// Report `decl` as a recursive type declaration (`N006`), naming the other
    /// members of `cycle` it mentions directly.
    fn report_recursive(&mut self, decl: &TypeDecl, cycle: &HashSet<SymbolId>) {
        let name_tok = match &decl.item {
            TypeItem::Struct(s) => s.name(),
            TypeItem::Enum(e) => e.name(),
        };
        let Some(name_tok) = name_tok else { return };
        let through: Vec<String> = mentioned_types(decl, self.type_refs)
            .into_iter()
            .filter(|s| *s != decl.symbol && cycle.contains(s))
            .filter_map(|s| self.names.get(s).map(|sym| sym.name.clone()))
            .collect();
        let at = self.file_span(name_tok.text_range());
        self.diagnostics
            .push(crate::diagnostics::recursive_type_declaration(
                at,
                name_tok.text(),
                &through,
            ));
    }

    fn declare_one(&mut self, decl: &TypeDecl) {
        match &decl.item {
            TypeItem::Struct(s) => self.declare_struct(decl.symbol, s),
            TypeItem::Enum(e) => self.declare_enum(decl.symbol, e),
        }
    }

    /// Register a `struct` declaration's type (§4.5): resolve each field's
    /// annotation, build the `RecordDef`, and record the resulting `Type`.
    fn declare_struct(&mut self, symbol: SymbolId, item: &StructItem) {
        let Some(name_tok) = item.name() else { return };
        let range = name_tok.text_range();
        let mut fields = Vec::new();
        if let Some(fl) = item.field_list() {
            for f in fl.fields() {
                let fname = f.name().map(|t| t.text().to_string()).unwrap_or_default();
                let fty = self.resolve_or_fresh(f.ty().as_ref());
                fields.push((fname, fty));
            }
        }
        let fields = match FieldSet::from_pairs(fields) {
            Ok(fields) => fields,
            Err(praxis_typeck::TypeCtorError::DuplicateField(dup)) => {
                self.diagnostics.push(crate::diagnostics::duplicate_member(
                    self.file_span(range),
                    "field",
                    &dup,
                ));
                return;
            }
            Err(_) => return,
        };
        let name = name_tok.text().to_string();
        let ty = self.db.record(Some(name), fields);
        self.bind_type(symbol, ty);
    }

    /// Register an `enum` declaration's type (§4.6) and give each variant
    /// constructor a type: `(payload…) -> Enum`, or the enum type itself for a
    /// payload-less variant (which is used as a path, not a call).
    fn declare_enum(&mut self, symbol: SymbolId, item: &EnumItem) {
        let Some(name_tok) = item.name() else { return };
        let range = name_tok.text_range();
        let mut variants = Vec::new();
        // (variant name, payload types, declaration range) for the constructors.
        let mut variant_info: Vec<(Vec<Type>, TextRange)> = Vec::new();
        for v in item.variants() {
            let vname = v.name().map(|t| t.text().to_string()).unwrap_or_default();
            let payload: Vec<Type> = v
                .payload_types()
                .unwrap_or_default()
                .iter()
                .map(|t| self.resolve_or_fresh(Some(t)))
                .collect();
            // One payload representation: an empty payload vec *is* a
            // payload-less variant (`EnumVariantDef::bare`), so this arm needs
            // no special case for one.
            variants.push(EnumVariantDef::new(vname, payload.clone()));
            if let Some(vtok) = v.name() {
                variant_info.push((payload, vtok.text_range()));
            }
        }
        let variants = match VariantSet::new(variants) {
            Ok(variants) => variants,
            Err(praxis_typeck::TypeCtorError::DuplicateVariant(dup)) => {
                self.diagnostics.push(crate::diagnostics::duplicate_member(
                    self.file_span(range),
                    "variant",
                    &dup,
                ));
                return;
            }
            Err(_) => return,
        };
        let name = name_tok.text().to_string();
        let enum_ty = self.db.enum_(Some(name), variants);
        self.bind_type(symbol, enum_ty);
        for (payload, vrange) in &variant_info {
            let Some(vsymbol) = self.decls.get(vrange).copied() else {
                continue;
            };
            let ctor_ty = if payload.is_empty() {
                enum_ty
            } else {
                self.db.func(payload.clone(), enum_ty)
            };
            if let Some(sym) = self.names.get_mut(vsymbol) {
                sym.scheme = Some(Scheme::monotype(ctor_ty));
            }
        }
    }

    /// Record `ty` as what `symbol` denotes, in the environment *and* on the
    /// symbol itself (which is what hover and the record-literal path read).
    fn bind_type(&mut self, symbol: SymbolId, ty: Type) {
        self.env.types.insert(symbol, ty);
        if let Some(sym) = self.names.get_mut(symbol) {
            sym.scheme = Some(Scheme::monotype(ty));
        }
    }

    fn resolve_or_fresh(&mut self, ty: Option<&TypeRef>) -> Type {
        match ty.and_then(|t| self.annotations().resolve(t)) {
            Some(t) => t,
            None => self.db.fresh_var(),
        }
    }

    /// Mint the signature placeholder of every top-level `fn`.
    ///
    /// The placeholder is a plain variable, minted at whatever level the caller
    /// has open — which must be the group's body level, not the level the group
    /// binds at: unifying it with the derived function type lowers that type's
    /// variables to the placeholder's level, so a placeholder one level out
    /// would clamp every parameter and result and no signature could ever
    /// generalize.
    fn declare_signatures(&mut self, root: &SourceFile) {
        for stmt in root.stmts() {
            let Some(item) = FnItem::cast(stmt) else {
                continue;
            };
            let Some(name_tok) = item.name() else {
                continue;
            };
            // A `fn` with no `decls` entry is one resolution refused: a nested
            // function or the second of a duplicate pair. Both are already
            // reported (N005 / N004) and neither gets a signature.
            let Some(symbol) = self.decls.get(&name_tok.text_range()).copied() else {
                continue;
            };
            let placeholder = self.db.fresh_var();
            self.env.signatures.insert(symbol, placeholder);
            if let Some(sym) = self.names.get_mut(symbol) {
                sym.scheme = Some(Scheme::monotype(placeholder));
            }
        }
    }
}

/// Whether any type name written inside `decl` resolves to a symbol that has
/// not been registered yet.
fn mentions(
    decl: &TypeDecl,
    undeclared: &HashSet<SymbolId>,
    type_refs: &HashMap<TextRange, SymbolId>,
) -> bool {
    mentioned_types(decl, type_refs)
        .iter()
        .any(|symbol| undeclared.contains(symbol))
}

/// Every type symbol an annotation inside `decl` names, in source order, each
/// once.
///
/// Only annotation tokens are in `type_refs`, so the declaration's own name, its
/// field names and its variant names never appear — which is what makes
/// `struct Node { node: Int }` not a self-reference and `struct Node { next: Node }`
/// one.
fn mentioned_types(decl: &TypeDecl, type_refs: &HashMap<TextRange, SymbolId>) -> Vec<SymbolId> {
    let mut seen = Vec::new();
    for e in decl.item.syntax().descendants_with_tokens() {
        let rowan::NodeOrToken::Token(t) = e else {
            continue;
        };
        if t.kind() != SyntaxKind::Ident {
            continue;
        }
        if let Some(&symbol) = type_refs.get(&t.text_range())
            && !seen.contains(&symbol)
        {
            seen.push(symbol);
        }
    }
    seen
}

/// The indices of the declarations in `pending` that can reach **themselves**
/// through the mention graph — the ones that are genuinely recursive.
///
/// A stalled topological pass leaves more than the cycle behind: a declaration
/// that merely *waits on* a cycle member is stuck too, and it is not the mistake.
/// `struct C { a: A }` above a recursive `A`/`B` pair is a perfectly ordinary
/// declaration and gets a real type once the pair is out of the way, so it must
/// not be reported and must not be registered with a variable.
///
/// The graph is small (one node per type declaration in the file) and the search
/// is a plain depth-first reachability per node, which is the clearest way to say
/// "reaches itself". An SCC algorithm would answer the same question for the same
/// nodes with more machinery.
fn self_referring(pending: &[TypeDecl], type_refs: &HashMap<TextRange, SymbolId>) -> Vec<usize> {
    let edges: Vec<Vec<SymbolId>> = pending
        .iter()
        .map(|d| mentioned_types(d, type_refs))
        .collect();
    let index_of = |symbol: SymbolId| pending.iter().position(|d| d.symbol == symbol);
    (0..pending.len())
        .filter(|&start| {
            let mut seen: HashSet<usize> = HashSet::new();
            let mut stack: Vec<usize> = vec![start];
            while let Some(node) = stack.pop() {
                for next in edges[node].iter().filter_map(|s| index_of(*s)) {
                    if next == start {
                        return true;
                    }
                    if seen.insert(next) {
                        stack.push(next);
                    }
                }
            }
            false
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Annotations
// ---------------------------------------------------------------------------

/// Resolving a written type annotation to a [`Type`].
///
/// Borrows exactly what that needs, so the declaration pass (still building the
/// environment) and inference (reading a sealed one) resolve annotations
/// through the same code rather than two near-duplicates.
pub(crate) struct Annotations<'a> {
    file: FileId,
    db: &'a mut TypeDb,
    env: &'a TypeEnv,
    type_refs: &'a HashMap<TextRange, SymbolId>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl<'a> Annotations<'a> {
    pub(crate) fn new(
        file: FileId,
        db: &'a mut TypeDb,
        env: &'a TypeEnv,
        type_refs: &'a HashMap<TextRange, SymbolId>,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> Annotations<'a> {
        Annotations {
            file,
            db,
            env,
            type_refs,
            diagnostics,
        }
    }

    fn file_span(&self, range: TextRange) -> FileSpan {
        FileSpan::new(self.file, range_to_span(range))
    }

    /// Resolve a written annotation. `None` means the annotation named
    /// something with no type — already reported by resolution as `N002`/`N003`,
    /// or by this pass as `Y007` — and the caller falls back to inference.
    pub(crate) fn resolve(&mut self, ty: &TypeRef) -> Option<Type> {
        // The wrapper accepts all four annotation node kinds, so its node is
        // already the thing to dispatch on.
        self.resolve_node(ty.syntax())
    }

    /// Resolve one annotation node. Total over the four node kinds
    /// [`SyntaxKind::is_type_node`] admits; anything else is `None`.
    fn resolve_node(&mut self, node: &SyntaxNode) -> Option<Type> {
        match node.kind() {
            SyntaxKind::TYPE_REF => self.resolve_named_or_grouped(node),
            SyntaxKind::RECORD_TYPE => self.resolve_record_type(node),
            SyntaxKind::TUPLE_TYPE => {
                let els = self.resolve_children(node);
                Some(tuple_or_degenerate(self.db, els))
            }
            SyntaxKind::FN_TYPE => {
                // An FN_TYPE node has a param-type group (a TYPE_REF group or a
                // TUPLE_TYPE) and a result type, separated by `->`.
                let mut parts = self.resolve_children(node);
                if parts.len() >= 2 {
                    let result = parts.pop().expect(">=2 elements");
                    let params = self.flatten_param_group(parts.pop().expect(">=2 elements"));
                    Some(self.db.func(params, result))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// The three shapes that wear the `TYPE_REF` kind, told apart by what the
    /// node holds rather than by where it was found:
    ///
    /// - `Int` — a bare name: an `Ident` token of this node itself.
    /// - `Vec[Int]` — a collection: no `Ident` of its own; the *first* type-node
    ///   child holds the constructor name and the rest are its arguments (the
    ///   parser emits the name as its own `TYPE_REF`, then reopens at a
    ///   checkpoint to wrap the brackets).
    /// - `(T)` — a parenthesized group: exactly one type-node child and no name.
    ///   `()` is the degenerate case and is [`Unit`](praxis_typeck::TypeData::Unit),
    ///   which is what makes `() -> Int` a nullary function type rather than one
    ///   taking an invented variable.
    fn resolve_named_or_grouped(&mut self, node: &SyntaxNode) -> Option<Type> {
        if let Some(name) = direct_ident(node) {
            return self.named_type(&name);
        }
        let children: Vec<_> = node
            .children()
            .filter(|c| c.kind().is_type_node())
            .collect();
        match children.split_first() {
            None => Some(self.db.unit()),
            Some((only, [])) => self.resolve_node(only),
            Some((ctor, args)) => {
                let name = direct_ident(ctor)?;
                let type_args: Vec<Type> = args
                    .iter()
                    .map(|c| self.resolve_node(c).unwrap_or_else(|| self.db.fresh_var()))
                    .collect();
                self.collection_from_name(name.text(), type_args, node.text_range())
            }
        }
    }

    /// `{ name: T, … }` — an anonymous record type (§5.6, ADR-187).
    ///
    /// Built through the same [`TypeDb::record`] a record *literal* is, so an
    /// annotation and a value of one field set are one type, and the shape has
    /// one canonical field order whichever was written first (ADR-152). A field
    /// whose type does not resolve becomes a fresh variable, as a tuple element
    /// does, so one bad field does not discard the shape. A field named twice is
    /// `Y008`, as it is in a `struct`, and builds no record: which of the two
    /// types the program meant is not a question this can answer.
    fn resolve_record_type(&mut self, node: &SyntaxNode) -> Option<Type> {
        let list = node
            .children()
            .find(|c| c.kind() == SyntaxKind::FIELD_LIST)?;
        let mut fields: Vec<(String, Type)> = Vec::new();
        let mut repeated = false;
        for field in list.children().filter(|c| c.kind() == SyntaxKind::FIELD) {
            // A field with no name is the parser's to report, and has been.
            let Some(name) = direct_ident(&field) else {
                continue;
            };
            let ty = field
                .children()
                .find(|c| c.kind().is_type_node())
                .and_then(|t| self.resolve_node(&t))
                .unwrap_or_else(|| self.db.fresh_var());
            if fields.iter().any(|(seen, _)| seen == name.text()) {
                let at = self.file_span(name.text_range());
                self.diagnostics.push(crate::diagnostics::duplicate_member(
                    at,
                    "field",
                    name.text(),
                ));
                repeated = true;
                continue;
            }
            fields.push((name.text().to_string(), ty));
        }
        if repeated {
            return None;
        }
        // The check above is what makes this infallible: `FieldSet` refuses a
        // repeated name and there is no other way to build one.
        let set = FieldSet::from_pairs(fields).ok()?;
        Some(self.db.record(None, set))
    }

    /// Resolve every type-node child of `node`, in order. An unresolvable child
    /// becomes a fresh variable so one bad element does not discard the shape.
    fn resolve_children(&mut self, node: &SyntaxNode) -> Vec<Type> {
        node.children()
            .filter(|c| c.kind().is_type_node())
            .collect::<Vec<_>>()
            .iter()
            .map(|c| self.resolve_node(c).unwrap_or_else(|| self.db.fresh_var()))
            .collect()
    }

    /// Given a type that represents a parameter group, return the parameter
    /// types. `(A, B)` (a tuple type) flattens to `[A, B]`, `()` to no
    /// parameters at all, and anything else stays `[itself]`.
    fn flatten_param_group(&mut self, ty: Type) -> Vec<Type> {
        let rep = self.db.follow(ty);
        match self.db.data(rep) {
            praxis_typeck::TypeData::Tuple(els) => els.clone(),
            praxis_typeck::TypeData::Unit => Vec::new(),
            // A single param: the type itself, not a re-interned copy of its
            // shape — the representative handle is already in hand.
            _ => vec![rep],
        }
    }

    /// A bare name in type position: a built-in scalar, a **nullary collection**
    /// (`BitSet`, `Range`), or a user `struct`/`enum`.
    ///
    /// The user case reads the symbol the *resolver* bound the name to. A scope
    /// lookup here would be a second, weaker answer to a question resolution
    /// already answered — and one that has to know to look for an `enum` as well
    /// as a `struct`.
    ///
    /// The nullary-collection case: a name with no brackets must still reach
    /// [`collection_from_name`], or `fn f(r: Range)` and `fn f(b: BitSet)`
    /// resolve to *nothing* and the parameter silently becomes a fresh variable
    /// that unifies with whatever the body does to it. A first-class range you
    /// cannot annotate is half a value (D6), and `BitSet` is the same. Routing a
    /// bare name through the same door also makes a bracket-less `Vec` a `Y007`
    /// ("expected 1 type argument, got 0") instead of a silent variable, which
    /// is exactly what that code says.
    fn named_type(&mut self, name: &SyntaxToken) -> Option<Type> {
        let scalar = match name.text() {
            "Int" => ScalarType::Int,
            "Text" => ScalarType::Text,
            "Bool" => ScalarType::Bool,
            "Char" => ScalarType::Char,
            "Float" => ScalarType::Float,
            "Unit" => return Some(self.db.unit()),
            "Never" => return Some(self.db.never()),
            text if is_type_ctor_name(text) => {
                return self.collection_from_name(text, Vec::new(), name.text_range());
            }
            _ => {
                let symbol = self.type_refs.get(&name.text_range()).copied()?;
                return self.env.ty(symbol);
            }
        };
        Some(self.db.scalar(scalar))
    }

    /// Resolve a collection type name + args to a [`Type`] (§4.4, §11.2). Every
    /// §6.1 ctor resolves to its [`CollectionCtor`]; `Seq` is compiler-internal
    /// (§6.3) and never user-named, so `Seq[T]` in source surfaces as an unknown
    /// type.
    fn collection_from_name(
        &mut self,
        name: &str,
        args: Vec<Type>,
        range: TextRange,
    ) -> Option<Type> {
        // `Option[T]`: an application of the prelude's *one* `Option` def. A
        // fresh def per annotation site would make the annotation and the
        // `Some`/`None` value it describes two nominal types, joined only by a
        // relaxed unification arm.
        if name == "Option" {
            let want = 1;
            let got = args.len();
            if got > want {
                self.diagnostics
                    .push(crate::diagnostics::wrong_type_argument_count(
                        self.file_span(range),
                        "Option",
                        got,
                        want,
                    ));
                return None;
            }
            let elem = args
                .into_iter()
                .next()
                .unwrap_or_else(|| self.db.fresh_var());
            return Some(self.db.option_of(elem));
        }
        let ctor = collection_ctor_for(name)?;
        // The ctor declares how many type args it takes, and a wrong arity is
        // reported here: interning one anyway makes a type nothing can unify
        // with, and the user sees a `Y001` about a type they never wrote.
        let want = ctor.arity();
        let got = args.len();
        match CollectionArgs::new(ctor, args) {
            Ok(args) => self.db.collection(ctor, args).ok(),
            Err(_) => {
                self.diagnostics
                    .push(crate::diagnostics::wrong_type_argument_count(
                        self.file_span(range),
                        ctor.name(),
                        got,
                        want,
                    ));
                None
            }
        }
    }
}

/// The `Ident` token belonging to `node` **itself**, not to a descendant. A
/// type node names a type iff it has one: `Int` does, the group `(Int)` does
/// not (its `Ident` sits inside a nested `TYPE_REF`), and neither does the
/// bracket-wrapping `TYPE_REF` of `Vec[Int]`.
fn direct_ident(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens().find_map(|e| match e {
        rowan::NodeOrToken::Token(t) if t.kind() == SyntaxKind::Ident => Some(t),
        _ => None,
    })
}

/// A tuple type from `els`, honouring the arity invariant.
///
/// The parser and the tuple-expression path can both hand over fewer than two
/// elements, and `TupleElems` refuses to represent either degenerate case as a
/// tuple — correctly, because neither *is* one: `()` is `Unit`, and a lone
/// parenthesized element is that element. Interning a one-element `Tuple`
/// produces a type that could never unify with anything.
pub(crate) fn tuple_or_degenerate(db: &mut TypeDb, mut els: Vec<Type>) -> Type {
    match els.len() {
        0 => db.unit(),
        1 => els.remove(0),
        _ => {
            let elems = praxis_typeck::TupleElems::new(els).expect("two or more elements");
            db.tuple(elems)
        }
    }
}

/// Resolve a collection ctor name (e.g. `"Deque"`) to its [`CollectionCtor`].
/// `Seq` is compiler-internal (§6.3) and deliberately absent.
///
/// The mapping itself lives on `CollectionCtor`, beside the `name()` it
/// inverts, because MIR resolves the same names when it lowers a construction
/// and the two written separately would be two statements of one fact.
pub(crate) fn collection_ctor_for(name: &str) -> Option<CollectionCtor> {
    CollectionCtor::from_name(name)
}

/// Whether `name` is a compiler-owned type constructor — a §6.1 collection or
/// `Option`. These are legal type-annotation names that are *not* scope
/// symbols, so name resolution accepts them without a lookup and
/// [`Annotations`] turns them into types.
pub(crate) fn is_type_ctor_name(name: &str) -> bool {
    name == "Option" || collection_ctor_for(name).is_some()
}
