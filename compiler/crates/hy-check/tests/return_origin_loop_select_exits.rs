//! Two-sided regression tests for `Stmt::Break` and `Stmt::Continue` control-flow
//! exits in `walk_stmt_shared_return_pairs` and `walk_stmt_const_return_roots`.
//!
//! Covers:
//! 1. Early `break` in a `for` loop before trailing fresh rebinds (`HYB-E3003`).
//! 2. Early `continue` in a `for` loop before trailing fresh rebinds (`HYB-E3003`).
//! 3. Unlabeled `break` inside a `select` arm followed by `return` in that arm,
//!    reaching a trailing `return shared` (`HYB-E3004` / `HYB-E3006`) or shared
//!    return pair (`HYB-E3003`).
//! 4. Labeled `break loop` inside a `select` arm exiting an enclosing `for` loop
//!    before trailing fresh rebinds (`HYB-E3003`).
//! 5. Inner-block lexical shadow before `break` restoring outer shared origins
//!    on scope exit (`HYB-E3003`).
//! 6. Positive controls: unconditional fresh rebinds before `break`, inner-loop
//!    `break` overwritten by outer-loop fresh rebinds, and non-breaking `select`
//!    where all arms genuinely return fresh values (`Verdict::Accept`).

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let parsed = parse_file("<test>", src).expect("unexpected parse errors");
    check_file(&parsed)
}

fn error_codes(r: &CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn loop_break_before_fresh_rebind_preserves_shared_return_pair_e3003() {
    let src = "\
fn leak_pair(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := map[string]int{\"a\": 1}
    b := map[string]int{\"b\": 2}
    for i in 0..2 {
        if flag {
            a = src
            b = src
            break
        }
        a = map[string]int{\"fresh_a\": i}
        b = map[string]int{\"fresh_b\": i}
    }
    return a, b
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 1)
    a, b := leak_pair(true)
    task worker(move a, done)
    b[\"k\"] = 2
    <-done
}
";
    let res = check(src);
    let codes = error_codes(&res);
    assert_eq!(res.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.contains(&"HYB-E3003".to_string()),
        "expected HYB-E3003 when loop break exits with aliased pair before fresh rebind, got: {codes:?}"
    );
}

#[test]
fn loop_continue_before_fresh_rebind_preserves_shared_return_pair_e3003() {
    let src = "\
fn leak_pair_continue(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := map[string]int{\"a\": 1}
    b := map[string]int{\"b\": 2}
    for i in 0..2 {
        if flag {
            a = src
            b = src
            continue
        }
        a = map[string]int{\"fresh_a\": i}
        b = map[string]int{\"fresh_b\": i}
    }
    return a, b
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 1)
    a, b := leak_pair_continue(true)
    task worker(move a, done)
    b[\"k\"] = 2
    <-done
}
";
    let res = check(src);
    let codes = error_codes(&res);
    assert_eq!(res.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.contains(&"HYB-E3003".to_string()),
        "expected HYB-E3003 when loop continue skips trailing fresh rebind, got: {codes:?}"
    );
}

#[test]
fn select_break_does_not_mask_trailing_const_or_shared_returns() {
    let src_const = "\
const shared = map[string]int{\"k\": 0}

fn leak_const_select(flag bool) map[string]int {
    select {
        default: {
            if flag {
                break
            }
            return map[string]int{\"fresh\": 1}
        }
    }
    return shared
}

fn worker(m map[string]int, done chan<- bool) {
    _ = m
    done <- true
}

fn main() {
    done := make(chan bool, 1)
    m := leak_const_select(true)
    m[\"k\"] = 2
    task worker(move m, done)
    <-done
}
";
    let r_const = check(src_const);
    let c_const = error_codes(&r_const);
    assert_eq!(
        r_const.verdict,
        Verdict::Reject,
        "expected Reject, got {c_const:?}"
    );
    assert!(
        c_const.contains(&"HYB-E3006".to_string()),
        "expected HYB-E3006 on mutation of const map returned after select break, got: {c_const:?}"
    );
    assert!(
        c_const.contains(&"HYB-E3004".to_string()),
        "expected HYB-E3004 on move of const map returned after select break, got: {c_const:?}"
    );

    let src_pair = "\
fn leak_pair_select(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    select {
        default: {
            if flag {
                break
            }
            return map[string]int{\"a\": 1}, map[string]int{\"b\": 2}
        }
    }
    return src, src
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 1)
    a, b := leak_pair_select(true)
    task worker(move a, done)
    b[\"k\"] = 2
    <-done
}
";
    let r_pair = check(src_pair);
    let c_pair = error_codes(&r_pair);
    assert_eq!(
        r_pair.verdict,
        Verdict::Reject,
        "expected Reject, got {c_pair:?}"
    );
    assert!(
        c_pair.contains(&"HYB-E3003".to_string()),
        "expected HYB-E3003 on shared pair returned after select break, got: {c_pair:?}"
    );
}

#[test]
fn select_labeled_break_loop_and_inner_shadow_preserve_shared_origins() {
    let src_break_loop = "\
fn leak_via_break_loop(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := map[string]int{\"a\": 1}
    b := map[string]int{\"b\": 2}
    for i in 0..2 {
        select {
            default: {
                if flag {
                    a = src
                    b = src
                    break loop
                }
            }
        }
        a = map[string]int{\"fresh_a\": i}
        b = map[string]int{\"fresh_b\": i}
    }
    return a, b
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 1)
    a, b := leak_via_break_loop(true)
    task worker(move a, done)
    b[\"k\"] = 2
    <-done
}
";
    let r1 = check(src_break_loop);
    let c1 = error_codes(&r1);
    assert_eq!(r1.verdict, Verdict::Reject, "expected Reject, got {c1:?}");
    assert!(
        c1.contains(&"HYB-E3003".to_string()),
        "expected HYB-E3003 when `break loop` inside select exits enclosing loop, got: {c1:?}"
    );

    let src_shadow_break = "\
fn leak_with_shadow_before_break(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := src
    b := src
    for i in 0..2 {
        if flag {
            a := map[string]int{\"inner\": 1}
            _ = a
            break
        }
        a = map[string]int{\"fresh_a\": i}
        b = map[string]int{\"fresh_b\": i}
    }
    return a, b
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 1)
    a, b := leak_with_shadow_before_break(true)
    task worker(move a, done)
    b[\"k\"] = 2
    <-done
}
";
    let r2 = check(src_shadow_break);
    let c2 = error_codes(&r2);
    assert_eq!(r2.verdict, Verdict::Reject, "expected Reject, got {c2:?}");
    assert!(
        c2.contains(&"HYB-E3003".to_string()),
        "expected HYB-E3003 when inner-block shadow pops on break exit, got: {c2:?}"
    );

    let src_select_continue_and_infinite_cond_break = "\
fn leak_via_select_continue(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := map[string]int{\"a\": 1}
    b := map[string]int{\"b\": 2}
    for i in 0..2 {
        select {
            default: {
                if flag {
                    a = src
                    b = src
                    continue
                }
            }
        }
        a = map[string]int{\"fresh_a\": i}
        b = map[string]int{\"fresh_b\": i}
    }
    return a, b
}

fn leak_via_infinite_cond_break(flag bool) (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := map[string]int{\"a\": 1}
    b := map[string]int{\"b\": 2}
    for {
        if flag {
            a = src
            b = src
            break
        }
        a = map[string]int{\"fresh_a\": 1}
        b = map[string]int{\"fresh_b\": 2}
        break
    }
    return a, b
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 2)
    a1, b1 := leak_via_select_continue(true)
    task worker(move a1, done)
    b1[\"k\"] = 2
    a2, b2 := leak_via_infinite_cond_break(true)
    task worker(move a2, done)
    b2[\"k\"] = 3
    <-done
    <-done
}
";
    let r3 = check(src_select_continue_and_infinite_cond_break);
    let c3 = error_codes(&r3);
    assert_eq!(r3.verdict, Verdict::Reject, "expected Reject, got {c3:?}");
    let e3003_count = c3.iter().filter(|c| c.as_str() == "HYB-E3003").count();
    assert!(
        e3003_count >= 2,
        "expected HYB-E3003 for both select-continue and conditional infinite-loop break, got: {c3:?}"
    );
}

#[test]
fn positive_controls_accept_unconditional_fresh_rebinds_and_non_breaking_select() {
    let src = "\
const shared = map[string]int{\"k\": 0}

fn clean_infinite_break() (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := src
    b := src
    for {
        a = map[string]int{\"fresh_a\": 1}
        b = map[string]int{\"fresh_b\": 2}
        break
    }
    return a, b
}

fn clean_nested_loop_break() (map[string]int, map[string]int) {
    src := map[string]int{\"k\": 0}
    a := map[string]int{\"a\": 1}
    b := map[string]int{\"b\": 2}
    for {
        for i in 0..2 {
            a = src
            b = src
            break
        }
        a = map[string]int{\"clean_a\": 1}
        b = map[string]int{\"clean_b\": 2}
        break
    }
    return a, b
}

fn clean_select_all_return() map[string]int {
    select {
        default: {
            return map[string]int{\"fresh\": 1}
        }
    }
    return shared
}

fn worker(m map[string]int, done chan<- bool) {
    m[\"k\"] = 1
    done <- true
}

fn main() {
    done := make(chan bool, 3)
    a1, b1 := clean_infinite_break()
    task worker(move a1, done)
    b1[\"k\"] = 2

    a2, b2 := clean_nested_loop_break()
    task worker(move a2, done)
    b2[\"k\"] = 3

    m3 := clean_select_all_return()
    m3[\"k\"] = 4
    task worker(move m3, done)

    <-done
    <-done
    <-done
}
";
    let res = check(src);
    let codes = error_codes(&res);
    assert_eq!(
        res.verdict,
        Verdict::Accept,
        "expected Accept on safe controls, got: {codes:?}"
    );
    assert!(codes.is_empty(), "expected 0 error diagnostics, got: {codes:?}");
}
