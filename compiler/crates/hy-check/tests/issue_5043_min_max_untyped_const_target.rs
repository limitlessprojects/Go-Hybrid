//! Regression tests for #5043:
//! `min`/`max` anchored every argument to the FIRST one, so an untyped
//! non-integral float constant slipped past a typed integer argument that
//! appeared later (`min(1, 2.5, x)` with `x int` — Go refuses `2.5`
//! truncated to `int`). Untyped constants must now be representable in the
//! arguments' common typed target.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> (Verdict, Vec<hy_diag::Diagnostic>) {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    let res = check_file(&ast);
    (res.verdict, res.diagnostics)
}

#[test]
fn min_max_non_integral_float_const_with_typed_int_rejects() {
    let cases = [
        // issue reproducer, both orders
        r#"
fn main() {
    x := 3
    _ = min(1, 2.5, x)
}
"#,
        r#"
fn main() {
    x := 3
    _ = min(1, x, 2.5)
}
"#,
        r#"
fn main() {
    x := 3
    _ = max(1, 2.5, x)
}
"#,
        // typed fixed-width target
        r#"
fn main() {
    var u uint8 = 200
    _ = min(1, 2.5, u)
}
"#,
        // untyped int constant overflowing the typed target
        r#"
fn main() {
    var u uint8 = 200
    _ = min(300, u)
}
"#,
        // float32 overflow
        r#"
fn main() {
    var f float32 = 1.0
    _ = min(1e300, f)
}
"#,
        // string constant against a numeric target
        r#"
fn main() {
    x := 3
    _ = min(1, "a", x)
}
"#,
    ];

    for (idx, src) in cases.iter().enumerate() {
        let (verdict, diags) = check(src);
        assert_eq!(
            verdict,
            Verdict::Reject,
            "case #{idx} should reject, got Accept:\n{src}"
        );
        assert!(
            diags.iter().any(|d| d.code == "HYB-E1002"),
            "case #{idx} should emit HYB-E1002: {diags:?}\n{src}"
        );
    }
}

#[test]
fn min_max_representable_untyped_consts_still_accept() {
    let cases = [
        // integral float constant converts to int
        r#"
fn main() {
    x := 3
    _ = min(1, 2.0, x)
}
"#,
        // untyped int + float constants with a float target
        r#"
fn main() {
    f := 1.5
    _ = min(1, 2.5, f)
    _ = max(1, f, 2.5)
}
"#,
        // all-untyped numeric mix keeps its untyped float result
        r#"
fn main() {
    _ = min(1, 2.5)
}
"#,
        // string target with string constants
        r#"
fn main() {
    s := "b"
    _ = min("a", "c", s)
}
"#,
        // in-range constants on fixed-width targets
        r#"
fn main() {
    var u uint8 = 200
    _ = min(7, u)
    var i int64 = -5
    _ = max(-9, i)
}
"#,
    ];

    for (idx, src) in cases.iter().enumerate() {
        let (verdict, diags) = check(src);
        assert_eq!(
            verdict,
            Verdict::Accept,
            "case #{idx} should accept, got {verdict:?}: {diags:?}\n{src}"
        );
    }
}
