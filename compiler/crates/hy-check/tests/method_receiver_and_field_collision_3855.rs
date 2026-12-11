//! Issue #3855: `Checker::declare_method` must reject foreign receiver types
//! (HYB-E2007), reject struct field/method name collisions (HYB-E1003), and
//! accept zero-field local structs that shadow primitive names.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src).expect("test snippet must parse");
    check_file(&ast)
}

fn assert_rejects_with(src: &str, code: &str) {
    let result = check(src);
    assert_eq!(result.verdict, Verdict::Reject, "src:\n{src}");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.code == code),
        "expected {code}, got {:?}",
        result.diagnostics
    );
}

#[test]
fn rejects_method_on_foreign_receiver() {
    let src = r#"
import "net/http"

fn (r *http.request) custom() int {
    return 1
}

fn main() {
    fmt.println("ok")
}
"#;
    assert_rejects_with(src, "HYB-E2007");
}

#[test]
fn rejects_field_and_method_with_same_name() {
    let src = r#"
struct box_val {
    foo int
}

fn (b box_val) foo() int {
    return 1
}

fn main() {
    b := box_val{foo: 1}
    _ = b.foo
}
"#;
    assert_rejects_with(src, "HYB-E1003");
}

#[test]
fn accepts_zero_field_struct_shadowing_primitive_receiver() {
    let src = r#"
struct byte {}

fn (b byte) tag() int {
    return 1
}

fn main() {
    var z byte
    _ = z.tag()
}
"#;
    let result = check(src);
    assert_eq!(
        result.verdict,
        Verdict::Accept,
        "zero-field struct shadowing primitive must accept: {:?}",
        result.diagnostics
    );
}
