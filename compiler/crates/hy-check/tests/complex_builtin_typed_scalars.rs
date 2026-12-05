//! Regression tests for typed non-complex / non-float / mismatched-float
//! arguments to Go's built-in `real`, `imag`, and `complex` functions.
//!
//! Go §Complex numbers requires:
//! - `real(c)` / `imag(c)`: argument must have complex type (`complex64` or
//!   `complex128`), or be an untyped numeric constant representable as complex.
//!   Passing a typed integer or float (`var x int`, `var f float64`, `int(1)`,
//!   `float32(2.0)`, `real(c)`) fails `go build`.
//! - `complex(r, i)`: both arguments must have the same floating-point type
//!   (`float32` or `float64`), or untyped numeric constants. Passing a typed
//!   integer/complex (`var x int`, `complex(c, 0)`) or mismatched float types
//!   (`complex(float32(1), float64(2))`) fails `go build`.

use hy_check::check_file;
use hy_syntax::parse_file;

fn check_source(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("test.hy", src).expect("test snippet must parse");
    check_file(&ast)
}

fn has_e1002(src: &str, needle: &str) -> bool {
    let r = check_source(src);
    r.diagnostics
        .iter()
        .any(|d| d.code == "HYB-E1002" && d.message.contains(needle))
}

#[test]
fn real_and_imag_reject_typed_int_and_float() {
    let cases = [
        r#"package main
import "fmt"
fn main() {
    var x int = 1
    fmt.println(real(x))
}
"#,
        r#"package main
import "fmt"
fn main() {
    var f float64 = 1.5
    fmt.println(imag(f))
}
"#,
        r#"package main
import "fmt"
fn main() {
    fmt.println(real(int64(7)))
}
"#,
        r#"package main
import "fmt"
fn main() {
    var c complex128 = complex(1.0, 2.0)
    fmt.println(real(real(c)))
}
"#,
    ];
    for src in cases {
        assert!(
            has_e1002(src, "must be complex"),
            "expected HYB-E1002 (must be complex) for:\n{src}\ngot: {:?}",
            check_source(src).diagnostics
        );
    }
}

#[test]
fn complex_rejects_typed_int_and_complex_args() {
    let cases = [
        r#"package main
import "fmt"
fn main() {
    var x int = 1
    fmt.println(complex(x, 2))
}
"#,
        r#"package main
import "fmt"
fn main() {
    fmt.println(complex(1, uint32(2)))
}
"#,
        r#"package main
import "fmt"
fn main() {
    var c complex128 = complex(1.0, 2.0)
    fmt.println(complex(c, 0))
}
"#,
    ];
    for src in cases {
        assert!(
            has_e1002(src, "must be float"),
            "expected HYB-E1002 (must be float) for:\n{src}\ngot: {:?}",
            check_source(src).diagnostics
        );
    }
}

#[test]
fn complex_rejects_mismatched_float_widths() {
    let cases = [
        r#"package main
import "fmt"
fn main() {
    var a float32 = 1.0
    var b float64 = 2.0
    fmt.println(complex(a, b))
}
"#,
        r#"package main
import "fmt"
fn main() {
    fmt.println(complex(float64(1), float32(2)))
}
"#,
    ];
    for src in cases {
        assert!(
            has_e1002(src, "mismatched types"),
            "expected HYB-E1002 (mismatched types) for:\n{src}\ngot: {:?}",
            check_source(src).diagnostics
        );
    }
}

#[test]
fn real_imag_complex_accept_valid_forms() {
    let src = r#"package main
import "fmt"
fn main() {
    var c64 complex64 = complex(float32(1), float32(2))
    var c128 complex128 = complex(float64(1), 2)
    var f32 float32 = 1.5
    var f64 float64 = 2.5
    fmt.println(real(c64), imag(c64), real(c128), imag(c128))
    fmt.println(real(1), imag(1.5), complex(1, 2), complex(f32, 2), complex(1, f64))
}
"#;
    let r = check_source(src);
    assert!(
        r.diagnostics.is_empty(),
        "valid real/imag/complex calls should produce 0 diagnostics, got: {:?}",
        r.diagnostics
    );
}
