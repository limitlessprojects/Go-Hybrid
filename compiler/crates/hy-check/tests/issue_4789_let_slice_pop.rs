//! Regression tests for issue #4789: `pop` rewrites the slice header, which
//! rebinds the receiver binding. A `let` binding is shallow-immutable (T22),
//! so `let s = []int{...}; _ = s.pop()` must reject with HYB-E3006 instead of
//! being accepted (the corpus T22 row already forbids rebinding a `let`).
//!
//! `var` receivers stay poppable, and element stores through a `let` slice
//! stay legal (the header is unchanged by `s[i] = v`).
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn analyze(tag: &str, src: &str) -> hy_check::CheckResult {
    let _ = tag;
    check_file(&parse_file("t.hy", src).expect("snippet parses"))
}

#[test]
fn let_slice_pop_rewrites_header_rejects_e3006() {
    let r = analyze(
        "let-pop",
        r#"fn main() {
    let s = []int{1, 2}
    _ = s.pop()
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        r.diagnostics
    );
}

#[test]
fn var_slice_pop_stays_accepted_4789() {
    let r = analyze(
        "var-pop",
        r#"fn main() {
    var s = []int{1, 2}
    _ = s.pop()
    println(len(s))
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}

#[test]
fn let_slice_element_store_stays_accepted_4789() {
    let r = analyze(
        "let-store",
        r#"fn main() {
    let s = []int{1, 2}
    s[0] = 3
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}

#[test]
fn let_slice_clear_stays_accepted_4789() {
    // clear zeroes elements; the slice header is untouched.
    let r = analyze(
        "let-clear",
        r#"fn main() {
    let s = []int{1, 2}
    clear(s)
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}
