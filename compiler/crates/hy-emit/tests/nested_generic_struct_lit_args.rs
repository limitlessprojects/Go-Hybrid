use hy_emit::emit_go;
use hy_syntax::parse_file;

#[test]
fn nested_generic_struct_lit_preserves_expected_field_types() {
    let src = r#"
struct pair[a, b] {
    first a
    second b
}

struct box[t] {
    item t
    xs []int64
}

fn main() {
    v := box[pair[int, string]]{item: pair[int, string]{first: 1, second: "ok"}, xs: [1, 2]}
    _ = v
}
"#;
    let file = parse_file("nested_generic.hy", src).expect("parse");
    let go = emit_go(&file).expect("emit");
    assert!(
        go.contains("xs: []int64{1, 2}"),
        "expected xs: []int64{{1, 2}} in emitted Go, got:\n{go}"
    );
}

#[test]
fn multi_arg_nested_generic_struct_lit_preserves_field_types() {
    let src = r#"
struct pair[a, b] {
    first a
    second b
}

struct bundle[a, b] {
    left a
    right b
    nums []u32
}

fn main() {
    v := bundle[pair[int, string], pair[bool, int]]{
        left: pair[int, string]{first: 1, second: "a"},
        right: pair[bool, int]{first: true, second: 2},
        nums: [10, 20],
    }
    _ = v
}
"#;
    let file = parse_file("multi_nested.hy", src).expect("parse");
    let go = emit_go(&file).expect("emit");
    assert!(
        go.contains("nums: []uint32{10, 20}"),
        "expected nums: []uint32{{10, 20}} in emitted Go, got:\n{go}"
    );
}

#[test]
fn deeply_nested_generic_struct_lit_preserves_field_types() {
    let src = r#"
struct pair[a, b] {
    first a
    second b
}

struct box[t] {
    item t
    xs []i64
}

fn main() {
    v := box[pair[pair[int, string], bool]]{
        item: pair[pair[int, string], bool]{
            first: pair[int, string]{first: 1, second: "deep"},
            second: true,
        },
        xs: [3, 4],
    }
    _ = v
}
"#;
    let file = parse_file("deeply_nested.hy", src).expect("parse");
    let go = emit_go(&file).expect("emit");
    assert!(
        go.contains("xs: []int64{3, 4}"),
        "expected xs: []int64{{3, 4}} in emitted Go, got:\n{go}"
    );
}

#[test]
fn generic_struct_lit_substitutes_nested_parameterized_field_types() {
    let src = r#"
struct pair[a, b] {
    first a
    second b
}

struct wrapper[t] {
    items []pair[t, string]
}

fn main() {
    v := wrapper[i64]{items: [{first: 1, second: "ok"}]}
    _ = v
}
"#;
    let file = parse_file("nested_subst.hy", src).expect("parse");
    let go = emit_go(&file).expect("emit");
    assert!(
        go.contains("[]pair[int64, string]{pair[int64, string]{first: 1, second: \"ok\"}}")
            || go.contains("[]pair[int64, string]{{first: 1, second: \"ok\"}}"),
        "expected substituted pair[int64, string] slice in emitted Go, got:\n{go}"
    );
    assert!(
        !go.contains("pair[t, string]{"),
        "must not leak unsubstituted type param `t` in emitted Go:\n{go}"
    );
}
