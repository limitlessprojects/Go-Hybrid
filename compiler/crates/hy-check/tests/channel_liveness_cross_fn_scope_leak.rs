//! Regression tests for cross-function and lexical-block scope leakage
//! in `hy_check::channel_liveness`.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check_src(src: &str) -> hy_check::CheckResult {
    let file = parse_file("test.hy", src).expect("source should parse");
    check_file(&file)
}

#[test]
fn accepts_worker_declared_after_caller_that_moves_same_cap_name() {
    let src = r#"
fn main() {
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    rx.drain()
}

fn worker(tx hy.send_cap[int]) {
    tx.send(42)
    tx.close()
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "moving `tx` in main must not poison `tx` in a later function: {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_later_fn_passing_non_cap_variable_with_same_name_to_task() {
    let src = r#"
fn producer() {
    tx, rx := hy.pipe[int]()
    tx.close()
    rx.drain()
}

fn consume(x int) {}

fn helper(tx int) {
    task consume(tx)
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "pipe cap `tx` in producer must not mark `tx` as a cap in helper: {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_sibling_blocks_reusing_pipe_names_after_move() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run() {
    {
        tx, rx := hy.pipe[int]()
        task worker(move tx)
        rx.drain()
    }
    {
        tx, rx := hy.pipe[int]()
        tx.send(1)
        tx.close()
        rx.drain()
    }
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "moving `tx` in first block must not leak into sibling block: {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_non_cap_variable_after_inner_pipe_block_exits() {
    let src = r#"
fn consume(x int) {}

fn run() {
    {
        tx, rx := hy.pipe[int]()
        tx.close()
        rx.drain()
    }
    tx := 7
    task consume(tx)
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "local pipe `tx` must not stay registered as a capability after its block exits: {:?}",
        res.diagnostics
    );
}

#[test]
fn still_rejects_outer_cap_use_after_move_inside_inner_block() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run() {
    tx, rx := hy.pipe[int]()
    {
        task worker(move tx)
    }
    tx.send(1)
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
        "expected HYB-E3001 when outer cap is moved in inner block and used after: {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_inner_shadowing_pipe_after_outer_pipe_moved() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run() {
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    {
        tx, rx := hy.pipe[int]()
        tx.send(1)
        tx.close()
        rx.drain()
    }
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "fresh inner `tx` shadowing a moved outer `tx` should be accepted: {:?}",
        res.diagnostics
    );
}
