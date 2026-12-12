//! Regression tests for #4462: channel-liveness capability identity
//! (`moved_caps`, `cap_to_pipe`) must be scoped per function body so a `move tx`
//! or `pipe` binding in an earlier function never leaks into a later function
//! reusing the same capability variable name (`tx`, `rx`).

use hy_check::{check_file, CheckResult, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline_4462.hy", src)
        .unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
    check_file(&ast)
}

#[test]
fn moved_cap_does_not_leak_between_functions_regardless_of_order() {
    let src = r#"import "fmt"

fn main() {
    tx, rx := hy.pipe[int]()
    task push_three(move tx)
    for v in rx {
        fmt.println("{v}")
    }
}

fn push_three(tx hy.send_cap[int]) {
    for i in 0..3 {
        tx.send(i)
    }
    tx.close()
}

fn second_pipe_user() {
    tx, rx := hy.pipe[int]()
    tx.send(1)
    tx.close()
    for _ in rx {
    }
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}

#[test]
fn use_after_move_inside_same_function_still_rejected_e3001() {
    let src = r#"import "fmt"

fn main() {
    tx, rx := hy.pipe[int]()
    task push_three(move tx)
    tx.send(99)
    for v in rx {
        fmt.println("{v}")
    }
}

fn push_three(tx hy.send_cap[int]) {
    tx.close()
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3001"),
        "expected HYB-E3001 inside main, got: {:?}",
        r.diagnostics
    );
}
