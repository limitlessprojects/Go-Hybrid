//! `for i in lo..hi` evaluates `lo` before `hi`, also when `hi` is hoisted
//! into `hyHi := hi` (a call, a receive, or a bound that names the loop
//! variable). The inclusive form already did.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn run(src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file = std::env::temp_dir().join(format!("hy_range_order_{}.go", std::process::id()));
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
fn hoisted_hi_runs_after_lo() {
    let src = r#"package main

struct ctr {
    n int
}

fn (c *ctr) lo() int {
    fmt.print("lo ")
    return 0
}

fn (c *ctr) hi() int {
    fmt.print("hi ")
    c.n = 1
    return 2
}

fn main() {
    c := ctr{n: 0}
    for i in c.lo()..c.hi() {
        fmt.print(i, " ")
    }
    fmt.println()
    c.n = 0
    for i in c.n..c.hi() {
        fmt.print(i, " ")
    }
    fmt.println()
    c.n = 0
    for i in c.lo()..=c.hi() {
        fmt.print(i, " ")
    }
    fmt.println()
}
"#;
    assert_eq!(run(src), "lo hi 0 1 \nhi 0 1 \nlo hi 0 1 2");
}
