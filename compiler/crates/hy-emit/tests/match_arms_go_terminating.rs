//! An exhaustive guarded option `match` whose arms end in any Go terminating
//! statement (`panic(..)`, `if`/`else` that both return), not only a literal
//! `return`, gets the trailing `panic("unreachable")`, so Go does not report
//! `missing return`. An arm that can fall through still gets none.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn run(name: &str, src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file =
        std::env::temp_dir().join(format!("hy_match_term_{name}_{}.go", std::process::id()));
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
    assert_eq!(run("arms", src), "1 5 1\n1 5 2 4\n1 1 7\nmid\n0");
}

/// A `panic` the program has rebound (closure local, match binding, user
/// fn) is an ordinary call: its arm falls through, so no trailing
/// `panic("unreachable")` may follow the match.
#[test]
fn shadowed_panic_does_not_terminate_an_arm() {
    let locals = r#"package main

fn nothing() option[int] {
    return none
}

fn f(o option[int]) {
    match o {
        some(v) if v > 5: return
        some(v) if v > 3: return
        some(v): return
        none: {
            panic := fn(s string) {
                fmt.println("local", s)
            }
            panic("d")
        }
    }
    fmt.println("after")
}

fn g(o option[fn()]) {
    match o {
        some(panic) if true: panic()
        none if false: return
        some(panic): panic()
        none: return
    }
    fmt.println("after")
}

fn hi() {
    fmt.println("bound")
}

fn main() {
    f(nothing())
    g(some(hi))
}
"#;
    assert_eq!(run("locals", locals), "local d\nafter\nbound\nafter");
    let user_fn = r#"package main

fn panic(s string) {
    fmt.println("user", s)
}

fn f(o option[int]) {
    match o {
        some(v) if v > 5: panic("a")
        some(v) if v > 3: panic("b")
        some(v): panic("c")
        none: panic("d")
    }
    fmt.println("after")
}

fn main() {
    f(some(9))
}
"#;
    assert_eq!(run("user_fn", user_fn), "user a\nafter");
}

/// A `panic` local whose block has closed shadows nothing at the match: the
/// builtin `panic` arms still terminate it, so a value fn needs no return
/// after the match (Go would otherwise say `missing return`).
#[test]
fn closed_local_panic_leaves_builtin_panic_terminating() {
    let src = r#"package main

fn pick(o option[int]) int {
    {
        panic := fn(s string) {
            fmt.println("local", s)
        }
        panic("a")
    }
    match o {
        some(v) if v > 5: return 1
        some(v) if v > 3: return 5
        some(v): return v
        none: {
            {
                panic := fn(s string) {
                    fmt.println("inner", s)
                }
                panic("b")
            }
            panic("none")
        }
    }
}

fn main() {
    fmt.println(pick(some(9)), pick(some(4)), pick(some(2)))
}
"#;
    assert_eq!(run("closed", src), "local a\nlocal a\nlocal a\n1 5 2");
}
