//! In a non-constant shift `300 << s`, Go gives the untyped constant `300`
//! the type of the context (`var b u8 = 300 << s` → `300 overflows uint8`),
//! and a sibling constant of such a shift (`1<<s + 300`) takes it too.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(body: &str) -> (Verdict, Vec<String>) {
    check_src(&format!(
        "fn take(v u8) {{\n    fmt.println(v)\n}}\n\nfn main() {{\n    s := 3\n    {body}\n}}\n"
    ))
}

fn check_src(src: &str) -> (Verdict, Vec<String>) {
    let r = check_file(&parse_file("t.hy", src).expect("parses"));
    (
        r.verdict,
        r.diagnostics.iter().map(|d| d.message.clone()).collect(),
    )
}

#[test]
fn context_typed_shift_constants_must_fit() {
    for body in [
        "var b u8 = 300 << s\n    fmt.println(b)",
        "var b u8 = 1 << s + 300\n    fmt.println(b)",
        "take(1 << s + 300)",
        "var x u8 = 2\n    fmt.println(x + (300 << s))",
        "var x i8 = 300 >> s\n    fmt.println(x)",
        "var b u8 = 0\n    b = 300 << s\n    fmt.println(b)",
        "var b u8 = (300 << s) >> s\n    fmt.println(b)",
        "var b u8 = (300 << s) >> 2\n    fmt.println(b)",
    ] {
        let (v, d) = check(body);
        assert_eq!(v, Verdict::Reject, "{body}: {d:?}");
        assert!(
            d.iter().any(|m| m.contains("constant `300` overflows")),
            "{body}: {d:?}"
        );
    }
}

#[test]
fn fitting_or_wider_contexts_accept() {
    let (v, d) = check(
        "var b u8 = 1 << s + 200\n    take(3 << s)\n    var c i64 = 300 << s\n    var x u8 = 2\n    fmt.println(b, c, x + (1 << s))",
    );
    assert_eq!(v, Verdict::Accept, "{d:?}");
}

#[test]
fn constant_counts_the_folder_cannot_fold_accept() {
    // Go folds these shifts whole, so `300` never takes the `u8` type.
    let (v, d) = check_src(
        "const str = \"ab\"\nconst j u8 = 300 >> len(\"ab\")\n\ntype sh = uint\n\nfn main() {\n    var arr [2]int\n    var a u8 = 300 >> len(\"ab\")\n    var b u8 = 300 >> len(str)\n    var c u8 = 300 >> len(arr)\n    var e u8 = 300 >> cap(arr)\n    var f u8 = 300 >> min(2, 3)\n    var g u8 = 300 >> sh(2)\n    var h u8 = 1 << len(\"ab\") + 300 - 100\n    fmt.println(a, b, c, e, f, g, h, j, arr)\n}\n",
    );
    assert_eq!(v, Verdict::Accept, "{d:?}");
}

#[test]
fn float_count_is_not_also_an_overflow() {
    let (v, d) = check("var b u8 = 300 >> 2.0\n    fmt.println(b, s)");
    assert_eq!(v, Verdict::Reject, "{d:?}");
    assert!(!d.iter().any(|m| m.contains("overflows")), "{d:?}");
}
