//! slice_conversion_elem_kinds_2725.rs — issue #2725 (Row 13 BUILDABLE).
//!
//! A Go slice conversion requires the source and target slice element types to
//! be identical (`[]string([]int)` is `cannot convert ... to type []string`).
//! The named-conversion path (`conversion_kinds_conflict`) already enforced
//! this, but a slice-LITERAL conversion (`[]string(xs)`) reached a different
//! arm that only checked the operand was a slice, so cross-kind conversions
//! (`[]string([]int)`, `[]int([]float64)`, `[]bool([]int)`) passed `hyb check`
//! with 0 diagnostics and failed `go build`.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    check_file(&ast)
}

fn error_codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == hy_diag::Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn slice_conversions_with_mismatched_element_kinds_reject_e1002() {
    for (name, src) in [
        (
            "[]string([]int)",
            "fn main() {\n    s := []int{1, 2}\n    _ = []string(s)\n}\n",
        ),
        (
            "[]int([]float64)",
            "fn main() {\n    f := []float64{1.0}\n    _ = []int(f)\n}\n",
        ),
        (
            "[]bool([]int)",
            "fn main() {\n    s := []int{1}\n    _ = []bool(s)\n}\n",
        ),
        (
            "[]float64([]string)",
            "fn main() {\n    s := []string{\"a\"}\n    _ = []float64(s)\n}\n",
        ),
        (
            "[]int([]string) declared var (#1838)",
            "fn main() {\n    var s []string = []string{\"alpha\", \"beta\"}\n    var numbers = []int(s)\n    println(numbers[0])\n}\n",
        ),
        (
            "[]byte([]int) (#1838)",
            "fn main() {\n    s := []int{1, 2}\n    _ = []byte(s)\n}\n",
        ),
        (
            "[]rune([]int) (#1838)",
            "fn main() {\n    var s []int = []int{1}\n    _ = []rune(s)\n}\n",
        ),
        (
            "[]int([]int64) (#1838)",
            "fn main() {\n    s := []int64{1}\n    _ = []int(s)\n}\n",
        ),
        (
            "[]uint8([]int8) (#1838)",
            "fn main() {\n    s := []int8{1}\n    _ = []uint8(s)\n}\n",
        ),
        (
            "[]float64([]float32) (#1838)",
            "fn main() {\n    s := []float32{1.0}\n    _ = []float64(s)\n}\n",
        ),
        (
            "[][]int([][]int64) (#1838)",
            "fn main() {\n    var s [][]int64 = [][]int64{}\n    _ = [][]int(s)\n}\n",
        ),
        (
            "[][2]int([][2]int64) (#1838)",
            "fn main() {\n    var s [][2]int64 = [][2]int64{}\n    _ = [][2]int(s)\n}\n",
        ),
        (
            "[][3]int([][2]int) (#1838)",
            "fn main() {\n    var s [][2]int = [][2]int{}\n    _ = [][3]int(s)\n}\n",
        ),
        (
            "zero-value []int([]string) (#1838)",
            "fn main() {\n    var s []string\n    _ = []int(s)\n}\n",
        ),
        (
            "octal length vs different decimal length (#1838)",
            "fn main() {\n    var s [][010]int = [][010]int{}\n    _ = [][9]int(s)\n}\n",
        ),
        (
            "hex length vs different decimal length (#1838)",
            "fn main() {\n    var s [][0x8]int = [][0x8]int{}\n    _ = [][9]int(s)\n}\n",
        ),
        (
            "decimal source vs different octal target length (#1838)",
            "fn main() {\n    var s [][8]int = [][8]int{}\n    _ = [][011]int(s)\n}\n",
        ),
        (
            "equal octal lengths, different element type (#1838)",
            "fn main() {\n    var s [][010]int = [][010]int{}\n    _ = [][010]int64(s)\n}\n",
        ),
    ] {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "{name}");
        assert!(
            error_codes(&r).contains(&"HYB-E1002".to_string()),
            "{name}: {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn matching_and_unknown_element_kinds_stay_accepted() {
    for (name, src) in [
        (
            "[]int([]int)",
            "fn main() {\n    s := []int{1, 2}\n    _ = []int(s)\n}\n",
        ),
        (
            "[]byte(string)",
            "fn main() {\n    s := \"hi\"\n    _ = []byte(s)\n}\n",
        ),
        (
            "[]rune(string)",
            "fn main() {\n    s := \"hi\"\n    _ = []rune(s)\n}\n",
        ),
        (
            "[]float64([]float64)",
            "fn main() {\n    f := []float64{1.0}\n    _ = []float64(f)\n}\n",
        ),
        (
            "[]byte([]uint8)",
            "fn main() {\n    s := []uint8{1}\n    _ = []byte(s)\n}\n",
        ),
        (
            "[]rune([]int32)",
            "fn main() {\n    s := []int32{1}\n    _ = []rune(s)\n}\n",
        ),
        (
            "[]int64([]i64)",
            "fn main() {\n    s := []i64{1}\n    _ = []int64(s)\n}\n",
        ),
        (
            "[]float32([]f32)",
            "fn main() {\n    s := []f32{1.0}\n    _ = []float32(s)\n}\n",
        ),
        (
            "[][]int64([][]i64)",
            "fn main() {\n    var s [][]i64 = [][]i64{}\n    _ = [][]int64(s)\n}\n",
        ),
        (
            "zero-value []int([]int)",
            "fn main() {\n    var s []int\n    _ = []int(s)\n}\n",
        ),
        (
            "octal length equals decimal length (#1838)",
            "fn main() {\n    var s [][010]int = [][010]int{}\n    _ = [][8]int(s)\n}\n",
        ),
        (
            "hex length equals decimal length (#1838)",
            "fn main() {\n    var s [][0x8]int = [][0x8]int{}\n    _ = [][8]int(s)\n}\n",
        ),
        (
            "decimal length equals hex length (#1838)",
            "fn main() {\n    var s [][8]int = [][8]int{}\n    _ = [][0x8]int(s)\n}\n",
        ),
        (
            "same octal spelling on both sides (#1838)",
            "fn main() {\n    var s [][010]int = [][010]int{}\n    _ = [][010]int(s)\n}\n",
        ),
        (
            "binary length equals decimal length (#1838)",
            "fn main() {\n    var s [][0b1000]int = [][0b1000]int{}\n    _ = [][8]int(s)\n}\n",
        ),
        (
            "0o length equals decimal length (#1838)",
            "fn main() {\n    var s [][0o10]int = [][0o10]int{}\n    _ = [][8]int(s)\n}\n",
        ),
    ] {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Accept, "{name}: {:?}", r.diagnostics);
        assert!(error_codes(&r).is_empty(), "{name}: {:?}", r.diagnostics);
    }
}
