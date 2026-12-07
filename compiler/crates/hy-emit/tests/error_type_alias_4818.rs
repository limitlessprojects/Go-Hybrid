//! Regression tests for #4818: type aliases to `error` (direct or chained)
//! must work across `?`, `return _`, short `return v`, and bare-error `?` arity
//! in both functions and closures.

use hy_emit::emit_go;
use hy_syntax::parse_file;

fn emit(src: &str) -> String {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|d| panic!("parse failed: {:?}", d));
    emit_go(&ast).unwrap_or_else(|e| panic!("emit failed: {:?}", e))
}

#[test]
fn fn_error_alias_try_short_return_and_bare_error_arity_4818() {
    let src = r#"type failure = error
type e1 = error
type e2 = e1

fn val() (int, error) {
    return 1, nil
}

fn step() failure {
    return nil
}

fn outer() (int, failure) {
    x := val()?
    step()?
    return x, nil
}

fn short_and_blank(flag bool) (int, e2) {
    if flag {
        return _, nil
    }
    x := val()?
    return x
}

fn main() {
    _, _ = outer()
    _, _ = short_and_blank(true)
}
"#;
    let go = emit(src);
    assert!(go.contains("hyErr"), "expected `?` lowering in go:\n{go}");
    assert!(go.contains("step()"), "expected bare-error step()? call");
    assert!(!go.contains("_, hyErr"), "bare-error step()? must assign 1 target, got:\n{go}");
    assert!(go.contains("return 0, nil"), "expected `return _` zero-fill, got:\n{go}");
    assert!(go.contains("return x, nil"), "expected short return trailing nil, got:\n{go}");
}

#[test]
fn closure_error_alias_try_and_bare_error_arity_4818() {
    let src = r#"type e1 = error
type e2 = e1

fn val() (int, e2) {
    return 42, nil
}

fn run() (int, e2) {
    f := fn() e2 {
        _ = val()?
        return nil
    }
    f()?
    g := fn(ok bool) (int, e2) {
        if !ok {
            return _, nil
        }
        v := val()?
        return v
    }
    res := g(true)?
    return res
}

fn main() {
    _, _ = run()
}
"#;
    let go = emit(src);
    assert!(go.contains("hyErr"), "expected closure `?` lowering in go:\n{go}");
    assert!(go.contains("return 0, nil"), "expected closure `return _` zero-fill, got:\n{go}");
    assert!(go.contains("return v, nil"), "expected closure short return trailing nil, got:\n{go}");
}
