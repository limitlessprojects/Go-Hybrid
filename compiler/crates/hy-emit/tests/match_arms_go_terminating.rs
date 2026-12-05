//! An exhaustive guarded option `match` whose arms end in any Go terminating
//! statement (`panic(..)`, `if`/`else` that both return), not only a literal
//! `return`, gets the trailing `panic("unreachable")`, so Go does not report
//! `missing return`. An arm that can fall through still gets none.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn run(src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file = std::env::temp_dir().join(format!("hy_match_term_{}.go", std::process::id()));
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
fn panic_and_if_else_arms_terminate_the_match() {
    let src = r#"package main

fn f(o option[int]) int {
    match o {
        some(v) if v > 5: return 1
        some(v) if v > 3: return 5
        some(v): return v
        none: panic("no value")
    }
}

fn g(o option[int]) int {
    match o {
        some(v) if v > 5: return 1
        some(v) if v > 3: return 5
        some(v): {
            if v > 0 {
                return 2
            } else {
                return 3
            }
        }
        none: return 4
    }
}

fn h(o option[int]) int {
    match o {
        some(v) if v > 5: return 1
        none if false: return 9
        some(v): return v
        none: {
            if true {
                return 7
            } else {
                return 8
            }
        }
    }
}

fn k(o option[int]) int {
    match o {
        some(v) if v > 5: return 1
        some(v) if v > 3: fmt.println("mid")
        some(v): return v
        none: panic("no value")
    }
    return 0
}

fn nothing() option[int] {
    return none
}

fn main() {
    fmt.println(f(some(9)), f(some(4)), f(some(1)))
    fmt.println(g(some(9)), g(some(4)), g(some(1)), g(nothing()))
    fmt.println(h(some(9)), h(some(1)), h(nothing()))
    fmt.println(k(some(4)))
}
"#;
    assert_eq!(run(src), "1 5 1\n1 5 2 4\n1 1 7\nmid\n0");
}
