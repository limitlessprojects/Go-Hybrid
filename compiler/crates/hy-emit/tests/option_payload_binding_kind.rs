//! Regression tests for option[map/set/chan] payload BindingKind preservation
//! across `match`, `.unwrap()`, and `.or()` (separate from #4458/#4466
//! receive provenance).

use hy_emit::emit_go;
use hy_syntax::parse_file;

fn emit(src: &str) -> String {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|d| panic!("parse failed: {:?}", d));
    emit_go(&ast).unwrap_or_else(|e| panic!("emit failed: {:?}", e))
}

#[test]
fn match_and_unwrap_preserve_map_set_binding_kinds() {
    let src = r#"fn get_map() option[map[string]int] {
    return some(map[string]int{"k": 1})
}
fn get_set() option[set[string]] {
    return some(set[string]{})
}
fn main() {
    match get_map() {
        some(m) => {
            for key in m {
                fmt.println(key)
            }
        }
        none => {}
    }
    s := get_set().unwrap()
    _ = len(s)
}
"#;
    let go = emit(src);
    assert!(go.contains("for key := range m {"), "expected single-var map range:\n{go}");
    assert!(go.contains("s.len()"), "expected set len() lowering:\n{go}");
}
