//! A user `pop()` method called on a collection ELEMENT stays a method
//! call: `hs[0].pop()`, `a[0].pop()`, `x.arr[0].pop()`, `m["a"].pop()` and
//! a range value `p.pop()` used to lower to the slice helper
//! `hy_pop(&…)` and fail `go build`. A real slice `q.pop()` still does.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn go_run(tag: &str, src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file =
        std::env::temp_dir().join(format!("hy_user_pop_elems_{tag}_{}.go", std::process::id()));
    std::fs::write(&go_file, &go_src).expect("write go");
    let out = Command::new("go")
        .args(["run", go_file.to_str().unwrap()])
        .output()
        .expect("go run");
    let _ = std::fs::remove_file(&go_file);
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        go_src
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn user_pop_on_element_receivers_is_a_method_call() {
    let src = r#"package main

struct stack {
    items []int
}

fn (s *stack) pop() int {
    n := len(s.items)
    v := s.items[n - 1]
    s.items = s.items[:n - 1]
    return v * 10
}

struct holder {
    arr [1]stack
}

fn first(hs []stack) int {
    return hs[0].pop()
}

fn main() {
    hs := []stack{stack{items: []int{1, 2}}}
    fmt.println(hs[0].pop())
    var a [1]stack
    a[0].items = []int{3}
    fmt.println(a[0].pop())
    x := holder{}
    x.arr[0].items = []int{4}
    fmt.println(x.arr[0].pop())
    for i, _ in hs {
        fmt.println(hs[i].pop())
    }
    ps := []*stack{&stack{items: []int{5}}}
    for _, p in ps {
        fmt.println(p.pop())
    }
    m := map[string]*stack{"a": &stack{items: []int{6}}}
    fmt.println(m["a"].pop())
    hs[0].items = []int{7}
    fmt.println(first(hs))
    q := []int{8, 9}
    fmt.println(q.pop(), len(q))
}
"#;
    assert_eq!(go_run("a", src), "20\n30\n40\n10\n50\n60\n70\n9 1\n");
}

/// The element struct also flows through `make`, copies, `append`,
/// reslices, untyped and inline literals, a slot loan `&hs[0]`, and a
/// range value that shadows its own collection.
#[test]
fn user_pop_element_struct_flows_through_values() {
    let src = r#"package main

struct vs { n int }

fn (v vs) pop() int {
    return v.n
}

fn main() {
    hs := []vs{vs{n: 1}}
    w := &hs[0]
    fmt.println(w.pop())
    vv := []vs{vs{n: 2}}
    for _, vv in vv {
        fmt.println(vv.pop())
    }
    a := make([]vs, 1)
    a[0].n = 3
    fmt.println(a[0].pop())
    m := make(map[string]vs{})
    m["k"] = vs{n: 4}
    fmt.println(m["k"].pop())
    h2 := hs
    fmt.println(h2[0].pop())
    u := [vs{n: 5}]
    fmt.println(u[0].pop())
    h3 := append(hs, vs{n: 6})
    fmt.println(h3[1].pop(), hs[0:][0].pop())
    for _, p in []vs{vs{n: 7}} {
        fmt.println(p.pop())
    }
}
"#;
    assert_eq!(go_run("b", src), "1\n2\n3\n4\n1\n5\n6 1\n7\n");
}

/// `arr []t` in `holder[t any]` names the type param, not the declared
/// struct `t`: `x.arr[0]` is a `[]int` and `.pop()` is the slice helper.
#[test]
fn type_param_shadowing_a_struct_is_not_its_element() {
    let src = r#"package main

struct t { n int }
struct holder[t any] { arr []t }

fn main() {
    x := holder[[]int]{arr: [][]int{[]int{1, 2}}}
    fmt.println(x.arr[0].pop())
    _ = t{n: 1}
}
"#;
    assert_eq!(go_run("c", src), "2\n");
}
