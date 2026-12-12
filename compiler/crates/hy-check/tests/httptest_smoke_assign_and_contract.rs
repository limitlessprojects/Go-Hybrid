//! Regression tests for `httptest.get` / `httptest.post` Row 13 BUILDABLE
//! contracts and assignment-form lowering (`code, body = httptest.get(...)?`).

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

#[test]
fn httptest_smoke_valid_decl_assign_and_parens_accepted() {
    let cases = [
        // Basic `:=` and `=` reuse (GET + POST)
        r#"fn main() {
    mux := http.new_serve_mux()
    code, body := httptest.get(mux, "/a")?
    fmt.println(code, body)
    code, body = httptest.post(mux, "/b")?
    fmt.println(code, body)
}"#,
        // Multi-request `:=`, `_, _` discard assignment, parenthesized callee, nested `?` path arg
        r#"fn p() (string, error) { return "/p", nil }
fn main() {
    mux := http.new_serve_mux()
    c1, b1 := httptest.get(mux, p()?)?
    fmt.println(c1, b1)
    _, _ = ((httptest).post(mux, p()?)?)
    _, _ = (httptest.get)(mux, "/q")?
}"#,
        // `if` initializer form and struct-field assignment
        r#"struct resp {
    code int
    body string
}
fn main() {
    mux := http.new_serve_mux()
    if c, b := httptest.get(mux, "/if")?; c != 200 {
        fmt.println(c, b)
    }
    r := resp{}
    r.code, r.body = httptest.post(mux, "/struct")?
    fmt.println(r.code, r.body)
}"#,
        // Binding `httptest` in the target of `:=` still sees outer `httptest` pkg on RHS,
        // and shadowing `httptest` afterwards treats `httptest.get(...)` as a local value call.
        r#"struct fake_client { tag string }
fn (c fake_client) get(a string, b string) string { return c.tag + a + b }
fn main() {
    mux := http.new_serve_mux()
    httptest, body := httptest.get(mux, "/self")?
    fmt.println(httptest, body)
    c := fake_client{tag: "ok"}
    _ = c.get("x", "y")
}"#,
        // Shadowed local `httptest` variable does not trigger package contract errors
        r#"struct local_recorder { val int }
fn (l local_recorder) get(a int) int { return l.val + a }
fn main() {
    httptest := local_recorder{val: 1}
    x := httptest.get(2)
    fmt.println(x)
}"#,
    ];

    for (idx, src) in cases.iter().enumerate() {
        let r = check(src);
        assert_eq!(
            r.verdict, Verdict::Accept,
            "valid case {idx} rejected:\nsrc:\n{src}\ndiags: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn httptest_smoke_non_try_and_bad_target_forms_rejected_e1002() {
    let cases = [
        // 3-var non-`?` binding
        r#"fn main() {
    mux := http.new_serve_mux()
    c, b, e := httptest.get(mux, "/a")
    fmt.println(c, b, e)
}"#,
        // 2-var non-`?` binding
        r#"fn main() {
    mux := http.new_serve_mux()
    c, b := httptest.get(mux, "/a")
    fmt.println(c, b)
}"#,
        // 2-var non-`?` assignment
        r#"fn main() {
    mux := http.new_serve_mux()
    c, b := 0, ""
    c, b = httptest.post(mux, "/a")
    fmt.println(c, b)
}"#,
        // 1-var non-`?` and with `?`
        r#"fn main() {
    mux := http.new_serve_mux()
    x := httptest.get(mux, "/a")
    fmt.println(x)
}"#,
        r#"fn main() {
    mux := http.new_serve_mux()
    x := httptest.get(mux, "/a")?
    fmt.println(x)
}"#,
        r#"fn main() {
    mux := http.new_serve_mux()
    let x = httptest.get(mux, "/a")?
    fmt.println(x)
}"#,
        // 3-var with `?` (define and assign)
        r#"fn main() {
    mux := http.new_serve_mux()
    a, b, c := httptest.get(mux, "/a")?
    fmt.println(a, b, c)
}"#,
        r#"fn main() {
    mux := http.new_serve_mux()
    a, b, c := 0, "", ""
    a, b, c = httptest.post(mux, "/a")?
    fmt.println(a, b, c)
}"#,
        // 1-target `?` assign
        r#"fn main() {
    mux := http.new_serve_mux()
    c := 0
    c = httptest.get(mux, "/a")?
    fmt.println(c)
}"#,
        // Statement position without `?` and with `?`
        r#"fn main() {
    mux := http.new_serve_mux()
    httptest.get(mux, "/a")
}"#,
        r#"fn main() {
    mux := http.new_serve_mux()
    httptest.post(mux, "/a")?
}"#,
        // Nested expression position
        r#"fn use_pair(c int, b string) { fmt.println(c, b) }
fn main() {
    mux := http.new_serve_mux()
    use_pair(httptest.get(mux, "/a")?)
}"#,
    ];

    for (idx, src) in cases.iter().enumerate() {
        let r = check(src);
        assert_eq!(
            r.verdict, Verdict::Reject,
            "invalid case {idx} unexpectedly accepted:\nsrc:\n{src}"
        );
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "case {idx} expected HYB-E1002, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn httptest_smoke_bad_arity_spread_and_shadowed_deps_rejected_e1002() {
    let cases = [
        // Too few args
        r#"fn main() {
    mux := http.new_serve_mux()
    c, b := httptest.get(mux)?
    fmt.println(c, b)
}"#,
        // Too many args
        r#"fn main() {
    mux := http.new_serve_mux()
    c, b := httptest.post(mux, "/a", "extra")?
    fmt.println(c, b)
}"#,
        // Spread argument
        r#"fn main() {
    mux := http.new_serve_mux()
    xs := ["/a"]
    c, b := httptest.get(mux, xs...)?
    fmt.println(c, b)
}"#,
        // Shadowed `strings`
        r#"fn main() {
    mux := http.new_serve_mux()
    strings := "shadow"
    c, b := httptest.get(mux, "/a")?
    fmt.println(c, b, strings)
}"#,
        // Shadowed `http` via file-level symbol or local? Local var would break `http.new_serve_mux`,
        // so pass `nil` handler with shadowed `http`.
        r#"fn main() {
    http := "shadow"
    c, b := httptest.post(nil, "/a")?
    fmt.println(c, b, http)
}"#,
    ];

    for (idx, src) in cases.iter().enumerate() {
        let r = check(src);
        assert_eq!(
            r.verdict, Verdict::Reject,
            "invalid case {idx} unexpectedly accepted:\nsrc:\n{src}"
        );
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "case {idx} expected HYB-E1002, got: {:?}",
            r.diagnostics
        );
    }
}
