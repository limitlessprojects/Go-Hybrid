use hy_emit::emit_go;
use hy_syntax::parse_file;

fn emit(src: &str) -> String {
    let file = parse_file("t.hy", src).expect("parse");
    emit_go(&file).expect("emit")
}

/// Calls or receives in the exclusive upper bound force the bound to be
/// hoisted. That hoist used to land *before* the lower bound was evaluated,
/// so `hi` ran before `lo` — the exact reversal reported in #5098. `lo` and
/// `hi` must keep left-to-right (source) order on every hoisted path.
#[test]
fn hoisted_hi_does_not_overtake_lo_5098() {
    let go = emit(
        r#"package main

struct ctr {
    n int
}

fn (c *ctr) lo() int {
    fmt.print("lo ")
    return 0
}

fn (c *ctr) hi() int {
    fmt.print("hi ")
    c.n = 1
    return 2
}

fn main() {
    c := ctr{n: 0}
    for i in c.lo()..c.hi() {
        fmt.print(i, " ")
    }
    fmt.println()
}
"#,
    );

    let lo_pos = go.find("c.lo()").expect("lower bound is evaluated");
    let hi_pos = go.find("c.hi()").expect("upper bound is evaluated");
    assert!(
        lo_pos < hi_pos,
        "lower bound must be evaluated before the upper bound, got:\n{}",
        go
    );

    // Both bounds are hoisted exactly once: the loop head must reference the
    // temporaries, never re-invoke the calls.
    assert_eq!(
        go.matches("c.lo()").count(),
        1,
        "lower bound must be evaluated once, got:\n{}",
        go
    );
    assert_eq!(
        go.matches("c.hi()").count(),
        1,
        "upper bound must be evaluated once, got:\n{}",
        go
    );
}

/// The same reversal reached a second way: a plain variable lower bound that
/// the body reassigns is read *after* the hoisted upper bound ran. The loop
/// must still not start from the post-side-effect value, i.e. `lo` is
/// captured before `hi`.
#[test]
fn hoisted_hi_keeps_plain_lo_before_it_5098() {
    let go = emit(
        r#"package main

fn hi() int {
    return 2
}

fn main() {
    lo := 0
    for i in lo..hi() {
        fmt.print(i)
        lo = 1
    }
}
"#,
    );

    let lo_pos = go.find("hyLo").expect("lower bound is captured into a temp");
    // Match the *call*, not the `func hi() int {` definition earlier in the file.
    let hi_pos = go.find(":= hi()").expect("upper bound is evaluated");
    assert!(
        lo_pos < hi_pos,
        "lower bound must be captured before the hoisted upper bound, got:\n{}",
        go
    );
}
