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
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file = std::env::temp_dir().join(format!("hy_fn_value_kinds_{}.go", std::process::id()));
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
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a\na\na\n1\n9\n");
}
