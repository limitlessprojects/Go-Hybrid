//! Regression tests for #4829: constant left shifts whose magnitude reaches
//! 2^512 are `constant shift overflow` in Go, even inside untyped consts or
//! expressions that mask/shift the value back down. `hyb check` must reject
//! them with HYB-E6002 while keeping smaller and run-time shifts accepted.

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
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
fn issue_repro_rejected_e6002() {
    let src = "const huge = 1 << 512\n\nfn main() {\n    a := (1 << 512) & 0\n    b := (1 << 600) >> 599\n    _ = a\n    _ = b\n}\n";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject);
    let n = error_codes(&r).iter().filter(|c| *c == "HYB-E6002").count();
    assert!(n >= 3, "expected one HYB-E6002 per overflowing shift, got: {:?}", r.diagnostics);
}

#[test]
fn overflowing_shift_shapes_rejected_e6002() {
    for e in ["(2 << 511) & 0", "((1 << 300) << 212) & 0", "(-1 << 512) & 0", "(1 << 1000) > 0"] {
        let src = format!("fn main() {{\n    x := {e}\n    _ = x\n}}\n");
        let r = check(&src);
        assert_eq!(r.verdict, Verdict::Reject, "expected Reject for {e}");
        assert!(
            error_codes(&r).contains(&"HYB-E6002".to_string()),
            "expected HYB-E6002 for {e}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn in_range_and_runtime_shifts_accepted() {
    let src = "const a = (1 << 511) & 0\nconst b = (3 << 510) & 0\nconst c = (-1 << 511) & 0\nconst d = ((1 << 300) << 211) & 0\nconst z = 0 << 1000\n\nfn main() {\n    n := 600\n    x := 1 << n\n    _ = x\n    _ = a + b + c + d + z\n}\n";
    let r = check(src);
    assert!(
        !error_codes(&r).contains(&"HYB-E6002".to_string()),
        "unexpected HYB-E6002: {:?}",
        r.diagnostics
    );
}
