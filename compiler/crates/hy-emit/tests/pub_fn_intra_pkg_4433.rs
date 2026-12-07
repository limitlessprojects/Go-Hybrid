//! Regression tests for #4433: in `--package` mode (`export_pub == true`),
//! intra-package references to top-level `pub fn` declarations must emit the
//! exported PascalCase Go identifier (`to_go_name`) rather than the raw `.hy`
//! name, while respecting local/parameter shadowing, non-pub helpers, and
//! non-package mode (`emit_go`).

use hy_emit::{emit_go, emit_go_package};
use hy_syntax::parse_file;
use std::process::Command;

fn parse(src: &str) -> hy_syntax::File {
    parse_file("pkg_4433.hy", src).unwrap_or_else(|d| panic!("parse failed: {:?}", d))
}

#[test]
fn package_mode_translates_intra_package_pub_fn_references() {
    let src = r#"import "errors"

struct item_box {
    val int
}

pub fn add_one(x int) int {
    return x + 1
}

pub fn add_two(x int) int {
    return add_one(add_one(x))
}

pub fn id_val[t any](x t) t {
    return x
}

pub fn use_generic() u8 {
    return id_val[u8](3)
}

pub fn bump_box(b *item_box) int {
    b.val = b.val + 1
    return b.val
}

pub fn auto_addr_caller() int {
    b := item_box{val: 10}
    return bump_box(b)
}

pub fn is_even(n int) bool {
    if n == 0 {
        return true
    }
    return is_odd(n - 1)
}

pub fn is_odd(n int) bool {
    if n == 0 {
        return false
    }
    return is_even(n - 1)
}

pub fn may_fail(flag bool) (int, error) {
    if !flag {
        return 0, errors.new("bad")
    }
    return 42, nil
}

pub fn try_caller(flag bool) (int, error) {
    v := may_fail(flag)?
    return add_one(v), nil
}

pub fn fn_value_and_defer_task() int {
    f := add_one
    defer add_one(5)
    task add_one(6)
    return f(7)
}

fn private_helper(x int) int {
    return add_one(x)
}

pub fn shadowed_local(add_one int) int {
    return add_one + 1
}

pub fn shadowed_closure() int {
    g := fn(add_one int) int {
        return add_one + 2
    }
    return g(5) + private_helper(1)
}
"#;
    let file = parse(src);
    let go_pkg = emit_go_package(&file, "demo", "hybrid.program").expect("emit_go_package");

    assert!(go_pkg.contains("func AddOne(x int) int"), "missing AddOne:\n{go_pkg}");
    assert!(go_pkg.contains("return AddOne(AddOne(x))"), "unexported add_one call:\n{go_pkg}");
    assert!(go_pkg.contains("return IDVal[uint8](3)"), "generic pub fn call failed:\n{go_pkg}");
    assert!(go_pkg.contains("return BumpBox(&b)"), "pointer auto-addr pub fn call failed:\n{go_pkg}");
    assert!(go_pkg.contains("return IsOdd((n - 1))") || go_pkg.contains("return IsOdd(n - 1)"), "mutual rec failed:\n{go_pkg}");
    assert!(go_pkg.contains("MayFail(flag)"), "try hoist pub fn call failed:\n{go_pkg}");
    assert!(go_pkg.contains("f := AddOne"), "first-class fn value failed:\n{go_pkg}");
    assert!(go_pkg.contains("defer AddOne(5)"), "defer pub fn call failed:\n{go_pkg}");
    assert!(go_pkg.contains("go AddOne(6)"), "task pub fn call failed:\n{go_pkg}");
    assert!(go_pkg.contains("func private_helper(x int) int"), "non-pub should stay unexported:\n{go_pkg}");
    assert!(go_pkg.contains("return (add_one + 1)") || go_pkg.contains("return add_one + 1"), "param shadow should stay unexported:\n{go_pkg}");
    assert!(go_pkg.contains("return (add_one + 2)") || go_pkg.contains("return add_one + 2"), "closure param shadow should stay unexported:\n{go_pkg}");
    assert!(go_pkg.contains("private_helper(1)"), "call to non-pub helper should stay unexported:\n{go_pkg}");

    // Verify the emitted Go package actually compiles with go build.
    let tmp = std::env::temp_dir().join(format!("hy_emit_4433_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("go.mod"), "module demo\n\ngo 1.21\n").unwrap();
    std::fs::write(tmp.join("demo.go"), &go_pkg).unwrap();
    let out = Command::new("go")
        .args(["build", "."])
        .current_dir(&tmp)
        .output()
        .expect("go build invocation");
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(
        out.status.success(),
        "go build failed:\nstdout={}\nstderr={}\ngo:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
        go_pkg
    );

    // Non-package mode (`emit_go`) must keep `pub fn` and its call sites unexported.
    let go_bin = emit_go(&file).expect("emit_go");
    assert!(go_bin.contains("func add_one(x int) int"), "emit_go shouldn't export add_one:\n{go_bin}");
    assert!(go_bin.contains("return add_one(add_one(x))"), "emit_go shouldn't rewrite add_one call:\n{go_bin}");
}
