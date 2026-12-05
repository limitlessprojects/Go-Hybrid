//! #5165: `hy-emit` omitted the `http.HandlerFunc` conversion for a bare fn
//! literal returned into a handler slot when the slot's type is a local alias
//! (`type handler = http.handler`).
//!
//! `result_conv_key` looked the alias name up in `CONVERSIONS`, found nothing,
//! and returned `None`, so the emitter wrote a bare `func` where Go needs
//! `http.HandlerFunc`. `hyb check` passed and `go build` then failed with
//! "does not implement http.Handler (missing method ServeHTTP)".
//!
//! Pins the alias path specifically: the non-aliased `return fn(...)` fast path
//! was already covered and is unaffected by this fix.

use hy_emit::emit_go;
use hy_syntax::parse_file;

const ALIASED_HANDLER: &str = r#"
import "net/http"
import "fmt"

type handler = http.handler

fn logging(next handler) handler {
    return fn(w http.response_writer, r *http.request) {
        next.serve_http(w, r)
    }
}

fn main() {
    l := logging(http.handler(fn(w http.response_writer, r *http.request) {
        fmt.fprintln(w, "hi")
    }))
    _ = l
    fmt.println("ok")
}
"#;

#[test]
fn aliased_handler_return_wraps_bare_fn_literal_in_handler_func_5165() {
    let go = emit_go(&parse_file("test.hy", ALIASED_HANDLER).expect("parse")).expect("emit");

    // The return slot must carry the conversion, not a bare literal.
    assert!(
        go.contains("return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {"),
        "aliased handler return must wrap in http.HandlerFunc:\n{}",
        go
    );

    // And it must not have regressed into emitting a bare func at that return.
    assert!(
        !go.contains("return func(w http.ResponseWriter, r *http.Request) {"),
        "aliased handler return emitted a bare func again (#5165):\n{}",
        go
    );
}

#[test]
fn unaliased_handler_return_still_wraps_5165() {
    // Guard the path that already worked, so the alias fix does not have to be
    // re-litigated the other way round.
    let src = r#"
import "net/http"
import "fmt"

fn wrap(next http.handler) http.handler {
    return fn(w http.response_writer, r *http.request) {
        next.serve_http(w, r)
    }
}

fn main() {
    h := wrap(http.handler(fn(w http.response_writer, r *http.request) {
        fmt.fprintln(w, "hi")
    }))
    _ = h
    fmt.println("ok")
}
"#;
    let go = emit_go(&parse_file("test.hy", src).expect("parse")).expect("emit");
    assert!(
        go.contains("return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {"),
        "unaliased handler return must still wrap in http.HandlerFunc:\n{}",
        go
    );
}
