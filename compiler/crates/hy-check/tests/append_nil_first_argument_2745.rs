//! Regression for #2745: untyped nil is unknown, but cannot be append's slice.
use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

#[test]
fn untyped_nil_first_argument_is_rejected() {
    for call in [
        "append(nil, 1)",
        "append((nil), 1)",
        "append(((nil)), 1)",
        "append(nil)",
        "append(nil, xs...)",
    ] {
        let src = format!("fn main() {{ var xs []int\n_ = xs\n_ = {call} }}");
        let ast = parse_file("append-nil.hy", &src).expect("valid syntax");
        let result = check_file(&ast);
        assert_eq!(
            result.verdict,
            Verdict::Reject,
            "{call}: {:?}",
            result.diagnostics
        );
        assert!(
            result.diagnostics.iter().any(|d| {
                d.severity == Severity::Error
                    && d.code == "HYB-E2005"
                    && d.message.contains("first argument")
                    && d.message.contains("nil")
            }),
            "{call}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn typed_nil_slice_and_nilable_elements_stay_accepted() {
    for src in [
        "fn main() { var xs []int\n_ = append(xs, 1) }",
        "fn main() { var xs []int\n_ = append((xs), 1) }",
        "fn main() { var xs []int\n_ = append(xs) }",
        "fn main() { var xs []int\n_ = append(xs, nil...) }",
        "fn main() { var xs []*int\n_ = append(xs, nil) }",
        "fn main() { var xs [][]int\n_ = append(xs, nil) }",
        "fn append(x *int, y int) int { return y }\nfn main() { _ = append(nil, 1) }",
    ] {
        let ast = parse_file("append-control.hy", src).expect("valid syntax");
        let result = check_file(&ast);
        assert_eq!(
            result.verdict,
            Verdict::Accept,
            "{src}: {:?}",
            result.diagnostics
        );
        assert!(
            result.diagnostics.is_empty(),
            "{src}: {:?}",
            result.diagnostics
        );
    }
}
