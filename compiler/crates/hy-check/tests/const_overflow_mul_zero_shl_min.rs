use hy_check::check_file;
use hy_syntax::parse_file;

fn check_codes(src: &str) -> Vec<String> {
    let ast = parse_file("test.hy", src).expect("parses");
    check_file(&ast).diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn mul_toobig_by_zero_folds_to_zero_without_false_overflow() {
    let src = r#"fn main() {
    var a u8 = (1 << 200) * 0
    var b u8 = 0 * (1 << 200)
    _ = a
    _ = b
}
"#;
    let codes = check_codes(src);
    assert!(
        !codes.iter().any(|c| c == "HYB-E6002"),
        "expected no HYB-E6002 for (1 << 200) * 0, got: {codes:?}"
    );
}

#[test]
fn shl_producing_i128_min_folds_accurately() {
    // (-1) << 127 == i128::MIN.
    // Shifting right by 120 yields -128 (valid i8); shifting right by 119 yields -256 (overflows i8).
    let ok_src = r#"fn main() {
    var ok i8 = ((-1) << 127) >> 120
    _ = ok
}
"#;
    let ok_codes = check_codes(ok_src);
    assert!(
        !ok_codes.iter().any(|c| c == "HYB-E6002"),
        "expected ((-1) << 127) >> 120 == -128 to fit in i8, got: {ok_codes:?}"
    );

    let err_src = r#"fn main() {
    var bad i8 = ((-1) << 127) >> 119
    _ = bad
}
"#;
    let err_codes = check_codes(err_src);
    assert!(
        err_codes.iter().any(|c| c == "HYB-E6002"),
        "expected ((-1) << 127) >> 119 == -256 to trigger HYB-E6002, got: {err_codes:?}"
    );
}
