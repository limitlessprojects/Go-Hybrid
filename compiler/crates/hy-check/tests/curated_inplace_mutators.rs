//! Regression tests for #5049, #5056 and #5054:
//! curated stdlib functions that write in place — `hex.encode`/`decode`,
//! `json.unmarshal`, `fmt.append*`, `strconv.append_*`, `errors.as`, and
//! the variadic `fmt.*scan*` family — bypassed HYB-E3006 (`const`
//! immutability) and HYB-E3013 (captured-binding escape into a foreign Go
//! callback). `package_mutated_arg` now lists them, `package_mutated_args_from`
//! covers the variadic scan tail, and `call_mutates_captured` resolves the
//! pointee of `&v` out-params.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> (Verdict, Vec<hy_diag::Diagnostic>) {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    let res = check_file(&ast);
    (res.verdict, res.diagnostics)
}

#[test]
fn const_writes_through_curated_mutators_reject_e3006() {
    let cases = [
        // #5049 repro 1: hex.decode into a package const across tasks
        r#"
import "encoding/hex"
const shared_dst = []byte{0, 0}
fn worker() {
    _, _ = hex.decode(shared_dst, []byte("abcd"))
}
fn main() {
    task worker()
    task worker()
}
"#,
        // strconv.append_int into a const backing array
        r#"
import "strconv"
const shared_buf = []byte{}
fn worker() {
    _ = strconv.append_int(shared_buf[:0], 42, 10)
}
fn main() {
    task worker()
    task worker()
}
"#,
        // fmt.append into a const slice
        r#"
import "fmt"
const dst = []byte{}
fn main() {
    _ = fmt.append(dst, "x")
}
"#,
        // #5054: fmt.sscanf out-params into const struct fields
        r#"
import "fmt"
struct p { a int  b int }
const cp = p{a: 1, b: 2}
fn main() {
    _, _ = fmt.sscanf("1 2", "%d %d", &cp.a, &cp.b)
}
"#,
    ];
    for (idx, src) in cases.iter().enumerate() {
        let (verdict, diags) = check(src);
        assert_eq!(
            verdict,
            Verdict::Reject,
            "const-write case #{idx} should reject, got Accept:\n{src}"
        );
        assert!(
            diags.iter().any(|d| d.code == "HYB-E3006"),
            "const-write case #{idx} should emit HYB-E3006: {diags:?}\n{src}"
        );
    }
}

#[test]
fn captured_writes_inside_foreign_callbacks_reject_e3013() {
    let cases = [
        // #5049 repro 2: json.unmarshal writes captured `c` — the `&c`
        // out-param must resolve to the captured binding
        r#"
import "encoding/json"
import "net/http"
struct cfg { count int }
fn main() {
    c := cfg{count: 0}
    data := []byte("123")
    http.handle_func("/", fn(w http.response_writer, r *http.request) {
        _ = json.unmarshal(data, &c)
    })
}
"#,
        // #5056: hex.encode writes captured dst
        r#"
import "encoding/hex"
import "net/http"
fn main() {
    dst := make([]byte, 4)
    http.handle_func("/", fn(w http.response_writer, r *http.request) {
        _ = hex.encode(dst, []byte("ab"))
    })
}
"#,
        // #5054: fmt.sscanf variadic out-param writes captured n
        r#"
import "fmt"
import "net/http"
fn main() {
    n := 0
    http.handle_func("/scan", fn(w http.response_writer, r *http.request) {
        _, _ = fmt.sscanf("99", "%d", &n)
    })
}
"#,
        // fmt.fscanf: out-params start after reader and format
        r#"
import "fmt"
import "net/http"
fn main() {
    n := 0
    r := strings.new_reader("7")
    http.handle_func("/", fn(w http.response_writer, rq *http.request) {
        _, _ = fmt.fscanf(r, "%d", &n)
    })
}
"#,
    ];
    for (idx, src) in cases.iter().enumerate() {
        let (verdict, diags) = check(src);
        assert_eq!(
            verdict,
            Verdict::Reject,
            "captured-write case #{idx} should reject, got Accept:\n{src}"
        );
        assert!(
            diags.iter().any(|d| d.code == "HYB-E3013"),
            "captured-write case #{idx} should emit HYB-E3013: {diags:?}\n{src}"
        );
    }
}

#[test]
fn ordinary_mutable_uses_still_accept() {
    let cases = [
        // fmt.append result assigned back to a mutable local is fine
        r#"
import "fmt"
fn main() {
    dst := []byte{}
    dst = fmt.append(dst, "hi")
    println(string(dst))
}
"#,
        // json.unmarshal into a mutable local outside any callback
        r#"
import "encoding/json"
struct cfg { count int }
fn main() {
    c := cfg{count: 0}
    _ = json.unmarshal([]byte("1"), &c)
}
"#,
        // strconv.append_int building a fresh buffer
        r#"
import "strconv"
fn main() {
    buf := []byte{}
    buf = strconv.append_int(buf, 42, 10)
    println(string(buf))
}
"#,
    ];
    for (idx, src) in cases.iter().enumerate() {
        let (verdict, diags) = check(src);
        assert_eq!(
            verdict,
            Verdict::Accept,
            "mutable-use case #{idx} should accept, got {verdict:?}: {diags:?}\n{src}"
        );
    }
}
