use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    check_file(&parse_file("test.hy", src).expect("test program should parse"))
}

// Issue #5277: slice/string indices and slice bounds used untyped int
// constants that overflow Go's default `int` must be rejected (HYB-E6002).
// Previously `check_expr_type_conversions` / `check_place_type_conversions`
// only recursed into subexpressions of `Expr::Index` / `Expr::Slice`, never
// auditing the index/bound positions themselves against the default-int
// range, so programs below were accepted and then failed `go build`.

#[test]
fn index_overflow_positions_reject_e6002() {
    for src in [
        // 1. slice index
        "fn main() {\n a := []int{1, 2, 3}\n _ = a[1 << 63]\n}",
        // 2. string index
        "fn main() {\n s := \"abc\"\n _ = s[1 << 63]\n}",
        // 3. assign target index
        "fn main() {\n a := []int{1, 2, 3}\n a[1 << 63] = 9\n _ = a\n}",
        // 4. slice hi bound
        "fn main() {\n a := []int{1, 2, 3}\n _ = a[0:1 << 63]\n}",
        // 5. slice lo bound
        "fn main() {\n a := []int{1, 2, 3}\n _ = a[1 << 63:2]\n}",
        // 6. inside fmt.println interpolation
        "fn main() {\n a := []int{1, 2, 3}\n fmt.println(\"{a[1 << 63]}\")\n}",
    ] {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for:\n{src}");
        assert!(
            r.diagnostics.iter().any(|d| d.code == "HYB-E6002"),
            "{src}: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn index_accept_controls_stay_accepted() {
    for src in [
        // in-range constant index
        "fn main() {\n a := []int{1, 2, 3}\n _ = a[1]\n}",
        // run-time index (Go's job to bounds-check)
        "fn main() {\n a := []int{1, 2, 3}\n i := 1\n _ = a[i]\n}",
        // plain slice bounds
        "fn main() {\n a := []int{1, 2, 3}\n _ = a[0:2]\n}",
        // map key with in-range constant
        "fn main() {\n m := map[string]int{\"k\": 1}\n _ = m[\"k\"]\n}",
    ] {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Accept, "expected accept for:\n{src}");
        assert!(
            !r.diagnostics.iter().any(|d| d.code == "HYB-E6002"),
            "{src}: {:?}",
            r.diagnostics
        );
    }
}
