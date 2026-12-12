//! Regression tests for #4789: slice `.pop()` on an immutable `let` binding
//! must be rejected with `HYB-E3006` because `.pop()` lowers to `hy_pop(&s)`,
//! reassigning the slice header in place.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
    check_file(&ast)
}

fn error_codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn let_slice_pop_rejected_with_e3006() {
    let direct = check(
        r#"
package main

fn main() {
    let s = []int{1, 2}
    _ = s.pop()
}
"#,
    );
    assert_eq!(direct.verdict, Verdict::Reject);
    assert!(
        error_codes(&direct).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006 for let slice .pop(), got {:?}",
        direct.diagnostics
    );

    let paren = check(
        r#"
package main

fn main() {
    let s = []int{1, 2}
    _ = (s).pop()
}
"#,
    );
    assert_eq!(paren.verdict, Verdict::Reject);
    assert!(
        error_codes(&paren).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006 for parenthesized let slice .pop(), got {:?}",
        paren.diagnostics
    );

    let closure = check(
        r#"
package main

fn main() {
    let s = []int{1, 2}
    f := fn() {
        _ = s.pop()
    }
    f()
}
"#,
    );
    assert_eq!(closure.verdict, Verdict::Reject);
    assert!(
        error_codes(&closure).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006 for let slice .pop() in closure, got {:?}",
        closure.diagnostics
    );
}

#[test]
fn mutable_slice_pop_and_shadowed_var_remain_accepted() {
    let ok_var = check(
        r#"
package main

fn main() {
    var s = []int{1, 2}
    _ = s.pop()
    t := []int{3, 4}
    _ = t.pop()
}
"#,
    );
    assert_eq!(
        ok_var.verdict,
        Verdict::Accept,
        "mutable slice .pop() must be accepted: {:?}",
        ok_var.diagnostics
    );

    let ok_shadow = check(
        r#"
package main

fn main() {
    let s = []int{1, 2}
    f := fn() {
        var s = []int{3, 4}
        _ = s.pop()
    }
    f()
    _ = len(s)
}
"#,
    );
    assert_eq!(
        ok_shadow.verdict,
        Verdict::Accept,
        "shadowing var s inside closure must be accepted: {:?}",
        ok_shadow.diagnostics
    );
}
