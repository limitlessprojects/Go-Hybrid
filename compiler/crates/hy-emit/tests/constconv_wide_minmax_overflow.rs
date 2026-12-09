use hy_emit::emit_go;
use hy_syntax::parse_file;

#[test]
fn constconv_min_max_opposite_sign_wide_diff_does_not_overflow() {
    // Difference |(1 << 510) + 1 - (-((1 << 510) + 1))| = 2^511 + 2 > i512::MAX.
    // Previously `v.checked_sub(acc)?.is_neg()` overflowed and returned None,
    // aborting constant folding.
    let src = r#"fn main() {
    a := u8(min((1 << 510) + 1, -((1 << 510) + 1)))
    b := u8(max((1 << 510) + 1, -((1 << 510) + 1)))
    c := i8(min(-((1 << 510) + 1), (1 << 510) + 1))
    fmt.println(a, b, c)
}
"#;
    let ast = parse_file("test.hy", src).expect("parses");
    let go = emit_go(&ast).expect("emits");
    assert!(go.contains("a := uint8(255)"), "expected u8(-((1<<510)+1)) == 255:\n{go}");
    assert!(go.contains("b := uint8(1)"), "expected u8((1<<510)+1) == 1:\n{go}");
    assert!(go.contains("c := int8(-1)"), "expected i8(-((1<<510)+1)) == -1:\n{go}");
}

#[test]
fn constconv_wideint_min_times_zero_folds_to_zero() {
    // WideInt::MIN = -2^511 = -(1 << 510) - (1 << 510).
    // Multiplying WideInt::MIN by 0 must return 0 rather than failing checked_neg().
    let src = r#"fn main() {
    a := u8((-(1 << 510) - (1 << 510)) * 0)
    b := u8(0 * (-(1 << 510) - (1 << 510)))
    fmt.println(a, b)
}
"#;
    let ast = parse_file("test.hy", src).expect("parses");
    let go = emit_go(&ast).expect("emits");
    assert!(go.contains("a := uint8(0)"), "expected WideInt::MIN * 0 == 0:\n{go}");
    assert!(go.contains("b := uint8(0)"), "expected 0 * WideInt::MIN == 0:\n{go}");
}
