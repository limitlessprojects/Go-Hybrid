use hy_emit::emit_go;
use hy_syntax::parse_file;

// Issue #5015: `struct_lit_field_decls` split generic type arguments on
// every comma, so `box[pair[int, string]]` fragmented and every field lost
// its expected type (`xs: [1, 2]` emitted as `[]int` for a `[]int64`
// field).
#[test]
fn nested_generic_args_keep_expected_field_types() {
    let src = "\
struct pair[a, b] {
    first a
    second b
}

struct box[t] {
    item t
    xs []int64
}

fn main() {
    v := box[pair[int, string]]{item: pair[int, string]{first: 1, second: \"ok\"}, xs: [1, 2]}
    _ = v
}
";
    let go_src = emit_go(&parse_file("test.hy", src).expect("parse")).expect("emit");
    assert!(
        go_src.contains("xs: []int64{1, 2}"),
        "expected field type []int64 preserved through nested generic args:\n{go_src}"
    );
    assert!(
        !go_src.contains("xs: []int{"),
        "untyped []int must not be emitted for a []int64 field:\n{go_src}"
    );
}
