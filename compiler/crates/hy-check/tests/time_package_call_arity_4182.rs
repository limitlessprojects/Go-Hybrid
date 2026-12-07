//! Regression tests for #4182: curated `time` package calls.
//! Non-callable constants/types and arity mismatches on curated `time`
//! functions must be rejected by `hyb check` (HYB-E1002, Row 13 BUILDABLE).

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

fn assert_e1002(src: &str) {
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for: {src}");
    assert!(
        error_codes(&r).contains(&"HYB-E1002".to_string()),
        "expected HYB-E1002 for: {src}, got: {:?}",
        r.diagnostics
    );
}

#[test]
fn time_non_callable_members_rejected_e1002() {
    for m in [
        "second", "millisecond", "nanosecond", "hour", "rfc3339", "kitchen", "duration", "time",
        "month", "january", "monday", "utc", "local",
    ] {
        assert_e1002(&format!("import \"time\"\nfn main() {{\n    _ = time.{m}()\n}}\n"));
    }
}

#[test]
fn time_arity_mismatch_rejected_e1002() {
    let cases = [
        "import \"time\"\nfn main() {\n    _ = time.now(123)\n}\n",
        "import \"time\"\nfn main() {\n    time.sleep()\n}\n",
        "import \"time\"\nfn main() {\n    _ = time.since()\n}\n",
        "import \"time\"\nfn main() {\n    _ = time.unix(1)\n}\n",
        "import \"time\"\nfn main() {\n    _ = time.date(2020, 1, 1)\n}\n",
    ];
    for src in cases {
        assert_e1002(src);
    }
}

#[test]
fn time_spread_on_non_variadic_rejected_e1002() {
    assert_e1002(
        "import \"time\"\nfn main() {\n    xs := []int64{1, 0}\n    _ = time.unix(xs...)\n}\n",
    );
}

#[test]
fn time_valid_calls_accepted() {
    let src = "import \"time\"\nfn main() {\n    t := time.now()\n    _ = time.since(t)\n    time.sleep(time.millisecond)\n    _ = time.unix(1, 0)\n    _ = time.date(2020, time.january, 1, 0, 0, 0, 0, time.utc)\n    _ = time.seconds(2)\n    _ = time.second\n}\n";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got: {:?}", r.diagnostics);
}
