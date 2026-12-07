//! Integration tests for issue #5174: an untyped float constant with an
//! integral, in-range value converts to an integer slot under Go's
//! untyped-constant rules (SPEC T2 / X4). `var a int = 2.0` is valid Go;
//! `hyb check` used to reject it at every value site with diagnostics that
//! claimed "Go refuses" — a false claim (the Ravs0 diagnostic-accuracy
//! class, PR #360 / issue #353).
//!
//! Fixed sites: variable declaration, assignment, call argument, method
//! argument, return, slice/array composite elements, channel send,
//! `set.insert`, and binary-operand typing (`x * 2.0` is `int`).

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("test.hy", src).expect("test snippet must parse");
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
fn accepts_the_issue_repro_end_to_end() {
    let src = r#"
fn take(n int) int {
    return n
}

fn main() {
    var a int = 2.0
    var b i64 = 1e3
    var c u8 = 4.0 / 2
    x := 3
    x = 5.0
    fmt.println(take(2.0))
    fmt.println(x * 2.0)
    xs := []int{1.0}
    fmt.println(a, b, c, xs)
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "diags: {:?}", error_codes(&r));
}

#[test]
fn accepts_parallel_decl_send_and_set_sites() {
    let src = r#"
fn main() {
    var a int = 2.0
    var d i64 = 4.0
    ch := make(chan int, 1)
    ch <- 2.0
    seen := set[int]{}
    seen.insert(2.0)
    fmt.println(<-ch, seen.contains(2.0), a, d)
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "diags: {:?}", error_codes(&r));
}

#[test]
fn accepts_return_and_method_arg_sites() {
    let src = r#"
struct counter {}

fn (c counter) take(n int) int {
    return n
}

fn give() int {
    return 2.0
}

fn main() {
    v := counter{}
    fmt.println(v.take(2.0), give())
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "diags: {:?}", error_codes(&r));
}

#[test]
fn integral_float_const_adopts_the_int_side_only_for_typed_operands() {
    // `x * 2.0` is `int` (the untyped constant converts to the typed side);
    // two untyped constants (`2.0 * 3`) stay float — the float kind wins in Go.
    let int_side = check("fn main() {\n    x := 3\n    fmt.println(x * 2.0)\n}\n");
    assert_eq!(
        int_side.verdict,
        Verdict::Accept,
        "diags: {:?}",
        error_codes(&int_side)
    );
    let float_side = check(
        "fn f(n int) float64 {\n    return 2.0 * 3\n}\nfn main() {\n    fmt.println(f(1))\n}\n",
    );
    assert_eq!(
        float_side.verdict,
        Verdict::Accept,
        "diags: {:?}",
        error_codes(&float_side)
    );
}

#[test]
fn rejects_fractional_and_out_of_range_literals() {
    let frac = check("fn main() {\n    var x int = 2.5\n}\n");
    assert_eq!(frac.verdict, Verdict::Reject, "2.5 must still reject");
    assert!(error_codes(&frac)
        .iter()
        .any(|c| c == "HYB-E6002" || c == "HYB-E1002"));

    let out_of_range = check("fn main() {\n    var c u8 = 300.0\n}\n");
    assert_eq!(
        out_of_range.verdict,
        Verdict::Reject,
        "300.0 into u8 must still reject"
    );
    assert!(error_codes(&out_of_range).iter().any(|c| c == "HYB-E6002"));
}

#[test]
fn rejects_float_variables_and_typed_float_constants() {
    let var_case = check("fn main() {\n    f := 2.5\n    var x int = f\n}\n");
    assert_eq!(
        var_case.verdict,
        Verdict::Reject,
        "a float variable must still reject"
    );

    let typed_const = check("const f float64 = 2.0\nfn main() {\n    var x int = f\n}\n");
    assert_eq!(
        typed_const.verdict,
        Verdict::Reject,
        "a typed float64 constant must still reject"
    );

    let assign_var = check("fn main() {\n    x := 3\n    f := 2.5\n    x = f\n}\n");
    assert_eq!(
        assign_var.verdict,
        Verdict::Reject,
        "assigning a float variable must still reject"
    );
}

#[test]
fn rejects_non_integral_const_expressions() {
    // `4.5 / 2` is 2.25 — fractional, must reject in an integer slot.
    let frac_expr = check("fn main() {\n    var c u8 = 4.5 / 2\n}\n");
    assert_eq!(
        frac_expr.verdict,
        Verdict::Reject,
        "4.5/2 must still reject"
    );
}
