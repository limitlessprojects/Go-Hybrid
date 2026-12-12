//! Regression tests for single-iteration loop backedge suppression (`for i in 0..1` / `0..=0`)
//! when the loop induction variable is mutated or auto-addressed inside an assignment LHS place
//! sub-expression (`PlaceKind::Index` / `Field` / `AddrOf`).

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    check_file(&ast)
}

fn error_codes(r: &CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

fn rejects_e3003(src: &str) {
    let r = check(src);
    let cs = error_codes(&r);
    assert!(
        cs.iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003 for {:?}, got {:?}",
        src,
        cs
    );
    assert_eq!(r.verdict, Verdict::Reject, "verdict for {:?}", src);
}

fn accepts(src: &str) {
    let r = check(src);
    let cs = error_codes(&r);
    assert!(cs.is_empty(), "must accept {:?}, got {:?}", src, cs);
    assert_eq!(r.verdict, Verdict::Accept, "verdict for {:?}", src);
}

#[test]
fn single_iter_range_lhs_index_closure_rewinding_loop_var_rejects_e3003() {
    let src = r#"
package main

import "fmt"

fn worker(m map[string]int, done chan int) {
    for j in 0..5000 {
        m["hits"] = j
    }
    done <- 1
}

fn main() {
    m := map[string]int{"hits": 0}
    buf := []int{0}
    done := make(chan int, 2)
    rewound := false
    for i in 0..1 {
        if !rewound {
            rewound = true
            buf[(fn() int {
                i = -1
                return 0
            })()] = 1
        }
        task worker(move m, done)
    }
    a := <-done
    b := <-done
    fmt.println(a + b + buf[0])
}
"#;
    rejects_e3003(src);
}

#[test]
fn single_iter_range_lhs_index_auto_addr_rewinding_loop_var_rejects_e3003() {
    let src = r#"
package main

import "fmt"

fn worker(m map[string]int, done chan int) {
    m["hits"] = 1
    done <- 1
}

fn rewind(p *int) int {
    _, _ = fmt.sscan("-1", p)
    return 0
}

fn main() {
    m := map[string]int{"hits": 0}
    buf := []int{0}
    done := make(chan int, 2)
    rewound := false
    for i in 0..1 {
        if !rewound {
            rewound = true
            buf[rewind(i)] = 1
        }
        task worker(move m, done)
    }
    <-done
}
"#;
    rejects_e3003(src);
}

#[test]
fn single_iter_range_nested_lhs_inc_rewinding_loop_var_rejects_e3003() {
    let src = r#"
package main

fn worker(m map[string]int) {
    m["hits"] = 1
}

fn main() {
    m := map[string]int{"hits": 0}
    mat := [][]int{[]int{0}}
    for i in 0..=0 {
        mat[0][(fn() int {
            i = -1
            return 0
        })()]++
        task worker(move m)
    }
}
"#;
    rejects_e3003(src);
}

#[test]
fn single_iter_range_field_over_index_rewinding_loop_var_rejects_e3003() {
    let src = r#"
package main

struct cell {
    v int
}

fn worker(m map[string]int) {
    m["hits"] = 1
}

fn main() {
    m := map[string]int{"hits": 0}
    cs := []cell{cell{v: 0}}
    for i in 0..1 {
        cs[(fn() int {
            i = -1
            return 0
        })()].v = 1
        task worker(move m)
    }
}
"#;
    rejects_e3003(src);
}

#[test]
fn single_iter_range_multi_target_assign_rewinding_loop_var_rejects_e3003() {
    let src = r#"
package main

fn worker(m map[string]int) {
    m["hits"] = 1
}

fn main() {
    m := map[string]int{"hits": 0}
    x := 0
    buf := []int{0}
    for i in 0..1 {
        x, buf[(fn() int {
            i = -1
            return 0
        })()] = 1, 2
        task worker(move m)
    }
    _ = x
}
"#;
    rejects_e3003(src);
}

#[test]
fn single_iter_range_pure_lhs_index_read_still_accepts() {
    let src = r#"
package main

import "fmt"

fn worker(m map[string]int, done chan int) {
    m["hits"] = 1
    done <- 1
}

fn main() {
    m := map[string]int{"hits": 0}
    buf := []int{0}
    done := make(chan int, 1)
    for i in 0..1 {
        buf[i] = 42
        task worker(move m, done)
    }
    fmt.println(<-done + buf[0])
}
"#;
    accepts(src);
}

#[test]
fn single_iter_range_lhs_closure_mutating_unrelated_local_accepts() {
    let src = r#"
package main

import "fmt"

fn worker(m map[string]int, done chan int) {
    m["hits"] = 1
    done <- 1
}

fn main() {
    m := map[string]int{"hits": 0}
    buf := []int{0}
    done := make(chan int, 1)
    for i in 0..1 {
        _ = i
        buf[(fn() int {
            k := 0
            k = 1
            return k - 1
        })()] = 42
        task worker(move m, done)
    }
    fmt.println(<-done + buf[0])
}
"#;
    accepts(src);
}
