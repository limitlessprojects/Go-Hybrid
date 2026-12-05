use hy_check::check_file;
use hy_syntax::parse_file;

fn codes(src: &str) -> Vec<String> {
    let file = parse_file("t.hy", src).expect("parse");
    check_file(&file)
        .diagnostics
        .into_iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn a5_json_unmarshal_mutating_captured_struct_rejected() {
    let src = r#"
import "encoding/json"
import "net/http"

struct cfg {
    port int
}

fn register() {
    let shared = cfg{port: 80}
    let raw = []byte{123, 125}
    http.handle_func("/u", fn() {
        _ = json.unmarshal(raw, &shared)
    })
}
"#;
    let c = codes(src);
    assert!(
        c.iter().any(|x| x == "HYB-E3013"),
        "expected HYB-E3013 for json.unmarshal mutating captured var in http.handle_func, got {c:?}"
    );
}

#[test]
fn const_json_unmarshal_rejected() {
    let src = r#"
import "encoding/json"

struct cfg {
    port int
}

fn main() {
    const c = cfg{port: 80}
    let raw = []byte{123, 125}
    _ = json.unmarshal(raw, &c)
    _ = json.unmarshal(raw, &c.port)
}
"#;
    let c = codes(src);
    let e3006 = c.iter().filter(|x| x.as_str() == "HYB-E3006").count();
    assert!(
        e3006 >= 2,
        "expected at least 2 HYB-E3006 diagnostics for json.unmarshal into const struct and field, got {c:?}"
    );
}

#[test]
fn a5_hex_encode_and_fmt_append_and_strconv_append_rejected() {
    let src = r#"
import "encoding/hex"
import "fmt"
import "strconv"
import "net/http"

fn register() {
    let buf1 = []byte{0, 0}
    let buf2 = []byte{0, 0}
    let buf3 = []byte{0, 0}
    let src = []byte{1}
    http.handle_func("/h", fn() {
        _ = hex.encode(buf1, src)
    })
    http.handle_func("/f", fn() {
        _ = fmt.append(buf2, "hi")
    })
    http.handle_func("/s", fn() {
        _ = strconv.append_int(buf3, 42, 10)
    })
}
"#;
    let c = codes(src);
    let e3013 = c.iter().filter(|x| x.as_str() == "HYB-E3013").count();
    assert!(
        e3013 >= 3,
        "expected at least 3 HYB-E3013 diagnostics for hex.encode, fmt.append, strconv.append_int, got {c:?}"
    );
}

#[test]
fn const_hex_decode_fmt_appendf_strconv_append_bool_rejected() {
    let src = r#"
import "encoding/hex"
import "fmt"
import "strconv"

fn main() {
    const b1 = []byte{0, 0}
    const b2 = []byte{0, 0}
    const b3 = []byte{0, 0}
    let raw = []byte{48, 48}
    _, _ = hex.decode(b1, raw)
    _ = fmt.appendf(b2, "%d", 1)
    _ = strconv.append_bool(b3, true)
}
"#;
    let c = codes(src);
    let e3006 = c.iter().filter(|x| x.as_str() == "HYB-E3006").count();
    assert!(
        e3006 >= 3,
        "expected at least 3 HYB-E3006 diagnostics for hex.decode, fmt.appendf, strconv.append_bool into const, got {c:?}"
    );
}

#[test]
fn read_only_json_hex_errors_calls_allowed() {
    let src = r#"
import "encoding/json"
import "encoding/hex"
import "errors"

struct cfg {
    port int
}

fn main() {
    const c = cfg{port: 80}
    const raw = []byte{1, 2}
    const e1 = errors.new("a")
    const e2 = errors.new("b")
    _, _ = json.marshal(c)
    _ = hex.encode_to_string(raw)
    _ = errors.is(e1, e2)
}
"#;
    let c = codes(src);
    assert!(
        !c.iter().any(|x| x == "HYB-E3006" || x == "HYB-E3013"),
        "read-only calls must not trigger HYB-E3006/HYB-E3013, got {c:?}"
    );
}
