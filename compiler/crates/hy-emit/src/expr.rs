//! Expression emission — `Emitter` impl part 3.
//!
//! Precedence-aware minimal parenthesization (users read the emitted Go),
//! the special-member table (`os.args()` → `os.Args`, `fmt.eprintln` →
//! `fmt.Fprintln(os.Stderr, …)`, duration constructors), and the bug-#2
//! fix: `make`'s first argument renders as a BARE TYPE — the parser encodes
//! type-as-value as an empty `StructLit{ty: Some(t)}` / `SliceLit` /
//! `MapLit`, and rendering those as value literals inside `make(...)` is
//! invalid Go.

use hy_syntax::*;

use super::{
    go_quote, special_member, to_go_name, BindingKind, EmitError, Emitter, MemberSpecial, RetSig,
};

use super::shapes::{
    lookup_conversion, lookup_member, lookup_rust_crate, lookup_unbound_crate, MemberKind,
    RustCrateDesc,
};

/// Operator precedence (Go tiers; higher binds tighter).
fn bin_prec(op: BinOp) -> u8 {
    match op {
        BinOp::Or => 1,
        BinOp::And => 2,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => 3,
        BinOp::Add | BinOp::Sub => 4,
        BinOp::Mul | BinOp::Div | BinOp::Mod => 5,
        // SPEC-LANGUAGE 1.4: `|` `^` are AddOp level, `&` `<<` `>>` are MulOp level.
        BinOp::BitOr | BinOp::BitXor => 4,
        BinOp::BitAnd | BinOp::Shl | BinOp::Shr => 5,
    }
}

pub(crate) const ATOM: u8 = 100;

impl Emitter {
    /// The full expression emitter. `min_prec` = the precedence the CALLER
    /// requires; lower-precedence children parenthesize themselves.
    pub fn emit_expr(&mut self, e: &Expr, min_prec: u8) -> Result<String, EmitError> {
        if let Some(t) = self.expr_temps.get(&Self::expr_key(e)) {
            return Ok(t.clone());
        }
        let text = self.emit_expr_inner(e)?;
        let my = self.top_prec(e);
        if my < min_prec {
            Ok(format!("({})", text))
        } else {
            Ok(text)
        }
    }

    /// Expression emission with an EXPECTED type (Batch I, corpus 09): a
    /// type-elided struct literal inherits the context's type — a map
    /// literal's VALUE type, a slice literal's ELEM type. The elision is
    /// Go's own composite-literal sugar; the emitter fills in the head.
    /// Everything else emits exactly like emit_expr.
    pub fn emit_expr_exp(
        &mut self,
        e: &Expr,
        min_prec: u8,
        expected: Option<&TypeExpr>,
    ) -> Result<String, EmitError> {
        if let Some(exp) = expected {
            // `Paren` is semantically transparent: `({replicas: 2})` in a
            // map-value or slice-elem slot still has to inherit the expected
            // type's head, or the elided literal falls through to the
            // "spell the type" refusal. Peeling here is safe — the parens are
            // redundant in a Go element position and are dropped from output.
            let mut lit = e;
            while let Expr::Paren { inner, .. } = lit {
                lit = inner;
            }
            let resolved = self.n5_resolve_alias(exp);
            match lit {
                Expr::StructLit {
                    ty: None, fields, ..
                } => {
                    if let TypeExpr::Pointer { to, .. } = &resolved {
                        if fields.is_empty() && matches!(self.n5_resolve_alias(to), TypeExpr::Array { .. }) {
                            if let Some(init) = self.n5_zero_init_addr(to) {
                                return Ok(init);
                            }
                        }
                        let body = self.struct_lit_body(to, fields)?;
                        let s = format!("&{}{{{}}}", self.type_text(to), body);
                        return Ok(if min_prec > 50 { format!("({})", s) } else { s });
                    }
                    if let (true, Some(init)) = (fields.is_empty(), self.n5_zero_init(exp)) {
                        return Ok(init);
                    }
                    let head = self.type_text(exp);
                    let body = self.struct_lit_body(exp, fields)?;
                    return Ok(format!("{}{{{}}}", head, body)); // atomic head
                }
                Expr::SliceLit {
                    elem: None, items, ..
                } => match &resolved {
                    TypeExpr::Slice { elem, .. } | TypeExpr::Array { elem, .. } => {
                        let head = self.type_text(exp);
                        let mut parts = Vec::new();
                        for i in items {
                            parts.push(self.emit_expr_exp(i, 0, Some(elem))?);
                        }
                        if let (
                            TypeExpr::Array {
                                len: Some(len_expr),
                                ..
                            },
                            Some(init),
                        ) = (&resolved, self.n5_zero_init(elem))
                        {
                            if let Expr::Lit {
                                kind: LitKind::Int(s),
                                ..
                            } = Self::unwrap_parens(len_expr)
                            {
                                if let Some(n) = super::constconv::parse_int(s)
                                    .and_then(|v| usize::try_from(v).ok())
                                {
                                    parts.resize(n.max(parts.len()), init);
                                }
                            } else {
                                let skip = parts.len();
                                return Ok(format!(
                                    "func() (hyArr {head}) {{ hyArr = {head}{{{}}}; for hyIdx := {skip}; hyIdx < len(hyArr); hyIdx++ {{ hyArr[hyIdx] = {init} }}; return hyArr }}()",
                                    parts.join(", ")
                                ));
                            }
                        }
                        return Ok(format!("{}{{{}}}", head, parts.join(", ")));
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        self.emit_expr(e, min_prec)
    }

    fn top_prec(&self, e: &Expr) -> u8 {
        match e {
            Expr::Binary { op, .. } => bin_prec(*op),
            Expr::Call { callee, args, .. } if args.len() == 1 => {
                if let Expr::Field { base, name, .. } = callee.as_ref() {
                    if let Expr::Ident { name: pkg, .. } = base.as_ref() {
                        if self.is_unshadowed_pkg_root(pkg)
                            && matches!(special_member(pkg, name), Some(MemberSpecial::Duration(_)))
                        {
                            return bin_prec(BinOp::Mul);
                        }
                    }
                }
                ATOM
            }
            _ => ATOM,
        }
    }

    fn emit_expr_inner(&mut self, e: &Expr) -> Result<String, EmitError> {
        match e {
            Expr::Ident { name, .. } => {
                if name == "none" {
                    return Err(EmitError::unsupported(
                        "`none` outside a return (MVP-0 lowers `return none` against the declared option result)",
                    ));
                }
                let (head, type_args) = split_type_args(name);
                if let Some(ta) = type_args {
                    let translated = self.translate_type_args_suffix(ta);
                    return Ok(format!("{}{}", head, translated));
                }
                Ok(name.clone())
            }

            Expr::Lit { kind, .. } => Ok(self.lit_text(kind)),

            Expr::Interp { parts, .. } => self.emit_interp(parts),

            Expr::Binary { op, lhs, rhs, .. } => {
                let p = bin_prec(*op);
                let l = self.emit_expr(lhs, p)?;
                let r = self.emit_expr(rhs, p + 1)?;
                Ok(format!("{} {} {}", l, op.render(), r))
            }

            Expr::Unary { op, operand, .. } => {
                let o = self.emit_expr(operand, ATOM)?;
                if matches!(op, UnOp::Neg) && o.starts_with('-') {
                    Ok(format!("-({})", o))
                } else {
                    Ok(format!("{}{}", op.render(), o))
                }
            }

            Expr::AddrOf { operand, .. } => {
                let inner = Self::unwrap_parens(operand);
                if let Expr::SliceLit { items, .. } = inner {
                    if items.is_empty() {
                        if let Some((_, _, arr_ty)) = inner.as_array_lit() {
                            if let Some(init) = self.n5_zero_init_addr(arr_ty) {
                                return Ok(init);
                            }
                        }
                    } else if let Some((Some(len_expr), inner_elem, arr_ty)) = inner.as_array_lit() {
                        if !matches!(Self::unwrap_parens(len_expr), Expr::Lit { kind: LitKind::Int(_), .. })
                            && self.n5_zero_init(inner_elem).is_some()
                        {
                            let (val, head) = (self.emit_expr(inner, 0)?, self.type_text(arr_ty));
                            return Ok(format!("func() *{head} {{ hyArr := {val}; return &hyArr }}()"));
                        }
                    }
                } else if let Expr::StructLit { ty: Some(t), fields, .. } = inner {
                    if fields.is_empty() && matches!(self.n5_resolve_alias(t), TypeExpr::Array { .. }) {
                        if let Some(init) = self.n5_zero_init_addr(t) {
                            return Ok(init);
                        }
                    }
                }
                let o = self.emit_expr(operand, ATOM)?;
                Ok(format!("&{}", o))
            }

            // The move marker is ownership bookkeeping (O5) — the checker
            // verified it; Go receives the plain value.
            Expr::Move { operand, .. } => self.emit_expr_inner(operand),

            // E3: a hoisted try substitutes its temp (the expression-form
            // desugar); a try the hoister never saw is a clean error.
            Expr::Try { span, .. } => {
                if let Some(t) = self.try_temps.get(&(span.start.line, span.start.col)) {
                    return Ok(t.clone());
                }
                Err(EmitError::unsupported(
                    "`?` outside a binding position — E3 desugars binding-position and \
                     hoisted-expression `?` only"
                        .to_string(),
                ))
            }

            Expr::Receive { chan, .. } => {
                let c = self.emit_expr(chan, ATOM)?;
                Ok(format!("<-{}", c))
            }

            Expr::Index { base, index, .. } => {
                let b = self.emit_expr(base, ATOM)?;
                let i = self.emit_expr(index, 0)?;
                Ok(format!("{}[{}]", b, i))
            }

            Expr::Slice { base, lo, hi, .. } => {
                let b = self.emit_expr(base, ATOM)?;
                let lo_t = match lo {
                    Some(x) => self.emit_expr(x, 0)?,
                    None => String::new(),
                };
                let hi_t = match hi {
                    Some(x) => self.emit_expr(x, 0)?,
                    None => String::new(),
                };
                Ok(format!("{}[{}:{}]", b, lo_t, hi_t))
            }

            Expr::Field { base, name, .. } => {
                // `(x).f` is `x.f` in Go: peel a redundant receiver paren so
                // the member spelling is resolved and the emitted Go is the
                // same access (issue #618). A non-primary base keeps its
                // parentheses — `(*p).f` and `(a + b).f` need them.
                let base = Self::selector_base(base);
                let b = self.emit_expr(base, ATOM)?;
                // Package-qualified members register the import.
                if let Expr::Ident { name: root, .. } = base {
                    if self.is_unshadowed_pkg_root(root) {
                        self.use_package(root);
                    }
                }
                Ok(format!("{}.{}", b, self.member_of_typed(base, name)))
            }

            Expr::Call { callee, args, .. } => self.emit_call(callee, args),

            Expr::StructLit { ty, fields, .. } => {
                if let Some(t) = ty {
                    if matches!(self.resolve_type_alias(t), TypeExpr::Chan { .. }) {
                        return Err(EmitError::unsupported(
                            "channel type is not a value expression — construct a channel with `make(chan T)`",
                        ));
                    }
                    if let (true, Some(init)) = (fields.is_empty(), self.n5_zero_init(t)) {
                        return Ok(init);
                    }
                    let head = self.type_text(t);
                    let body = self.struct_lit_body(t, fields)?;
                    Ok(format!("{}{{{}}}", head, body))
                } else {
                    Err(EmitError::unsupported(
                        "type-elided struct literal — spell the type (MVP-0 emission surface)",
                    ))
                }
            }

            Expr::SliceLit { elem, items, .. } => {
                if let Some((len, inner_elem, arr_ty)) = e.as_array_lit() {
                    // N5: `[N]T{}` and the trailing elements of a partial `[N]T{…}`
                    // are zero values — allocate their maps (zeroinit.rs).
                    if let (true, Some(init)) = (items.is_empty(), self.n5_zero_init(arr_ty)) {
                        return Ok(init);
                    }
                    let head = self.type_text(arr_ty);
                    let mut parts = Vec::new();
                    for i in items {
                        parts.push(self.emit_expr_exp(i, 0, Some(inner_elem))?);
                    }
                    if let (Some(len_expr), Some(init)) = (len, self.n5_zero_init(inner_elem)) {
                        if let Expr::Lit { kind: LitKind::Int(s), .. } = Self::unwrap_parens(len_expr) {
                            if let Some(n) = super::constconv::parse_int(s).and_then(|v| usize::try_from(v).ok()) {
                                parts.resize(n.max(parts.len()), init);
                            }
                        } else {
                            let skip = parts.len();
                            return Ok(format!(
                                "func() (hyArr {head}) {{ hyArr = {head}{{{}}}; for hyIdx := {skip}; hyIdx < len(hyArr); hyIdx++ {{ hyArr[hyIdx] = {init} }}; return hyArr }}()",
                                parts.join(", ")
                            ));
                        }
                    }
                    return Ok(format!("{}{{{}}}", head, parts.join(", ")));
                }
                let head = match elem {
                    Some(t) => format!("[]{}", self.type_text(t)),
                    None => self.infer_slice_head(items)?,
                };
                let mut parts = Vec::new();
                for i in items {
                    // Elided struct elements inherit the slice's element
                    // type (Batch I, corpus 09).
                    parts.push(self.emit_expr_exp(i, 0, elem.as_deref())?);
                }
                Ok(format!("{}{{{}}}", head, parts.join(", ")))
            }

            Expr::MapLit {
                key,
                value,
                entries,
                ..
            } => {
                let head = format!("map[{}]{}", self.type_text(key), self.type_text(value));
                let mut parts = Vec::new();
                for (k, v) in entries {
                    let kt = self.emit_expr_exp(k, 0, Some(key))?;
                    // Elided struct values inherit the map's VALUE type
                    // (Batch I, corpus 09: `map[string]service{"k": {…}}`).
                    let vt = self.emit_expr_exp(v, 0, Some(value))?;
                    parts.push(format!("{}: {}", kt, vt));
                }
                Ok(format!("{}{{{}}}", head, parts.join(", ")))
            }

            Expr::FnLit {
                params,
                results,
                body,
                ..
            } => {
                // Conversion target (Batch E): untyped params take the
                // TARGET's types (`http.handler(fn(w, r) {…})` — the
                // literal's `w, r` are typed by HandlerFunc's signature).
                // Typed params in the source win; a count mismatch errors.
                let conv = self.pending_fnlit_conv.take(); // only the params consume it
                let mut untyped_params: Vec<usize> = Vec::new();
                let params: Vec<Param> =
                    if let Some(conv) = conv {
                        if params.len() != conv.params.len() {
                            return Err(EmitError::unsupported(format!(
                            "function literal takes {} params; the {} target's signature has {}",
                            params.len(),
                            conv.go,
                            conv.params.len()
                        )));
                        }
                        params
                        .iter()
                        .zip(conv.params)
                        .enumerate()
                        .map(|(i, (p, d))| {
                            let untyped =
                                matches!(&p.ty, TypeExpr::Named { name, .. } if name.is_empty());
                            if untyped {
                                untyped_params.push(i);
                                // The Go spelling the target's signature uses
                                // (`w ResponseWriter` interface vs `r *Request`
                                // pointer — ParamDesc carries the difference).
                                let base = TypeExpr::Named {
                                    name: d.go.to_string(),
                                    span: p.ty.span(),
                                };
                                let ty = if d.pointer {
                                    TypeExpr::Pointer { to: Box::new(base), span: p.ty.span() }
                                } else {
                                    base
                                };
                                Param { name: p.name.clone(), ty, span: p.span }
                            } else {
                                p.clone()
                            }
                        })
                        .collect()
                    } else {
                        params.clone()
                    };
                let rendered_params = params
                    .iter()
                    .map(|p| format!("{} {}", p.name, self.type_text(&p.ty)))
                    .collect::<Vec<_>>()
                    .join(", ");
                // Hints from closure param types (example-06's w, r) —
                // scoped: removed again when the literal ends. Conv-typed
                // params bind through the DESCRIPTOR's shape key (the Go
                // spelling in the signature is not the table's key).
                let saved_scope = self.save_scope();
                for r in results {
                    if let Some(n) = &r.name {
                        if n != "_" {
                            self.shadow_local_name(n);
                            if self.is_pointer_ty(&r.ty) {
                                self.pointer_vars.insert(n.clone());
                            }
                            if let Some(kind) = self.binding_kind_of_ty(&r.ty) {
                                self.bindings.insert(n.clone(), kind);
                            }
                            self.register_var_ty(n, &r.ty);
                        }
                    }
                }
                for (i, p) in params.iter().enumerate() {
                    if p.name != "_" {
                        self.shadow_local_name(&p.name);
                        if self.is_pointer_ty(&p.ty) {
                            self.pointer_vars.insert(p.name.clone());
                        }
                    }
                    self.register_var_ty(&p.name, &p.ty);
                    let desc_kind = conv
                        .and_then(|c| c.params.get(i))
                        .filter(|_| untyped_params.contains(&i))
                        .map(|d| BindingKind::ForeignTy(d.ty_key));
                    let kind = desc_kind.or_else(|| self.binding_kind_of_ty(&p.ty));
                    if let Some(kind) = kind {
                        self.bindings.insert(p.name.clone(), kind);
                    } else if self.type_is_foreign(&p.ty) {
                        self.bindings.insert(p.name.clone(), BindingKind::Foreign);
                    }
                }
                // E11: inside a propagation-carrying conversion the `?`
                // contract names the writer param.
                let saved_writer = self.handler_writer.take();
                if let Some(w) = conv.and_then(|c| c.propagate) {
                    // The writer param's NAME as the literal spells it
                    // (falls back to the descriptor's conventional one).
                    let name = params
                        .first()
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| w.to_string());
                    self.handler_writer = Some(name);
                }
                // E4: a closure's `?` binds to the closure's OWN results,
                // never the enclosing fn's — not main's wrapper `hyErr` (an
                // assignment to it from here returned from the closure only
                // and let main keep running), not the outer fn's zero-value
                // return list (the wrong arity for this literal).
                let saved_main_closure = std::mem::replace(&mut self.in_main_closure, false);
                let closure_err_returns = if matches!(
                    results.last().map(|r| &r.ty),
                    Some(TypeExpr::Named { name, .. }) if name == "error"
                ) {
                    let mut texts: Vec<String> = results[..results.len() - 1]
                        .iter()
                        .map(|r| self.zero_value(&r.ty))
                        .collect();
                    texts.push(String::new()); // filled by propagate_error
                    Some(texts)
                } else {
                    None
                };
                let saved_err_returns =
                    std::mem::replace(&mut self.cur_fn_error_returns, closure_err_returns);
                let mut closure_opt = None;
                let mut closure_conv = None;
                if results.len() == 1 && results[0].name.is_none() {
                    let rt = self.type_text(&results[0].ty);
                    if rt.starts_with("option[") {
                        closure_opt = Some(rt);
                    }
                    closure_conv = self.result_conv_key(&results[0].ty);
                }
                let saved_opt = std::mem::replace(&mut self.cur_option_result, closure_opt);
                let saved_conv = std::mem::replace(&mut self.cur_fn_conv_result, closure_conv);
                // Labels do not cross func boundaries: a labeled break/continue
                // must find its loop INSIDE the literal — reset the depth so
                // an outer loop's count cannot bless a closure-nested label.
                let saved_for_depth = self.for_depth;
                self.for_depth = 0;
                let saved_loop_labels = std::mem::take(&mut self.loop_labels);
                let mut out = String::from("func(");
                out.push_str(&rendered_params);
                out.push_str(") ");
                // Declared results (SPEC EBNF FuncLit = "fn" [Signature]
                // Block): emitted verbatim so `fn() int {…}` lowers to
                // `func() int {…}`.
                if !results.is_empty() {
                    let rs = self.result_list_text(results);
                    out.push_str(&format!("({}) ", rs));
                }
                out.push_str("{\n");
                // Redirect statement output into a scratch buffer: the
                // literal renders inline, its body keeps normal indents.
                let main_body = std::mem::take(&mut self.body);
                let saved_loans = std::mem::take(&mut self.loan_frames);
                let saved_inherit = self.branch_inherit.take();
                let body_res = self.emit_block_body(&body.stmts);
                self.branch_inherit = saved_inherit;
                self.loan_frames = saved_loans;
                self.loop_labels = saved_loop_labels;
                let closure_body = std::mem::take(&mut self.body);
                self.body = main_body;
                self.in_main_closure = saved_main_closure;
                self.cur_fn_error_returns = saved_err_returns;
                self.cur_option_result = saved_opt;
                self.cur_fn_conv_result = saved_conv;
                self.for_depth = saved_for_depth;
                self.handler_writer = saved_writer;
                self.restore_scope(saved_scope);
                body_res?;
                out.push_str(&closure_body);
                for _ in 0..self.indent {
                    out.push('\t');
                }
                out.push('}');
                Ok(out)
            }

            Expr::Paren { inner, .. } => {
                if let Some(t) = self.expr_temps.get(&Self::expr_key(inner)) {
                    return Ok(t.clone());
                }
                let i = self.emit_expr(inner, 0)?;
                Ok(format!("({})", i))
            }
        }
    }

    fn lit_text(&self, k: &LitKind) -> String {
        match k {
            LitKind::Int(s) | LitKind::Float(s) => s.clone(),
            LitKind::Bool(b) => b.to_string(),
            LitKind::Str(s) => go_quote(s),
            LitKind::RawStr(s) => format!("`{}`", s),
            LitKind::Char(c) => format!("'\\U{:08x}'", *c as u32),
            LitKind::Nil => "nil".to_string(),
        }
    }

    /// `"total={total}"` → `fmt.Sprintf("total=%v", total)`.
    /// All-literal interps stay plain strings (no Sprintf, no allocation).
    pub fn emit_interp(&mut self, parts: &[InterpPart]) -> Result<String, EmitError> {
        let has_expr = parts.iter().any(|p| matches!(p, InterpPart::Expr(_)));
        if !has_expr {
            let mut s = String::new();
            for p in parts {
                if let InterpPart::Lit(l) = p {
                    s.push_str(l);
                }
            }
            return Ok(go_quote(&s));
        }
        let (format_str, args) = self.interp_parts(parts)?;
        self.use_package("fmt");
        Ok(format!(
            "fmt.Sprintf({}, {})",
            go_quote(&format_str),
            args.join(", ")
        ))
    }

    /// The interpolation's (format, args) pieces — shared by `emit_interp`
    /// (Sprintf wrap) and the fprintf/printf splice (Batch E), which need
    /// the pieces SEPARATELY so Fprintf's format param consumes them.
    fn interp_parts(&mut self, parts: &[InterpPart]) -> Result<(String, Vec<String>), EmitError> {
        let mut format_str = String::new();
        let mut args = Vec::new();
        for p in parts {
            match p {
                InterpPart::Lit(l) => {
                    format_str.push_str(&l.replace('%', "%%"));
                }
                InterpPart::Expr(x) => {
                    format_str.push_str("%v");
                    args.push(self.emit_expr(x, 0)?);
                }
            }
        }
        Ok((format_str, args))
    }

    /// A struct literal's keyed fields plus, for a user struct, the N5
    /// allocation of every map-carrying field the literal leaves at its
    /// zero value (`bag{}` → `bag{counts: map[string]int{}}`, issue #645).
    fn struct_lit_body(
        &mut self,
        ty: &TypeExpr,
        fields: &[FieldInit],
    ) -> Result<String, EmitError> {
        let field_decls = match self.n5_resolve_alias(ty) {
            TypeExpr::Named { name, .. } => self.struct_lit_field_decls(&name),
            _ => None,
        };
        let mut parts = Vec::new();
        for f in fields {
            let exp_ty = field_decls.as_ref().and_then(|ds| {
                ds.iter()
                    .find(|d| d.name == f.name)
                    .map(|d| d.ty.clone())
            });
            let v = self.emit_expr_exp(&f.value, 0, exp_ty.as_ref())?;
            parts.push(format!("{}: {}", f.name, v));
        }
        let extra = self.n5_missing_fields(ty, fields);
        parts.extend(extra);
        Ok(parts.join(", "))
    }

    /// `["a","b"]` with no element type: infer from the first item. Unknown
    /// shapes error cleanly — never a wrong emission.
    fn infer_slice_head(&mut self, items: &[Expr]) -> Result<String, EmitError> {
        let Some(first) = items.first() else {
            return Err(EmitError::unsupported(
                "empty `[]` literal — write `[]T{}` with the element type",
            ));
        };
        // Parentheses and a sign on a numeric literal are transparent:
        // `[-1, 2]` is `[]int`, `[(2.5), 1]` is `[]float64` — the same head
        // hy-check's untyped-slice item check infers.
        let mut first = first;
        let mut negated = false;
        loop {
            match first {
                Expr::Paren { inner, .. } => first = inner,
                Expr::Unary {
                    op: UnOp::Neg,
                    operand,
                    ..
                } => {
                    negated = true;
                    first = operand;
                }
                _ => break,
            }
        }
        if negated
            && !matches!(
                first,
                Expr::Lit {
                    kind: LitKind::Int(_) | LitKind::Float(_),
                    ..
                }
            )
        {
            return Err(EmitError::unsupported(format!(
                "untyped slice literal of `-{}` — spell the element type",
                first.render()
            )));
        }
        let elem = match first {
            Expr::Lit { kind, .. } => match kind {
                LitKind::Int(_) => "int",
                LitKind::Float(_) => "float64",
                LitKind::Str(_) | LitKind::RawStr(_) => "string",
                LitKind::Bool(_) => "bool",
                LitKind::Char(_) => "rune",
                LitKind::Nil => {
                    return Err(EmitError::unsupported("nil in an untyped slice literal"))
                }
            },
            Expr::StructLit { ty: Some(t), .. } => {
                return Ok(format!("[]{}", self.type_text(t)));
            }
            _ => {
                return Err(EmitError::unsupported(format!(
                    "untyped slice literal of `{}` — spell the element type",
                    first.render()
                )));
            }
        };
        Ok(format!("[]{}", elem))
    }

    // -----------------------------------------------------------------------
    // Calls — builtins, package specials, foreign methods
    // -----------------------------------------------------------------------

    /// The user-declared struct type name an expression evaluates to, when
    /// the whole chain resolves through declared fields: `o`, `(&o)`,
    /// `o.sub`, `o.sub.deep`, parenthesized links included. None the moment
    /// a link is not a user struct (foreign shape, slice, `set[T]`, …).
    ///
    /// This is the recursive form of the single-hop `var_struct[Ident].field`
    /// lookup the emitters used to inline. `stats.mu.lock()` resolved one
    /// hop only; `o.sub.mu.lock()` dropped the shape, emitted the hy name
    /// verbatim, and died in `go build` with
    /// `has no field or method lock, but does have method Lock` (#1553).
    pub(crate) fn user_struct_name_of(&self, e: &Expr) -> Option<&str> {
        self.ty_struct_name(&self.type_of_in(e, true)?)
    }

    /// Result type of a call to a user fn, associated fn or method
    /// (`make_stats()`, `box.make_stats()`, `b.get_stats()`, method
    /// expression `box.get_stats(b)`), generic params instantiated from
    /// explicit type args, the call's args, or the receiver's type. A param
    /// that stays unknown gives None, or under `loose` the declared result
    /// as written (the pre-instantiation typing of struct results).
    fn call_ret_ty(&self, callee: &Expr, args: &[CallArg], loose: bool) -> Option<TypeExpr> {
        let callee_head = match Self::unwrap_parens(callee) {
            Expr::Index { base, .. } => Self::unwrap_parens(base),
            other => other,
        };
        let (sig, inst) = match callee_head {
            Expr::Ident { name, .. } => {
                let (fn_head, targs) = split_type_args(name);
                if self.local_vars.contains(fn_head) {
                    return None;
                }
                let sig = self.fn_rets.get(fn_head)?;
                (sig, self.fn_inst(sig, targs, args))
            }
            Expr::Field { base, name, .. } => {
                // The receiver, typed once: the slice-pop check, its element
                // and method dispatch all reuse it.
                let recv = self.type_of_in(base, loose);
                let loose_recv = || match &recv {
                    Some(_) => recv.clone(),
                    None if loose => None,
                    None => self.type_of_in(base, true),
                };
                if self.is_slice_pop(base, name, args, loose_recv) {
                    return self.elem_of(&recv?);
                }
                let (head, targs) = split_type_args(name);
                if let Some(root) = self.assoc_fn_root(base, head) {
                    let sig = self.fn_rets.get(&format!("{root}.{head}"))?;
                    (sig, self.fn_inst(sig, targs, args))
                } else if let Some(m) =
                    recv.as_ref()
                        .and_then(|t| self.struct_inst(t))
                        .and_then(|(sn, inst)| {
                            Some((self.method_rets.get(&format!("{sn}.{head}"))?, inst))
                        })
                {
                    m
                } else {
                    // Method expression `box.get(b)`: the receiver is the first arg.
                    let Expr::Ident { name: pkg, .. } = Self::unwrap_parens(base) else {
                        return None;
                    };
                    if self.local_vars.contains(pkg) || self.bindings.contains_key(pkg) {
                        return None;
                    }
                    let sig = self.method_rets.get(&format!("{pkg}.{head}"))?;
                    let recv = args.first().and_then(|a| self.type_of_in(&a.value, loose));
                    let inst = recv
                        .and_then(|t| self.struct_inst(&t))
                        .map_or_else(Vec::new, |r| r.1);
                    (sig, inst)
                }
            }
            _ => return None,
        };
        let n = sig.type_params.len();
        let inst = if inst.len() == n { inst } else { vec![None; n] };
        Self::n5_substitute_type_params(&sig.ret, &sig.type_params, &inst).or_else(|| {
            if !loose {
                return None;
            }
            // Pre-instantiation typing: a bare param result (`t`, `*t`)
            // keeps its declared head; one nested in a generic result
            // (`holder[map[int]t]`) becomes `_`, which names no type: the
            // struct and the map shape stay, the fields and elements that
            // need it are unknown. Typing-only; never emitted.
            let mut head = &sig.ret;
            while let TypeExpr::Pointer { to, .. } = head {
                head = to;
            }
            let is_param = |n: &str| sig.type_params.iter().any(|p| p.name == n);
            if matches!(head, TypeExpr::Named { name, .. } if is_param(name)) {
                return Some(sig.ret.clone());
            }
            let blank = TypeExpr::Named {
                name: "_".to_string(),
                span: sig.ret.span(),
            };
            let inst: Vec<_> = inst
                .into_iter()
                .map(|a| Some(a.unwrap_or_else(|| blank.clone())))
                .collect();
            Self::n5_substitute_type_params(&sig.ret, &sig.type_params, &inst)
        })
    }

    /// `root` when `root.head(…)` calls the associated fn `root.head`
    /// (mangled `root_head`); this wins over a method of the same name.
    fn assoc_fn_root<'e>(&self, base: &'e Expr, head: &str) -> Option<&'e str> {
        let Expr::Ident { name: root, .. } = Self::unwrap_parens(base) else {
            return None;
        };
        (!self.is_unshadowed_pkg_root(root)
            && !self.bindings.contains_key(root)
            && self.assoc_fns.contains(&format!("{root}.{head}")))
        .then_some(root.as_str())
    }

    /// `sig`'s type args: explicit (`wrap[[]int]`), else inferred from the
    /// positional args; unknown ones None.
    fn fn_inst(
        &self,
        sig: &RetSig,
        targs: Option<&str>,
        args: &[CallArg],
    ) -> Vec<Option<TypeExpr>> {
        let n = sig.type_params.len();
        let explicit = targs
            .and_then(|t| Self::parse_type_args(t.strip_prefix('[')?.strip_suffix(']')?))
            .filter(|a| a.len() == n);
        let mut inst: Vec<Option<TypeExpr>> = match explicit {
            Some(a) => a.into_iter().map(Some).collect(),
            None => vec![None; n],
        };
        if inst.iter().any(Option::is_none) && args.iter().all(|a| a.name.is_none()) {
            for (p, a) in sig.params.iter().zip(args) {
                if let Some(at) = self.type_of(&a.value) {
                    self.unify(p, &at, &sig.type_params, &mut inst);
                }
            }
        }
        inst
    }

    /// Bind the type params in param type `p` from arg type `a`
    /// (`[]t` ← `[]vs` binds `t = vs`); the first binding wins.
    fn unify(
        &self,
        p: &TypeExpr,
        a: &TypeExpr,
        params: &[TypeParam],
        out: &mut [Option<TypeExpr>],
    ) {
        if let TypeExpr::Named { name, .. } = p {
            if let Some(i) = params.iter().position(|q| q.name == *name) {
                out[i].get_or_insert_with(|| a.clone());
                return;
            }
        }
        match (p, &self.n5_resolve_alias(a)) {
            (TypeExpr::Pointer { to: p, .. }, TypeExpr::Pointer { to: a, .. })
            | (TypeExpr::Slice { elem: p, .. }, TypeExpr::Slice { elem: a, .. })
            | (TypeExpr::Array { elem: p, .. }, TypeExpr::Array { elem: a, .. })
            | (TypeExpr::Chan { elem: p, .. }, TypeExpr::Chan { elem: a, .. })
            | (TypeExpr::Option { elem: p, .. }, TypeExpr::Option { elem: a, .. }) => {
                self.unify(p, a, params, out)
            }
            (
                TypeExpr::Map {
                    key: pk, value: pv, ..
                },
                TypeExpr::Map {
                    key: ak, value: av, ..
                },
            ) => {
                self.unify(pk, ak, params, out);
                self.unify(pv, av, params, out);
            }
            _ => {}
        }
    }

    /// The user struct `ty` names, value or pointer.
    pub(crate) fn ty_struct_name(&self, ty: &TypeExpr) -> Option<&str> {
        self.resolve_to_struct_name(&super::base_ty_name(ty)?)
    }

    /// The user struct `ty` names (through pointers and aliases) and its
    /// type args as written: `*holder[vs]` → (`holder`, [vs]). Args the
    /// type does not spell (`holder` from a bare struct hint) are None.
    fn struct_inst(&self, ty: &TypeExpr) -> Option<(&str, Vec<Option<TypeExpr>>)> {
        let mut t = ty;
        while let TypeExpr::Pointer { to, .. } = t {
            t = to;
        }
        let full = super::base_ty_name(&self.n5_resolve_alias(t))?;
        let sn = self.resolve_to_struct_name(&full)?;
        let Some((params, _)) = self.n5_generic_structs.get(sn) else {
            return Some((sn, Vec::new()));
        };
        let args = full
            .split_once('[')
            .and_then(|(_, a)| Self::parse_type_args(a.strip_suffix(']')?))
            .filter(|a| a.len() == params.len());
        Some((
            sn,
            match args {
                Some(a) => a.into_iter().map(Some).collect(),
                None => vec![None; params.len()],
            },
        ))
    }

    /// Type of field `name` on a value of type `ty`, the struct's type args
    /// substituted (`holder[vs]`'s `arr []t` is `[]vs`). A field that needs
    /// a type arg `ty` does not spell is None; one that needs none
    /// (`arr [1]vs`) resolves regardless.
    fn field_ty(&self, ty: &TypeExpr, name: &str) -> Option<TypeExpr> {
        let (sn, args) = self.struct_inst(ty)?;
        let f = self.n5_structs.get(sn)?.iter().find(|f| f.name == name)?;
        match self.n5_generic_structs.get(sn) {
            None => Some(f.ty.clone()),
            Some((params, _)) => Self::n5_substitute_type_params(&f.ty, params, &args),
        }
    }

    /// The type of `e` when the emitter can see it: a typed local, a struct
    /// field (generic args substituted), an element, a literal, a receive,
    /// `new`/`make`/`append`, a reslice, or a user fn/method result.
    pub(crate) fn type_of(&self, e: &Expr) -> Option<TypeExpr> {
        self.type_of_in(e, false)
    }

    /// `type_of`; under `loose`, a call whose type args stay unknown types
    /// as its declared result (struct receivers, fields and casing resolve
    /// as they did before instantiation). Elements stay strict.
    pub(crate) fn type_of_in(&self, e: &Expr, loose: bool) -> Option<TypeExpr> {
        match Self::unwrap_parens(e) {
            Expr::Ident { name, span } => self.var_type_expr.get(name).cloned().or_else(|| {
                Some(TypeExpr::Named {
                    name: self.var_struct.get(name)?.clone(),
                    span: *span,
                })
            }),
            Expr::Try { operand, .. } | Expr::Move { operand, .. } => {
                self.type_of_in(operand, loose)
            }
            Expr::AddrOf { operand, span }
            | Expr::Unary {
                op: UnOp::Addr,
                operand,
                span,
            } => Some(TypeExpr::Pointer {
                to: Box::new(self.type_of_in(operand, loose)?),
                span: *span,
            }),
            Expr::Receive { chan, .. } => match self.n5_resolve_alias(&self.type_of(chan)?) {
                TypeExpr::Chan { elem, .. } => Some(*elem),
                _ => None,
            },
            Expr::StructLit { ty: Some(t), .. } => Some(t.clone()),
            v @ Expr::SliceLit {
                elem: Some(t),
                span,
                ..
            } => Some(match v.as_array_lit() {
                Some((_, _, arr)) => arr.clone(),
                None => TypeExpr::Slice {
                    elem: t.clone(),
                    span: *span,
                },
            }),
            Expr::SliceLit {
                elem: None,
                items,
                span,
            } => Some(TypeExpr::Slice {
                elem: Box::new(self.type_of(items.first()?)?),
                span: *span,
            }),
            Expr::MapLit {
                key, value, span, ..
            } => Some(TypeExpr::Map {
                key: key.clone(),
                value: value.clone(),
                span: *span,
            }),
            Expr::Index { base, .. } => self.elem_ty_of(base),
            Expr::Slice { base, .. } => {
                let t = self.type_of(base)?;
                match self.n5_resolve_alias(&t) {
                    TypeExpr::Array { elem, span, .. } => Some(TypeExpr::Slice { elem, span }),
                    _ => Some(t),
                }
            }
            Expr::Field { base, name, .. } => self.field_ty(&self.type_of_in(base, loose)?, name),
            Expr::Call { callee, args, .. } => match Self::unwrap_parens(callee) {
                Expr::Ident { name: b, span } if b == "new" && self.is_unshadowed_builtin(b) => {
                    let to = TypeExpr::Named {
                        name: Self::assoc_index_type_arg(&args.first()?.value)?,
                        span: *span,
                    };
                    Some(TypeExpr::Pointer {
                        to: Box::new(to),
                        span: *span,
                    })
                }
                Expr::Ident { name: b, .. }
                    if (b == "make" || b == "append") && self.is_unshadowed_builtin(b) =>
                {
                    let a = &args.first()?.value;
                    match Self::unwrap_parens(a) {
                        Expr::Ident { name, span }
                            if b == "make" && !self.local_vars.contains(name) =>
                        {
                            Some(TypeExpr::Named {
                                name: name.clone(),
                                span: *span,
                            })
                        }
                        _ => self.type_of(a),
                    }
                }
                _ => self.call_ret_ty(callee, args, loose),
            },
            _ => None,
        }
    }

    /// Element type of the collection `e`: slice, array, map value or
    /// channel element.
    pub(crate) fn elem_ty_of(&self, e: &Expr) -> Option<TypeExpr> {
        self.elem_of(&self.type_of(e)?)
    }

    /// Element type of collection type `ty`.
    fn elem_of(&self, ty: &TypeExpr) -> Option<TypeExpr> {
        match self.n5_resolve_alias(ty) {
            TypeExpr::Slice { elem, .. }
            | TypeExpr::Array { elem, .. }
            | TypeExpr::Map { value: elem, .. }
            | TypeExpr::Chan { elem, .. } => Some(*elem),
            _ => None,
        }
    }

    /// Map a type name to a declared struct, following `type alias = …`
    /// links (#1553 review): a field declared `sub wrapper` where
    /// `type wrapper = inner` still carries `inner`'s member shapes — the
    /// old `contains_key(fty)` test only accepted the spelled name, so an
    /// aliased hop dropped the chain exactly like a missing recursion did.
    /// A cycle (`type a = b; type b = a`) is not resolvable by Go either;
    /// bounded walk returns None.
    pub(crate) fn resolve_to_struct_name(&self, start: &str) -> Option<&str> {
        let mut cur = std::borrow::Cow::Borrowed(start);
        for _ in 0..16 {
            if let Some((k, _)) = self.struct_fields.get_key_value(cur.split('[').next().unwrap_or(cur.as_ref())) {
                return Some(k.as_str());
            }
            match self.n5_aliases.get::<str>(cur.as_ref()) {
                Some(ty) => match super::base_ty_name(ty) {
                    Some(next) if next.as_str() != cur.as_ref() => cur = std::borrow::Cow::Owned(next),
                    _ => return None,
                },
                None => return None,
            }
        }
        None
    }

    /// Descriptor type of an expression, when the shape table knows it
    /// (Batch E chain resolution):
    ///
    /// ```text
    /// r              → r's binding: ForeignTy("http.request")
    /// r.url          → http.request.url's result: "url.url"
    /// r.url.query    → url.url.query's result: "url.values"
    /// r.url.query.get("a")  — the CALL resolves its callee's base likewise
    /// ```
    /// Returns None the moment a link is unknown — the caller falls back to
    /// the M4 heuristic. Never guesses.
    pub fn type_of_expr(&self, e: &Expr) -> Option<&'static str> {
        // Parentheses are semantically transparent to a type question:
        // `(hits).add(1)` must resolve exactly like `hits.add(1)` (#618).
        match Self::unwrap_parens(e) {
            Expr::Ident { name, .. } => {
                if let Some(BindingKind::ForeignTy(t)) = self.bindings.get(name) {
                    return Some(t);
                }
                // Batch I: a var/param whose declared type is shape-known
                // (`var hits atomic.int64`) resolves through var_ty.
                if let Some((ty, _)) = self.var_ty.get(name) {
                    if let Some((k, _)) = super::shapes::SHAPES.iter().find(|(k, _)| *k == ty) {
                        return Some(k);
                    }
                }
                None
            }
            Expr::Field { base, name, .. } => {
                if let Some(bt) = self.type_of_expr(base) {
                    if let Some(m) = lookup_member(bt, name) {
                        return m.result;
                    }
                }
                // Batch I (recursive since #1553): user-struct field
                // typing — `stats.mu` and `o.sub.mu` resolve through the
                // instantiated field type when it is shape-known (18:
                // sync.mutex).
                if let Some(mut cur) = self
                    .type_of_in(e, true)
                    .as_ref()
                    .and_then(super::base_ty_name)
                {
                    for _ in 0..16 {
                        if let Some((k, _)) = super::shapes::SHAPES.iter().find(|(k, _)| *k == cur)
                        {
                            return Some(k);
                        }
                        let Some(next) = self.n5_aliases.get(&cur).and_then(super::base_ty_name)
                        else {
                            break;
                        };
                        cur = next;
                    }
                }
                None
            }
            Expr::Try { operand, .. }
            | Expr::Move { operand, .. }
            | Expr::AddrOf { operand, .. }
            | Expr::Unary {
                op: UnOp::Addr,
                operand,
                ..
            } => self.type_of_expr(operand),
            // A zero-arg/method call's result type is the member's result;
            // package constructors and user functions returning shape-known
            // foreign types resolve to their descriptor keys.
            Expr::Call { callee, args, .. } => {
                if let Some(t) = self.type_of_expr(callee) {
                    return Some(t);
                }
                let callee_head = match Self::unwrap_parens(callee) {
                    Expr::Index { base, .. } => Self::unwrap_parens(base),
                    other => other,
                };
                match callee_head {
                    Expr::Ident { name, span } => {
                        if name == "new" && self.is_unshadowed_builtin("new") {
                            if let Some(BindingKind::ForeignTy(t)) = args.first().and_then(|a| Self::assoc_index_type_arg(&a.value)).and_then(|n| self.binding_kind_of_ty(&TypeExpr::Named { name: n, span: *span })) { return Some(t); }
                        }
                        let (fn_head, _) = split_type_args(name);
                        if !self.local_vars.contains(fn_head) {
                            if let Some((_, _, Some(BindingKind::ForeignTy(t)), _)) =
                                self.fn_shapes.get(fn_head)
                            {
                                return Some(t);
                            }
                        }
                        None
                    }
                    Expr::Field { base, name, .. } => {
                        let (head, _) = split_type_args(name);
                        if let Some(recv_sn) = self.user_struct_name_of(base) {
                            if let Some((_, _, Some(BindingKind::ForeignTy(t)), _)) = self.fn_shapes.get(&format!("{recv_sn}.{head}")) { return Some(t); }
                        }
                        if let Expr::Ident { name: pkg, .. } = Self::unwrap_parens(base) {
                            if self.is_unshadowed_pkg_root(pkg) {
                                return match (pkg.as_str(), name.as_str()) {
                                    (
                                        "time",
                                        "since"
                                        | "until"
                                        | "milliseconds"
                                        | "seconds"
                                        | "minutes"
                                        | "hours"
                                        | "parse_duration",
                                    ) => Some("time.duration"),
                                    ("time", "now" | "parse") => Some("time.time"),
                                    ("serde_json", "parse" | "new_object" | "new_array") => {
                                        Some("serde_json.value")
                                    }
                                    ("http", "new_serve_mux") => Some("http.serve_mux"),
                                    ("url", "parse") => Some("url.url"),
                                    _ => None,
                                };
                            } else if !self.local_vars.contains(pkg) && !self.bindings.contains_key(pkg) {
                                if let Some((_, _, Some(BindingKind::ForeignTy(t)), _)) = self.fn_shapes.get(&format!("{pkg}.{head}")) { return Some(t); }
                            }
                        }
                        None
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Member spelling for a FIELD-position access, shape-table first.
    /// A MethodZero member in field position emits WITH parens — the hy
    /// surface spells `r.url.query`; Go requires `r.URL.Query()`.
    pub fn member_of_typed(&self, base: &Expr, name: &str) -> String {
        if let Some(t) = self.type_of_expr(base) {
            if let Some(m) = lookup_member(t, name) {
                return match m.kind {
                    MemberKind::Field => m.go.to_string(),
                    MemberKind::MethodZero => format!("{}()", m.go),
                    // A Method member in FIELD position (never called) is
                    // not expressible in Go; emit the bare name and let Go
                    // reject — a clean failure, never a wrong emission.
                    MemberKind::Method => m.go.to_string(),
                };
            }
        }
        if let Expr::Ident { name: root, .. } = Self::unwrap_parens_and_addr(base) {
            if matches!(
                self.bindings.get(root),
                Some(BindingKind::Foreign) | Some(BindingKind::ForeignTy(_))
            ) {
                return to_go_name(name);
            }
        }
        self.member_name(base, name)
    }

    fn unwrap_parens(mut e: &Expr) -> &Expr {
        while let Expr::Paren { inner, .. } = e {
            e = inner;
        }
        e
    }

    fn unwrap_parens_and_addr(mut e: &Expr) -> &Expr {
        loop {
            match e {
                Expr::Paren { inner, .. } => e = inner,
                Expr::AddrOf { operand, .. }
                | Expr::Unary {
                    op: UnOp::Addr,
                    operand,
                    ..
                } => e = operand,
                _ => return e,
            }
        }
    }

    pub(crate) fn assoc_index_type_arg(e: &Expr) -> Option<String> {
        match Self::unwrap_parens(e) {
            Expr::Ident { name, .. } => Some(name.clone()),
            Expr::Field { base, name, .. } => {
                Self::assoc_index_type_arg(base).map(|b| format!("{b}.{name}"))
            }
            Expr::Index { base, index, .. } => Some(format!("{}[{}]", Self::assoc_index_type_arg(base)?, Self::assoc_index_type_arg(index)?)),
            Expr::SliceLit {
                elem: Some(t),
                items,
                ..
            } if items.is_empty() => Some(format!("[]{}", t.render())),
            Expr::StructLit { ty: Some(t), fields, .. } if fields.is_empty() => super::base_ty_name(t),
            _ => None,
        }
    }

    /// A selector's base never needs parentheses when its inner expression is
    /// itself a primary expression: `(hits).add(1)` and `(mux).handle(...)`
    /// are the same accesses as `hits.add(1)` / `mux.Handle(...)`. For
    /// anything else (`(*p).f`, `(a + b).f`) the parentheses are load-bearing,
    /// so they are kept. Same whitelist the `.pop()` lowering already uses.
    fn selector_base(e: &Expr) -> &Expr {
        let peeled = Self::unwrap_parens(e);
        if matches!(
            peeled,
            Expr::Ident { .. } | Expr::Field { .. } | Expr::Index { .. }
        ) {
            peeled
        } else {
            e
        }
    }

    /// `base.pop()` is the builtin slice pop (`hy_pop(&base)`), not a user
    /// method or associated fn. `loose_ty` yields `base`'s loose type.
    fn is_slice_pop(
        &self,
        base: &Expr,
        name: &str,
        args: &[CallArg],
        loose_ty: impl FnOnce() -> Option<TypeExpr>,
    ) -> bool {
        name == "pop" && args.is_empty() && !self.is_user_struct_expr(base, loose_ty().as_ref())
    }

    /// `e`, of loose type `ty`, is a user struct value.
    fn is_user_struct_expr(&self, e: &Expr, ty: Option<&TypeExpr>) -> bool {
        match Self::unwrap_parens(e) {
            Expr::Ident { name, .. } => self.var_struct.contains_key(name),
            Expr::StructLit { .. } => true,
            Expr::Try { operand, .. }
            | Expr::Move { operand, .. }
            | Expr::AddrOf { operand, .. }
            | Expr::Unary {
                op: UnOp::Addr,
                operand,
                ..
            } => self.is_user_struct_expr(operand, ty),
            // Recursive since #1553: `o.sub` AND `o.sub.deep` are user
            // structs, not just `o.f`. The old single-hop read made a
            // three-level `o.sub.thing.pop()` look like a builtin pop and
            // rewrite to `hy_pop(&o.sub.thing)` — Go has no such method on
            // a user struct field.
            Expr::Field { .. } | Expr::Call { .. } | Expr::Index { .. } => {
                ty.and_then(|t| self.ty_struct_name(t)).is_some()
            }
            _ => false,
        }
    }

    fn is_unshadowed_builtin(&self, name: &str) -> bool {
        !self.local_vars.contains(name) && !self.fn_shapes.contains_key(name)
    }

    pub(crate) fn emit_call(
        &mut self,
        raw_callee: &Expr,
        args: &[CallArg],
    ) -> Result<String, EmitError> {
        let callee = Self::unwrap_parens(raw_callee);
        // --- make(...): the first argument is a TYPE (bug-#2 fix) ---
        if matches!(callee, Expr::Ident { name, .. } if name == "make")
            && self.is_unshadowed_builtin("make")
        {
            return self.emit_make(args);
        }
        // --- new(T) whose zero value allocates maps (N5, issue #645) ---
        if matches!(callee, Expr::Ident { name, .. } if name == "new")
            && self.is_unshadowed_builtin("new")
        {
            if let Some(alloc) = self.n5_new(args) {
                return Ok(alloc);
            }
        }

        // --- package-qualified calls ---
        if let Expr::Field { base, name, .. } = callee {
            if let Expr::Ident { name: pkg, .. } = Self::unwrap_parens(base.as_ref()) {
                // Known to the checker, unshipped by the runtime (the
                // audit's flate2 row): the honest refusal must come BEFORE
                // the package-root gate — an unbound crate is not a Go
                // package root, so its call used to fall through this whole
                // block, emit verbatim, and die in the toolchain with
                // `undefined: flate2`.
                if !self.local_vars.contains(pkg) && lookup_unbound_crate(pkg).is_some() {
                    return Err(EmitError::unbound_crate(pkg));
                }
                if self.is_unshadowed_pkg_root(pkg) {
                    return self.emit_pkg_call(pkg, name, args);
                }
            }
        }

        // --- method calls on foreign bindings normalize (M4 + shapes) ---
        // Shape-table first (Batch E): a typed chain resolves
        // field-vs-method exactly (`r.url.query.get("a")` →
        // `r.URL.Query().Get("a")`); generic Foreign falls back to M4.
        if let Expr::Field { base, name, .. } = callee {
            let base = Self::selector_base(base);
            if let Some(bt) = self.type_of_expr(base) {
                if let Some(m) = lookup_member(bt, name) {
                    if m.kind == MemberKind::Method {
                        let b = self.emit_expr(base, ATOM)?;
                        let mut parts = Vec::new();
                        for a in args {
                            parts.push(self.emit_call_arg(a)?);
                        }
                        return Ok(format!("{}.{}({})", b, m.go, parts.join(", ")));
                    }
                    // MethodZero called WITH args (or a Field called) is a
                    // surface error — fall through; Go rejects Field(args)
                    // — a clean failure, never a wrong emission.
                }
            }
            if let Expr::Ident { name: root, .. } = Self::unwrap_parens_and_addr(base) {
                if let Some(BindingKind::Foreign) = self.bindings.get(root) {
                    let b = self.emit_expr(base, ATOM)?;
                    let mut parts = Vec::new();
                    for a in args {
                        parts.push(self.emit_call_arg(a)?);
                    }
                    return Ok(format!("{}.{}({})", b, to_go_name(name), parts.join(", ")));
                }
            }
        }

        // --- slice `.pop()` → prelude helper (example 08's stack shape) ---
        if let Expr::Field { base, name, .. } = callee {
            if self.is_slice_pop(base, name, args, || self.type_of_in(base, true)) {
                let peeled = Self::unwrap_parens(base);
                if matches!(
                    peeled,
                    Expr::Ident { .. } | Expr::Field { .. } | Expr::Index { .. }
                ) {
                    let b = self.emit_expr(peeled, ATOM)?;
                    return Ok(format!("hy_pop(&{})", b));
                }
                return Err(EmitError::unsupported(
                    "`.pop()` on a non-addressable base (requires a slice variable, field, or element)",
                ));
            }
        }

        // --- associated-fn calls: `lru_cache.new[string, int](2)` →
        //     `lru_cache_new[string, int](2)` (Go has no dotted idents) ---
        let assoc_field_and_ta: Option<(&Expr, &str, Option<String>)> = match callee {
            Expr::Field { base, name, .. } => {
                let (head, ta) = split_type_args(name);
                Some((base.as_ref(), head, ta.map(str::to_string)))
            }
            Expr::Index {
                base: idx_base,
                index,
                ..
            } => {
                if let Expr::Field { base, name, .. } = Self::unwrap_parens(idx_base.as_ref()) {
                    Self::assoc_index_type_arg(index)
                        .map(|ta| (base.as_ref(), name.as_str(), Some(format!("[{ta}]"))))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((base, head, type_args)) = assoc_field_and_ta {
            if let Some(root) = self.assoc_fn_root(base, head) {
                let translated_ta = type_args
                    .as_deref()
                    .map(|ta| self.translate_type_args_suffix(ta))
                    .unwrap_or_default();
                let mut parts = Vec::new();
                for a in args {
                    parts.push(self.emit_call_arg(a)?);
                }
                return Ok(format!(
                    "{}_{}{}({})",
                    root,
                    head,
                    translated_ta,
                    parts.join(", ")
                ));
            }
        }

        let mut bare_callee = callee;
        while let Expr::Paren { inner, .. } = bare_callee {
            bare_callee = inner;
        }
        if matches!(bare_callee, Expr::Ident { name, .. } if name == "make")
            && self.is_unshadowed_builtin("make")
        {
            return self.emit_make(args);
        }
        if matches!(bare_callee, Expr::Ident { name, .. } if name == "new")
            && self.is_unshadowed_builtin("new")
            && args.len() == 1
        {
            return self.emit_new(&args[0]);
        }

        // --- a SPEC primitive conversion: `u8(300)` -> `uint8(300)`.
        //     SPEC-LANGUAGE line 1991 states `b := u8(300) // expect: 44`
        //     as an executable test-claim (§ "Examples are tests"), but the
        //     name used to fall through to the verbatim emission below and
        //     die in Go as `undefined: u8`. Issue #147. ---
        if let Expr::Ident { name, .. } = callee {
            if self.is_unshadowed_builtin(name) {
                if let Some(go) = super::shapes::go_primitive_name(name) {
                    if args.len() != 1 {
                        return Err(EmitError::unsupported(format!(
                            "`{}` conversion takes exactly one argument",
                            name
                        )));
                    }
                    // A CONSTANT operand that does not fit the target has to
                    // be folded here: Go rejects `uint8(300)` outright (the
                    // truncation Go does is only for a variable operand), yet
                    // SPEC-LANGUAGE line 1991 asserts `u8(300) == 44` as an
                    // executable test-claim. The fold computes that same
                    // two's-complement truncation at emit time.
                    if let Some(folded) = super::constconv::fold_constant(&args[0].value, name) {
                        return Ok(format!("{}({})", go, folded));
                    }
                    let a = self.emit_call_arg(&args[0])?;
                    return Ok(format!("{}({})", go, a));
                }
                if name == "len" && args.len() == 1 && self.is_set_expr(&args[0].value) {
                    let a = self.emit_call_arg(&args[0])?;
                    return Ok(format!("{}.len()", a));
                }
                if name == "delete" && args.len() == 2 && self.is_set_expr(&args[0].value) {
                    let s = self.emit_call_arg(&args[0])?;
                    let v = self.emit_call_arg(&args[1])?;
                    return Ok(format!("{}.remove({})", s, v));
                }
            }
        }

        // --- a slice type-as-value CALLED = a conversion: `[]byte("abc")`
        //     parses as SliceLit{elem, items: []} + a postfix call (the
        //     standing type-as-value encoding) and used to fall into the
        //     generic path below as `[]byte{}("abc")` — go:
        //     `invalid operation: cannot call []byte{}` — so even the
        //     legal Go conversion `[]byte(s)` never built (issue #228
        //     family C). Emit the conversion form directly. ---
        if let Expr::SliceLit {
            elem: Some(t),
            items,
            ..
        } = callee
        {
            if items.is_empty() && callee.as_array_lit().is_none() {
                let mut parts = Vec::new();
                for a in args {
                    parts.push(self.emit_call_arg(a)?);
                }
                return Ok(format!(
                    "[]{}({})",
                    self.type_text(t),
                    parts.join(", ")
                ));
            }
        }

        // --- everything else: callee(args...) ---
        // An addressable argument auto-addresses at a pointer param (Batch
        // I, corpus 09: `scale_then_register(e, …)` with `e *env` — Go's
        // own method-receiver auto-address precedent, pinned by the
        // pre-registered corpus).
        let mut ptr_params: Vec<bool> = Vec::new();
        if let Expr::Ident { name, .. } = callee {
            let (fn_head, _) = split_type_args(name);
            if let Some((_, _, _, params)) = self.fn_shapes.get(fn_head) {
                ptr_params = params.iter().map(|p| p.is_some()).collect();
            }
        }
        let c = self.emit_expr(raw_callee, ATOM)?;
        let mut parts = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let t = self.emit_call_arg(a)?;
            let wants_ptr = ptr_params.get(i).copied().unwrap_or(false);
            let already_ptr = self.expr_is_pointer(&a.value);
            let addressable = matches!(
                a.value,
                Expr::Ident { .. } | Expr::Field { .. } | Expr::Index { .. }
            );
            if wants_ptr && !already_ptr && addressable {
                parts.push(format!("&{}", t));
            } else {
                parts.push(t);
            }
        }
        Ok(format!("{}({})", c, parts.join(", ")))
    }

    fn emit_call_arg(&mut self, a: &CallArg) -> Result<String, EmitError> {
        let t = self.emit_expr(&a.value, 0)?;
        if a.spread {
            Ok(format!("{}...", t))
        } else {
            Ok(t)
        }
    }
    /// `make(chan job, 16)` / `make([]byte, 64*1024)` / `make(map[string]int)`.
    /// The parser encodes the type argument as an EMPTY composite literal of
    /// that type — rendering it as a value (`job{}`) was MVP-0 bug #2.
    fn emit_make(&mut self, args: &[CallArg]) -> Result<String, EmitError> {
        let Some(first) = args.first() else {
            return Err(EmitError::unsupported("`make` with no type argument"));
        };
        let mut first_val = &first.value;
        while let Expr::Paren { inner, .. } = first_val {
            first_val = inner;
        }
        let ty_text = match first_val {
            Expr::StructLit {
                ty: Some(t),
                fields,
                ..
            } if fields.is_empty() => self.type_text(t),
            Expr::SliceLit {
                elem: Some(t),
                items,
                ..
            } if items.is_empty() && first_val.as_array_lit().is_none() => {
                format!("[]{}", self.type_text(t))
            }
            Expr::MapLit {
                key,
                value,
                entries,
                ..
            } if entries.is_empty() => {
                format!("map[{}]{}", self.type_text(key), self.type_text(value))
            }
            Expr::Ident { name, .. } => name.clone(),
            other => {
                return Err(EmitError::unsupported(format!(
                    "`make` first argument must be a type; got value `{}`",
                    other.render()
                )));
            }
        };
        let mut parts = vec![ty_text];
        for a in &args[1..] {
            parts.push(self.emit_call_arg(a)?);
        }
        // N5: `make([]T, n[, c])` elements are zero values too — allocate their
        // maps through hy_n5_make (zeroinit.rs, N5_MAKE_PRELUDE). Go's `make`
        // takes any integer type for the sizes; the helper takes `int`.
        let elem = match first_val {
            Expr::SliceLit { elem: Some(t), items, .. } if items.is_empty() && first_val.as_array_lit().is_none() => Some(t.as_ref().clone()),
            Expr::Ident { name, span } if !self.local_vars.contains(name) => match self.n5_resolve_alias(&TypeExpr::Named { name: name.clone(), span: *span }) {
                TypeExpr::Slice { elem, .. } => Some(*elem),
                _ => None,
            },
            _ => None,
        };
        if let Some((elem, init)) = elem.and_then(|t| self.n5_zero_init(&t).map(|init| (t, init))) {
            parts[0] = format!("func() {} {{ return {} }}", self.type_text(&elem), init);
            for (a, s) in args[1..].iter().zip(&mut parts[1..]) {
                if !matches!(a.value, Expr::Lit { kind: LitKind::Int(_), .. }) {
                    *s = format!("int({})", s);
                }
            }
            return Ok(format!("hy_n5_make({})", parts.join(", ")));
        }
        Ok(format!("make({})", parts.join(", ")))
    }

    fn emit_new(&mut self, arg: &CallArg) -> Result<String, EmitError> {
        let mut val = &arg.value;
        while let Expr::Paren { inner, .. } = val {
            val = inner;
        }
        let ty_text = match val {
            Expr::StructLit {
                ty: Some(t),
                fields,
                ..
            } if fields.is_empty() => self.type_text(t),
            Expr::SliceLit {
                elem: Some(t),
                items,
                ..
            } if items.is_empty() => {
                if val.as_array_lit().is_some() {
                    self.type_text(t)
                } else {
                    format!("[]{}", self.type_text(t))
                }
            }
            Expr::MapLit {
                key,
                value,
                entries,
                ..
            } if entries.is_empty() => format!("map[{}]{}", self.type_text(key), self.type_text(value)),
            other => if let Some(name) = Self::assoc_index_type_arg(other) { self.go_type_name(&name) } else { self.emit_expr(other, 0)? },
        };
        Ok(format!("new({})", ty_text))
    }

    /// The rust-crate call lowering (M6): `sha3.digest256(w)` →
    /// `sha3binding.Digest256([]byte(w))`; `sha3.stream_checksum(n, seed=7)`
    /// → `sha3binding.StreamChecksum(n, 7)` (named args place by the
    /// descriptor's param order — Go has no named args). Unknown fn or an
    /// unknown arg name is a CLEAN error naming the descriptor surface.
    fn emit_rust_call(
        &mut self,
        crate_desc: &'static RustCrateDesc,
        name: &str,
        args: &[CallArg],
    ) -> Result<String, EmitError> {
        let Some(f) = crate_desc.fns.iter().find(|f| f.hy == name) else {
            return Err(EmitError::unsupported(format!(
                "rust/{}: `{}` is not in the pinned binding surface (available: {})",
                crate_desc.hy,
                name,
                crate_desc
                    .fns
                    .iter()
                    .map(|f| f.hy)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        };
        self.use_package(crate_desc.binding_root);
        // Slot the arguments: named → by descriptor position; positional →
        // first free slot left-to-right.
        let mut slots: Vec<Option<String>> = vec![None; f.params.len()];
        let mut next_free = 0usize;
        for a in args {
            let text = if f.bytes_coerce {
                format!("[]byte({})", self.emit_expr(&a.value, 0)?)
            } else {
                self.emit_expr(&a.value, 0)?
            };
            match &a.name {
                Some(n) => {
                    let i = f
                        .params
                        .iter()
                        .position(|p| *p == n.as_str())
                        .ok_or_else(|| {
                            EmitError::unsupported(format!(
                                "rust/{}.{}: no parameter named `{}` (params: {})",
                                crate_desc.hy,
                                name,
                                n,
                                f.params.join(", ")
                            ))
                        })?;
                    if slots[i].is_some() {
                        return Err(EmitError::unsupported(format!(
                            "rust/{}.{}: parameter `{}` bound twice",
                            crate_desc.hy, name, n
                        )));
                    }
                    slots[i] = Some(text);
                }
                None => {
                    while next_free < slots.len() && slots[next_free].is_some() {
                        next_free += 1;
                    }
                    if next_free >= slots.len() {
                        return Err(EmitError::unsupported(format!(
                            "rust/{}.{}: too many arguments (descriptor has {})",
                            crate_desc.hy,
                            name,
                            f.params.len()
                        )));
                    }
                    slots[next_free] = Some(text);
                    next_free += 1;
                }
            }
        }
        if slots.iter().any(|s| s.is_none()) {
            return Err(EmitError::unsupported(format!(
                "rust/{}.{}: missing arguments (params: {})",
                crate_desc.hy,
                name,
                f.params.join(", ")
            )));
        }
        Ok(format!(
            "{}.{}({})",
            crate_desc.binding_root,
            f.go,
            slots
                .into_iter()
                .map(|s| s.unwrap())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }

    fn emit_pkg_call(
        &mut self,
        pkg: &str,
        name: &str,
        args: &[CallArg],
    ) -> Result<String, EmitError> {
        // --- rust crate bindings (M6, Phase 2): `sha3.digest256(w)` →
        //     `sha3binding.Digest256([]byte(w))`. The binding descriptor
        //     owns param order (named args place by name — Go has none). ---
        if let Some(crate_desc) = lookup_rust_crate(pkg) {
            return self.emit_rust_call(crate_desc, name, args);
        }

        // Known to the checker, unshipped by the runtime (the audit's
        // flate2 row): refuse HERE, not at go build with `undefined: flate2`
        // — a call without an explicit import line used to reach this
        // fallthrough, get recorded as a plain Go package use, and die in
        // the toolchain with a message about std packages.
        if lookup_unbound_crate(pkg).is_some() {
            return Err(EmitError::unbound_crate(pkg));
        }

        if pkg != "errors" || name != "wrap" {
            self.use_package(pkg);
        }

        // --- conversion targets (Batch E): `http.handler(fn(w, r) { … })`
        //     → `http.HandlerFunc(func(w http.ResponseWriter, r *http.
        //     Request) { … })`. Untyped fn-lit params take the TARGET's
        //     types (pending_fnlit_conv); `?` inside takes the E11
        //     handler contract (handler_writer). ---
        if let Some(conv) = lookup_conversion(&format!("{}.{}", pkg, name)) {
            if args.len() != 1 {
                return Err(EmitError::unsupported(format!(
                    "{}.{} conversion takes exactly one function literal",
                    pkg, name
                )));
            }
            if !matches!(args[0].value, Expr::FnLit { .. }) {
                return Err(EmitError::unsupported(format!(
                    "{}.{} conversion argument must be a function literal",
                    pkg, name
                )));
            }
            self.pending_fnlit_conv = Some(conv);
            let lit = self.emit_expr(&args[0].value, ATOM)?;
            self.pending_fnlit_conv = None;
            return Ok(format!("{}({})", conv.go, lit));
        }

        // --- the httptest smoke client is a COMPOSITE lowering (Batch E):
        //     `httptest.get(mux, path)` is the in-process recorder dance.
        //     It carries (code, body, error) — only legal at a `?` binding
        //     (emit_try_define expands it statement-wise); a bare call
        //     errors cleanly here. ---
        if pkg == "httptest" && (name == "get" || name == "post") {
            return Err(EmitError::unsupported(
                "httptest.get/post is a (code, body, error) call — bind it with `?` \
                 (the E3/E6 desugar expands the recorder dance)",
            ));
        }

        if let Some(special) = special_member(pkg, name) {
            return match special {
                MemberSpecial::Var(text) => {
                    if args.is_empty() {
                        Ok(text.to_string())
                    } else {
                        Err(EmitError::unsupported(format!(
                            "{}.{} takes no arguments",
                            pkg, name
                        )))
                    }
                }
                MemberSpecial::Renamed(go_name) => {
                    let mut parts = Vec::new();
                    for a in args {
                        parts.push(self.emit_call_arg(a)?);
                    }
                    Ok(format!("{}.{}({})", pkg, go_name, parts.join(", ")))
                }
                MemberSpecial::StderrCall(go_name) => {
                    self.use_package("os");
                    let mut parts = vec!["os.Stderr".to_string()];
                    for a in args {
                        parts.push(self.emit_call_arg(a)?);
                    }
                    Ok(format!("{}.{}({})", pkg, go_name, parts.join(", ")))
                }
                MemberSpecial::Duration(unit) => {
                    self.use_package("time");
                    if args.len() != 1 {
                        return Err(EmitError::unsupported(format!(
                            "time.{} takes exactly one argument",
                            name
                        )));
                    }
                    let n = self.emit_call_arg(&args[0])?;
                    Ok(format!("time.Duration({}) * time.{}", n, unit))
                }
                MemberSpecial::ErrorsWrap => {
                    self.use_package("fmt");
                    if args.len() != 2 {
                        return Err(EmitError::unsupported(
                            "errors.wrap takes exactly two arguments (err, msg)",
                        ));
                    }
                    let (err_arg, msg_arg) = if args[0].name.as_deref() == Some("msg")
                        || args[1].name.as_deref() == Some("err")
                    {
                        (&args[1], &args[0])
                    } else {
                        (&args[0], &args[1])
                    };
                    let err = self.emit_call_arg(err_arg)?;
                    let msg = self.emit_call_arg(msg_arg)?;
                    Ok(format!("fmt.Errorf(\"%s: %w\", {}, {})", msg, err))
                }
            };
        }

        // fmt.print on a byte buffer → os.Stdout.Write (a byte-slice dump
        // prints `[104 105]`, not the bytes — the reason the hint exists).
        if pkg == "fmt" && name == "print" && args.len() == 1 {
            if let Expr::Ident { name: b, .. } = &args[0].value {
                if let Some(BindingKind::Bytes) = self.bindings.get(b) {
                    self.use_package("os");
                    let t = self.emit_call_arg(&args[0])?;
                    return Ok(format!("os.Stdout.Write({})", t));
                }
            }
        }

        // Interpolation in a FORMAT-carrying call (Batch E, example 06):
        // `fmt.fprintf(w, "{a}+{b}={a+b}\n")` must splice the interp's
        // arguments into the call — `fmt.Fprintf(w, "%v+%v=%v\n", a, b, a+b)`.
        // (Wrapping the whole interp in Sprintf would print the %v's as
        // literals — Fprintf's format param consumes them.)
        if (pkg == "fmt" && (name == "fprintf" || name == "printf")) && !args.is_empty() {
            if let Expr::Interp { parts, .. } = &args[args.len() - 1].value {
                let (fmt_str, interp_args) = self.interp_parts(parts)?;
                let mut call_args = Vec::new();
                for a in &args[..args.len() - 1] {
                    call_args.push(self.emit_call_arg(a)?);
                }
                call_args.push(go_quote(&fmt_str));
                call_args.extend(interp_args);
                return Ok(format!(
                    "{}.{}({})",
                    pkg,
                    to_go_name(name),
                    call_args.join(", ")
                ));
            }
        }

        let mut parts = Vec::new();
        for a in args {
            parts.push(self.emit_call_arg(a)?);
        }
        Ok(format!(
            "{}.{}({})",
            pkg,
            to_go_name(name),
            parts.join(", ")
        ))
    }
}

/// `new[string, int]` → ("new", Some("[string, int]")).
fn split_type_args(name: &str) -> (&str, Option<&str>) {
    match name.find('[') {
        Some(i) => (&name[..i], Some(&name[i..])),
        None => (name, None),
    }
}

// ---------------------------------------------------------------------------
// Total-rendering helper for type positions (never fail, never panic)
// ---------------------------------------------------------------------------

impl Emitter {
    /// Expression text for contexts that cannot hold a `?`/match (array
    /// lengths, etc.). Falls back to the AST's lossy `render()` — a
    /// description, never a wrong emission.
    pub fn expr_text_static(&mut self, e: &Expr) -> String {
        match self.emit_expr(e, 0) {
            Ok(t) => t,
            Err(err) => format!("{} /* unsupported: {} */", e.render(), err.message),
        }
    }
}
