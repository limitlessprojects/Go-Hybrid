//! T2/X4: an untyped float constant with an integral value converts to an
//! integer type implicitly, as in Go (`var x int = 2.0` builds). Fractional
//! or out-of-range constants and typed float values still reject.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    check_file(&ast)
}

fn main_body(body: &str) -> String {
    format!(
        "struct p {{\n    n int\n}}\nfn take(n int) int {{\n    return n\n}}\nfn three() int {{\n    return 3.0\n}}\nfn main() {{\n{body}\n}}\n"
    )
}

#[test]
fn integral_untyped_float_constants_fit_integer_slots() {
    for body in [
        "    var x int = 2.0\n    fmt.println(x)",
        "    var x i64 = 1e3\n    fmt.println(x)",
        "    var x u8 = 4.0 / 2\n    fmt.println(x)",
        "    const half = 4.0\n    var x int = half\n    fmt.println(x)",
        "    x := 3\n    x = 5.0\n    fmt.println(x, three())",
        "    fmt.println(take(2.0))",
        "    xs := []int{1.0, 2}\n    m := map[int]int{1.0: 2.0}\n    v := p{n: 3.0}\n    fmt.println(xs, m, v)",
        "    xs := make([]int, 3.0, 4.0)\n    m := map[int]int{1: 2}\n    s := \"abc\"\n    fmt.println(xs[1.0], xs[1.0:2.0], m[1.0], s[2.0], 1 << 2.0)",
        "    var x i64 = -9223372036854775808.0\n    fmt.println(x)",
        "    ch := make(chan int, 1)\n    ch <- 2.0\n    fmt.println(<-ch)",
        "    x := 3\n    fmt.println(x * 2.0, x + 1.0, x % 2.0, 2.0 * x, x == 3.0)",
        "    x := 5\n    x += 1.0\n    x <<= 1.0\n    fmt.println(x)",
    ] {
        let src = main_body(body);
        let r = check(&src);
        assert_eq!(r.verdict, Verdict::Accept, "expected accept for:\n{src}\ngot: {:?}", r.diagnostics);
    }
}

#[test]
fn fractional_typed_or_out_of_range_floats_still_reject() {
    for body in [
        "    var x int = 2.5\n    fmt.println(x)",
        "    var x u8 = 300.0\n    fmt.println(x)",
        "    fmt.println(take(2.5))",
        "    xs := []int{1, 2}\n    fmt.println(xs[0.5])",
        "    arr := [2]int{1, 2}\n    fmt.println(arr[2.0])",
        "    xs := make([]int, 2.5)\n    fmt.println(xs)",
        "    x := 1\n    fmt.println(x << 2.5)",
        "    xs := []int{1.5}\n    fmt.println(xs)",
        "    var x int = 9223372036854775808.0\n    fmt.println(x)",
        "    var x u64 = 18446744073709551616.0\n    fmt.println(x)",
        "    fmt.println(i64(9223372036854775808.0))",
        "    x := 3\n    fmt.println(x * 2.5)",
        "    x := 7\n    fmt.println(x % 2.5)",
        "    x := 1\n    x += 1.5\n    fmt.println(x)",
        "    f := 2.0\n    var n int = f\n    fmt.println(n)",
        "    const h f64 = 2.0\n    var n int = h\n    fmt.println(n)",
        "    f := 2.0\n    n := 3\n    fmt.println(n + f)",
        "    fmt.println(2.0 % 3)",
        "    x := 3\n    y := x * 2.0\n    var f f64 = y\n    fmt.println(f)",
    ] {
        let src = main_body(body);
        let r = check(&src);
        assert_eq!(r.verdict, Verdict::Reject, "expected reject for:\n{src}");
    }
}
