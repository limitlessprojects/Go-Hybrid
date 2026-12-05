//! Issue #1345: the parser folds `[…]` suffixes before `(` or `{` into the
//! callee name (`fns[i](x)` → `Ident("fns[i]")`, `r.fns[i](x)` →
//! `Field { name: "fns[i]" }`). `rangebind::expr_reads` compared the whole
//! folded name against the target, so identifiers inside the brackets —
//! the index variable and the indexed base — were invisible to the
//! range-binder read analysis. Loop binders and option-match prebindings
//! were then elided or hoisted into scopes where the emitted Go failed
//! (`undefined: i`) or silently read the wrong `i`.

use hy_emit::emit_go;
use hy_syntax::parse_file;

#[test]
fn rangebind_preserves_index_var_read_by_folded_indexed_callee() {
    let src = r#"package main

fn step_a(x int) int {
    return x + 1
}

fn run_all() {
    fns := []fn(int) int{step_a}
    for i, _ in fns {
        fmt.println(fns[i](10))
    }
}

fn main() {
    run_all()
}
"#;
    let file = parse_file("test.hy", src).expect("parse succeeds");
    let go = emit_go(&file).expect("emit succeeds");
    assert!(
        go.contains("for i, _ := range fns {"),
        "expected `i` read inside folded `fns[i]` callee to keep its binding, got:\n{go}"
    );
    assert!(
        !go.contains("for range fns {"),
        "must not elide `i` when `fns[i](10)` reads it:\n{go}"
    );
}

#[test]
fn rangebind_preserves_outer_var_read_by_folded_field_indexed_callee() {
    let src = r#"package main

struct registry {
    fns []fn(int) int
}

fn step_a(x int) int {
    return x + 1
}

fn run_all(r registry) {
    for i, _ in r.fns {
        fmt.println(r.fns[i](10))
    }
}

fn main() {
    run_all(registry{fns: []fn(int) int{step_a}})
}
"#;
    let file = parse_file("test.hy", src).expect("parse succeeds");
    let go = emit_go(&file).expect("emit succeeds");
    assert!(
        go.contains("for i, _ := range r.fns {"),
        "expected `i` inside folded `r.fns[i]` field callee to keep its binding, got:\n{go}"
    );
}

#[test]
fn rangebind_emits_match_binding_before_guard_reading_folded_indexed_callee() {
    let src = r#"package main

fn pred_a() bool { return true }
fn pred_b() bool { return false }

fn main() {
    opt := some(1)
    preds := []fn() bool{pred_a, pred_b}
    fmt.println(len(preds))
    match opt {
        some(i) if preds[i](): fmt.println("arm {i}")
        some(x): fmt.println("other {x}")
        none: fmt.println("none")
    }
}
"#;
    let file = parse_file("test.hy", src).expect("parse succeeds");
    let go = emit_go(&file).expect("emit succeeds");
    assert!(
        go.contains("i := hyMatch0.val"),
        "expected `some(i)` prebinding for the guard `preds[i]()` read, got:\n{go}"
    );
    assert!(
        go.contains("if preds[i]() {"),
        "expected guard call on the bound `i`, got:\n{go}"
    );
}

#[test]
fn rangebind_does_not_hoist_inner_some_binding_over_outer_i_read_by_folded_callee() {
    // `some(i)` shadows the outer loop `i` only inside its own arm; the
    // `some(x)` arm's `fns[i](x)` reads the OUTER `i`. If the folded `i`
    // read is invisible, the emitter hoists `i := hyMatch0.val` into the
    // shared `if hyMatch0.ok` block and `fns[i]` silently resolves to the
    // match payload.
    let src = r#"package main

fn step(x int) int { return x * 10 }

fn main() {
    fns := []fn(int) int{step, step}
    opts := []option[int]{some(1), some(2)}
    fmt.println(len(fns))
    for i, opt in opts {
        match opt {
            some(i) if i > 0: fmt.println("first {i}")
            some(x): fmt.println("{fns[i](x)}")
            none: fmt.println("none")
        }
    }
}
"#;
    let file = parse_file("test.hy", src).expect("parse succeeds");
    let go = emit_go(&file).expect("emit succeeds");
    assert!(
        go.contains("for i, opt := range opts {"),
        "expected outer `i` binding preserved, got:\n{go}"
    );
    // The `some(i)` binding must stay scoped to its own arm block: it may
    // not be hoisted to the top of `if hyMatch0.ok {` where it would
    // shadow the loop variable for `fns[i](x)` in the `some(x)` arm.
    let ok_block = go
        .split("if hyMatch0.ok {")
        .nth(1)
        .expect("option match lowers to hyMatch0.ok");
    let head = ok_block.split('{').next().unwrap_or("");
    assert!(
        !head.contains("i := hyMatch0.val"),
        "inner `some(i)` binding was hoisted over the outer `i` read by `fns[i](x)`:\n{go}"
    );
}
