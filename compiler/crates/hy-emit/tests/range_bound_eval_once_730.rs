use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn emit(src: &str) -> String {
    let file = parse_file("t.hy", src).expect("parse");
    emit_go(&file).expect("emit")
}

fn run(name: &str, src: &str) -> String {
    let go_src = emit(src);
    let go_file = std::env::temp_dir().join(format!("hy_730_{name}.go"));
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
fn range_bound_eval_once_issue_730() {
    let go = emit(
        r#"package main

fn bound() int {
    return 2
}

fn main() {
    n := 3
    for i in 0..n {
        fmt.println("exclusive {i}")
    }
    for n in 0..n {
        fmt.println("grow {n}")
    }
    for i in 0..bound() {
        fmt.println("call {i}")
    }
}
"#,
    );
    assert!(
        go.contains("for i := 0; i < n; i++"),
        "unshadowed ident upper bound stays direct:\n{}",
        go
    );
    assert!(
        go.contains("hyHi0 := n") && go.contains("for n := 0; n < hyHi0; n++"),
        "shadowed loop var must compare against pre-evaluated bound:\n{}",
        go
    );
    assert!(
        go.contains("hyHi1 := bound()") && go.contains("for i := 0; i < hyHi1; i++"),
        "call bound must evaluate once before loop:\n{}",
        go
    );
}

/// The bound is read once even when the body (directly or through a
/// closure) reassigns a variable it mentions.
#[test]
fn range_bound_mutated_in_body_runs_original_count() {
    let src = r#"package main

const n_max = 2

fn main() {
    limit := 2
    for i in 0..limit {
        limit = 5
        fmt.print(i)
    }
    fmt.println()
    k := 2
    grow := fn() { k = 5 }
    for i in 0..k + 1 {
        grow()
        fmt.print(i)
    }
    fmt.println()
    m := 2
    for i in 0..=m {
        m = 5
        fmt.print(i)
    }
    fmt.println()
    var w u8 = 2
    for i in u8(0)..w + 1 {
        w = 9
        fmt.print(i)
    }
    for i in u8(0)..n_max {
        fmt.print(i)
    }
    fmt.println()
    sh := 1
    for i in u8(0)..1 << sh {
        sh = 3
        fmt.print(i)
    }
    fmt.println()
}
"#;
    assert_eq!(run("mutated", src), "01\n012\n012\n01201\n01");
}
