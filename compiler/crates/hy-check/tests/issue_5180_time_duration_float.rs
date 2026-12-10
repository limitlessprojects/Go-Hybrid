//! Regression tests for #5180:
//! `time.seconds/milliseconds/minutes/hours` must reject float counts (both
//! float variables that silently truncate and fractional float constants that
//! fail `go build`) with HYB-E1002, while accepting integer counts and
//! integral float constants such as `2.0`.

use hy_check::{check_file, CheckResult, Verdict};
use hy_syntax::parse_file;

fn check_src(src: &str) -> CheckResult {
    let ast = parse_file("test.hy", src).expect("valid Hybrid source");
    check_file(&ast)
}

#[test]
fn rejects_float_variable_in_time_duration_constructors() {
    for unit in ["seconds", "milliseconds", "minutes", "hours"] {
        let src = format!(
            r#"
import "time"

fn main() {{
    f := 1.5
    d := time.{unit}(f)
    fmt.println(d)
}}
"#
        );
        let r = check_src(&src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for time.{unit}(f): {:?}", r.diagnostics);
        assert!(
            r.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
            "expected HYB-E1002 for time.{unit}(f), got {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn rejects_fractional_float_literal_and_const() {
    let src = r#"
import "time"

const half = 0.5

fn main() {
    a := time.seconds(1.5)
    b := time.minutes(-2.25)
    c := time.hours(half)
    fmt.println(a, b, c)
}
"#;
    let r = check_src(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    let e1002_count = r.diagnostics.iter().filter(|d| d.code == "HYB-E1002").count();
    assert_eq!(e1002_count, 3, "expected 3 HYB-E1002 diagnostics, got {:?}", r.diagnostics);
}

#[test]
fn accepts_integer_counts_and_integral_float_constants() {
    let src = r#"
import "time"

const whole = 2.0

fn main() {
    n := 5
    a := time.seconds(n)
    b := time.hours(2.0)
    c := time.milliseconds(1e3)
    d := time.minutes(whole)
    fmt.println(a, b, c, d)
}
"#;
    let r = check_src(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
