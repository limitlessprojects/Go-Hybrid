//! A call through a fn VALUE — a closure local (`f := fn() map[..] {…}`)
//! or a fn-typed param (`get fn() map[..]`) — keeps its first result's
//! map/set/chan kind, like a user fn call does: single-var `for k in f()`
//! yields keys (LX13), `len(s)` on a closure-returned set lowers to the
//! prelude, and a closure-returned chan ranges with one variable.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

#[test]
fn fn_value_calls_keep_result_binding_kinds() {
    let src = r#"package main

fn keys_of(get fn() map[string]int) {
    for k in get() {
        fmt.println(k)
    }
}

fn main() {
    f := fn() map[string]int {
        return map[string]int{"a": 1}
    }
    for k in f() {
        fmt.println(k)
    }
    m := f()
    for k in m {
        fmt.println(k)
    }
    keys_of(f)
    g := fn() set[int] {
        return set[int]{}
    }
    s := g()
    s.insert(4)
    fmt.println(len(s))
    h := fn() chan int {
        c := make(chan int, 1)
        c <- 9
        close(c)
        return c
    }
    for v in h() {
        fmt.println(v)
    }
}
"#;
    assert_eq!(go_run(src, "kinds"), "a\na\na\n1\n9\n");
}

/// A dotted type ARGUMENT never makes a user generic type foreign
/// (`box[time.duration]`'s own fields stay lowercase); closure-literal
/// fn params, typed `var g fn() T`, `g := f` and `t := top` carry the
/// call-result kind; `f().milliseconds` resolves through a closure local.
#[test]
fn fn_value_kinds_follow_params_aliases_and_user_generics() {
    let src = r#"package main

struct box[t any] {
    val t
    n int
}

fn (b box[t]) size() int {
    return b.n
}

fn show(get fn() box[time.duration]) {
    b := get()
    fmt.println(b.n)
}

fn mk() box[time.duration] {
    return box[time.duration]{val: 1500 * time.millisecond, n: 4}
}

fn top() map[string]int {
    return map[string]int{"d": 1}
}

fn main() {
    f := fn() box[time.duration] {
        return box[time.duration]{val: 1500 * time.millisecond, n: 3}
    }
    b := f()
    fmt.println(b.n, b.size())
    show(f)
    u := mk()
    fmt.println(u.val, u.n)
    m := fn() map[string]int {
        return map[string]int{"a": 1}
    }
    g := fn(get fn() map[string]int) {
        for k in get() {
            fmt.println(k)
        }
    }
    g(m)
    var v fn() map[string]int
    v = fn() map[string]int {
        return map[string]int{"b": 1}
    }
    for k in v() {
        fmt.println(k)
    }
    a := m
    for k in a() {
        fmt.println(k)
    }
    t := top
    for k in t() {
        fmt.println(k)
    }
    d := fn() time.duration {
        return 1500 * time.millisecond
    }
    fmt.println(d().milliseconds)
}
"#;
    assert_eq!(go_run(src, "follow"), "3 3\n3\n1.5s 4\na\nb\na\nd\n1500\n");
}

fn go_run(src: &str, tag: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file =
        std::env::temp_dir().join(format!("hy_fn_value_kinds_{tag}_{}.go", std::process::id()));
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
