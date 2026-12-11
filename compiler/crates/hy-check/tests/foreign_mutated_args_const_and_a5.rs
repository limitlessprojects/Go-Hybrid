//! Regression tests for in-place mutating curated Go stdlib functions
//! (`encoding/hex.decode`, `encoding/json.unmarshal`, `strconv.append_*`)
//! across both `const` deep-immutability (`HYB-E3006`) and A5 foreign-Go
//! closure escapes (`HYB-E3013`).

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    check_file(&ast)
}

#[test]
fn const_hex_decode_rejects_e3006() {
    let src = "\
import \"encoding/hex\"
const shared_dst = []byte{0, 0}
fn worker() {
    _, _ = hex.decode(shared_dst, []byte(\"abcd\"))
}
fn main() {
    task worker()
    task worker()
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        r.diagnostics
    );
}

#[test]
fn const_strconv_append_int_rejects_e3006() {
    let src = "\
import \"strconv\"
const shared_buf = []byte{0, 0, 0, 0}
fn worker() {
    sub := shared_buf[:0]
    _ = strconv.append_int(sub, 42, 10)
}
fn main() {
    task worker()
    task worker()
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_hex_decode_into_captured_slice_rejects_e3013() {
    let src = "\
import \"encoding/hex\"
import \"net/http\"
fn main() {
    dst := []byte{0, 0}
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        _, _ = hex.decode(dst, []byte(\"abcd\"))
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
fn a5_json_unmarshal_into_captured_struct_rejects_e3013() {
    let src = "\
import \"encoding/json\"
import \"net/http\"
struct cfg {
    count int
}
fn main() {
    c := cfg{count: 0}
    data := []byte(\"123\")
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        _ = json.unmarshal(data, &c)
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
fn a5_strconv_append_int_into_captured_buf_rejects_e3013() {
    let src = "\
import \"strconv\"
import \"net/http\"
fn main() {
    buf := make([]byte, 0, 32)
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        _ = strconv.append_int(buf, 42, 10)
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
fn local_buf_hex_decode_and_strconv_append_stay_accepted() {
    let src = "\
import \"encoding/hex\"
import \"strconv\"
import \"net/http\"
fn main() {
    http.handle_func(\"/\", fn(w http.response_writer, r *http.request) {
        dst := []byte{0, 0}
        _, _ = hex.decode(dst, []byte(\"abcd\"))
        buf := make([]byte, 0, 32)
        _ = strconv.append_int(buf, 42, 10)
    })
}
";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}
