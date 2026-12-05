//! `time.seconds(n)` and friends lower to `time.Duration(n) * time.Second`.
//! A fractional constant fails `go build`. A float variable is silently
//! truncated (`time.seconds(1.5)` would run as 1s). Both reject. Integer
//! counts and integral float constants still build.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn verdict(body: &str) -> (Verdict, String) {
    let src = format!("import \"time\"\n\nfn main() {{\n{body}\n}}\n");
    let r = check_file(&parse_file("t.hy", &src).expect("snippet parses"));
    let codes = r
        .diagnostics
        .iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    (r.verdict, codes)
}

#[test]
fn float_duration_counts_reject() {
    for body in [
        "    f := 1.5\n    fmt.println(time.seconds(f))",
        "    fmt.println(time.seconds(1.5))",
        "    fmt.println(time.milliseconds(3.0 / 2))",
        "    var f f64 = 2\n    fmt.println(time.minutes(f * 2))",
        "    fmt.println(time.hours((0.5)))",
    ] {
        let (v, diags) = verdict(body);
        assert_eq!(v, Verdict::Reject, "expected reject for:\n{body}");
        assert!(
            diags.contains("HYB-E1002") && diags.contains("integer count"),
            "{body}\n{diags}"
        );
    }
}

#[test]
fn integer_duration_counts_accept() {
    for body in [
        "    n := 2\n    fmt.println(time.seconds(n), time.milliseconds(n * 10 + 1))",
        "    fmt.println(time.seconds(2), time.hours(2.0))",
        "    f := 1.5\n    fmt.println(time.milliseconds(int(f * 1000)))",
    ] {
        let (v, diags) = verdict(body);
        assert_eq!(v, Verdict::Accept, "expected accept for:\n{body}\n{diags}");
    }
}
