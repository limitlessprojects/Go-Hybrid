//! Regression tests for issue #5310: a struct-literal field whose value is a
//! map literal of a different concrete key/value type was accepted and
//! emitted verbatim, then `go build` refused it (`cannot use
//! map[string]byte{鈥 as map[string]int value in struct literal`).
//!
//! The fix types `Expr::MapLit` as `map[K]V` and compares two literal map
//! spellings; a named map type stays fail-open (an unnamed type is assignable
//! to a named one). These tests pin both directions: the reject cases are the
//! BUILDABLE guarantee (GUARANTEES.md row 13), and the accept cases are the
//! legal assignability forms that must not regress.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn analyze(tag: &str, src: &str) -> hy_check::CheckResult {
    check_file(&parse_file("t.hy", src).expect("snippet parses"))
}

#[test]
fn map_literal_value_type_mismatch_rejects() {
    let r = analyze(
        "value-type",
        r#"struct holder {
    m map[string]int
}

fn main() {
    h := holder{m: map[string]byte{"a": 1}}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject:\n{}", r.diagnostics.len());
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
        "expected HYB-E1002, got {:?}",
        r.diagnostics
    );
}

#[test]
fn map_literal_key_type_mismatch_rejects() {
    let r = analyze(
        "key-type",
        r#"struct holder {
    m map[string]int
}

fn main() {
    h := holder{m: map[int]int{1: 2}}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject:\n{}", r.diagnostics.len());
    assert!(r.diagnostics.iter().any(|d| d.code == "HYB-E1002"));
}

#[test]
fn map_literal_exact_type_still_accepts() {
    let r = analyze(
        "exact",
        r#"struct holder {
    m map[string]int
}

fn main() {
    h := holder{m: map[string]int{"a": 1}}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}

#[test]
fn map_variable_of_the_field_type_still_accepts() {
    let r = analyze(
        "variable",
        r#"struct holder {
    m map[string]int
}

fn main() {
    lit := map[string]int{"a": 1}
    h := holder{m: lit}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}

#[test]
fn named_map_type_field_accepts_unnamed_map_literal() {
    // Go assignability: identical underlying types, at least one side is not a
    // named type 鈥?`map[string]int` is assignable to `mint`.
    let r = analyze(
        "named",
        r#"type mint = map[string]int
struct holder {
    m mint
}

fn main() {
    h := holder{m: map[string]int{"a": 1}}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}

#[test]
fn generic_map_field_instantiated_accepts() {
    let r = analyze(
        "generic",
        r#"struct box[t] {
    m map[string]t
}

fn main() {
    b := box[int]{m: map[string]int{"a": 1}}
    _ = b
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {:?}", r.diagnostics);
}
