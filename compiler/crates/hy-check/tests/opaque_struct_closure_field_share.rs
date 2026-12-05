//! Regression tests for `Checker::is_opaque_interproc_call` on user-struct closure fields
//! whose field name coincides with prelude `set[T]` (`insert`, `contains`, `remove`, `len`)
//! or slice (`pop`) method names, plus legal neighbor acceptance controls.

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
fn struct_closure_field_named_insert_records_may_share_and_rejects_e3003() {
    let src = r#"
package main

import "fmt"

struct runner {
    insert fn(dst map[string]map[string]int, src map[string]int)
}

fn worker(outer map[string]map[string]int, done chan<- int) {
    m := outer["x"]
    for i in 0..5000 {
        m["k"] = i
    }
    done <- 1
}

fn main() {
    r := runner{
        insert: fn(dst map[string]map[string]int, src map[string]int) {
            dst["x"] = src
        },
    }
    outer := map[string]map[string]int{}
    inner := map[string]int{"k": 0}
    r.insert(outer, inner)

    done := make(chan int, 1)
    task worker(move outer, done)
    for i in 0..5000 {
        inner["k"] = i
    }
    <-done
    fmt.println(inner["k"])
}
"#;
    rejects_e3003(src);
}

#[test]
fn transitive_helper_calling_struct_closure_field_contains_rejects_e3003() {
    let src = r#"
package main

struct hooks {
    contains fn(dst map[string]map[string]int, src map[string]int)
}

fn wire(h hooks, dst map[string]map[string]int, src map[string]int) {
    h.contains(dst, src)
}

fn sink(outer map[string]map[string]int) {
    _ = outer
}

fn main() {
    h := hooks{
        contains: fn(dst map[string]map[string]int, src map[string]int) {
            dst["alias"] = src
        },
    }
    outer := map[string]map[string]int{}
    inner := map[string]int{"k": 1}
    wire(h, outer, inner)
    task sink(move outer)
    inner["k"] = 2
}
"#;
    rejects_e3003(src);
}

#[test]
fn struct_closure_field_named_pop_records_may_share_rejects_e3003() {
    let src = r#"
package main

struct source {
    pop fn(dst map[string]map[string]int, src map[string]int)
}

fn sink(outer map[string]map[string]int) {
    _ = outer
}

fn main() {
    s := source{
        pop: fn(dst map[string]map[string]int, src map[string]int) {
            dst["x"] = src
        },
    }
    outer := map[string]map[string]int{}
    inner := map[string]int{"k": 1}
    s.pop(outer, inner)
    task sink(move outer)
    inner["k"] = 2
}
"#;
    rejects_e3003(src);
}

#[test]
fn ptr_to_prelude_set_methods_remain_non_opaque_accept() {
    let src = r#"
package main

fn touch(sp *set[int], m map[string]int) bool {
    _ = sp.insert(1)
    ok := sp.contains(1)
    _ = sp.remove(1)
    _ = sp.len()
    _ = m
    return ok
}

fn sink(m map[string]int) {
    m["a"] = 2
}

fn main() {
    s := set[int]{}
    m := map[string]int{"a": 1}
    _ = touch(&s, m)
    task sink(move m)
}
"#;
    accepts(src);
}

#[test]
fn type_alias_and_struct_field_prelude_set_methods_accept() {
    let src = r#"
package main

type ids = set[string]

struct holder {
    s set[string]
}

fn sink(xs ids, h holder) {
    _ = xs.len()
    _ = h.s.len()
}

fn main() {
    var a ids = set[string]{}
    _ = a.insert("x")
    _ = a.contains("x")
    _ = a.remove("x")

    h := holder{s: set[string]{}}
    _ = h.s.insert("y")
    _ = h.s.contains("y")
    _ = h.s.remove("y")

    task sink(move a, move h)
}
"#;
    accepts(src);
}

#[test]
fn user_struct_method_contains_without_store_does_not_freeze_arg_accept() {
    let src = r#"
package main

struct other {
    tag int
}

fn (o other) contains(m map[string]int) bool {
    return len(m) == o.tag
}

fn sink(m map[string]int) {
    m["k"] = 2
}

fn main() {
    o := other{tag: 1}
    m := map[string]int{"k": 1}
    _ = o.contains(m)
    task sink(move m)
    _ = o.tag
}
"#;
    accepts(src);
}

#[test]
fn modeled_foreign_stdlib_len_and_contains_methods_accept() {
    let src = r#"
package main

import "strings"
import "net"

fn sink(m map[string]int) {
    m["k"] = 2
}

fn check_net(cidr *net.ip_net, ip net.ip) {
    var sb strings.builder
    _, _ = sb.write_string("hi")
    _ = sb.len()
    _ = cidr.contains(ip)
    m := map[string]int{"k": 1}
    task sink(move m)
}

fn main() {}
"#;
    accepts(src);
}

#[test]
fn slice_pop_and_set_methods_with_same_named_struct_method_accept() {
    let src = r#"
package main

import "fmt"

struct other {
    tag int
}

fn (o other) contains(x int) bool {
    return o.tag == x
}

fn sink(s set[int], xs []map[string]int, done chan int) {
    _ = s.len()
    _ = xs
    done <- 1
}

fn main() {
    s := set[int]{}
    _ = s.insert(1)
    _ = s.contains(1)
    _ = s.remove(1)

    m1 := map[string]int{"a": 1}
    m2 := map[string]int{"b": 2}
    xs := []map[string]int{m1, m2}
    popped := xs.pop()
    _ = popped

    done := make(chan int, 1)
    task sink(move s, move xs, done)
    fmt.println(<-done)
}
"#;
    accepts(src);
}
