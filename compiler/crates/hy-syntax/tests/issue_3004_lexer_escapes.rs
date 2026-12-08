//! Regression tests for issue #3004 — lexer escape and trivia bugs.
//!
//! - Truncated `\xNN` / `\uNNNN` / `\UNNNNNNNN` escapes used to consume the
//!   closing quote and cascade into `unterminated string literal` errors.
//! - Unknown one-character escapes (`"\z"`) bumped the closing quote as text.
//! - A rune literal that ended at EOF mid-escape was accepted with 0 diagnostics.
//! - Go-compatible four-digit `\uNNNN` rune escapes were rejected.
//! - U+FEFF (UTF-8 BOM) was not trivia, so a leading/inline BOM failed with
//!   `HYB-E0002: unexpected character`.

use hy_diag::Diagnostic;
use hy_syntax::{Tok, lex};

fn lex_errs(src: &str) -> Vec<Diagnostic> {
    match lex("test.hy", src) {
        Ok(toks) => panic!("expected lex failure for {src:?}, got tokens: {toks:?}"),
        Err(diags) => diags,
    }
}

fn lex_ok(src: &str) -> Vec<Tok> {
    lex("test.hy", src)
        .unwrap_or_else(|diags| panic!("expected successful lex for {src:?}, got {diags:?}"))
        .into_iter()
        .map(|t| t.tok)
        .collect()
}

fn has(diags: &[Diagnostic], needle: &str) -> bool {
    diags.iter().any(|d| d.message.contains(needle))
}

#[test]
fn truncated_string_hex_escape_keeps_the_closing_quote() {
    // `\x4` then `"`: the old scanner bumped the quote while probing for the
    // second hex digit and then bumped again, eating whatever followed.
    let errs = lex_errs(r#"fn main() { s := "\x4" }"#);
    assert!(has(&errs, "malformed \\x escape"), "{errs:?}");
    assert!(
        !has(&errs, "unterminated string literal"),
        "truncated escape must not desynchronize the string: {errs:?}"
    );
}

#[test]
fn unknown_string_escape_keeps_the_closing_quote() {
    let errs = lex_errs(r#"fn main() { s := "\z" }"#);
    assert!(has(&errs, "unknown escape sequence"), "{errs:?}");
    assert!(!has(&errs, "unterminated string literal"), "{errs:?}");
}

#[test]
fn truncated_rune_hex_escape_is_diagnosed_not_accepted() {
    let errs = lex_errs(r#"fn main() { c := '\x4' }"#);
    assert!(has(&errs, "malformed \\x escape"), "{errs:?}");
}

#[test]
fn rune_ended_at_eof_mid_escape_is_an_unterminated_literal() {
    for src in [r"fn main() { c := '\", r"fn main() { c := '\x", r"fn main() { c := '\u00"] {
        let errs = lex_errs(src);
        assert!(
            has(&errs, "unterminated char literal"),
            "expected unterminated char literal diagnostic for {src:?}: {errs:?}"
        );
    }
}

#[test]
fn four_digit_rune_u_escapes_lex_to_their_scalar() {
    let toks = lex_ok(r#"fn main() { a := '\u0041' b := '\u00e9' c := '\u4e2d' }"#);
    assert!(toks.contains(&Tok::CharLit('A')), "{toks:?}");
    assert!(toks.contains(&Tok::CharLit('\u{e9}')), "{toks:?}");
    assert!(toks.contains(&Tok::CharLit('\u{4e2d}')), "{toks:?}");
}

#[test]
fn brace_rune_escape_still_wins_when_a_brace_follows() {
    let toks = lex_ok(r#"fn main() { c := '\u{1F600}' }"#);
    assert!(toks.contains(&Tok::CharLit('\u{1F600}')), "{toks:?}");
}

#[test]
fn truncated_string_u_escape_keeps_the_closing_quote() {
    let errs = lex_errs(r#"fn main() { s := "\u004" }"#);
    assert!(has(&errs, "malformed \\u escape"), "{errs:?}");
    assert!(!has(&errs, "unterminated string literal"), "{errs:?}");
}

#[test]
fn leading_and_inline_bom_are_trivia() {
    // Leading BOM: the classic Windows "UTF-8 with BOM" save.
    let leading = "\u{feff}fn main() { x := 1 }\n";
    assert!(!lex_ok(leading).is_empty());

    // Inline BOM between tokens, including before a contextual `map [K]V`.
    let inline = "fn main() {\u{feff}x := 1\u{feff}m := map\u{feff}[string]int{} }\n";
    assert!(!lex_ok(inline).is_empty());
}
