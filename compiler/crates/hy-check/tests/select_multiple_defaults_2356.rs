#[test]
fn select_with_multiple_defaults_rejects_with_e1002_2356() {
    let bad = "\
fn main() {
    select {
        default: { fmt.println(0) }
        default: { fmt.println(1) }
    }
}
";
    let parsed = hy_syntax::parse_file("dup_default.hy", bad).expect("parse");
    let rep = hy_check::check_file(&parsed);
    assert!(
        rep.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
        "expected HYB-E1002 for multiple default arms in select, got {:?}",
        rep.diagnostics
    );

    let ok_recv = "\
fn main() {
    ch := make(chan int, 1)
    select {
        v := <-ch: { fmt.println(v) }
        default: { fmt.println(0) }
    }
}
";
    let rep_recv = hy_check::check_file(&hy_syntax::parse_file("ok_recv.hy", ok_recv).unwrap());
    assert!(
        rep_recv.diagnostics.is_empty(),
        "expected single default with recv arm to pass, got {:?}",
        rep_recv.diagnostics
    );

    let ok_send = "\
fn main() {
    ch := make(chan int, 1)
    select {
        ch <- 1: { }
        default: { }
    }
}
";
    let rep_send = hy_check::check_file(&hy_syntax::parse_file("ok_send.hy", ok_send).unwrap());
    assert!(
        rep_send.diagnostics.is_empty(),
        "expected single default with send arm to pass, got {:?}",
        rep_send.diagnostics
    );
}
