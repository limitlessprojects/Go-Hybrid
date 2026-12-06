use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn run_hy(name: &str, src: &str) -> String {
    let file = parse_file("test.hy", src).expect("parse");
    let go_src = emit_go(&file).expect("emit");
    let go_file = std::env::temp_dir().join(format!("hy_{}_{}.go", name, std::process::id()));
    std::fs::write(&go_file, &go_src).expect("write go");
    let out = Command::new("go")
        .args(["run", go_file.to_str().unwrap()])
        .output()
        .expect("go run");
    let _ = std::fs::remove_file(&go_file);
    assert!(
        out.status.success(),
        "go run failed:\n{}\n--- emitted ---\n{}",
        String::from_utf8_lossy(&out.stderr),
        go_src
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn pointer_method_and_auto_addr_preserve_mutations_before_try_arg() {
    let src = r#"package main

import "fmt"

struct counter {
    n int
}

struct holder {
    c counter
}

struct trace {
    items []string
}

fn (c *counter) add(delta int) {
    c.n += delta
}

fn add_to(c *counter, delta int) {
    c.n += delta
}

fn pick(log *trace, tag string) int {
    log.items = append(log.items, tag)
    return 0
}

fn get_holder(h *holder, log *trace) *holder {
    log.items = append(log.items, "holder")
    return h
}

fn get_slice(cs []counter, log *trace) []counter {
    log.items = append(log.items, "slice")
    return cs
}

fn delta(log *trace, tag string, v int) (int, error) {
    log.items = append(log.items, tag)
    return v, nil
}

fn run() error {
    log := trace{items: []string{}}
    cs := []counter{counter{n: 10}}
    cs[pick(&log, "p1")].add(delta(&log, "d1", 5)?)
    add_to(cs[pick(&log, "p2")], delta(&log, "d2", 7)?)
    get_slice(cs, &log)[pick(&log, "p3")].add(delta(&log, "d3", 3)?)

    h := holder{c: counter{n: 100}}
    get_holder(&h, &log).c.add(delta(&log, "d4", 23)?)

    hs := []holder{holder{c: counter{n: 50}}}
    hs[pick(&log, "p5")].c.add(delta(&log, "d5", 9)?)

    ss := []set[int]{set[int]{}}
    ss[pick(&log, "p6")].insert(delta(&log, "d6", 42)?)

    fmt.println(cs[0].n, h.c.n, hs[0].c.n, ss[0].contains(42))
    fmt.println(log.items)
    return nil
}

fn main() {
    _ = run()
}
"#;
    let out = run_hy("addr_mut", src);
    assert_eq!(
        out,
        "25 123 59 true\n[p1 d1 p2 d2 slice p3 d3 holder d4 p5 d5 p6 d6]"
    );
}

#[test]
fn addressable_receiver_subexpressions_run_before_failing_try_arg() {
    let src = r#"package main

import "errors"
import "fmt"

struct counter {
    n int
}

fn (c *counter) add(delta int) {
    c.n += delta
}

fn add_to(c *counter, delta int) {
    c.n += delta
}

fn pick(hits *counter) int {
    hits.n += 1
    return 0
}

fn fail() (int, error) {
    return 0, errors.new("boom")
}

fn run_method(hits *counter) error {
    cs := []counter{counter{n: 0}}
    cs[pick(hits)].add(fail()?)
    return nil
}

fn run_auto_addr(hits *counter) error {
    cs := []counter{counter{n: 0}}
    add_to(cs[pick(hits)], fail()?)
    return nil
}

fn main() {
    hits := counter{n: 0}
    _ = run_method(&hits)
    _ = run_auto_addr(&hits)
    fmt.println(hits.n)
}
"#;
    let out = run_hy("addr_fail_order", src);
    assert_eq!(out, "2");
}
