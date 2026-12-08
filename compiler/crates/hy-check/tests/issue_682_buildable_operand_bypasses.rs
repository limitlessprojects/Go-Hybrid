//! Regression tests for issue #682: the 16 accepted-but-unbuildable
//! type/shape bypasses in the BUILDABLE pass.
//!
//! Every program below was accepted with zero diagnostics on `main` at the
//! issue's commit. They are all rejected now, and must stay rejected:
//! this is the executable form of the BUILDABLE guarantee (GUARANTEES.md
//! row 13) for the operand-shape bypasses reported in the issue.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_reject(tag: &str, src: &str, code: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for {tag}:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == code),
        "expected {code} for {tag}, got {:?} for:\n{src}",
        r.diagnostics
    );
}

#[test]
fn u1_method_value_arity_rejects() {
    assert_reject("U1", r#"struct c {
    n int
}

fn (x *c) add(k int) int {
    return x.n + k
}

fn main() {
    var z c
    f := z.add
    v := f(1, 2)
    fmt.println("{v}")
}
"#, "HYB-E1002");
}

#[test]
fn u2_call_to_an_undefined_method_on_a_non_rejects() {
    assert_reject("U2", r#"fn main() {
    x := 5
    v := x.nope()
    fmt.println("{v}")
}
"#, "HYB-E1002");
}

#[test]
fn u3_call_to_an_undefined_field_method_on_rejects() {
    assert_reject("U3", r#"struct s {
    a int
}

fn main() {
    var q s
    v := q.missing()
    fmt.println("{v}")
}
"#, "HYB-E1002");
}

#[test]
fn u4_defer_arity_rejects() {
    assert_reject("U4", r#"fn g(a int) {
    fmt.println("{a}")
}

fn main() {
    defer g()
}
"#, "HYB-E1002");
}

#[test]
fn u5_append_element_type_rejects() {
    assert_reject("U5", r#"fn main() {
    xs := []int{1}
    ys := append(xs, "str")
    fmt.println("{ys}")
}
"#, "HYB-E1002");
}

#[test]
fn u6_multi_value_call_in_a_binary_operati_rejects() {
    assert_reject("U6", r#"fn two() (int, int) {
    return 1, 2
}

fn main() {
    v := two() + 1
    fmt.println("{v}")
}
"#, "HYB-E2002");
}

#[test]
fn u7_multi_value_call_as_one_argument_rejects() {
    assert_reject("U7", r#"fn two() (int, int) {
    return 1, 2
}

fn g(a int) {
    fmt.println("{a}")
}

fn main() {
    g(two())
}
"#, "HYB-E1002");
}

#[test]
fn u8_a_no_result_call_used_as_a_value_rejects() {
    assert_reject("U8", r#"fn v() {
    fmt.println("x")
}

fn main() {
    a := v()
    fmt.println("{a}")
}
"#, "HYB-E1002");
}

#[test]
fn u9_arithmetic_on_any_rejects() {
    assert_reject("U9", r#"fn main() {
    var a any = 1
    b := a + 1
    fmt.println("{b}")
}
"#, "HYB-E1002");
}

#[test]
fn u10_field_access_on_any_rejects() {
    assert_reject("U10", r#"fn main() {
    var a any = 1
    b := a.nope
    fmt.println("{b}")
}
"#, "HYB-E1002");
}

#[test]
fn u11_index_on_any_rejects() {
    assert_reject("U11", r#"fn main() {
    var a any = 1
    b := a[0]
    fmt.println("{b}")
}
"#, "HYB-E1002");
}

#[test]
fn u12_call_of_any_rejects() {
    assert_reject("U12", r#"fn main() {
    var a any = 1
    b := a()
    fmt.println("{b}")
}
"#, "HYB-E1002");
}

#[test]
fn u13_conversion_arity_rejects() {
    assert_reject("U13", r#"fn main() {
    v := int(1, 2)
    fmt.println("{v}")
}
"#, "HYB-E1002");
}

#[test]
fn u14_unknown_field_in_a_struct_literal_rejects() {
    assert_reject("U14", r#"struct s {
    a int
}

fn main() {
    q := s{nope: 1}
    fmt.println("{q.a}")
}
"#, "HYB-E1002");
}

#[test]
fn u15_duplicate_field_in_a_struct_literal_rejects() {
    assert_reject("U15", r#"struct s {
    a int
}

fn main() {
    q := s{a: 1, a: 2}
    fmt.println("{q.a}")
}
"#, "HYB-E1002");
}

#[test]
fn u16_field_assignment_of_the_wrong_type_rejects() {
    assert_reject("U16", r#"struct s {
    a int
}

fn main() {
    var q s
    q.a = "str"
    fmt.println("{q.a}")
}
"#, "HYB-E1002");
}
