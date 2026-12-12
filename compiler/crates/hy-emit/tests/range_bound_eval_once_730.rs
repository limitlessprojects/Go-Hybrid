use hy_emit::emit_go;
use hy_syntax::parse_file;

fn emit(src: &str) -> String {
    let file = parse_file("t.hy", src).expect("parse");
    emit_go(&file).expect("emit")
}

#[test]
fn range_bound_eval_once_issue_730() {
    let go = emit(
        r#"package main

fn bound() int {
    return 2
}

fn main() {
    n := 3
    for i in 0..n {
        fmt.println("exclusive {i}")
    }
    for n in 0..n {
        fmt.println("grow {n}")
    }
    for i in 0..bound() {
        fmt.println("call {i}")
    }
}
"#,
    );
    assert!(
        go.contains("for i := 0; i < n; i++"),
        "unshadowed ident upper bound stays direct:\n{}",
        go
    );
    // #5098: on every hoisted path the lower bound is captured into a temp
    // BEFORE the upper bound is hoisted, so `hi` can no longer run before
    // `lo` (SPEC-LANGUAGE.md E3b: hoists happen in evaluation order).
    assert!(
        go.contains("hyLo0 := 0")
            && go.contains("hyHi1 := n")
            && go.contains("for n := hyLo0; n < hyHi1; n++"),
        "shadowed loop var: lower bound captured first, then the bound:\n{}",
        go
    );
    assert!(
        go.contains("hyLo2 := 0")
            && go.contains("hyHi3 := bound()")
            && go.contains("for i := hyLo2; i < hyHi3; i++"),
        "call bound evaluated once, in source order, before the loop:\n{}",
        go
    );
}
