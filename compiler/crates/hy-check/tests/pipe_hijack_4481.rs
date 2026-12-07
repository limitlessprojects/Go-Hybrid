//! Regression tests for #4481: `multi_value_shapes`, `multi_value_tys`, and
//! `channel_liveness::is_pipe_call` must never treat unqualified `pipe()` /
//! `new_pipe()` or shadowed `hy.pipe()` / `hy.new_pipe()` as `OwnHandle` SPSC
//! capability constructors.

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline_4481.hy", src)
        .unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
    check_file(&ast)
}

fn error_codes(r: &CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn user_pipe_closures_rejected_e3001() {
    let src = r#"fn pipe() (fn(), fn()) {
    m := map[string]int{"k": 0}
    return fn() { m["k"] = 1 }, fn() { m["k"] = 2 }
}

fn worker(f fn(), done chan<- int) {
    f()
    done <- 1
}

fn main() {
    a, b := pipe()
    done := make(chan int, 2)
    task worker(move a, done)
    task worker(move b, done)
    <-done
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got: {:?}", r.diagnostics);
    assert!(
        error_codes(&r).contains(&"HYB-E3001".to_string()),
        "expected HYB-E3001, got: {:?}",
        r.diagnostics
    );
}

#[test]
fn shadowed_hy_receiver_and_assoc_pipe_rejected_e3001() {
    let local_shadow = r#"struct router {}

fn (r router) pipe() (fn(), fn()) {
    m := map[string]int{"k": 0}
    return fn() { m["k"] = 1 }, fn() { m["k"] = 2 }
}

fn worker(f fn(), done chan<- int) {
    f()
    done <- 1
}

fn main() {
    hy := router{}
    a, b := hy.pipe()
    done := make(chan int, 2)
    task worker(move a, done)
    task worker(move b, done)
    <-done
    <-done
}
"#;
    let r1 = check(local_shadow);
    assert_eq!(r1.verdict, Verdict::Reject);
    assert!(error_codes(&r1).contains(&"HYB-E3001".to_string()));

    let assoc_shadow = r#"struct hy {}

fn hy.pipe() (fn(), fn()) {
    m := map[string]int{"k": 0}
    return fn() { m["k"] = 1 }, fn() { m["k"] = 2 }
}

fn worker(f fn(), done chan<- int) {
    f()
    done <- 1
}

fn main() {
    a, b := hy.pipe()
    done := make(chan int, 2)
    task worker(move a, done)
    task worker(move b, done)
    <-done
    <-done
}
"#;
    let r2 = check(assoc_shadow);
    assert_eq!(r2.verdict, Verdict::Reject);
    assert!(error_codes(&r2).contains(&"HYB-E3001".to_string()));
}

#[test]
fn user_new_pipe_mutex_and_generic_rejected() {
    let mutex_src = r#"import "sync"

fn new_pipe() (*sync.mutex, []int) {
    return new(sync.mutex), []int{1}
}

fn worker(mu *sync.mutex, done chan<- int) {
    mu.lock()
    mu.unlock()
    done <- 1
}

fn main() {
    a, b := new_pipe()
    _ = b
    done := make(chan int, 1)
    task worker(move a, done)
    <-done
}
"#;
    let r1 = check(mutex_src);
    assert_eq!(r1.verdict, Verdict::Reject);
    assert!(error_codes(&r1).contains(&"HYB-E3001".to_string()));

    let generic_src = r#"fn pipe[t any](x t) (t, int) {
    return x, 1
}

fn sink[t any](x t) {
    _ = x
}

fn run[t any](x t) {
    a, b := pipe[t](x)
    _ = b
    task sink[t](move a)
}

fn main() {}
"#;
    let r2 = check(generic_src);
    assert_eq!(r2.verdict, Verdict::Reject);
    assert!(
        error_codes(&r2).contains(&"HYB-E3005".to_string()),
        "expected HYB-E3005, got: {:?}",
        r2.diagnostics
    );
}

#[test]
fn safe_user_pipe_and_shadowed_hy_pipe_accepted_without_e4004() {
    let src = r#"struct router {}

fn (r router) pipe() (int, int) {
    return 1, 2
}

fn pipe() (int, int) {
    return 3, 4
}

fn main() {
    a, b := pipe()
    hy := router{}
    c, d := hy.pipe()
    _ = a + b + c + d
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
