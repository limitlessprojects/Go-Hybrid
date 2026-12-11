//! Soundness regression tests for A5 (`HYB-E3013`):
//! A closure that *reads* a captured mutable binding and escapes into a foreign
//! Go call (`time.after_func`, `http.handle_func`, `mux.handle_func`, etc.)
//! races with any subsequent (or loop-carried / deferred) mutation of that
//! binding in the enclosing function (`go run -race` reports `WARNING: DATA RACE`).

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
fn time_after_func_read_then_outer_slice_write_rejects_e3013() {
    let src = r#"
import "time"

fn main() {
    s := [1, 2, 3]
    done := make(chan int, 1)
    _ = time.after_func(1, fn() {
        _ = s[0]
        done <- 1
    })
    for i in 0..10 {
        s[0] = i
    }
    _ = <-done
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn http_handle_func_read_then_outer_scalar_write_rejects_e3013() {
    let src = r#"
import "net/http"

fn main() {
    count := 0
    http.handle_func("/", fn(w http.response_writer, r *http.request) {
        _ = count
    })
    count = 42
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn named_closure_read_then_outer_map_delete_rejects_e3013() {
    let src = r#"
import "time"

fn main() {
    m := map[string]int{"a": 1}
    cb := fn() {
        _ = m["a"]
    }
    _ = time.after_func(1, cb)
    delete(m, "a")
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn loop_carried_outer_write_before_after_func_read_rejects_e3013() {
    let src = r#"
import "time"

fn main() {
    s := [1, 2, 3]
    for i in 0..3 {
        s[0] = i
        _ = time.after_func(1, fn() {
            _ = s[0]
        })
    }
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn read_only_capture_never_mutated_after_escape_stays_accepted() {
    let src = r#"
import "time"

fn main() {
    s := [1, 2, 3]
    s[0] = 7
    _ = time.after_func(1, fn() {
        _ = s[0]
    })
}
"#;
    assert_accepted(src);
}

#[test]
fn managed_escape_hatch_stays_accepted() {
    let src = r#"
import "time"

fn main() {
    s := [1, 2, 3]
    managed("synchronized externally", "interop") {
        _ = time.after_func(1, fn() {
            _ = s[0]
        })
    }
    s[0] = 99
}
"#;
    assert_accepted(src);
}

#[test]
fn synchronous_sort_slice_then_later_write_stays_accepted() {
    let src = r#"
import "sort"

fn main() {
    s := [3, 1, 2]
    sort.slice(s, fn(i int, j int) bool {
        return s[i] < s[j]
    })
    s[0] = 99
}
"#;
    assert_accepted(src);
}
