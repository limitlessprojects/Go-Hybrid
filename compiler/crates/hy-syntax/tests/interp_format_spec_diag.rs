//! SPEC-LANGUAGE.md T4: verb-controlled interpolation (`{x:.3}`-style) is
//! [TBD] post-MVP. A `:` after the embedded expression used to report the
//! generic "expected '}' closing interpolation, found `:`", which does not
//! tell the author that format specifiers are unsupported or what to use.
//! The parser now names the feature and points at `fmt.printf`.

use hy_syntax::parse_file;

fn err_text(src: &str) -> String {
    match parse_file("t.hy", src) {
        Ok(_) => panic!("expected a parse error for {src:?}"),
        Err(e) => format!("{e:?}"),
    }
}

#[test]
fn format_spec_in_interpolation_names_the_feature() {
    for spec in [":.3", ":x", ":5", ":>8"] {
        let src = format!("fn main() {{\n    n := 7\n    fmt.println(\"{{n{spec}}}\")\n}}\n");
        let msg = err_text(&src);
        assert!(
            msg.contains("format specifiers in interpolation"),
            "{spec}: {msg}"
        );
        assert!(msg.contains("fmt.printf"), "{spec}: {msg}");
        assert!(msg.contains("T4"), "{spec}: {msg}");
    }
}

#[test]
fn colons_inside_the_embedded_expression_still_parse() {
    let src = "fn main() {\n    fmt.println(\"{map[int]int{1: 2}[1]}\")\n}\n";
    parse_file("t.hy", src).expect("map literal with `:` inside interpolation must parse");
}

#[test]
fn unclosed_interpolation_keeps_the_generic_message() {
    let msg = err_text("fn main() {\n    n := 7\n    fmt.println(\"{n n}\")\n}\n");
    assert!(msg.contains("closing interpolation"), "{msg}");
    assert!(!msg.contains("format specifiers"), "{msg}");
}
