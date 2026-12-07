//! zeroinit.rs — N5: a Hybrid-declared map's zero value auto-allocates.
//!
//! SPEC-LANGUAGE N5 (and T8, N3's zero-value table): `var m map[k]v;
//! m[k] = v` works — first write allocates — where Go panics on a nil map.
//! The emitter used to lower these declarations Go-exact, so an accepted
//! program built and then died with `assignment to entry in nil map`
//! (issue #645). D11 (keep N5 vs Go-exact) is still open; until it is
//! decided the emitted program follows the spec as written.
//!
//! Lowering: the zero value is allocated where it is DECLARED, never at the
//! write site — the write site would need the place's static type, and a
//! guard there evaluates the place twice. The spec makes the two the same
//! value: a Hybrid map has no `nil` (N1) and its zero value IS the empty
//! map (N3).
//!
//!   * `var m map[k]v`            → `var m map[k]v = map[k]v{}`
//!   * `var b bag` (bag has a map field, directly or through a nested
//!     struct field)              → `var b bag = bag{counts: map[string]int{}}`
//!   * `bag{}` / `bag{name: "x"}` → the unkeyed map fields are added
//!   * `new(bag)`                 → `&bag{counts: map[string]int{}}`
//!   * `make([]bag, n[, c])`      → `hy_n5_make(func() bag { return bag{…} }, n[, c])`
//!     (N5_MAKE_PRELUDE: every slot up to the capacity is allocated)
//!   * `var a [2]bag` / `[2]bag{}` → an IIFE that fills every element (#1206 part 1)
//!
//! Generic structs (`box[t]{}`) keep Go's zero value: their field types
//! need the literal's type arguments substituted, which the folded
//! `box[int]` name does not carry structurally. Zero values produced by a READ
//! (a missing map element, a closed-channel receive) have no allocation site
//! and are not reached either.

use std::collections::BTreeSet;

use hy_syntax::*;

use super::Emitter;

/// Nested-struct depth guard. Go value types are acyclic (a struct cannot
/// contain itself by value), so this only bounds pathological inputs.
const MAX_DEPTH: usize = 16;

impl Emitter {
    /// The Go initializer that gives a zero value of `ty` allocated maps
    /// (N5), or None when Go's zero value already is the Hybrid one.
    pub(crate) fn n5_zero_init(&mut self, ty: &TypeExpr) -> Option<String> {
        self.n5_zero_init_at(ty, 0)
    }

    pub(crate) fn n5_zero_init_addr(&mut self, ty: &TypeExpr) -> Option<String> {
        if let TypeExpr::Array { len: Some(_), elem, .. } = self.n5_resolve_alias(ty) {
            let (init, arr) = (self.n5_zero_init_at(&elem, 1)?, self.type_text(ty));
            return Some(format!("func() *{arr} {{ var hyArr {arr}; for hyIdx := range hyArr {{ hyArr[hyIdx] = {init} }}; return &hyArr }}()"));
        }
        self.n5_zero_init(ty).map(|init| format!("&{}", init))
    }

    fn n5_zero_init_at(&mut self, ty: &TypeExpr, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        match self.n5_resolve_alias(ty) {
            TypeExpr::Map { .. } => Some(format!("{}{{}}", self.type_text(ty))),
            // `[N]T` whose elements need allocation: an IIFE fills every
            // element, so the init is one expression for a literal or const N.
            TypeExpr::Array { len: Some(_), elem, .. } => {
                let (init, arr) = (self.n5_zero_init_at(&elem, depth + 1)?, self.type_text(ty));
                Some(format!("func() (hyArr {arr}) {{ for hyIdx := range hyArr {{ hyArr[hyIdx] = {init} }}; return hyArr }}()"))
            }
            TypeExpr::Named { name, .. } => {
                let fields = self.n5_structs.get(&name)?.clone();
                let extra = self.n5_missing_fields_at(&fields, &BTreeSet::new(), depth + 1);
                if extra.is_empty() {
                    None
                } else {
                    Some(format!("{}{{{}}}", self.type_text(ty), extra.join(", ")))
                }
            }
            _ => None,
        }
    }

    /// `name: init` entries for the map-carrying fields of the struct
    /// literal type `ty` that the literal does not key itself (`given`).
    /// Empty for anything that is not a non-generic user struct.
    pub(crate) fn n5_missing_fields(&mut self, ty: &TypeExpr, given: &[FieldInit]) -> Vec<String> {
        let TypeExpr::Named { name, .. } = self.n5_resolve_alias(ty) else {
            return Vec::new();
        };
        let Some(fields) = self.n5_structs.get(&name).cloned() else {
            return Vec::new();
        };
        let given: BTreeSet<String> = given.iter().map(|f| f.name.clone()).collect();
        self.n5_missing_fields_at(&fields, &given, 1)
    }

    fn n5_missing_fields_at(
        &mut self,
        fields: &[FieldDecl],
        given: &BTreeSet<String>,
        depth: usize,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for f in fields {
            if given.contains(&f.name) {
                continue;
            }
            if let Some(init) = self.n5_zero_init_at(&f.ty, depth) {
                out.push(format!("{}: {}", f.name, init));
            }
        }
        out
    }

    /// `ty` with `params` replaced by `args`, inside generic names too
    /// (`holder[t]` → `holder[[]int]`). None when `ty` mentions a param
    /// whose arg is unknown.
    pub(crate) fn n5_substitute_type_params(
        ty: &TypeExpr,
        params: &[TypeParam],
        args: &[Option<TypeExpr>],
    ) -> Option<TypeExpr> {
        let sub = |t: &TypeExpr| Self::n5_substitute_type_params(t, params, args).map(Box::new);
        Some(match ty {
            TypeExpr::Named { name, span } => {
                if let Some(i) = params.iter().position(|p| p.name == *name) {
                    return args.get(i)?.clone();
                }
                let Some(open) = name.find('[') else { return Some(ty.clone()) };
                let (head, mut rest) = name.split_at(open);
                let mut out = String::with_capacity(name.len());
                out.push_str(head);
                let mut prev_dot = false;
                while let Some(c) = rest.chars().next() {
                    let n = if c.is_alphanumeric() || c == '_' {
                        rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len())
                    } else {
                        c.len_utf8()
                    };
                    let tok = &rest[..n];
                    match params.iter().position(|p| p.name == tok).filter(|_| !prev_dot) {
                        Some(p) => out.push_str(&args.get(p)?.as_ref()?.render()),
                        None => out.push_str(tok),
                    }
                    prev_dot = tok == ".";
                    rest = &rest[n..];
                }
                TypeExpr::Named { name: out, span: *span }
            }
            TypeExpr::Pointer { to, span } => TypeExpr::Pointer { to: sub(to)?, span: *span },
            TypeExpr::Slice { elem, span } => TypeExpr::Slice { elem: sub(elem)?, span: *span },
            TypeExpr::Array { len, elem, span } => TypeExpr::Array { len: len.clone(), elem: sub(elem)?, span: *span },
            TypeExpr::Map { key, value, span } => TypeExpr::Map { key: sub(key)?, value: sub(value)?, span: *span },
            TypeExpr::Chan { dir, elem, span } => TypeExpr::Chan { dir: *dir, elem: sub(elem)?, span: *span },
            TypeExpr::Option { elem, span } => TypeExpr::Option { elem: sub(elem)?, span: *span },
            TypeExpr::Fn { .. } => ty.clone(),
        })
    }

    /// Parse a type-argument list (`[]int, map[k]v`) into types.
    pub(crate) fn parse_type_args(args: &str) -> Option<Vec<TypeExpr>> {
        let params: Vec<String> = super::split_type_list(args)
            .iter()
            .enumerate()
            .map(|(idx, a)| format!("_p{idx} {a}"))
            .collect();
        let src = format!("fn _f({}) {{}}\n", params.join(", "));
        let Decl::Fn(func) = parse_file("n5.hy", &src).ok()?.decls.into_iter().next()? else { return None };
        Some(func.params.into_iter().map(|p| p.ty).collect())
    }

    pub(crate) fn struct_lit_field_decls(&self, name: &str) -> Option<Vec<FieldDecl>> {
        if let Some(fields) = self.n5_structs.get(name) {
            return Some(fields.clone());
        }
        let i = name.find('[')?;
        let head = &name[..i];
        if self.local_vars.contains(head) {
            return None;
        }
        let (params, fields) = self.n5_generic_structs.get(head)?;
        let args_str = name.strip_prefix(head)?.strip_prefix('[')?.strip_suffix(']')?;
        let arg_tys: Vec<Option<TypeExpr>> = Self::parse_type_args(args_str)?.into_iter().map(Some).collect();
        if arg_tys.len() != params.len() {
            return None;
        }
        fields.iter().map(|fd| Some(FieldDecl { name: fd.name.clone(), ty: Self::n5_substitute_type_params(&fd.ty, params, &arg_tys)?, span: fd.span })).collect()
    }

    /// `new(T)` where T's zero value needs N5 allocation → `&T{…}`. The
    /// parser encodes the type argument as a bare identifier (`new(bag)`)
    /// or as an empty type-as-value literal (`new(map[string]int)`).
    pub(crate) fn n5_new(&mut self, args: &[CallArg]) -> Option<String> {
        let [arg] = args else { return None };
        // Issue #1615: hy-check peels parentheses on the `new` type operand
        // (`new((bag))`), so the emitter must peel them too or the map-field
        // allocation silently falls back to raw Go `new`.
        let mut value = &arg.value;
        while let Expr::Paren { inner, .. } = value {
            value = inner.as_ref();
        }
        let ty = match value {
            Expr::Ident { name, span } => TypeExpr::Named {
                name: name.clone(),
                span: *span,
            },
            Expr::StructLit {
                ty: Some(t),
                fields,
                ..
            } if fields.is_empty() => t.clone(),
            Expr::MapLit {
                key,
                value,
                entries,
                span,
            } if entries.is_empty() => TypeExpr::Map {
                key: key.clone(),
                value: value.clone(),
                span: *span,
            },
            Expr::SliceLit { items, .. } if items.is_empty() => value.as_array_lit()?.2.clone(),
            _ => return None,
        };
        if let TypeExpr::Named { name, .. } = &ty {
            // A local value named like a type is not a type argument.
            if self.local_vars.contains(name) {
                return None;
            }
        }
        self.n5_zero_init_addr(&ty)
    }

    /// Follow user type aliases (`type counts = map[string]int`) to the
    /// type they name; anything else is returned as written.
    pub(crate) fn n5_resolve_alias(&self, ty: &TypeExpr) -> TypeExpr {
        let mut cur = ty.clone();
        for _ in 0..MAX_DEPTH {
            let next = match &cur {
                TypeExpr::Named { name, .. } => self.n5_aliases.get(name).cloned(),
                _ => None,
            };
            match next {
                Some(t) => cur = t,
                None => break,
            }
        }
        cur
    }
}
