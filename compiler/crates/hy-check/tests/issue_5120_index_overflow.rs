//! #5120 — a slice/string index or slice bound is a default-`int` position in
//! the emitted Go. An untyped constant that overflows Go's `int` is rejected by
//! `go build` (`1 << 63 (untyped int constant 9223372036854775808) overflows
//! int`), so an accepted Hybrid program would be unbuildable (GUARANTEES.md
//! Row 13). Map keys, fixed-array indices, range bounds and `make` lengths have
//! their own audits; slice/string index and slice-bound positions had none.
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
fn overflowing_slice_and_string_indices_are_rejected() {
    for src in [
        "import \"fmt\"\nfn main() {\n    a := []int{1, 2, 3}\n    fmt.println(\"{a[1 << 63]}\")\n}\n",
        "import \"fmt\"\nfn main() {\n    s := \"hello\"\n    fmt.println(\"{s[1 << 63]}\")\n}\n",
        "fn main() {\n    a := []int{1, 2, 3}\n    a[1 << 63] = 9\n}\n",
    ] {
        assert_e6002(src);
    }
}

#[test]
fn overflowing_slice_bounds_are_rejected() {
    for src in [
        "import \"fmt\"\nfn main() {\n    a := []int{1, 2, 3}\n    fmt.println(\"{a[0:1 << 63]}\")\n}\n",
        "import \"fmt\"\nfn main() {\n    a := []int{1, 2, 3}\n    fmt.println(\"{a[1 << 63:2]}\")\n}\n",
    ] {
        assert_e6002(src);
    }
}

#[test]
fn in_range_and_run_time_indices_stay_accepted() {
    for src in [
        "fn main() {\n    a := []int{1, 2, 3}\n    _ = a[1 << 62]\n}\n",
        "fn main() {\n    a := []int{1, 2, 3}\n    i := 1\n    _ = a[i]\n    _ = a[0:2]\n}\n",
    ] {
        assert_clean(src);
    }
}
