//! Regression tests for parenthesized task-arg bypasses and unwalked Expr/Place forms
//! in `hy_check::channel_liveness`.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check_src(src: &str) -> hy_check::CheckResult {
    let file = parse_file("test.hy", src).expect("source should parse");
    check_file(&file)
}

#[test]
fn rejects_parenthesized_unmoved_cap_in_task_arg() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run() {
    tx, rx := hy.pipe[int]()
    task worker((tx))
    tx.close()
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E3002"),
        "expected HYB-E3002 for parenthesized unmoved capture ((tx)): {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_parenthesized_addr_of_cap_in_task_arg() {
    let src = r#"
fn worker(tx *hy.send_cap[int]) {}

fn run() {
    tx, rx := hy.pipe[int]()
    task worker((&tx))
    tx.close()
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E3002"),
        "expected HYB-E3002 for parenthesized reference capture ((&tx)): {:?}",
        res.diagnostics
    );
}

#[test]
fn accepts_parenthesized_move_cap_in_task_arg() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.send(1)
    tx.close()
}

fn run() {
    tx, rx := hy.pipe[int]()
    task worker((move tx))
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "parenthesized move should transfer capability cleanly: {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_moved_cap_in_addr_of_expr() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run() {
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    p := &tx
    _ = p
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
        "expected HYB-E3001 for &tx after move: {:?}",
        res.diagnostics
    );
}

#[test]
fn rejects_moved_cap_in_slice_struct_and_map_literals() {
    let cases = [
        ("slice literal", "xs := [tx]\n    _ = xs"),
        ("struct literal", "h := holder{c: tx}\n    _ = h"),
        ("map literal", "m := map[string]int{\"k\": tx}\n    _ = m"),
    ];
    for (label, use_stmt) in cases {
        let src = format!(
            r#"
fn worker(tx hy.send_cap[int]) {{
    tx.close()
}}

fn run() {{
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    {use_stmt}
    rx.drain()
}}
"#
        );
        let res = check_src(&src);
        assert_eq!(res.verdict, Verdict::Reject, "{label}: {:?}", res.diagnostics);
        assert!(
            res.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
            "expected HYB-E3001 for moved cap in {label}: {:?}",
            res.diagnostics
        );
    }
}

#[test]
fn rejects_moved_cap_in_string_interpolation_and_field_expr() {
    let cases = [
        ("string interpolation", "s := \"{tx}\"\n    _ = s"),
        ("field expression", "f := tx.state\n    _ = f"),
    ];
    for (label, use_stmt) in cases {
        let src = format!(
            r#"
fn worker(tx hy.send_cap[int]) {{
    tx.close()
}}

fn run() {{
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    {use_stmt}
    rx.drain()
}}
"#
        );
        let res = check_src(&src);
        assert_eq!(res.verdict, Verdict::Reject, "{label}: {:?}", res.diagnostics);
        assert!(
            res.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
            "expected HYB-E3001 for moved cap in {label}: {:?}",
            res.diagnostics
        );
    }
}

#[test]
fn rejects_moved_cap_in_assign_target_place() {
    let src = r#"
fn worker(tx hy.send_cap[int]) {
    tx.close()
}

fn run() {
    tx, rx := hy.pipe[int]()
    task worker(move tx)
    tx.state = 1
    rx.drain()
}
"#;
    let res = check_src(src);
    assert_eq!(res.verdict, Verdict::Reject, "{:?}", res.diagnostics);
    assert!(
        res.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
        "expected HYB-E3001 for assignment target place tx.state after move: {:?}",
        res.diagnostics
    );
}
