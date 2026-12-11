//! #5098: `for i in lo..hi` must evaluate `lo` before `hi`.
//!
//! `emit_for` hoists `hi` into `hyHi := hi` when it has a call or receive (the
//! hoist added for #730), but it left `lo` inline in the loop head. The emitted
//! Go therefore ran `hi` before `lo` and, when `hi` has a side effect that the
//! `lo` expression reads, ran the wrong number of iterations.
//!
//! SPEC-LANGUAGE.md E3b: "hoists happen in evaluation order".

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const PROGRAM: &str = r#"struct ctr {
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
}
"#;

#[test]
fn exclusive_range_evaluates_lo_before_hi() {
    let dir: PathBuf = std::env::temp_dir().join(format!("hyb-5098-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("range_bound_order.hy");
    fs::write(&src, PROGRAM).unwrap();
    let bin = dir.join("range_bound_order");

    let build = Command::new(env!("CARGO_BIN_EXE_hyb"))
        .arg("build")
        .arg(&src)
        .arg("-o")
        .arg(&bin)
        .current_dir(&dir)
        .output()
        .expect("run hyb build");
    assert!(
        build.status.success(),
        "hyb build failed\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&bin).output().expect("run the range_bound_order binary");
    let _ = fs::remove_dir_all(&dir);
    assert!(run.status.success(), "binary exited {:?}", run.status);

    let stdout = String::from_utf8(run.stdout).expect("UTF-8 stdout");
    let got: Vec<&str> = stdout.lines().map(str::trim_end).collect();
    assert_eq!(
        got,
        vec!["lo hi 0 1", "hi 0 1"],
        "#5098: `lo` must be evaluated before the hoisted `hi`; \
         got {stdout:?}"
    );
}
