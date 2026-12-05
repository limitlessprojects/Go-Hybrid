//! T9: a `set[T]` handed to a callee shares its elements with the caller
//! whether or not it was inserted into first. The empty set used to carry
//! a nil map that the callee's `insert` allocated privately, so the insert
//! was lost; after one insert in the caller the same call was visible.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn run(src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file = std::env::temp_dir().join(format!("hy_set_zero_{}.go", std::process::id()));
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn empty_set_copies_share_inserts() {
    let src = r#"package main

struct g {
    seen set[int]
}

type ids = set[int]

fn add(s set[int], v int) {
    s.insert(v)
}

fn mark(x g, v int) {
    x.seen.insert(v)
}

fn main() {
    a := set[int]{}
    add(a, 3)
    b := set[int]{}
    b.insert(1)
    add(b, 3)
    var c set[int]
    d := c
    d.insert(1)
    v := g{}
    mark(v, 1)
    var e ids
    add(e, 2)
    xs := make([]set[int], 1)
    add(xs[0], 4)
    arr := [1]set[int]{}
    add(arr[0], 5)
    fmt.println(len(a), len(b), len(c), len(v.seen), len(e), xs[0].contains(4), arr[0].contains(5))
}
"#;
    assert_eq!(run(src), "1 2 1 1 1 true true");
}
