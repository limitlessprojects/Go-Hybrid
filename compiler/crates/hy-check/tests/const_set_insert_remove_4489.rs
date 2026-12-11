//! Regression tests for #4489: mutating a `const set[T]` via `.insert()` or
//! `.remove()` (including nested control flow and aliased set types) must
//! be rejected with HYB-E3006 (read-only const binding).

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline.hy", src)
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
fn const_set_insert_and_remove_nested_and_aliased_rejected_e3006() {
    let cases = [
        r#"fn main() {
    const s = set[string]{}
    if true {
        _ = s.insert("b")
    }
}"#,
        r#"fn main() {
    const s = set[int]{}
    for i in 0..1 {
        _ = s.remove(i)
    }
}"#,
        r#"type tags = set[string]
const s = tags{}
fn main() {
    _ = s.insert("y")
}"#,
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected Reject for: {src}");
        assert!(
            error_codes(&r).contains(&"HYB-E3006".to_string()),
            "expected HYB-E3006 for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn mutable_set_insert_and_remove_accepted() {
    let src = r#"fn main() {
    s := set[string]{}
    _ = s.insert("b")
    _ = s.remove("a")
}"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
