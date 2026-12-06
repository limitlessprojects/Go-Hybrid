use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::{fs, process::Command};

#[test]
fn errors_wrap_evaluates_operands_in_written_order_and_preserves_identity() {
    let src = r#"package main
import "errors"
import "fmt"

struct counter { n int }
fn cause(c *counter, sentinel error) error {
    c.n += 1
    return sentinel
}
fn message_at(c *counter) string {
    return fmt.sprintf("step %d at 50%%", c.n)
}
fn main() {
    c := counter{n: 0}
    sentinel := errors.new("stopped")
    a := errors.wrap(cause(&c, sentinel), message_at(&c))
    b := errors.wrap(err=cause(&c, sentinel), msg=message_at(&c))
    d := errors.wrap(msg=message_at(&c), err=cause(&c, sentinel))
    fmt.println(a, errors.is(a, sentinel))
    fmt.println(b, errors.is(b, sentinel))
    fmt.println(d, errors.is(d, sentinel))
    fmt.println(c.n)
}
"#;
    let go = emit_go(&parse_file("wrap.hy", src).expect("parse")).expect("emit");
    let path = std::env::temp_dir().join(format!("hy_wrap_order_{}.go", std::process::id()));
    fs::write(&path, go).expect("write emitted Go");
    let result = Command::new("go").arg("run").arg(&path).output();
    fs::remove_file(path).expect("remove emitted Go");
    let out = result.expect("run emitted Go");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).lines().collect::<Vec<_>>(),
        [
            "step 1 at 50%: stopped true",
            "step 2 at 50%: stopped true",
            "step 2 at 50%: stopped true",
            "3",
        ]
    );
}
