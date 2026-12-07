//! Issue #971 — Go forbids value-only builtins, type conversions, and non-call /
//! non-receive expressions in expression-statement context (`HYB-E1002`), and
//! forbids deferring value-only builtins or type conversions (`HYB-E2001`).

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src).unwrap_or_else(|d| panic!("must parse: {d:?}"));
    check_file(&ast)
}

fn error_codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect()
}

fn assert_rejects_with(src: &str, code: &str) {
    let r = check(src);
    let errs = error_codes(&r);
    assert_eq!(
        r.verdict,
        Verdict::Reject,
        "expected Reject ({code}) for:\n{src}\ngot: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.starts_with(code)),
        "expected {code} for:\n{src}\ngot: {errs:?}"
    );
}

fn assert_accepts(src: &str) {
    let r = check(src);
    let errs = error_codes(&r);
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "expected Accept for:\n{src}\ngot: {errs:?}"
    );
}

#[test]
fn rejects_value_only_builtins_as_expr_stmts() {
    for stmt in [
        r#"len("abc")"#,
        r#"cap([]int{1, 2})"#,
        r#"make([]int, 5)"#,
        r#"new(int)"#,
        r#"append([]int{1}, 2)"#,
        r#"min(1, 2)"#,
        r#"max(1, 2)"#,
    ] {
        let src = format!("package main\nfn main() {{\n    {stmt}\n}}\n");
        assert_rejects_with(&src, "HYB-E1002");
    }
}

#[test]
fn rejects_type_conversions_as_expr_stmts() {
    assert_rejects_with(
        r#"
package main
fn main() {
    x := 10
    int(x)
}
"#,
        "HYB-E1002",
    );
    assert_rejects_with(
        r#"
package main
fn main() {
    s := "abc"
    string(s)
}
"#,
        "HYB-E1002",
    );
    assert_rejects_with(
        r#"
package main
type my_int = int
fn main() {
    x := 10
    my_int(x)
}
"#,
        "HYB-E1002",
    );
}

#[test]
fn rejects_non_call_non_receive_expr_stmts() {
    for stmt in ["x", "42", "1 + 2", "xs[0]", "p.v"] {
        let src = format!(
            "package main\nstruct box {{ v int }}\nfn main() {{\n    x := 1\n    xs := []int{{1}}\n    p := box{{v: 1}}\n    {stmt}\n    println(x, len(xs), p.v)\n}}\n"
        );
        assert_rejects_with(&src, "HYB-E1002");
    }
}

#[test]
fn rejects_deferred_value_only_builtins_and_conversions() {
    for stmt in [
        r#"defer len(s)"#,
        r#"defer cap(xs)"#,
        r#"defer make([]int, 5)"#,
        r#"defer new(int)"#,
        r#"defer append(xs, 3)"#,
        r#"defer int(x)"#,
        r#"defer my_int(x)"#,
    ] {
        let src = format!(
            "package main\ntype my_int = int\nfn main() {{\n    s := \"abc\"\n    xs := []int{{1, 2}}\n    x := 10\n    {stmt}\n    println(s, len(xs), x)\n}}\n"
        );
        assert_rejects_with(&src, "HYB-E2001");
    }
}

#[test]
fn accepts_valid_expr_stmts_defers_and_shadowed_names() {
    assert_accepts(
        r#"
package main

fn cleanup() {}

fn main() {
    ch := make(chan int, 1)
    ch <- 1
    <-ch
    defer close(ch)
    defer cleanup()
    m := map[string]int{"a": 1}
    delete(m, "a")
    println(len(m))
}
"#,
    );

    // Shadowing a builtin or type name with a local callable must not be falsely rejected.
    assert_accepts(
        r#"
package main

fn main() {
    len := fn() { println("custom") }
    len()
    defer len()
}
"#,
    );
}
