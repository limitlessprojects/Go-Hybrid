//! Regression tests for #4670: raw string literals containing U+FEFF (BOM)
//! must not emit literal BOM bytes into Go source (which fails gofmt and go build).

use hy_emit::emit_go;
use hy_syntax::parse_file;

fn emit(src: &str) -> String {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|d| panic!("parse failed: {:?}", d));
    emit_go(&ast).unwrap_or_else(|e| panic!("emit failed: {:?}", e))
}

#[test]
fn raw_str_with_bom_emits_escaped_const_concat_4670() {
    let src = "const lead = `\u{feff}hello`\nconst only = `\u{feff}`\nfn main() {\n    mid := `a\u{feff}\u{feff}b`\n    plain := `clean`\n    fmt.println(lead, only, mid, plain)\n}\n";
    let go = emit(src);
    assert!(!go.contains('\u{feff}'), "emitted Go must contain no literal U+FEFF:\n{go}");
    assert!(go.contains(r#"("\ufeff" + `hello`)"#), "got:\n{go}");
    assert!(go.contains(r#""\ufeff""#), "got:\n{go}");
    assert!(go.contains(r#"(`a` + "\ufeff\ufeff" + `b`)"#), "got:\n{go}");
    assert!(go.contains("`clean`"), "got:\n{go}");
}
