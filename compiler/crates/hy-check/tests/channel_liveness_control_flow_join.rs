//! Regression tests for SPSC channel liveness control-flow joins and early returns.
//!
//! Previously, `ChannelLivenessChecker` mutated pipe states in-place across `if`,
//! `match`, and `select` branches without joining states, and ignored early `return`
//! statements. That allowed accepted-but-unsound programs where a linear `send_cap`
//! or `recv_cap` was only closed/drained/moved on one branch or leaked on an early return.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check_src(src: &str) -> hy_check::CheckResult {
    let f = parse_file("test.hy", src).expect("parse failed");
    check_file(&f)
}

#[test]
fn rejects_if_without_else_only_closing_and_draining_in_then() {
    let src = r#"
fn run(flag bool) {
    tx, rx := hy.pipe[int]()
    if flag {
        tx.close()
        rx.drain()
    }
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E4004"),
        "expected HYB-E4004 when tx.close() only runs on then branch: {:?}",
        res.diagnostics
    );
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E4005"),
        "expected HYB-E4005 when rx.drain() only runs on then branch: {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_if_else_where_only_one_branch_terminates_caps() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run(flag bool) {
    tx, rx := hy.pipe[int]()
    if flag {
        task worker(move tx)
        rx.drain()
    } else {
        rx.drain()
    }
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E4004"),
        "expected HYB-E4004 when tx is only moved on then branch: {:?}",
        res.diagnostics
    );
    assert!(
        !res.diagnostics.iter().any(|d| d.code == "HYB-E4005"),
        "rx is drained on both branches and should not emit HYB-E4005: {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_if_else_when_both_branches_terminate_caps() {
    let src = r#"
fn run(flag bool) {
    tx, rx := hy.pipe[int]()
    if flag {
        tx.send(1)
        tx.close()
        rx.drain()
    } else {
        tx.send(2)
        tx.close()
        rx.drain()
    }
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "both branches close tx and drain rx: {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_early_return_before_close_and_drain() {
    let src = r#"
fn run(early bool) {
    tx, rx := hy.pipe[int]()
    if early {
        return
    }
    tx.close()
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E4004"),
        "expected HYB-E4004 on early return before tx.close(): {:?}",
        res.diagnostics
    );
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E4005"),
        "expected HYB-E4005 on early return before rx.drain(): {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_early_return_after_closing_and_draining() {
    let src = r#"
fn run(early bool) {
    tx, rx := hy.pipe[int]()
    if early {
        tx.close()
        rx.drain()
        return
    }
    tx.send(1)
    tx.close()
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "early return closed and drained before returning: {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_select_when_one_arm_omits_drain() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.send(1)
    tx.close()
}

fn main() {
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    select {
        <-rx => {
            rx.drain()
        }
        default => {
        }
    }
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E4005"),
        "expected HYB-E4005 when default select arm does not drain rx: {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_use_after_conditional_move_in_if() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run(flag bool) {
    tx, rx := hy.pipe[int]()
    if flag {
        task worker(move tx)
    }
    tx.send(1)
    tx.close()
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
        "expected HYB-E3001 for use after may-move in if branch: {:?}",
        res.diagnostics
    );
}
