//! Regression tests for issue #5616: check_loop_backedge must not skip
//! check_loop_backedge_replay on break/return-terminated loops that contain
//! continue when no move is present (O2 HYB-E3104 loan escape).
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

#[test]
fn o2_break_terminated_loop_with_continue_rejects_e3104() {
    let src = concat!(
        "struct item {\n",
        "    v int\n",
        "}\n",
        "fn escape_local() *item {\n",
        "    x := item{v: 1}\n",
        "    p := new(item)\n",
        "    for i in 0..2 {\n",
        "        if i == 1 {\n",
        "            return p\n",
        "        }\n",
        "        p = &x\n",
        "        if i == 0 {\n",
        "            continue\n",
        "        }\n",
        "        break\n",
        "    }\n",
        "    return new(item)\n",
        "}\n",
        "fn main() {\n",
        "    p := escape_local()\n",
        "    _ = p\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert!(
        r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3104"),
        "expected HYB-E3104, got {:?}",
        r.diagnostics
    );
}

#[test]
fn o2_return_terminated_loop_with_continue_rejects_e3104() {
    let src = concat!(
        "struct item {\n",
        "    v int\n",
        "}\n",
        "fn escape_local() *item {\n",
        "    x := item{v: 1}\n",
        "    p := new(item)\n",
        "    for i in 0..2 {\n",
        "        if i == 1 {\n",
        "            return p\n",
        "        }\n",
        "        p = &x\n",
        "        if i == 0 {\n",
        "            continue\n",
        "        }\n",
        "        return new(item)\n",
        "    }\n",
        "    return new(item)\n",
        "}\n",
        "fn main() {\n",
        "    p := escape_local()\n",
        "    _ = p\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert!(
        r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3104"),
        "expected HYB-E3104, got {:?}",
        r.diagnostics
    );
}

#[test]
fn o2_break_terminated_loop_without_continue_remains_accepted() {
    let src = concat!(
        "struct item {\n",
        "    v int\n",
        "}\n",
        "fn no_escape() *item {\n",
        "    x := item{v: 1}\n",
        "    p := new(item)\n",
        "    for i in 0..2 {\n",
        "        if i == 1 {\n",
        "            return p\n",
        "        }\n",
        "        p = &x\n",
        "        _ = p\n",
        "        break\n",
        "    }\n",
        "    return new(item)\n",
        "}\n",
        "fn main() {\n",
        "    p := no_escape()\n",
        "    _ = p\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "expected Accept when loop cannot iterate past first break, got {:?}",
        r.diagnostics
    );
}
