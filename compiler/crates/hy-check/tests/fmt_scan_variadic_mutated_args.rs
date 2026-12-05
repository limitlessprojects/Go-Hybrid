//! Regression tests for variadic in-place writes in `fmt.scan*` / `fmt.sscan*` / `fmt.fscan*`:
//! - Passing `&constVar` to `fmt.sscanf` / `fmt.sscan` / `fmt.scan` must reject with `HYB-E3006`
//!   (T22 deep immutability), including for the 2nd+ variadic destination argument.
//! - Calling `fmt.sscanf("1 2", "%d %d", &a, &b)` on captured variables inside an unmanaged
//!   foreign Go callback (`http.handle_func`) must reject with `HYB-E3013` (A5 Go-escape).

use hy_check::check_file;
use hy_syntax::parse_file;

fn codes(src: &str) -> Vec<String> {
    let ast = parse_file("t.hy", src).unwrap_or_else(|d| panic!("parse failed: {:?}", d));
    check_file(&ast).diagnostics.into_iter().map(|d| d.code).collect()
}

#[test]
fn fmt_sscanf_mutating_const_first_and_second_dest_rejected() {
    let src = r#"
import "fmt"

struct pair {
    a int
    b int
}

fn main() {
    const p = pair{a: 0, b: 0}
    _, _ = fmt.sscanf("1 2", "%d %d", &p.a, &p.b)
}
"#;
    let ds = codes(src);
    let e3006 = ds.iter().filter(|c| c.as_str() == "HYB-E3006").count();
    assert_eq!(
        e3006, 2,
        "expected 2 HYB-E3006 diagnostics for fmt.sscanf writing const &p.a and &p.b, got {:?}",
        ds
    );
}

#[test]
fn fmt_sscan_and_scan_mutating_const_rejected() {
    let src = r#"
import "fmt"

struct box {
    x int
}

fn main() {
    const bx = box{x: 0}
    const by = box{x: 0}
    _, _ = fmt.sscan("42", &bx.x)
    _, _ = fmt.scan(&by.x)
}
"#;
    let ds = codes(src);
    let e3006 = ds.iter().filter(|c| c.as_str() == "HYB-E3006").count();
    assert_eq!(
        e3006, 2,
        "expected 2 HYB-E3006 diagnostics for fmt.sscan/fmt.scan writing const &bx.x and &by.x, got {:?}",
        ds
    );
}

#[test]
fn a5_foreign_callback_mutating_captured_var_via_fmt_sscanf_rejected() {
    let src = r#"
import "fmt"
import "net/http"

fn main() {
    n := 0
    http.handle_func("/scan", fn() {
        _, _ = fmt.sscanf("99", "%d", &n)
    })
}
"#;
    let ds = codes(src);
    assert!(
        ds.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013 for fmt.sscanf mutating captured &n inside unmanaged http.handle_func, got {:?}",
        ds
    );
}

#[test]
fn a5_foreign_callback_mutating_second_variadic_dest_rejected() {
    let src = r#"
import "fmt"
import "net/http"

fn main() {
    shared := 0
    http.handle_func("/scan2", fn() {
        local := 0
        _, _ = fmt.sscanf("1 2", "%d %d", &local, &shared)
    })
}
"#;
    let ds = codes(src);
    assert!(
        ds.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013 for fmt.sscanf mutating 2nd variadic dest &shared inside unmanaged http.handle_func, got {:?}",
        ds
    );
}

#[test]
fn fmt_sprintf_reading_const_and_captured_var_allowed() {
    let src = r#"
import "fmt"
import "net/http"

fn main() {
    const x = 42
    _ = fmt.sprintf("%d", x)
    http.handle_func("/ok", fn() {
        _ = fmt.sprintf("%d", x)
    })
}
"#;
    let ds = codes(src);
    assert!(
        !ds.iter().any(|c| c == "HYB-E3006" || c == "HYB-E3013"),
        "read-only fmt.sprintf should not trigger HYB-E3006 or HYB-E3013, got {:?}",
        ds
    );
}
