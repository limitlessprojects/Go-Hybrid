//! A5 Go-escape check-site (`HYB-E3013`) — `append(s, elem...)` writes into
//! `s`'s backing array whenever `cap(s) > len(s)` even without rebinding `s`,
//! causing a data race across concurrent foreign callbacks (e.g. `http.handle_func`).

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    check_file(&ast)
}

#[test]
fn a5_append_to_captured_slice_rejects_e3013() {
    let src = "\
import \"net/http\"
fn main() {
    s := make([]int, 1, 4)
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        _ = append(s, 1)
    })
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_append_to_captured_slice_into_local_rejects_e3013() {
    let src = "\
import \"net/http\"
fn main() {
    s := make([]int, 1, 4)
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        out := append(s, 1)
        _ = out
    })
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_append_single_arg_noop_stays_accepted() {
    let src = "\
import \"net/http\"
fn main() {
    s := make([]int, 1, 4)
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        out := append(s)
        _ = out
    })
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn a5_append_inside_managed_interop_stays_accepted() {
    let src = "\
import \"net/http\"
fn main() {
    s := make([]int, 1, 4)
    managed(\"explicitly synchronized\", \"interop\") {
        http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
            _ = append(s, 1)
        })
    }
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}
