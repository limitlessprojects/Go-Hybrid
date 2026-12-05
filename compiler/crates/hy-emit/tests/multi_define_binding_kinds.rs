//! A multi-name define keeps each name's map/set/chan kind: `m, err :=
//! load()` (first result of a user fn) and pairwise `a, n := map..{..}, 1`.
//! Single-var `for k in m` must yield keys (LX13), `len(s)` on a set must
//! lower to the prelude, and a chan range binds the received value.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

#[test]
fn multi_name_define_keeps_binding_kinds() {
    let src = r#"package main

fn load() (map[string]int, error) {
    return map[string]int{"k": 7}, nil
}

fn mkset() (set[int], int) {
    return set[int]{}, 3
}

fn feed() (chan int, error) {
    c := make(chan int, 1)
    c <- 5
    close(c)
    return c, nil
}

fn main() {
    m, err := load()
    if err != nil {
        return
    }
    for k in m {
        fmt.println(k)
    }
    a, n := map[string]int{"j": 1}, 1
    for k in a {
        fmt.println(k, n)
    }
    s, c := mkset()
    s.insert(c)
    fmt.println(len(s))
    ch, e2 := feed()
    if e2 != nil {
        return
    }
    for v in ch {
        fmt.println(v)
    }
}
"#;
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file = std::env::temp_dir().join(format!("hy_multi_define_{}.go", std::process::id()));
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
    assert_eq!(String::from_utf8_lossy(&out.stdout), "k\nj 1\n1\n5\n");
}
