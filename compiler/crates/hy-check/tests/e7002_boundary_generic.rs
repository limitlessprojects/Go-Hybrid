//! SPEC-LANGUAGE §4 G4 / HYB-E7002: a free type parameter may not cross the
//! Rust boundary. Boundary descriptors are per-signature and unparameterized,
//! so `serde_json.to_string_pretty(v)` with `v t` was accepted by `hyb check`
//! and then failed `go build` (`cannot use v (variable of type t) as
//! jsonbinding.Value`). The checker now rejects it at the call site.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_e7002(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E7002"),
        "expected HYB-E7002, got {:?} for:\n{src}",
        r.diagnostics
    );
}

fn assert_clean(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "unexpected {:?}: {:?} for:\n{src}",
        r.verdict,
        r.diagnostics
    );
}

#[test]
fn generic_type_param_to_boundary_rejects_e7002() {
    assert_e7002(
        r#"
import "rust/serde_json"

fn render[t](v t) (string, error) {
    s, err := serde_json.to_string_pretty(v)
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn generic_map_type_param_to_boundary_rejects_e7002() {
    assert_e7002(
        r#"
import "rust/serde_json"

fn render[k comparable, v any](m map[k]v) (string, error) {
    s, err := serde_json.to_string_pretty(m)
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn generic_slice_type_param_to_boundary_rejects_e7002() {
    assert_e7002(
        r#"
import "rust/serde_json"

fn render[t](xs []t) (string, error) {
    s, err := serde_json.to_string_pretty(xs)
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn slice_index_type_param_to_boundary_rejects_e7002() {
    assert_e7002(
        r#"
import "rust/serde_json"

fn render[t](v t) (string, error) {
    xs := []t{v}
    s, err := serde_json.to_string_pretty(xs[0])
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn map_index_type_param_to_boundary_rejects_e7002() {
    assert_e7002(
        r#"
import "rust/serde_json"

fn render[t](v t) (string, error) {
    m := map[string]t{"x": v}
    s, err := serde_json.to_string_pretty(m["x"])
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn generic_call_result_to_boundary_rejects_e7002() {
    assert_e7002(
        r#"
import "rust/serde_json"

fn id[t](v t) t {
    return v
}

fn render[t](v t) (string, error) {
    s, err := serde_json.to_string_pretty(id(v))
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn generic_call_with_concrete_result_accepts() {
    assert_clean(
        r#"
import "rust/serde_json"

fn wrap[t](v t) serde_json.value {
    _ = v
    return serde_json.new_object()
}

fn render[t](v t) (string, error) {
    s, err := serde_json.to_string_pretty(wrap(v))
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn concrete_boundary_call_accepts() {
    assert_clean(
        r#"
import "rust/serde_json"

fn render(v serde_json.value) (string, error) {
    s, err := serde_json.to_string_pretty(v)
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}

#[test]
fn generic_fn_without_boundary_accepts() {
    assert_clean(
        r#"
fn id[t](v t) t {
    return v
}
"#,
    );
}

#[test]
fn generic_go_stdlib_call_accepts() {
    assert_clean(
        r#"
import "fmt"

fn show[t](v t) {
    fmt.println(v)
}
"#,
    );
}

#[test]
fn generic_fn_with_concrete_boundary_arg_accepts() {
    assert_clean(
        r#"
import "rust/serde_json"

fn empty_json[t](v t) (string, error) {
    _ = v
    s, err := serde_json.to_string_pretty(serde_json.new_object())
    if err != nil {
        return "", err
    }
    return s, nil
}
"#,
    );
}
