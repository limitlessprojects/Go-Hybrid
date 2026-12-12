//! Regression tests for #4179: curated `net/http/httptest` package calls.
//! Non-callable symbols and arity mismatches must be rejected with HYB-E1002.

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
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
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        error_codes(&r).contains(&"HYB-E1002".to_string()),
        "expected HYB-E1002 for:\n{src}\ngot: {:?}",
        r.diagnostics
    );
}

#[test]
fn httptest_non_callable_members_rejected_e1002() {
    for m in ["server", "response_recorder", "default_remote_addr"] {
        assert_e1002(&format!(
            "import \"net/http/httptest\"\nfn main() {{\n    _ = httptest.{m}()\n}}\n"
        ));
    }
}

#[test]
fn httptest_arity_mismatch_and_spread_rejected_e1002() {
    let cases = [
        "import \"net/http/httptest\"\nfn main() {\n    _ = httptest.new_recorder(1)\n}\n",
        "import \"net/http/httptest\"\nfn main() {\n    _ = httptest.new_server()\n}\n",
        "import \"net/http/httptest\"\nfn main() {\n    _ = httptest.new_tls_server()\n}\n",
        "import \"net/http/httptest\"\nfn main() {\n    _ = httptest.new_unstarted_server()\n}\n",
        "import \"net/http/httptest\"\nfn main() {\n    _ = httptest.new_request(\"GET\")\n}\n",
        "import \"net/http/httptest\"\nfn main() {\n    xs := []string{\"GET\", \"/\"}\n    _ = httptest.new_request(xs...)\n}\n",
    ];
    for src in cases {
        assert_e1002(src);
    }
}

#[test]
fn httptest_valid_calls_accepted() {
    let src = r#"import "net/http"
import "net/http/httptest"
fn main() {
    rec := httptest.new_recorder()
    _ = rec
    mux := http.new_serve_mux()
    srv := httptest.new_server(mux)
    _ = srv
    _ = httptest.default_remote_addr
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
