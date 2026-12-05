//! A5 Go-escape check-site (`HYB-E3013`): a returned closure that calls a
//! closure parameter (a trampoline) must inherit the call-site argument's
//! captured origins. Without the seed, `trampoline(bump)` hides `bump`'s
//! write to `hits`, the checker accepts, and the built program races under
//! `go run -race`.
//!
//! This is the residual returned-closure shape that the associated/indirect
//! callee fix (#4393) still misses; the direct-literal and factory-capture
//! controls are pinned in `a5_assoc_indirect_4381.rs`.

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

#[test]
fn returned_trampoline_calling_closure_param_rejects_e3013() {
    assert_e3013(
        r#"
import "time"

fn trampoline(f fn()) fn() {
    return fn() { f() }
}

fn main() {
    hits := 0
    bump := fn() { hits++ }
    _ = time.after_func(time.milliseconds(10), trampoline(bump))
    time.sleep(time.milliseconds(100))
    hits++
}
"#,
    );
}

#[test]
fn named_returned_trampoline_calling_closure_param_rejects_e3013() {
    assert_e3013(
        r#"
import "time"

fn trampoline(f fn()) fn() {
    g := fn() { f() }
    return g
}

fn main() {
    hits := 0
    bump := fn() { hits++ }
    _ = time.after_func(time.milliseconds(10), trampoline(bump))
    time.sleep(time.milliseconds(100))
    hits++
}
"#,
    );
}

#[test]
fn alias_returned_trampoline_calling_closure_param_rejects_e3013() {
    assert_e3013(
        r#"
import "time"

fn trampoline(f fn()) fn() {
    g := fn() { f() }
    h := g
    return h
}

fn main() {
    hits := 0
    bump := fn() { hits++ }
    _ = time.after_func(time.milliseconds(10), trampoline(bump))
    time.sleep(time.milliseconds(100))
    hits++
}
"#,
    );
}

#[test]
fn inline_closure_control_still_rejects_e3013() {
    assert_e3013(
        r#"
import "time"

fn main() {
    hits := 0
    _ = time.after_func(time.milliseconds(10), fn() { hits++ })
    time.sleep(time.milliseconds(100))
    hits++
}
"#,
    );
}

#[test]
fn trampoline_with_fresh_local_param_accepts() {
    assert_clean(
        r#"
import "time"

fn trampoline(f fn()) fn() {
    return fn() { f() }
}

fn main() {
    _ = time.after_func(time.milliseconds(10), trampoline(fn() {
        x := 0
        x++
    }))
    time.sleep(time.milliseconds(100))
}
"#,
    );
}
