//! Issue #5611: opt-in Rust-side fallible JSON query pushdown (`HYB_JSON_QUERY_PUSHDOWN=1`)
//! admits read-only filter+projection loops over unaliased `serde_json.parse(...)` documents
//! and rejects escaping documents, loop-body logging, and partial-result callbacks.

use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn emit_with_pushdown(src: &str) -> String {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: serialized under ENV_LOCK for test-only opt-in flag toggle.
    unsafe { std::env::set_var("HYB_JSON_QUERY_PUSHDOWN", "1") };
    let ast = parse_file("inline.hy", src).expect("test snippet must parse");
    let res = emit_go(&ast).expect("emit must succeed");
    unsafe { std::env::remove_var("HYB_JSON_QUERY_PUSHDOWN") };
    res
}

#[test]
fn admits_example_05_read_only_query_loop() {
    let src = r#"
import "rust/serde_json"

fn main() {
    doc := serde_json.parse(`{"users":[{"name":"ada","logins":5},{"name":"linus","logins":2}]}`)?
    var names []string
    for u in doc.array("users")? {
        if u.int("logins")? >= 3 {
            names = append(names, u.string("name")?)
        }
    }
    fmt.println("{len(names)}")
}
"#;
    let go = emit_with_pushdown(src);
    assert!(
        go.contains("jsonbinding.QueryFilterStrings("),
        "expected QueryFilterStrings pushdown:\n{go}"
    );
    assert!(
        !go.contains("doc.Array("),
        "scalar doc.Array should be elided on pushdown:\n{go}"
    );
}

#[test]
fn rejects_escaping_doc_logging_loop_and_partial_callback() {
    let escaping_doc = r#"
import "rust/serde_json"

fn main() {
    doc := serde_json.parse(`{"users":[]}`)?
    var names []string
    for u in doc.array("users")? {
        if u.int("logins")? >= 3 {
            names = append(names, u.string("name")?)
        }
    }
    _ = doc
    fmt.println("{len(names)}")
}
"#;
    let logging_loop = r#"
import "rust/serde_json"

fn main() {
    doc := serde_json.parse(`{"users":[]}`)?
    var names []string
    for u in doc.array("users")? {
        fmt.println("row")
        if u.int("logins")? >= 3 {
            names = append(names, u.string("name")?)
        }
    }
    fmt.println("{len(names)}")
}
"#;
    let callback_loop = r#"
import "rust/serde_json"

fn touch(xs []string) {
    _ = len(xs)
}

fn main() {
    doc := serde_json.parse(`{"users":[]}`)?
    var names []string
    for u in doc.array("users")? {
        if u.int("logins")? >= 3 {
            names = append(names, u.string("name")?)
            touch(names)
        }
    }
    fmt.println("{len(names)}")
}
"#;
    for (label, src) in [
        ("escaping_doc", escaping_doc),
        ("logging_loop", logging_loop),
        ("callback_loop", callback_loop),
    ] {
        let go = emit_with_pushdown(src);
        assert!(
            !go.contains("jsonbinding.QueryFilterStrings("),
            "{label} must NOT be pushed down:\n{go}"
        );
        assert!(
            go.contains("doc.Array("),
            "{label} must fall back to scalar doc.Array:\n{go}"
        );
    }
}
