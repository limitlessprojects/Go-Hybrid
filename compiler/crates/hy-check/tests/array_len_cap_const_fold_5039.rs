//! Integration tests for issue #5039: constant `len(arr)` and `cap(arr)` on
//! fixed-size arrays in bounds, negative-array-length, and div-by-zero checks.

use hy_check::check_file;
use hy_diag::Severity;
use hy_syntax::parse_file;

fn error_codes(src: &str) -> Vec<String> {
    let ast = parse_file("test.hy", src).expect("test snippet must parse");
    check_file(&ast)
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn rejects_oob_index_and_slice_from_array_len_and_cap() {
    let src = r#"
package main

fn main() {
    var a [3]int
    _ = a[len(a)]
    _ = a[cap(a)]
    _ = a[0:cap(a)+1]
}
"#;
    let codes = error_codes(src);
    assert_eq!(
        codes.iter().filter(|c| c.as_str() == "HYB-E1002").count(),
        3,
        "expected 3 HYB-E1002 diagnostics, got {:?}",
        codes
    );
}

#[test]
fn rejects_negative_array_length_from_cap_and_len() {
    let src = r#"
package main

fn main() {
    var a [3]int
    var b [cap(a) - 4]int
    var c [len(a) - 4]int
    _ = b
    _ = c
}
"#;
    let codes = error_codes(src);
    assert_eq!(
        codes.iter().filter(|c| c.as_str() == "HYB-E6004").count(),
        2,
        "expected 2 HYB-E6004 diagnostics, got {:?}",
        codes
    );
}

#[test]
fn rejects_const_div_by_zero_from_array_len_and_cap() {
    let src = r#"
package main

fn main() {
    var a [3]int
    _ = 1 / (len(a) - 3)
    _ = 1 / (cap(a) - 3)
}
"#;
    let codes = error_codes(src);
    assert_eq!(
        codes.iter().filter(|c| c.as_str() == "HYB-E6001").count(),
        2,
        "expected 2 HYB-E6001 diagnostics, got {:?}",
        codes
    );
}

#[test]
fn accepts_in_bounds_and_non_constant_call_operand() {
    let src = r#"
package main

fn make_arr() [3]int {
    var r [3]int
    return r
}

fn main() {
    var a [3]int
    _ = a[len(a)-1]
    _ = a[cap(a)-1]
    _ = a[0:cap(a)]
    var b [cap(a) - 1]int
    _ = b
    _ = 1 / (len(a) - 2)
    // Go spec: len(make_arr()) contains a call so it is not a constant.
    _ = 1 / (len(make_arr()) - 3)
}
"#;
    let codes = error_codes(src);
    assert!(
        codes.is_empty(),
        "expected 0 errors for valid / non-const-call cases, got {:?}",
        codes
    );
}

#[test]
fn shadowed_len_and_cap_do_not_fold_as_builtins() {
    let src = r#"
package main

fn cap(x [3]int) int {
    _ = x
    return 10
}

fn main() {
    var a [3]int
    _ = 1 / (cap(a) - 3)
}
"#;
    let codes = error_codes(src);
    assert!(
        codes.is_empty(),
        "shadowed cap() must not fold as builtin, got {:?}",
        codes
    );
}
