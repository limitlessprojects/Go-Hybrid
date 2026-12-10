//! Issues #1566 / #3252: recursive value types (direct, mutual, `[N]T`,
//! generic instantiation, `option[T]`, and recursive `type` aliases) must be
//! rejected with `HYB-E1002`, while pointer/slice/map/chan indirections stay accepted.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src).expect("test snippet must parse");
    check_file(&ast)
}

fn assert_rejects_recursive(src: &str) {
    let result = check(src);
    assert_eq!(result.verdict, Verdict::Reject, "src:\n{src}");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.code == "HYB-E1002"),
        "expected HYB-E1002, got {:?}",
        result.diagnostics
    );
}

fn assert_accepts(src: &str) {
    let result = check(src);
    assert_eq!(
        result.verdict,
        Verdict::Accept,
        "legal recursive indirection must accept: {:?}",
        result.diagnostics
    );
}

#[test]
fn rejects_direct_and_mutual_struct_value_cycles() {
    assert_rejects_recursive(
        r#"
struct node {
    next node
}
fn main() {
    var n node
    _ = n
}
"#,
    );
    assert_rejects_recursive(
        r#"
struct a {
    b b
}
struct b {
    a a
}
fn main() {
    var x a
    _ = x
}
"#,
    );
}

#[test]
fn rejects_generic_instantiation_value_cycle() {
    assert_rejects_recursive(
        r#"
struct box[t] {
    v t
}
struct node {
    b box[node]
}
fn main() {
    var n node
    _ = n
}
"#,
    );
}

#[test]
fn rejects_option_value_cycle() {
    assert_rejects_recursive(
        r#"
struct node {
    o option[node]
}
fn main() {
    var n node
    _ = n
}
"#,
    );
}

#[test]
fn rejects_recursive_type_alias() {
    assert_rejects_recursive(
        r#"
type bad = [3]bad
fn main() {
    var b bad
    _ = b
}
"#,
    );
    assert_rejects_recursive(
        r#"
type bad = []bad
fn main() {
    var b bad
    _ = b
}
"#,
    );
}

#[test]
fn accepts_slice_map_chan_and_generic_slice_indirections() {
    assert_accepts(
        r#"
struct box_slice[t] {
    xs []t
}
struct node {
    xs []node
    mp map[string]node
    ch chan node
    bs box_slice[node]
}
fn main() {
    var n node
    _ = n
}
"#,
    );
}
