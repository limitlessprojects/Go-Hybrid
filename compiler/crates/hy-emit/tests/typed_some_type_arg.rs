//! `some(x)` in a slot typed `option[T]` spells the type argument: Go
//! infers the prelude `some`'s `v` from `x` alone, so `some(1)` is an
//! `option[int]` and `var o option[f64] = some(1)` failed `go build`.
//! Covers typed var decls (incl. an alias), returns (fn and closure), and
//! slice / struct-field / map-value elements.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn run(name: &str, src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file =
        std::env::temp_dir().join(format!("hy_typed_some_{name}_{}.go", std::process::id()));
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
fn some_in_typed_composite_slots_and_returns() {
    let src = r#"package main

struct cfg {
    rate option[f64]
}

fn half() option[f64] {
    return some(1)
}

fn main() {
    var o option[f64] = some(1)
    xs := []option[f64]{some(2)}
    c := cfg{rate: some(3)}
    m := map[string]option[u8]{"a": some(4)}
    fmt.println(o.unwrap() / 2, xs[0].unwrap() / 4, c.rate.unwrap() / 2, m["a"].unwrap(), half().unwrap() / 2)
}
"#;
    assert_eq!(run("a", src), "0.5 0.5 1.5 4 0.5\n");
}

#[test]
fn some_in_alias_decls_and_closure_returns() {
    let src = r#"package main

type of = option[f64]

fn pick(b bool) option[f64] {
    if b {
        return some(2)
    }
    return none
}

fn main() {
    var a of = some(5)
    f := fn() option[u8] {
        return some(7)
    }
    var s option[string] = some("x")
    fmt.println(a.unwrap() / 2, f().unwrap(), pick(true).unwrap() / 4, s.unwrap())
}
"#;
    assert_eq!(run("b", src), "2.5 7 0.5 x\n");
}

/// A type name a local or param shadows is no longer a type at the use
/// site, so `some` stays bare there (Go infers the same `T`). A nested
/// `some(some(1))` and a result through an alias spell `T` too.
#[test]
fn some_with_shadowed_type_names_nested_and_alias_results() {
    let src = r#"package main

type score = int
type user_id = int
type of = option[f64]

struct user {
    id option[user_id]
}

fn best(score score) option[score] {
    if score > 3 {
        return some(0)
    }
    return some(score)
}

fn shadow_int() option[int] {
    int := 3
    _ = int
    return some(1)
}

fn aliased() of {
    return some(1)
}

fn main() {
    user_id := 7
    u := user{id: some(0)}
    var n option[option[f64]] = some(some(1))
    fmt.println(best(5).unwrap(), best(1).unwrap(), user_id, u.id.unwrap(), shadow_int().unwrap())
    fmt.println(n.unwrap().unwrap() / 2, aliased().unwrap() / 2)
}
"#;
    assert_eq!(run("c", src), "0 1 7 0 1\n0.5 0.5\n");
}
