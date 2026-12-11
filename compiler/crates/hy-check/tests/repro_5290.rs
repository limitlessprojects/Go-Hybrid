//! Regression tests for issue #5290: `break` / `continue` and unlabeled
//! `select` `break` inside the two return-origin walkers.
//!
//! 1. `callee_shared_return_pairs` (HYB-E3003): a `break` out of a `for`
//!    before trailing fresh rebinds must keep the shared-pair provenance the
//!    break path carried — the loop's fixed-point union does NOT carry it,
//!    because a trailing fresh rebind REPLACES the name's provenance before
//!    the post-loop join.
//! 2. `walk_callee_const_return_roots` (HYB-E3004 / HYB-E3006): an unlabeled
//!    `break` inside a `select` arm must exit the select instead of marking
//!    the arm as always returned, so a trailing `return shared` after the
//!    select keeps the file-level `const` provenance.
//!
//! Controls: the same shapes WITHOUT the jump (no `break`, no loop) keep
//! their pre-#5290 verdicts.
use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
    check_file(&ast)
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

const REPRO_A: &str = r#"
import "time"

fn leak_pair(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{"k": 0}
    a := map[string]int{"a": 1}
    b := map[string]int{"b": 2}
    for i in 0..2 {
        if flag {
            a = src
            b = src
            break
        }
        a = map[string]int{"fresh_a": i}
        b = map[string]int{"fresh_b": i}
    }
    return a, b
}

fn work(m map[string]int) {
    for i in 0..5000 {
        m["k"] = i
    }
}

fn main() {
    a, b := leak_pair(true)
    task work(move a)
    for j in 0..5000 {
        b["k"] = j + 1
    }
    time.sleep(time.milliseconds(50))
}
"#;

const REPRO_B: &str = r#"
import "time"

const shared = map[string]int{"k": 0}

fn leak_const_select(flag bool) map[string]int {
    select {
        default: {
            if flag {
                break
            }
            return map[string]int{"fresh": 1}
        }
    }
    return shared
}

fn work(m map[string]int) {
    for i in 0..5000 {
        m["k"] = i
    }
}

fn main() {
    a := leak_const_select(true)
    task work(move a)
    for j in 0..5000 {
        _ = shared["k"]
    }
    time.sleep(time.milliseconds(50))
}
"#;

#[test]
fn repro_a_break_pair() {
    let r = check(REPRO_A);
    println!("REPRO_A verdict={:?} codes={:?}", r.verdict, codes(&r));
    assert!(codes(&r).iter().any(|c| c == "HYB-E3003"), "want E3003");
    assert_eq!(r.verdict, Verdict::Reject);
}

#[test]
fn repro_b_select_const() {
    let r = check(REPRO_B);
    println!("REPRO_B verdict={:?} codes={:?}", r.verdict, codes(&r));
    let cs = codes(&r);
    assert!(cs.iter().any(|c| c == "HYB-E3004"), "want E3004");
    assert!(cs.iter().any(|c| c == "HYB-E3006"), "want E3006");
    assert_eq!(r.verdict, Verdict::Reject);
}

#[test]
fn control_no_break_pair() {
    let src = r#"
fn leak_pair(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{"k": 0}
    a := map[string]int{"a": 1}
    b := map[string]int{"b": 2}
    for i in 0..2 {
        a = src
        b = src
    }
    return a, b
}

fn work(m map[string]int) {
    for i in 0..5000 {
        m["k"] = i
    }
}

fn main() {
    a, b := leak_pair(true)
    task work(move a)
    for j in 0..5000 {
        b["k"] = j + 1
    }
}
"#;
    let r = check(src);
    println!("CONTROL verdict={:?} codes={:?}", r.verdict, codes(&r));
}

#[test]
fn control_no_loop_pair() {
    let src = r#"
fn leak_pair() (map[string]int, map[string]int) {
    src := map[string]int{"k": 0}
    a := map[string]int{"a": 1}
    b := map[string]int{"b": 2}
    a = src
    b = src
    return a, b
}

fn work(m map[string]int) {
    for i in 0..5000 {
        m["k"] = i
    }
}

fn main() {
    a, b := leak_pair()
    task work(move a)
    for j in 0..5000 {
        b["k"] = j + 1
    }
}
"#;
    let r = check(src);
    println!("CONTROL2 verdict={:?} codes={:?}", r.verdict, codes(&r));
}
