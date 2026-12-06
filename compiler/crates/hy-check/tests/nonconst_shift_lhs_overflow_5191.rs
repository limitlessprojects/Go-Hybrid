//! Regression tests for #5191:
//! Untyped constant operands in non-constant shift expressions (`300 << s`,
//! `1 << s + 300`, `take(1 << s + 300)`, `x + (300 << s)`, `300 >> s`,
//! `b = 300 << s`) take the outer context type in Go and must reject with
//! `HYB-E6002` when they overflow that type.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src).expect("must parse");
    check_file(&ast)
}

fn assert_rejects_e6002(src: &str) {
    let r = check(src);
    let codes: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect();
    assert!(
        codes.contains(&"HYB-E6002"),
        "expected HYB-E6002, got {codes:?} for:\n{src}"
    );
    assert_eq!(r.verdict, Verdict::Reject);
}

fn assert_accepts(src: &str) {
    let r = check(src);
    let codes: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect();
    assert!(
        codes.is_empty(),
        "expected 0 errors, got {codes:?} for:\n{src}"
    );
    assert_eq!(r.verdict, Verdict::Accept);
}

#[test]
fn nonconst_shift_untyped_constant_overflow_rejects_e6002() {
    // 1. Primary repro: var b u8 = 300 << s
    assert_rejects_e6002(
        "fn main() {\n    s := 3\n    var b u8 = 300 << s\n    fmt.println(b)\n}\n",
    );

    // 2. Constant sibling of shift: var b u8 = 1 << s + 300
    assert_rejects_e6002(
        "fn main() {\n    s := 3\n    var b u8 = 1 << s + 300\n    fmt.println(b)\n}\n",
    );

    // 3. Call argument: take(1 << s + 300) with take(v u8)
    assert_rejects_e6002(
        "fn take(v u8) { fmt.println(v) }\nfn main() {\n    s := 3\n    take(1 << s + 300)\n}\n",
    );

    // 4. Typed operand: x + (300 << s) with var x u8
    assert_rejects_e6002(
        "fn main() {\n    s := 3\n    var x u8 = 1\n    y := x + (300 << s)\n    fmt.println(y)\n}\n",
    );

    // 5. Right shift: var x i8 = 300 >> s
    assert_rejects_e6002(
        "fn main() {\n    s := 3\n    var x i8 = 300 >> s\n    fmt.println(x)\n}\n",
    );

    // 6. Assignment: b = 300 << s
    assert_rejects_e6002(
        "fn main() {\n    s := 3\n    var b u8 = 0\n    b = 300 << s\n    fmt.println(b)\n}\n",
    );
}

#[test]
fn nonconst_shift_in_range_and_shift_rhs_accept() {
    // In-range untyped constants in u8 / i8 non-constant shifts must accept
    assert_accepts(
        "fn main() {\n    s := 3\n    var b u8 = 200 << s\n    var c u8 = 1 << s + 10\n    var d i8 = -100 >> s\n    b = 255 << s\n    fmt.println(b, c, d)\n}\n",
    );

    // Right-hand side of shift (shift count) does NOT take the outer u8 context type
    assert_accepts(
        "fn main() {\n    s := 1\n    var b u8 = 1 << (s + 300)\n    fmt.println(b)\n}\n",
    );
}
