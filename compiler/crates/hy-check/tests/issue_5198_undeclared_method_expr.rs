//! Regression tests for #5198:
//! Selecting an undeclared method or a struct field on a struct type name
//! (e.g. `pt.nope` or `pt.v`) must be rejected with HYB-E1002, while declared
//! value-receiver method expressions and associated functions stay accepted.

use hy_check::{check_file, CheckResult, Verdict};
use hy_syntax::parse_file;

fn check_src(src: &str) -> CheckResult {
    let ast = parse_file("test.hy", src).expect("valid Hybrid source");
    check_file(&ast)
}

#[test]
fn rejects_undeclared_method_expression_on_struct_type() {
    let src = r#"
struct pt {
    v int
}

fn (b pt) get() int {
    return b.v
}

fn main() {
    f := pt.nope
    fmt.println(f(pt{v: 4}))
}
"#;
    let r = check_src(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
        "expected HYB-E1002, got {:?}",
        r.diagnostics
    );
}

#[test]
fn rejects_field_selected_on_struct_type() {
    let src = r#"
struct pt {
    v int
}

fn main() {
    fmt.println(pt.v)
}
"#;
    let r = check_src(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
        "expected HYB-E1002, got {:?}",
        r.diagnostics
    );
}

#[test]
fn accepts_declared_value_method_expr_and_associated_fn() {
    let src = r#"
struct pt {
    v int
}

fn (b pt) get() int {
    return b.v
}

fn pt.origin() pt {
    return pt{v: 0}
}

fn main() {
    f := pt.get
    o := pt.origin()
    fmt.println(f(o))
}
"#;
    let r = check_src(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
