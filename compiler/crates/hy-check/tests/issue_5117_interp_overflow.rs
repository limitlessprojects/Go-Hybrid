//! #5117 — a string interpolation argument is an `interface{}` position in the
//! emitted `fmt.Sprintf("%v", <expr>)`. Go assigns such an untyped constant its
//! default type (`int` / `float64`) and rejects values outside it, so the
//! checker must apply the same default-type overflow audit it applies to call
//! arguments. Without this, `"{1 << 63}"` is accepted and `go build` fails.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_e6002(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E6002"),
        "expected HYB-E6002, got {:?} for:\n{src}",
        r.diagnostics
    );
}

fn assert_clean(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "unexpected {:?}: {:?} for:\n{src}",
        r.verdict,
        r.diagnostics
    );
}

#[test]
fn overflowing_int_constants_in_interpolation_are_rejected() {
    for src in [
        "import \"fmt\"\nfn main() {\n    fmt.println(\"{1 << 63}\")\n}\n",
        "fn main() {\n    s := \"{9223372036854775807 + 1}\"\n    _ = s\n}\n",
        "fn main() {\n    s := \"{1 << 64}\"\n    _ = s\n}\n",
        "fn main() {\n    s := \"{-9223372036854775808 - 1}\"\n    _ = s\n}\n",
    ] {
        assert_e6002(src);
    }
}

#[test]
fn overflowing_float_constant_in_interpolation_is_rejected() {
    assert_e6002("import \"fmt\"\nfn main() {\n    fmt.println(\"{1e309}\")\n}\n");
}

#[test]
fn in_range_and_typed_interpolations_stay_accepted() {
    for src in [
        "import \"fmt\"\nfn main() {\n    x := 5\n    fmt.println(\"value {x} done\")\n}\n",
        "import \"fmt\"\nfn main() {\n    fmt.println(\"{1 + 2}\")\n}\n",
        "import \"fmt\"\nfn main() {\n    fmt.println(\"{int64(5)}\")\n}\n",
        "import \"fmt\"\nfn main() {\n    a := []int{1}\n    fmt.println(\"{a[0]}\")\n}\n",
    ] {
        assert_clean(src);
    }
}
