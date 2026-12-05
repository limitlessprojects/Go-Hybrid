//! A5 Go-escape check-site (`HYB-E3013`): a returned closure reached through
//! a projection of a container literal/local (`[]fn(){...}[0]`, `m["x"]`,
//! `b.g`) must inherit the call-site argument's captured origins just like a
//! direct or named returned closure. Without the projection-aware seed,
//! `trampoline(bump)` hides `bump`'s write to `hits`, the checker accepts, and
//! the built program races under `go run -race` (#5158).

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_e3013(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?} for:\n{src}",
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

fn main_with_foreign_sink(body: &str) -> String {
    format!(
        r#"
import "time"

{body}

fn main() {{
    hits := 0
    bump := fn() {{ hits++ }}
    _ = time.after_func(time.milliseconds(10), trampoline(bump))
    time.sleep(time.milliseconds(100))
    hits++
}}
"#
    )
}

#[test]
fn slice_literal_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"fn trampoline(f fn()) fn() {
    return []fn(){fn() { f() }}[0]
}"#,
    ));
}

#[test]
fn map_literal_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"fn trampoline(f fn()) fn() {
    return map[string]fn(){"x": fn() { f() }}["x"]
}"#,
    ));
}

#[test]
fn slice_variable_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"fn trampoline(f fn()) fn() {
    fs := []fn(){fn() { f() }}
    return fs[0]
}"#,
    ));
}

#[test]
fn map_variable_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"fn trampoline(f fn()) fn() {
    fs := map[string]fn(){"x": fn() { f() }}
    return fs["x"]
}"#,
    ));
}

#[test]
fn struct_field_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"struct box { g fn() }

fn trampoline(f fn()) fn() {
    b := box{g: fn() { f() }}
    return b.g
}"#,
    ));
}

#[test]
fn nested_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"fn trampoline(f fn()) fn() {
    return []map[string]fn(){map[string]fn(){"x": fn() { f() }}}[0]["x"]
}"#,
    ));
}

#[test]
fn pointer_struct_field_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"struct box { g fn() }

fn trampoline(f fn()) fn() {
    b := &box{g: fn() { f() }}
    return b.g
}"#,
    ));
}

#[test]
fn reslice_projection_rejects_e3013() {
    assert_e3013(&main_with_foreign_sink(
        r#"fn trampoline(f fn()) fn() {
    fs := []fn(){fn() { f() }}
    return fs[:][0]
}"#,
    ));
}

#[test]
fn projected_closure_called_in_language_accepts() {
    assert_clean(
        r#"
fn trampoline(f fn()) fn() {
    return []fn(){fn() { f() }}[0]
}

fn main() {
    hits := 0
    bump := fn() { hits++ }
    g := trampoline(bump)
    g()
    hits++
}
"#,
    );
}

#[test]
fn projected_read_only_closure_accepts() {
    assert_clean(
        r#"
import "time"

fn trampoline() fn() {
    return []fn(){fn() { println("ok") }}[0]
}

fn main() {
    _ = time.after_func(time.milliseconds(10), trampoline())
    time.sleep(time.milliseconds(100))
}
"#,
    );
}

#[test]
fn pointer_struct_read_only_projection_accepts() {
    assert_clean(
        r#"
import "time"

struct box { g fn() }

fn trampoline() fn() {
    b := &box{g: fn() { println("ok") }}
    return b.g
}

fn main() {
    _ = time.after_func(time.milliseconds(10), trampoline())
    time.sleep(time.milliseconds(100))
}
"#,
    );
}

#[test]
fn projected_closure_under_managed_accepts() {
    assert_clean(
        r#"
import "time"

fn trampoline(f fn()) fn() {
    return []fn(){fn() { f() }}[0]
}

fn main() {
    hits := 0
    bump := fn() { hits++ }
    managed("interop test", "interop") {
        _ = time.after_func(time.milliseconds(10), trampoline(bump))
    }
    time.sleep(time.milliseconds(100))
    hits++
}
"#,
    );
}
