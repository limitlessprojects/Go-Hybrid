//! Regression tests for Issue #2315: post-closure block shadowing (`m := 1`)
//! must not overwrite the lexical capture environment snapshotted when the
//! closure literal (`FnLit`) was defined.

fn codes(src: &str) -> Vec<String> {
    let file = hy_syntax::parse_file("t.hy", src).expect("parse");
    hy_check::check_file(&file)
        .diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn post_closure_block_shadow_preserves_captured_env_e3001() {
    let src = r#"fn worker(m map[string]int, done chan<- bool) {
    m["worker"] = 1
    done <- true
}

fn main() {
    m := map[string]int{"init": 0}
    done := make(chan bool, 1)
    if true {
        f := fn() {
            task worker(m, done)
        }
        f()
        m := 1
        _ = m
    }
    m["main"] = 2
    <-done
}
"#;
    assert_eq!(codes(src), vec!["HYB-E3001"]);
}

#[test]
fn post_closure_block_shadow_after_move_preserves_e3003() {
    let src = r#"fn worker(m map[string]int, done chan<- bool) {
    m["worker"] = 1
    done <- true
}

fn main() {
    m := map[string]int{"init": 0}
    done := make(chan bool, 1)
    task worker(move m, done)
    if true {
        f := fn() {
            m["closure"] = 2
        }
        f()
        m := map[string]int{"fresh": 3}
        _ = m
    }
    <-done
}
"#;
    let diags = codes(src);
    assert!(
        diags.iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003, got {diags:?}"
    );
}

#[test]
fn closure_after_shadow_captures_shadowed_primitive_accepts() {
    let src = r#"fn worker(x int, done chan<- bool) {
    _ = x
    done <- true
}

fn main() {
    m := map[string]int{"init": 0}
    done := make(chan bool, 1)
    if true {
        m := 1
        f := fn() {
            task worker(m, done)
        }
        f()
    }
    m["main"] = 2
    <-done
}
"#;
    assert_eq!(codes(src), Vec::<String>::new());
}
