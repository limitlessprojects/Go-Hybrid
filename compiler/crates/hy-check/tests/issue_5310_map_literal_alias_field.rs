//! Falsifier follow-up for #5310: the same hole through the *alias* spelling
//! of a named map type.
//!
//! Hybrid's parser accepts only `type m = map[K]V` (an alias, not a defined
//! type), so every named map type reaches this checker arm with the surface
//! name `m`. The #5310 fix compared two concrete `map[...]` spellings and
//! deliberately skipped the named spelling; that carve-out leaves
//! `map[string]byte` assignable to a field declared `mymap = map[string]int`,
//! which `go build` refuses. The fix resolves the alias before comparing.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn analyze(src: &str) -> hy_check::CheckResult {
    check_file(&parse_file("t.hy", src).expect("snippet parses"))
}

#[test]
fn alias_field_value_type_mismatch_rejects() {
    let r = analyze(
        r#"type mymap = map[string]int

struct holder {
    m mymap
}

fn main() {
    h := holder{m: map[string]byte{"a": 1}}
    _ = h
}
"#,
    );
    assert_eq!(
        r.verdict,
        Verdict::Reject,
        "expected Reject, got {:?}",
        r.diagnostics
    );
    assert!(r.diagnostics.iter().any(|d| d.code == "HYB-E1002"));
}

#[test]
fn alias_field_numeric_width_mismatches_reject() {
    for (name, value) in [
        ("uint8", "map[string]uint8"),
        ("int64", "map[string]int64"),
        ("int32", "map[string]int32"),
        ("uint64", "map[string]uint64"),
    ] {
        let src = format!(
            r#"type mymap = map[string]int

struct holder {{
    m mymap
}}

fn main() {{
    h := holder{{m: {value}{{"a": 1}}}}
    _ = h
}}
"#,
        );
        let r = analyze(&src);
        assert_eq!(
            r.verdict,
            Verdict::Reject,
            "expected Reject for {name}, got {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn alias_field_identical_spelling_accepts() {
    let r = analyze(
        r#"type mymap = map[string]int

struct holder {
    m mymap
}

fn main() {
    h := holder{m: map[string]int{"a": 1}}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn alias_field_same_alias_variable_accepts() {
    let r = analyze(
        r#"type mymap = map[string]int

struct holder {
    m mymap
}

fn main() {
    var v mymap = map[string]int{"a": 1}
    h := holder{m: v}
    _ = h
}
"#,
    );
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn alias_field_key_and_family_mismatches_reject() {
    let key = analyze(
        r#"type mymap = map[string]int

struct holder {
    m mymap
}

fn main() {
    h := holder{m: map[int]int{1: 1}}
    _ = h
}
"#,
    );
    assert_eq!(key.verdict, Verdict::Reject, "{:?}", key.diagnostics);

    let family = analyze(
        r#"type mymap = map[string]int

struct holder {
    m mymap
}

fn main() {
    h := holder{m: map[string]bool{"a": true}}
    _ = h
}
"#,
    );
    assert_eq!(family.verdict, Verdict::Reject, "{:?}", family.diagnostics);
}
