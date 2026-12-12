//! The full `strings` call surface must be arity-checked at `hyb check`
//! (issue #4184, Row 13 BUILDABLE, HYB-E1002).
//!
//! `strings` is a curated package: `foreign.rs` blesses every member below,
//! so the checker owes the same rejection it already gives `strconv`, `sort`,
//! `url`, `filepath`, `hex`, `sync` and `sha3`. Before this test the package
//! had no arity guard at all — `hyb check` returned 0 diagnostics for
//! `strings.split()` and `strings.trim_space("a", "b")`, and `go build` on
//! the emitted Go then failed with "not enough arguments in call to
//! strings.Split" / "too many arguments in call to strings.TrimSpace".
//!
//! Arities are `go doc strings` at the pinned toolchain (go1.26.9).
//! `new_replacer` is `NewReplacer(oldnew ...string)` — variadic, so it is the
//! one member with no exact-count rule.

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
fn strings_non_callable_types_rejected_e1002() {
    let cases = [
        "fn main() { strings.builder() }",
        "fn main() { strings.reader() }",
        "fn main() { strings.replacer() }",
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for: {src}");
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "expected HYB-E1002 for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_one_arg_members_accept_exact_arity() {
    let cases = [
        r#"fn main() { strings.clone("a") }"#,
        r#"fn main() { strings.fields("a b") }"#,
        r#"fn main() { strings.title("a") }"#,
        r#"fn main() { strings.to_lower("A") }"#,
        r#"fn main() { strings.to_title("a") }"#,
        r#"fn main() { strings.to_upper("a") }"#,
        r#"fn main() { strings.trim_space(" a ") }"#,
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(
            r.verdict,
            Verdict::Accept,
            "expected accept for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_two_arg_members_accept_exact_arity() {
    let cases = [
        r#"fn main() { strings.compare("a", "b") }"#,
        r#"fn main() { strings.contains("ab", "a") }"#,
        r#"fn main() { strings.contains_any("ab", "a") }"#,
        r#"fn main() { strings.contains_rune("ab", 'a') }"#,
        r#"fn main() { strings.count("ab", "a") }"#,
        r#"fn main() { strings.cut("ab", "a") }"#,
        r#"fn main() { strings.cut_prefix("ab", "a") }"#,
        r#"fn main() { strings.cut_suffix("ab", "b") }"#,
        r#"fn main() { strings.equal_fold("a", "A") }"#,
        r#"fn main() { strings.has_prefix("ab", "a") }"#,
        r#"fn main() { strings.has_suffix("ab", "b") }"#,
        r#"fn main() { strings.index("ab", "a") }"#,
        r#"fn main() { strings.index_any("ab", "a") }"#,
        r#"fn main() { strings.index_byte("ab", 'a') }"#,
        r#"fn main() { strings.index_rune("ab", 'a') }"#,
        r#"fn main() { strings.last_index("ab", "a") }"#,
        r#"fn main() { strings.last_index_any("ab", "a") }"#,
        r#"fn main() { strings.last_index_byte("ab", 'a') }"#,
        r#"fn main() { strings.last_index_func("ab", fn(c rune) (b bool) { return true }) }"#,
        r#"fn main() { strings.repeat("ab", 2) }"#,
        r#"fn main() { strings.split("a,b", ",") }"#,
        r#"fn main() { strings.split_after("a,b", ",") }"#,
        r#"fn main() { strings.trim(" ab ", " ") }"#,
        r#"fn main() { strings.trim_left(" ab", " ") }"#,
        r#"fn main() { strings.trim_prefix("ab", "a") }"#,
        r#"fn main() { strings.trim_right("ab ", " ") }"#,
        r#"fn main() { strings.trim_suffix("ab", "b") }"#,
        r#"fn main() { strings.to_valid_utf8("ab", "?") }"#,
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(
            r.verdict,
            Verdict::Accept,
            "expected accept for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_three_and_four_arg_members_accept_exact_arity() {
    let cases = [
        r#"fn main() { strings.split_n("a,b", ",", 2) }"#,
        r#"fn main() { strings.split_after_n("a,b", ",", 2) }"#,
        r#"fn main() { strings.replace_all("aaa", "a", "b") }"#,
        r#"fn main() { strings.replace("aaa", "a", "b", 1) }"#,
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(
            r.verdict,
            Verdict::Accept,
            "expected accept for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_new_replacer_accepts_any_pair_count() {
    // NewReplacer(oldnew ...string) — variadic, so 0, 2 and 6 args are all
    // legal Go. The exact-count rule must not apply to it.
    let cases = [
        r#"fn main() { strings.new_replacer() }"#,
        r#"fn main() { strings.new_replacer("a", "b") }"#,
        r#"fn main() { strings.new_replacer("a", "b", "c", "d", "e", "f") }"#,
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(
            r.verdict,
            Verdict::Accept,
            "expected accept for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_one_arg_members_reject_wrong_arity() {
    let cases = [
        "fn main() { strings.split() }",
        r#"fn main() { strings.clone("a", "b") }"#,
        r#"fn main() { strings.fields("a b", "c") }"#,
        r#"fn main() { strings.trim_space("a", "b") }"#,
        r#"fn main() { strings.to_lower("A", 1) }"#,
        r#"fn main() { strings.to_upper("a", 2) }"#,
        "fn main() { strings.title() }",
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for: {src}");
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "expected HYB-E1002 for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_two_arg_members_reject_wrong_arity() {
    let cases = [
        r#"fn main() { strings.contains("hello") }"#,
        r#"fn main() { strings.contains("a", "b", "c") }"#,
        "fn main() { strings.split() }",
        r#"fn main() { strings.split("a") }"#,
        r#"fn main() { strings.split("a", ",", "x") }"#,
        "fn main() { strings.join() }",
        r#"fn main() { strings.repeat("a") }"#,
        r#"fn main() { strings.has_prefix("a") }"#,
        "fn main() { strings.new_reader() }",
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for: {src}");
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "expected HYB-E1002 for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_three_and_four_arg_members_reject_wrong_arity() {
    let cases = [
        r#"fn main() { strings.replace_all("a", "b") }"#,
        r#"fn main() { strings.replace_all("a") }"#,
        r#"fn main() { strings.split_n("a", ",") }"#,
        r#"fn main() { strings.replace("a", "b", "c") }"#,
        r#"fn main() { strings.replace("a", "b", "c", 1, 2) }"#,
    ];
    for src in cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for: {src}");
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "expected HYB-E1002 for: {src}, got: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn strings_arity_error_message_is_actionable() {
    let r = check(r#"fn main() { strings.trim_space("a", "b") }"#);
    let msg = r
        .diagnostics
        .iter()
        .map(|d| format!("{} {}", d.message, d.notes.join(" ")))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        msg.contains("strings.trim_space") && msg.contains("exactly 1 argument"),
        "diagnostic must name the member and its arity, got: {msg}"
    );
    assert!(
        msg.contains("strings.TrimSpace"),
        "diagnostic must name the Go function it lowers to, got: {msg}"
    );
}

#[test]
fn strings_shadowed_binding_is_not_treated_as_the_package() {
    // A local named `strings` shadows the package; its calls must not be
    // arity-checked against Go's stdlib surface (that would be a false
    // positive on user code).
    let src = r#"
fn main() {
    let strings := maker()
    strings.anything(1, 2, 3)
}
"#;
    let r = check(src);
    assert!(
        !error_codes(&r).contains(&"HYB-E1002".to_string()),
        "a shadowed `strings` must not raise the package-arity diagnostic, got: {:?}",
        r.diagnostics
    );
}
