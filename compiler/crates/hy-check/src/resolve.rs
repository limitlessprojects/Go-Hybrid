//! resolve.rs — issue #228 family A: `HYB-E1001 unresolved-name`.
//!
//! The registry has carried HYB-E1001 since the diagnostic was drafted, but
//! nothing ever constructed it: an identifier that resolves to no local,
//! parameter, file-level declaration, import, or builtin passed `hyb check`
//! with 0 diagnostics and then failed the emitted Go with `undefined: X`
//! (`undefined_fn()`, `y := undefined_var + 1`, `undefined_var = 3`,
//! a closure body reading a name nothing declares, a `[N]T` array length
//! naming a constant that does not exist — issue #228 family A).
//!
//! Package selectors (e.g. `fmt.println`, `strings.split`, imported packages)
//! resolve via the M4/M5 curated allowlist, builtin packages, and explicit
//! imports. A field base that is not a package root must resolve against
//! declared locals, parameters, or file-level declarations; undeclared field
//! bases (e.g. `q.a`) reject with HYB-E1001 (issue #2271 Case 1).
//!
//! Scoping evaluates short variable declaration (`:=`) right-hand sides
//! before introducing new bindings, rejecting self-referential bindings
//! like `ch := ch` with HYB-E1001 (issue #2271 Case 2). Lexical blocks
//! maintain proper scoping for block/loop/arm statements. Type positions
//! (`TypeExpr::Named`) are out of scope here — foreign/qualified type
//! spellings resolve through their own tables and are a separate family.

use std::collections::HashSet;

use hy_diag::Span;
use hy_syntax::{
    Block, Decl, Expr, FnDecl, InterpPart, MatchPattern, Place, PlaceKind, SelectArmKind, Stmt,
    TypeExpr,
};

use crate::model::Checker;

/// Go's predeclared identifiers that are legal in VALUE position without any
/// declaration: builtin functions, predeclared types, and the literals that
/// parse as `Lit` but may appear as idents in defensive tables. The SPEC
/// spellings the emitter translates (`u8`, `i8`, …) belong here for the same
/// reason the conversion pass treats `u8(300)` as legal — issue #147.
/// `usize`/`isize` are included conservatively: the emitter deliberately does
/// NOT translate them (SPEC §402 — "there is no usize/isize at the language
/// level") so a value-position use keeps its honest `undefined: usize` go
/// build failure instead of gaining a new check-time claim.
const PREDECLARED: &[&str] = &[
    // Go builtin functions
    "append", "cap", "clear", "close", "complex", "copy", "delete", "imag", "len", "make", "max",
    "min", "new", "panic", "print", "println", "real", "recover",
    // Go predeclared types (also legal as conversions: `int(x)`, `string(b)`)
    "bool", "byte", "complex64", "complex128", "error", "float32", "float64", "int", "int8",
    "int16", "int32", "int64", "rune", "string", "uint", "uint8", "uint16", "uint32", "uint64",
    "uintptr", "any", "comparable",
    // SPEC spellings (emitter-translated conversions, issue #147) + the two
    // SPEC says do not exist at the language level (status quo preserved).
    "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "f64", "usize", "isize",
    // option surface (example 07: `return some(v)` / `return none`)
    "some", "none",
    // wildcard binding target (`_ = x` is a Place::Ident, not a Lit)
    "_",
];

/// True for names Go/the SPEC predeclare at file scope (builtins, predeclared
/// types, SPEC spellings, `some`/`none`/`_`). Used by value-position type-name
/// checks (composite literals, issue #1593 reserve) to stay fail-open on names
/// the resolver itself accepts as file-scope values.
pub(crate) fn is_predeclared_type_name(name: &str) -> bool {
    PREDECLARED.iter().any(|p| *p == name)
}

/// Which names the current walk records.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Record every name this function declares (defines pass).
    Collect,
    /// Report every value-position ident outside the allowed set (check pass).
    Check,
}

struct Scan<'a> {
    path: &'a str,
    packages: &'a HashSet<String>,
    file_decls: &'a HashSet<String>,
    allowed: &'a mut HashSet<String>,
    local_decls: &'a mut HashSet<String>,
    type_params: &'a HashSet<String>,
    uncurated_imports: &'a HashSet<String>,
    diags: &'a mut Vec<hy_diag::Diagnostic>,
}

impl<'a> Scan<'a> {
    fn define(&mut self, name: &str) {
        self.allowed.insert(name.to_string());
        self.local_decls.insert(name.to_string());
    }

    /// Receiver/parameter/result signature types of one `FnDecl`, walked
    /// with those names deliberately OUT of scope (Go: the scope of a
    /// receiver/parameter/result name begins after the FunctionSignature —
    /// issue #3876). The caller runs this BEFORE seeding the signature
    /// names, so an array length like `fn foo(n int, a [n + 1]int)` is
    /// diagnosed `undefined: n` instead of failing at `go build`.
    fn check_sig_types_unseeded(&mut self, f: &FnDecl) {
        let mut sig_names = HashSet::new();
        if let Some(r) = &f.receiver {
            sig_names.insert(r.name.clone());
        }
        for p in &f.params {
            sig_names.insert(p.name.clone());
        }
        for r in &f.results {
            if let Some(n) = &r.name {
                sig_names.insert(n.clone());
            }
        }
        self.allowed.retain(|n| !sig_names.contains(n));
        self.local_decls.retain(|n| !sig_names.contains(n));
        if let Some(r) = &f.receiver {
            self.run_type(&r.ty);
        }
        for p in &f.params {
            self.run_type(&p.ty);
        }
        for r in &f.results {
            self.run_type(&r.ty);
        }
    }

    fn ident(&mut self, name: &str, span: Span) {
        if self.allowed.contains(name) {
            return;
        }
        // `parser.rs` (`fold_type_args`) folds bracketed type arguments (and
        // single-ident index expressions before `(`) into `Expr::Ident`
        // (`id[int](42)` -> `Ident("id[int]")`, `m[k](42)` -> `Ident("m[k]")`).
        if let Some((head, rest)) = name.split_once('[') {
            if self.allowed.contains(head) {
                if let Some(inside) = rest.strip_suffix(']') {
                    self.run_bracketed_type_args(inside, span, true);
                }
                return;
            }
        }
        let msg = format!(
            "`{}` is not available here — nothing declares this name in the file or this scope \
             (HYB-E1001)",
            name
        );
        self.diags.push(
            hy_diag::Diagnostic::error("HYB-E1001", self.path.to_string(), span, msg).with_notes(
                vec![
                    format!(
                        "declare `{}` before use: a local (`{} := ...`), a parameter, a file-level \
                         `const`/`fn`, or a struct/enum/alias declaration",
                        name, name
                    ),
                    "or `import` the package that provides it — imports (plus the builtin package \
                     table) are the only package-qualified roots"
                        .to_string(),
                    "check the spelling (foreign names normalize to snake_case at binding time)"
                        .to_string(),
                ],
            ),
        );
    }

    fn run_block(&mut self, b: &Block) {
        let saved_allowed = self.allowed.clone();
        let saved_locals = self.local_decls.clone();
        for s in &b.stmts {
            self.run_stmt(s);
        }
        *self.allowed = saved_allowed;
        *self.local_decls = saved_locals;
    }

    fn run_stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Local(l) => {
                if let Some(t) = &l.ty {
                    self.run_type(t);
                }
                for v in &l.values {
                    self.run_expr(v);
                }
                for n in &l.names {
                    self.define(n);
                }
            }
            Stmt::Assign {
                targets,
                values,
                span,
                ..
            } => {
                // An assignment target is a USE, never a declaration: Go has
                // no declare-on-assign, so `undefined_var = 3` is exactly the
                // `undefined: undefined_var` class this pass exists for.
                for t in targets {
                    self.run_place(t);
                }
                for v in values {
                    self.run_expr(v);
                }
                let _ = span;
            }
            Stmt::Expr { expr, .. } => self.run_expr(expr),
            Stmt::Send { chan, value, .. } => {
                self.run_expr(chan);
                self.run_expr(value);
            }
            Stmt::If {
                init,
                cond,
                then,
                otherwise,
                ..
            } => {
                let saved_allowed = self.allowed.clone();
                let saved_locals = self.local_decls.clone();
                if let Some(i) = init {
                    self.run_stmt(i);
                }
                self.run_expr(cond);
                self.run_block(then);
                if let Some(o) = otherwise {
                    self.run_stmt(o);
                }
                *self.allowed = saved_allowed;
                *self.local_decls = saved_locals;
            }
            Stmt::For { kind, body, .. } => {
                let saved_allowed = self.allowed.clone();
                let saved_locals = self.local_decls.clone();
                match kind {
                    hy_syntax::ForKind::Infinite => {}
                    hy_syntax::ForKind::While { cond } => self.run_expr(cond),
                    hy_syntax::ForKind::Range { var, lo, hi, .. } => {
                        self.run_expr(lo);
                        self.run_expr(hi);
                        self.define(var);
                    }
                    hy_syntax::ForKind::Iterate { vars, expr } => {
                        self.run_expr(expr);
                        for v in vars {
                            self.define(v);
                        }
                    }
                }
                self.run_block(body);
                *self.allowed = saved_allowed;
                *self.local_decls = saved_locals;
            }
            Stmt::Return { values, .. } => {
                for v in values {
                    self.run_expr(v);
                }
            }
            Stmt::Task { callee, args, .. } => {
                self.run_expr(callee);
                for a in args {
                    self.run_expr(&a.value);
                }
            }
            Stmt::Managed { body, .. } => self.run_block(body),
            Stmt::Match {
                subject,
                arms,
                ..
            } => {
                self.run_expr(subject);
                for arm in arms {
                    let saved_allowed = self.allowed.clone();
                    let saved_locals = self.local_decls.clone();
                    if let MatchPattern::Path { segments, binding } = &arm.pattern {
                        let arm_span = arm
                            .guard
                            .as_ref()
                            .map(|g| g.span())
                            .unwrap_or(arm.body.span);
                        if segments.len() == 1 {
                            self.ident(&segments[0], arm_span);
                        } else if segments.len() >= 2 {
                            // `pkg.member` / `enum.variant` / `pkg.enum.variant`:
                            // resolve the qualifier head via `check_type_name`
                            // (fail-open on members, mirroring value-position
                            // `Expr::Field`): an undeclared enum qualifier
                            // fires HYB-E1001 here, while imported packages,
                            // builtin packages (`option`) and locally declared
                            // enums pass (issue #4068 — 2-segment patterns
                            // were skipped entirely).
                            self.check_type_name(&segments.join("."), arm_span);
                        }
                        if let Some(b) = binding {
                            self.define(b);
                        }
                    }
                    if let Some(g) = &arm.guard {
                        self.run_expr(g);
                    }
                    self.run_block(&arm.body);
                    *self.allowed = saved_allowed;
                    *self.local_decls = saved_locals;
                }
            }
            Stmt::Defer { call, .. } => self.run_expr(call),
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Block { block, .. } => self.run_block(block),
            Stmt::Select { arms, .. } => {
                for arm in arms {
                    let saved_allowed = self.allowed.clone();
                    let saved_locals = self.local_decls.clone();
                    match &arm.kind {
                        SelectArmKind::Send { chan, value, .. } => {
                            self.run_expr(chan);
                            self.run_expr(value);
                        }
                        SelectArmKind::Recv { names, chan } => {
                            self.run_expr(chan);
                            for n in names {
                                self.define(n);
                            }
                        }
                        SelectArmKind::Default => {}
                    }
                    self.run_block(&arm.body);
                    *self.allowed = saved_allowed;
                    *self.local_decls = saved_locals;
                }
            }
        }
    }

    fn run_place(&mut self, p: &Place) {
        match &p.kind {
            PlaceKind::Ident(n) => self.ident(n, p.span),
            PlaceKind::Index { base, index } => {
                self.run_place(base);
                self.run_expr(index);
            }
            PlaceKind::Field { base, name } => {
                if let PlaceKind::Ident(base_name) = &base.kind {
                    if !self.local_decls.contains(base_name) {
                        if self.uncurated_imports.contains(base_name)
                            || crate::foreign::is_uncurated_go_stdlib_root(base_name)
                        {
                            let msg = format!(
                                "package `{}` is not in the M5 curated allowlist ({}) (HYB-E1001)",
                                base_name,
                                crate::foreign::CURATED_ALLOWLIST_DISPLAY
                            );
                            self.diags.push(
                                hy_diag::Diagnostic::error(
                                    "HYB-E1001",
                                    self.path.to_string(),
                                    p.span,
                                    msg,
                                ),
                            );
                            return;
                        } else if crate::foreign::is_curated_package_root(base_name) {
                            let member_head = name.split_once('[').map(|(h, _)| h).unwrap_or(name.as_str());
                            if !crate::foreign::is_curated_package_member(base_name, member_head) {
                                let msg = format!(
                                    "`{}.{}` is not a resolved member of curated package `{}` (HYB-E1001)",
                                    base_name, name, base_name
                                );
                                self.diags.push(
                                    hy_diag::Diagnostic::error(
                                        "HYB-E1001",
                                        self.path.to_string(),
                                        p.span,
                                        msg,
                                    ),
                                );
                            } else {
                                self.run_opt_bracket_suffix(name, p.span);
                            }
                            return;
                        } else if self.packages.contains(base_name)
                            || crate::foreign::BUILTIN_PACKAGES.contains(&base_name.as_str())
                        {
                            self.run_opt_bracket_suffix(name, p.span);
                            return;
                        }
                    }
                }
                self.run_opt_bracket_suffix(name, p.span);
                self.run_place(base);
            }
            PlaceKind::AddrOf { base } => self.run_place(base),
        }
    }

    fn run_expr(&mut self, e: &Expr) {
        match e {
            Expr::Ident { name, span } => self.ident(name, *span),
            Expr::Lit { .. } => {}
            Expr::Interp { parts, .. } => {
                for p in parts {
                    if let InterpPart::Expr(x) = p {
                        self.run_expr(x);
                    }
                }
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.run_expr(lhs);
                self.run_expr(rhs);
            }
            Expr::Unary { operand, .. }
            | Expr::AddrOf { operand, .. }
            | Expr::Move { operand, .. }
            | Expr::Try { operand, .. }
            | Expr::Paren { inner: operand, .. } => self.run_expr(operand),
            Expr::Receive { chan, .. } => self.run_expr(chan),
            Expr::Index { base, index, .. } => {
                self.run_expr(base);
                self.run_expr(index);
            }
            Expr::Slice { base, lo, hi, .. } => {
                self.run_expr(base);
                if let Some(l) = lo {
                    self.run_expr(l);
                }
                if let Some(h) = hi {
                    self.run_expr(h);
                }
            }
            Expr::Field { base, name, span } => {
                let unwrapped = crate::model::unwrap_parens(base);
                if let Expr::Ident { name: root, .. } = unwrapped {
                    if !self.local_decls.contains(root) {
                        if self.uncurated_imports.contains(root)
                            || crate::foreign::is_uncurated_go_stdlib_root(root)
                        {
                            self.diags.push(
                                hy_diag::Diagnostic::error(
                                    "HYB-E1001",
                                    self.path.to_string(),
                                    *span,
                                    format!(
                                        "`{}.{}` cannot be resolved — package `{}` is outside the M5 curated allowlist (allowlist: {}) (HYB-E1001)",
                                        root,
                                        name,
                                        root,
                                        crate::foreign::CURATED_ALLOWLIST_DISPLAY
                                    ),
                                )
                                .with_notes(vec![
                                    "SPEC M5: only packages on the curated allowlist have normalized bindings".to_string(),
                                ]),
                            );
                            return;
                        } else if crate::foreign::is_curated_package_root(root) {
                            let member_head = name.split_once('[').map(|(h, _)| h).unwrap_or(name.as_str());
                            if !crate::foreign::is_curated_package_member(root, member_head) {
                                self.diags.push(
                                    hy_diag::Diagnostic::error(
                                        "HYB-E1001",
                                        self.path.to_string(),
                                        *span,
                                        format!(
                                            "`{}.{}` is not a resolved member of curated package `{}` (HYB-E1001)",
                                            root, name, root
                                        ),
                                    )
                                    .with_notes(vec![
                                        format!(
                                            "check the M4 snake_case spelling for `{}` exports (e.g. `io.eof`, `http.status_ok`)",
                                            root
                                        ),
                                    ]),
                                );
                            } else {
                                self.run_opt_bracket_suffix(name, *span);
                            }
                            return;
                        } else if self.packages.contains(root)
                            || crate::foreign::BUILTIN_PACKAGES.contains(&root.as_str())
                        {
                            self.run_opt_bracket_suffix(name, *span);
                            return;
                        }
                    }
                }
                self.run_opt_bracket_suffix(name, *span);
                self.run_expr(base);
            }
            Expr::Call { callee, args, .. } => {
                self.run_expr(callee);
                let type_first_arg = matches!(
                    crate::model::unwrap_parens(callee),
                    Expr::Ident { name, .. }
                        if (name == "new" || name == "make") && !self.local_decls.contains(name)
                );
                for (i, a) in args.iter().enumerate() {
                    if type_first_arg && i == 0 {
                        self.run_type_arg_expr(&a.value);
                        continue;
                    }
                    self.run_expr(&a.value);
                }
            }
            Expr::StructLit { ty, fields, .. } => {
                if let Some(t) = ty {
                    self.run_type(t);
                }
                for f in fields {
                    self.run_expr(&f.value);
                }
            }
            Expr::SliceLit { elem, items, .. } => {
                if let Some(t) = elem {
                    self.run_type(t);
                }
                for i in items {
                    self.run_expr(i);
                }
            }
            Expr::MapLit {
                key,
                value,
                entries,
                ..
            } => {
                self.run_type(key);
                self.run_type(value);
                for (k, v) in entries {
                    self.run_expr(k);
                    self.run_expr(v);
                }
            }
            Expr::FnLit {
                params,
                results,
                body,
                ..
            } => {
                // Go scoping: a closure's parameter/result names come into
                // scope only INSIDE the body, never inside the closure's own
                // signature type expressions — `fn(n int, a [n + 1]int)` is
                // `undefined: n` at go build (issue #3876). Check the
                // signature types first against the outer scope, then seed.
                let mut sig_names = HashSet::new();
                for p in params {
                    sig_names.insert(p.name.clone());
                }
                for r in results {
                    if let Some(n) = &r.name {
                        sig_names.insert(n.clone());
                    }
                }
                {
                    let mut outer_allowed = self.allowed.clone();
                    let mut outer_locals = self.local_decls.clone();
                    for n in &sig_names {
                        outer_allowed.remove(n);
                        outer_locals.remove(n);
                    }
                    let mut sig_tps = self.type_params.clone();
                    for n in &sig_names {
                        sig_tps.remove(n);
                    }
                    let mut check = Scan {
                        path: self.path,
                        packages: self.packages,
                        file_decls: self.file_decls,
                        allowed: &mut outer_allowed,
                        local_decls: &mut outer_locals,
                        type_params: &sig_tps,
                        uncurated_imports: self.uncurated_imports,
                        diags: self.diags,
                    };
                    for p in params {
                        check.run_type(&p.ty);
                    }
                    for r in results {
                        check.run_type(&r.ty);
                    }
                }
                let mut fn_allowed = self.allowed.clone();
                let mut fn_locals = self.local_decls.clone();
                for n in sig_names {
                    fn_allowed.insert(n.clone());
                    fn_locals.insert(n);
                }
                let mut check = Scan {
                    path: self.path,
                    packages: self.packages,
                    file_decls: self.file_decls,
                    allowed: &mut fn_allowed,
                    local_decls: &mut fn_locals,
                    type_params: self.type_params,
                    uncurated_imports: self.uncurated_imports,
                    diags: self.diags,
                };
                check.run_block(body);
            }
        }
    }

    /// Type positions are NOT name-checked here (foreign/qualified spellings
    /// resolve through their own tables) — but an expression can hide inside
    /// a type: the `[N]T` array length, which is a real value-position use
    /// (`[undefined_const]int` fails `go build` exactly like any other
    /// undefined name).
    fn run_opt_bracket_suffix(&mut self, name: &str, span: Span) {
        if let Some((_, rest)) = name.split_once('[') {
            if let Some(inside) = rest.strip_suffix(']') {
                self.run_bracketed_type_args(inside, span, true);
            }
        }
    }

    fn check_type_name(&mut self, name: &str, span: Span) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some((pkg, _)) = trimmed.split_once('.') {
            if !self.local_decls.contains(pkg)
                && (pkg == "option"
                    || pkg == "set"
                    || self.packages.contains(pkg)
                    || crate::foreign::BUILTIN_PACKAGES.contains(&pkg)
                    || crate::foreign::is_curated_package_root(pkg))
            {
                return;
            }
            self.ident(pkg, span);
            return;
        }
        if (trimmed == "set" || trimmed == "option" || self.type_params.contains(trimmed))
            && !self.local_decls.contains(trimmed)
        {
            return;
        }
        self.ident(trimmed, span);
    }

    fn run_bracketed_type_args(&mut self, inside: &str, span: Span, check_named_types: bool) {
        let (mut depth, mut start) = (0usize, 0usize);
        for (i, ch) in inside.char_indices() {
            match ch {
                '[' | '(' | '{' => depth += 1,
                ']' | ')' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    self.run_single_type_arg_str(&inside[start..i], span, check_named_types);
                    start = i + 1;
                }
                _ => {}
            }
        }
        self.run_single_type_arg_str(&inside[start..], span, check_named_types);
    }

    fn run_single_type_arg_str(&mut self, raw: &str, span: Span, check_named_types: bool) {
        let s = raw.trim();
        if s.is_empty() {
            return;
        }
        if let Ok(parsed) = hy_syntax::parse_file(self.path, &format!("type _hy_ty_arg = {}\n", s)) {
            if let Some(Decl::TypeAlias(a)) = parsed.decls.first() {
                self.run_parsed_type(&a.ty, span, check_named_types);
                return;
            }
        }
        // Unparseable type argument: fail open (no false HYB-E1001 on exotic
        // syntax like `fn(c chan<- int)` that the alias grammar rejects);
        // the plain-ident fallback previously fired on the raw string and
        // flagged valid nested types (issue #4068 over-fire).
        let _ = check_named_types;
    }

    fn run_parsed_type(&mut self, t: &TypeExpr, span: Span, check_named_types: bool) {
        match t {
            TypeExpr::Named { name, .. } => {
                if let Some((head, rest)) = name.split_once('[') {
                    if check_named_types {
                        self.check_type_name(head, span);
                    }
                    if let Some(inside) = rest.strip_suffix(']') {
                        self.run_bracketed_type_args(inside, span, check_named_types);
                    }
                } else if check_named_types {
                    self.check_type_name(name, span);
                }
            }
            TypeExpr::Pointer { to, .. }
            | TypeExpr::Slice { elem: to, .. }
            | TypeExpr::Chan { elem: to, .. }
            | TypeExpr::Option { elem: to, .. } => self.run_parsed_type(to, span, check_named_types),
            TypeExpr::Array { len, elem, .. } => {
                if let Some(l) = len {
                    let before = self.diags.len();
                    self.run_expr(l);
                    for d in &mut self.diags[before..] {
                        d.span = span;
                    }
                }
                self.run_parsed_type(elem, span, check_named_types);
            }
            TypeExpr::Map { key, value, .. } => {
                self.run_parsed_type(key, span, check_named_types);
                self.run_parsed_type(value, span, check_named_types);
            }
            TypeExpr::Fn { params, results, .. } => {
                for p in params {
                    self.run_parsed_type(&p.ty, span, check_named_types);
                }
                for r in results {
                    self.run_parsed_type(r, span, check_named_types);
                }
            }
        }
    }

    fn run_type_arg_expr(&mut self, e: &Expr) {
        match crate::model::unwrap_parens(e) {
            Expr::Ident { name, span } => {
                if let Some((head, rest)) = name.split_once('[') {
                    self.check_type_name(head, *span);
                    if let Some(inside) = rest.strip_suffix(']') {
                        self.run_bracketed_type_args(inside, *span, true);
                    }
                    return;
                }
                self.check_type_name(name, *span);
            }
            Expr::Index { base, index, .. } => {
                self.run_type_arg_expr(base);
                self.run_type_arg_expr(index);
            }
            _ => self.run_expr(e),
        }
    }

    fn run_type(&mut self, t: &TypeExpr) {
        match t {
            TypeExpr::Named { name, span } => {
                if let Some((_, rest)) = name.split_once('[') {
                    if let Some(inside) = rest.strip_suffix(']') {
                        // Composite literals (`set[undef_ty]{}`), `var` type
                        // annotations, struct fields and enum variant payloads
                        // all resolve their type annotations through `run_type`:
                        // names inside `[...]` must be checked exactly like
                        // value-position bracket args (issue #4068 — the old
                        // `false` let `set[undef_ty]{}` bypass HYB-E1001).
                        self.run_bracketed_type_args(inside, *span, true);
                    }
                }
            }
            TypeExpr::Pointer { to, .. } => self.run_type(to),
            TypeExpr::Slice { elem, .. } => self.run_type(elem),
            TypeExpr::Array { len, elem, .. } => {
                if let Some(l) = len {
                    self.run_expr(l);
                }
                self.run_type(elem);
            }
            TypeExpr::Map { key, value, .. } => {
                self.run_type(key);
                self.run_type(value);
            }
            TypeExpr::Chan { elem, .. } | TypeExpr::Option { elem, .. } => self.run_type(elem),
            TypeExpr::Fn { params, results, .. } => {
                for p in params {
                    self.run_type(&p.ty);
                }
                for r in results {
                    self.run_type(r);
                }
            }
        }
    }

}

/// Top-level declaration names (functions, structs, enums, variants, type
/// aliases, plus predeclared conversions/builtins) whose `[…]` suffix in a
/// call is generic type instantiation rather than map/slice indexing.
fn collect_file_decl_names(file: &hy_syntax::File) -> HashSet<String> {
    let mut s: HashSet<String> = PREDECLARED.iter().map(|n| n.to_string()).collect();
    for d in &file.decls {
        match d {
            Decl::Struct(st) => {
                s.insert(st.name.clone());
            }
            Decl::Enum(e) => {
                s.insert(e.name.clone());
                for v in &e.variants {
                    s.insert(v.name.clone());
                }
            }
            Decl::TypeAlias(a) => {
                s.insert(a.name.clone());
            }
            Decl::Fn(f) => {
                s.insert(f.name.clone());
            }
            Decl::Import { .. } | Decl::Const(_) => {}
        }
    }
    s
}

/// File-level tables every scope can see: predeclared names, builtin package
/// prefixes, imports, and every top-level declaration (fns, consts, structs,
/// enums + their variants, type aliases) plus type-parameter names on
/// struct/enum declarations. Enum variant names are file-wide on purpose: a
/// bare variant is a value the same way `none` is, and the emitter's
/// enum/match refusal is a separate, already-covered failure.
fn collect_file_tables(file: &hy_syntax::File) -> HashSet<String> {
    let mut s: HashSet<String> = PREDECLARED.iter().map(|n| n.to_string()).collect();
    for d in &file.decls {
        match d {
            Decl::Import { .. } => {}
            Decl::Const(c) => {
                s.insert(c.name.clone());
            }
            Decl::Struct(st) => {
                s.insert(st.name.clone());
            }
            Decl::Enum(e) => {
                s.insert(e.name.clone());
                for v in &e.variants {
                    s.insert(v.name.clone());
                }
            }
            Decl::TypeAlias(a) => {
                s.insert(a.name.clone());
            }
            Decl::Fn(f) => {
                s.insert(f.name.clone());
            }
        }
    }
    s
}

fn collect_file_local_decls(file: &hy_syntax::File) -> HashSet<String> {
    let mut s = HashSet::new();
    for d in &file.decls {
        match d {
            Decl::Import { .. } => {}
            Decl::Const(c) => {
                s.insert(c.name.clone());
            }
            Decl::Struct(st) => {
                s.insert(st.name.clone());
            }
            Decl::Enum(e) => {
                s.insert(e.name.clone());
                for v in &e.variants {
                    s.insert(v.name.clone());
                }
            }
            Decl::TypeAlias(a) => {
                s.insert(a.name.clone());
            }
            Decl::Fn(f) => {
                s.insert(f.name.clone());
            }
        }
    }
    s
}

fn collect_uncurated_imports(file: &hy_syntax::File) -> HashSet<String> {
    let mut s = HashSet::new();
    for d in &file.decls {
        if let Decl::Import { path, .. } = d {
            if !crate::foreign::is_curated_import(path) {
                let root = path.rsplit('/').next().unwrap_or(path.as_str());
                s.insert(root.to_string());
            }
        }
    }
    s
}

fn seed_receiver_type_params(ty: &TypeExpr, type_params: &mut HashSet<String>) {
    match ty {
        TypeExpr::Named { name, .. } => {
            if let Some((_, rest)) = name.split_once('[') {
                if let Some((inside, _)) = rest.rsplit_once(']') {
                    for part in inside.split(',') {
                        if let Some(tp) = part.split_whitespace().next() {
                            if !tp.is_empty() {
                                type_params.insert(tp.to_string());
                            }
                        }
                    }
                }
            }
        }
        TypeExpr::Pointer { to, .. } => seed_receiver_type_params(to, type_params),
        _ => {}
    }
}

fn seed_fn_type_params(f: &FnDecl) -> HashSet<String> {
    let mut tps = HashSet::new();
    if let Some(r) = &f.receiver {
        seed_receiver_type_params(&r.ty, &mut tps);
    }
    for t in &f.type_params {
        tps.insert(t.name.clone());
    }
    tps
}

fn seed_fn_scope(f: &FnDecl, allowed: &mut HashSet<String>) {
    if let Some(r) = &f.receiver {
        allowed.insert(r.name.clone());
    }
    for p in &f.params {
        allowed.insert(p.name.clone());
    }
    for r in &f.results {
        if let Some(n) = &r.name {
            allowed.insert(n.clone());
        }
    }
}

fn is_composite_const_expr(e: &Expr) -> bool {
    matches!(
        crate::model::unwrap_parens(e),
        Expr::SliceLit { .. } | Expr::MapLit { .. } | Expr::StructLit { .. }
    )
}

fn collect_non_const_decls(file: &hy_syntax::File) -> HashSet<String> {
    let mut s: HashSet<String> = PREDECLARED.iter().map(|n| n.to_string()).collect();
    for d in &file.decls {
        match d {
            Decl::Struct(st) => {
                s.insert(st.name.clone());
            }
            Decl::Enum(e) => {
                s.insert(e.name.clone());
                for v in &e.variants {
                    s.insert(v.name.clone());
                }
            }
            Decl::TypeAlias(a) => {
                s.insert(a.name.clone());
            }
            Decl::Fn(f) => {
                s.insert(f.name.clone());
            }
            Decl::Import { .. } | Decl::Const(_) => {}
        }
    }
    s
}

fn decl_signature_types(d: &Decl) -> Vec<&TypeExpr> {
    let mut out: Vec<&TypeExpr> = Vec::new();
    match d {
        Decl::Const(_) | Decl::Struct(_) | Decl::Fn(_) | Decl::Import { .. } => {}
        Decl::Enum(e) => {
            for v in &e.variants {
                if let Some(t) = &v.payload {
                    out.push(t);
                }
            }
        }
        Decl::TypeAlias(a) => out.push(&a.ty),
    }
    out
}

impl Checker<'_> {
    /// File-level half of HYB-E1001: M5 curated import allowlist, const
    /// initializers, and every expression that hides inside a declaration's
    /// types (array lengths). Called once from `check_file` after the tables
    /// are built. Function BODIES are not scanned here —
    /// `check_fn_undefined_names` owns those (per-fn scope).
    pub(crate) fn check_file_undefined_names(&mut self) {
        for d in &self.file.decls {
            if let Decl::Import { path, span } = d {
                if !crate::foreign::is_curated_import(path) {
                    self.diags.push(
                        hy_diag::Diagnostic::error(
                            "HYB-E1001",
                            self.path.to_string(),
                            *span,
                            format!(
                                "import {:?} is outside the M5 curated package allowlist \
                                 (allowlist: {}) (HYB-E1001)",
                                path,
                                crate::foreign::CURATED_ALLOWLIST_DISPLAY
                            ),
                        )
                        .with_notes(vec![
                            "SPEC M5: MVP Hybrid imports a curated allowlist of Go packages and pinned Rust crates; anything outside the allowlist is a compile error naming the allowlist, not a silent link failure"
                                .to_string(),
                        ]),
                    );
                }
            }
        }
        let mut allowed = collect_file_tables(self.file);
        let file_decls = collect_file_decl_names(self.file);
        let mut local_decls = collect_file_local_decls(self.file);
        let non_const_decls = collect_non_const_decls(self.file);
        let uncurated_imports = collect_uncurated_imports(self.file);
        let consts: Vec<&hy_syntax::ConstDecl> = self
            .file
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Const(c) => Some(c),
                _ => None,
            })
            .collect();
        let structs: Vec<&hy_syntax::StructDecl> = self
            .file
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Struct(st) => Some(st),
                _ => None,
            })
            .collect();
        let fns: Vec<&FnDecl> = self
            .file
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Fn(f) => Some(f),
                _ => None,
            })
            .collect();
        let types: Vec<&TypeExpr> = self
            .file
            .decls
            .iter()
            .flat_map(decl_signature_types)
            .collect();
        let empty_tps = HashSet::new();
        let path = &self.path;
        let packages = &self.packages;
        let diags = &mut self.diags;
        for (idx, c) in consts.iter().enumerate() {
            let mut const_allowed = allowed.clone();
            let mut const_locals = local_decls.clone();
            let mut has_other_decl = non_const_decls.contains(&c.name);
            if !has_other_decl {
                for (other_idx, other_c) in consts.iter().enumerate() {
                    if other_idx != idx && other_c.name == c.name {
                        has_other_decl = true;
                        break;
                    }
                }
            }
            if !has_other_decl {
                const_allowed.remove(&c.name);
                const_locals.remove(&c.name);
            }
            if is_composite_const_expr(&c.value) {
                for later_c in &consts[idx + 1..] {
                    if is_composite_const_expr(&later_c.value)
                        && !non_const_decls.contains(&later_c.name)
                        && !consts[..=idx].iter().any(|prev| prev.name == later_c.name)
                    {
                        const_allowed.remove(&later_c.name);
                        const_locals.remove(&later_c.name);
                    }
                }
            }
            let mut scan = Scan {
                path,
                packages,
                file_decls: &file_decls,
                allowed: &mut const_allowed,
                local_decls: &mut const_locals,
                type_params: &empty_tps,
                uncurated_imports: &uncurated_imports,
                diags,
            };
            if let Some(t) = &c.ty {
                scan.run_type(t);
            }
            scan.run_expr(&c.value);
        }
        {
            let mut scan = Scan {
                path,
                packages,
                file_decls: &file_decls,
                allowed: &mut allowed,
                local_decls: &mut local_decls,
                type_params: &empty_tps,
                uncurated_imports: &uncurated_imports,
                diags,
            };
            for t in types {
                scan.run_type(t);
            }
        }
        for st_decl in structs {
            let mut struct_allowed = allowed.clone();
            let mut struct_locals = local_decls.clone();
            let struct_tps: HashSet<String> =
                st_decl.type_params.iter().map(|tp| tp.name.clone()).collect();
            let mut scan = Scan {
                path,
                packages,
                file_decls: &file_decls,
                allowed: &mut struct_allowed,
                local_decls: &mut struct_locals,
                type_params: &struct_tps,
                uncurated_imports: &uncurated_imports,
                diags,
            };
            for f in &st_decl.fields {
                scan.run_type(&f.ty);
            }
        }
        for f_decl in fns {
            let mut fn_allowed = allowed.clone();
            let mut fn_locals = local_decls.clone();
            let fn_tps = seed_fn_type_params(f_decl);
            // Signature types are checked BEFORE the receiver/parameter/result
            // names enter scope: Go's scope for those names begins after the
            // FunctionSignature, so `fn foo(n int, a [n + 1]int)` is
            // `undefined: n` at go build (issue #3876). The scratch scan
            // below diagnoses signature value positions (array lengths);
            // named types are re-checked by the seeded pass right after.
            {
                let mut sig_allowed = allowed.clone();
                let mut sig_locals = local_decls.clone();
                let mut sig_scan = Scan {
                    path,
                    packages,
                    file_decls: &file_decls,
                    allowed: &mut sig_allowed,
                    local_decls: &mut sig_locals,
                    type_params: &fn_tps,
                    uncurated_imports: &uncurated_imports,
                    diags,
                };
                sig_scan.check_sig_types_unseeded(f_decl);
            }
            seed_fn_scope(f_decl, &mut fn_allowed);
            seed_fn_scope(f_decl, &mut fn_locals);
            let mut scan = Scan {
                path,
                packages,
                file_decls: &file_decls,
                allowed: &mut fn_allowed,
                local_decls: &mut fn_locals,
                type_params: &fn_tps,
                uncurated_imports: &uncurated_imports,
                diags,
            };
            if let Some(r) = &f_decl.receiver {
                scan.run_type(&r.ty);
            }
            for p in &f_decl.params {
                scan.run_type(&p.ty);
            }
            for r in &f_decl.results {
                scan.run_type(&r.ty);
            }
        }
    }

    /// Function-body half of HYB-E1001 (issue #228 family A + #658 M4/M5).
    /// Two walks over the same body: COLLECT records every name the function
    /// declares anywhere (including closure params/locals), CHECK reports each
    /// value-position ident, assignment-target root, and unresolved curated
    /// package member.
    pub(crate) fn check_fn_undefined_names(&mut self, f: &FnDecl) {
        let Some(body) = &f.body else { return };
        let mut allowed = collect_file_tables(self.file);
        let file_decls = collect_file_decl_names(self.file);
        let mut local_decls = collect_file_local_decls(self.file);
        let uncurated_imports = collect_uncurated_imports(self.file);
        let fn_tps = seed_fn_type_params(f);
        seed_fn_scope(f, &mut allowed);
        seed_fn_scope(f, &mut local_decls);
        let mut scan = Scan {
            path: &self.path,
            packages: &self.packages,
            file_decls: &file_decls,
            allowed: &mut allowed,
            local_decls: &mut local_decls,
            type_params: &fn_tps,
            uncurated_imports: &uncurated_imports,
            diags: &mut self.diags,
        };
        scan.run_block(body);
    }
}
