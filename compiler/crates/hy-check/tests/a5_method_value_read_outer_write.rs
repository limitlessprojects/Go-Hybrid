//! Soundness regression tests for A5 (`HYB-E3013`):
//! A pointer-receiver method value (e.g. `c.read_n` or `cb := c.read_n`) passed
//! to a foreign Go call (`time.after_func`, `http.handle_func`, etc.) captures
//! `&c` and races with any subsequent (or loop-carried / deferred) mutation of
//! `c` in the enclosing function (`go run -race` reports `WARNING: DATA RACE`).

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
fn ptr_method_value_after_func_then_receiver_write_rejects_e3013() {
    let src = r#"
import "time"

struct counter_t {
    n int
}

fn (c *counter_t) read_n() {
    _ = c.n
}

fn main() {
    c := counter_t{n: 0}
    _ = time.after_func(1, c.read_n)
    for i in 0..10 {
        c.n = i
    }
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn aliased_ptr_method_value_after_func_then_receiver_write_rejects_e3013() {
    let src = r#"
import "time"

struct counter_t {
    n int
}

fn (c *counter_t) read_n() {
    _ = c.n
}

fn main() {
    c := counter_t{n: 0}
    cb := c.read_n
    _ = time.after_func(1, cb)
    c.n = 99
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn ptr_method_value_in_loop_with_prior_write_rejects_e3013() {
    let src = r#"
import "time"

struct counter_t {
    n int
}

fn (c *counter_t) read_n() {
    _ = c.n
}

fn main() {
    c := counter_t{n: 0}
    for i in 0..3 {
        c.n = i
        _ = time.after_func(1, c.read_n)
    }
}
"#;
    assert_rejected_e3013(src);
}

#[test]
fn value_receiver_method_value_copies_receiver_stays_accepted() {
    let src = r#"
import "time"

struct counter_t {
    n int
}

fn (c counter_t) read_n() {
    _ = c.n
}

fn main() {
    c := counter_t{n: 0}
    _ = time.after_func(1, c.read_n)
    c.n = 99
}
"#;
    assert_accepted(src);
}

#[test]
fn ptr_method_value_never_mutated_after_escape_stays_accepted() {
    let src = r#"
import "time"

struct counter_t {
    n int
}

fn (c *counter_t) read_n() {
    _ = c.n
}

fn main() {
    c := counter_t{n: 0}
    c.n = 7
    _ = time.after_func(1, c.read_n)
}
"#;
    assert_accepted(src);
}

#[test]
fn ptr_method_value_inside_managed_stays_accepted() {
    let src = r#"
import "time"

struct counter_t {
    n int
}

fn (c *counter_t) read_n() {
    _ = c.n
}

fn main() {
    c := counter_t{n: 0}
    managed("synchronized externally", "interop") {
        _ = time.after_func(1, c.read_n)
    }
    c.n = 99
}
"#;
    assert_accepted(src);
}
