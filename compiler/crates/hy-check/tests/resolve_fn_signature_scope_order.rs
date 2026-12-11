//! Regression tests for #3876 (`resolve.rs`: `check_file_undefined_names`
//! and the `Expr::FnLit` arm): a receiver/parameter/named-result name's
//! scope begins AFTER the function signature (Go spec), so referencing it
//! inside the signature's own type expressions — e.g. the array length of
//! `[n + 1]int` — is `undefined: n` at `go build` and must be HYB-E1001
//! at `hyb check` (GUARANTEES Row 13 BUILDABLE, fail-closed).

use hy_check::check_file;
use hy_syntax::parse_file;

fn codes(src: &str) -> Vec<String> {
    let file = parse_file("test.hy", src).expect("parses");
    check_file(&file)
        .diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect()
}

fn has_e1001_about(src: &str, name: &str) -> bool {
    let file = parse_file("test.hy", src).expect("parses");
    check_file(&file).diagnostics.iter().any(|d| {
        d.code.to_string() == "HYB-E1001" && d.message.contains(&format!("`{name}`"))
    })
}

#[test]
fn rejects_param_name_used_in_own_signature_array_length() {
    assert!(
        has_e1001_about(
            r#"import "fmt"
fn foo(n int, a [n + 1]int) {
    fmt.println(n, len(a))
}
fn main() {
    fmt.println(1)
}
"#,
            "n"
        ),
        "parameter `n` in `[n + 1]int` is out of scope in the signature itself"
    );
}

#[test]
fn rejects_unnamed_result_type_using_a_param_name() {
    // The result-position signature is checked with the same rule: a bare
    // `fn foo(n int) [n + 1]int` result type must reject `n` too.
    assert!(
        has_e1001_about(
            r#"import "fmt"
fn bar(n int) [n + 1]int {
    fmt.println(n)
    return [1]int{2}
}
fn main() {
    fmt.println(1)
}
"#,
            "n"
        ),
        "result-type array length `[n + 1]int` rejects `n` (same Go scoping rule)"
    );
}

#[test]
fn rejects_closure_param_used_in_own_signature_array_length() {
    assert!(
        has_e1001_about(
            r#"import "fmt"
fn main() {
    f := fn(m int, b [m + 1]int) {
        fmt.println(m, len(b))
    }
    _ = f
    fmt.println(1)
}
"#,
            "m"
        ),
        "closure parameter `m` is not in scope inside the closure signature"
    );
}

#[test]
fn accepts_file_consts_and_body_uses_of_signature_names() {
    let diags = codes(
        r#"import "fmt"
const k = 2
fn sized(n int, a [k + 1]int) {
    fmt.println(n, len(a))
}
fn useit(n int) int {
    return n + 1
}
fn main() {
    var a [3]int
    sized(1, a)
    fmt.println(useit(2))
    f := fn(n int, b [2]int) int {
        return n + len(b)
    }
    var c [2]int
    fmt.println(f(1, c))
}
"#,
    );
    assert!(
        diags.is_empty(),
        "outer `const k` in a signature length, and signature-name uses inside \
         the body (the seeded scope) must all pass; got {diags:?}"
    );
}

#[test]
fn accepts_generic_fn_signatures() {
    let diags = codes(
        r#"import "fmt"
fn id[t any](x t) t {
    return x
}
fn last[t any](xs []t) t {
    return xs[len(xs) - 1]
}
fn main() {
    fmt.println(id(1))
    fmt.println(last([]int{1, 2}))
}
"#,
    );
    assert!(
        diags.is_empty(),
        "generic type params stay in scope for the signature itself; got {diags:?}"
    );
}
