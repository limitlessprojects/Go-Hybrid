use hy_syntax::lex;

#[test]
fn eof_inside_interpolation_reports_both_interp_and_enclosing_string() {
    let diags = lex("eof_interp.hy", "\"hello {x").expect_err("expected lex errors");
    let msgs: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    assert!(
        msgs.iter().any(|m| m.contains("unterminated interpolation")),
        "expected unterminated interpolation diagnostic, got: {msgs:?}"
    );
    assert!(
        msgs.iter().any(|m| m.contains("unterminated string literal")),
        "expected unterminated string literal diagnostic for enclosing string, got: {msgs:?}"
    );
}

#[test]
fn eof_inside_nested_interpolation_drains_all_open_frames() {
    let diags = lex("eof_nested_interp.hy", "\"outer {\"inner {x").expect_err("expected lex errors");
    let interp_count = diags
        .iter()
        .filter(|d| d.message.contains("unterminated interpolation"))
        .count();
    let str_count = diags
        .iter()
        .filter(|d| d.message.contains("unterminated string literal"))
        .count();
    assert_eq!(
        interp_count, 2,
        "expected 2 unterminated interpolation diagnostics, got: {diags:#?}"
    );
    assert_eq!(
        str_count, 2,
        "expected 2 unterminated string literal diagnostics, got: {diags:#?}"
    );
}
