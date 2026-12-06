//! Soundness regression tests for interprocedural A5 (`HYB-E3013`):
//! When a helper function passes a closure reading one of its `may_share`
//! parameters (slice, map, pointer, or struct containing shared storage) into
//! a foreign Go call (`time.after_func`, `http.handle_func`, etc.) and a caller
//! mutates the passed argument after the helper call returns, `go run -race`
//! triggers `WARNING: DATA RACE`.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn codes(src: &str) -> Vec<String> {
    let ast = parse_file("test.hy", src).expect("parses");
    check_file(&ast)
        .diagnostics
        .into_iter()
        .map(|d| d.code)
        .collect()
}

fn assert_rejected_e3013(src: &str) {
    let ast = parse_file("test.hy", src).expect("parses");
    let r = check_file(&ast);
    let cs: Vec<_> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert!(
        r.verdict == Verdict::Reject && cs.contains(&"HYB-E3013"),
        "expected HYB-E3013, got {cs:?} for:\n{src}"
    );
}

fn assert_accepted(src: &str) {
    let cs = codes(src);
    assert!(cs.is_empty(), "expected 0 diagnostics, got {cs:?} for:\n{src}");
}

#[test]
fn helper_after_func_reads_slice_param_caller_mutates_rejects_e3013() {
    let src = r#"
import "time"

fn arm(s []int, done chan int) {
    _ = time.after_func(1, fn() {
        _ = s[0]
        done <- 1
    })
}

fn main() {
    s := [1, 2, 3]
    done := make(chan int, 1)
    arm(s, done)
    for i in 0..10 {
        s[0] = i
    }
    _ = <-done
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn helper_http_handle_func_reads_map_param_caller_deletes_rejects_e3013() {
    let src = r#"
import "net/http"

fn register(m map[string]int) {
    http.handle_func("/", fn(w http.response_writer, r *http.request) {
        _ = m["k"]
    })
}

fn main() {
    m := map[string]int{"k": 1}
    register(m)
    delete(m, "k")
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn helper_after_func_reads_scalar_value_param_stays_accepted() {
    let src = r#"
import "time"

fn arm_val(x int) {
    _ = time.after_func(1, fn() {
        _ = x
    })
}

fn main() {
    x := 1
    arm_val(x)
    x = 99
}
"#;
    assert_accepted(src);
}

#[test]
fn helper_after_func_reads_slice_param_caller_never_mutates_stays_accepted() {
    let src = r#"
import "time"

fn arm(s []int) {
    _ = time.after_func(1, fn() {
        _ = s[0]
    })
}

fn main() {
    s := [1, 2, 3]
    s[0] = 7
    arm(s)
}
"#;
    assert_accepted(src);
}

#[test]
fn helper_after_func_inside_managed_stays_accepted() {
    let src = r#"
import "time"

fn arm(s []int) {
    managed("synchronized externally", "interop") {
        _ = time.after_func(1, fn() {
            _ = s[0]
        })
    }
}

fn main() {
    s := [1, 2, 3]
    arm(s)
    s[0] = 99
}
"#;
    assert_accepted(src);
}
