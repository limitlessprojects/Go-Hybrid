//! Check-side evidence for #1769: a select receive-arm body that re-declares
//! the case binding at its top level must PASS hy-check with 0 diagnostics.
//!
//! The emit-side wrap (PR #1767) exists precisely because `hyb check` accepts
//! the program (arm scoping gives the arm body a fresh scope) while flat Go
//! would fail `no new variables on left side of :=`. Without a check-side
//! regression test, a future scope regression could silently flip the verdict
//! and the emitter's wrap would be guarding a shape check no longer accepts.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let f = parse_file("test.hy", src).expect("parse ok");
    check_file(&f)
}

#[test]
fn select_arm_top_level_redeclaration_is_accepted_with_zero_diagnostics() {
    // The issue's exact reproducer (sel1.hy from #1769): must ACCEPT.
    let src = "\
fn main() {
    ch := make(chan int, 1)
    ch <- 5
    select {
        v := <-ch: {
            v := v + 1
            fmt.println(v)
        }
        default: fmt.println(0)
    }
}
";
    let res = check(src);
    assert_eq!(res.verdict, Verdict::Accept, "diagnostics: {:?}", res.diagnostics);
    assert!(
        res.diagnostics.is_empty(),
        "the issue reported 0 diagnostics — none may appear, got: {:?}",
        res.diagnostics
    );
}

#[test]
fn select_arm_redeclaration_in_closure_also_accepted() {
    // Same shape inside a closure body: arm scoping must hold there too.
    let src = "\
fn run(ch chan int) {
    cb := fn() {
        select {
            v := <-ch: {
                v := v + 1
                fmt.println(v)
            }
            default: {}
        }
    }
    cb()
}
fn main() {}
";
    let res = check(src);
    assert_eq!(res.verdict, Verdict::Accept, "diagnostics: {:?}", res.diagnostics);
}

#[test]
fn select_arm_redeclaration_does_not_leak_the_binding_out_of_the_arm() {
    // The re-declared `v` shadows only inside the arm: the outer `v` (bound
    // by a PREVIOUS statement) stays typed/visible after the select —
    // an arm leak would either error here or silently retag the outer name.
    let src = "\
fn main() {
    ch := make(chan int, 1)
    ch <- 5
    v := 10
    select {
        v := <-ch: {
            v := v + 1
            fmt.println(v)
        }
        default: {}
    }
    fmt.println(v)
}
";
    let res = check(src);
    assert_eq!(res.verdict, Verdict::Accept, "diagnostics: {:?}", res.diagnostics);
}
