//! foreign_opaque_may_share.rs — regression tests for issue #4982.
//!
//! `TypeShape::ForeignOpaque(_)` values (Go stdlib structs/interfaces such as
//! `httptest.ResponseRecorder`, `bufio.Reader`, `http.Header`, etc.) can own
//! mutable internal maps or slice buffers and return aliased views into them
//! via method calls.
//!
//! Previously `shape_may_share_at` returned `false` for `ForeignOpaque(_)`, so
//! explicit type annotations (`var h1 map[string][]string = rec.header()` or
//! `var sl []byte; sl, err = r.peek(5)`) produced a sendable `Map`/`Slice`
//! binding with zero share edges to its foreign receiver. Moving `h1` or `sl`
//! across a task/channel boundary failed to freeze `rec`/`h2`/`r`, causing
//! live `WARNING: DATA RACE` failures under `go run -race`.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    check_file(&ast)
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn response_recorder_header_alias_freezes_peer_header() {
    // Issue #4982 Reproducer 1: two typed views into the same
    // `httptest.ResponseRecorder`'s internal header map share `rec` as a
    // may-share root. Moving `h1` must freeze `rec` and `h2`.
    let r = check(
        "import \"net/http/httptest\"\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             rec := httptest.new_recorder()\n\
             var h1 map[string][]string = rec.header()\n\
             var h2 map[string][]string = rec.header()\n\
             done := make(chan bool, 1)\n\
             task worker(move h1, done)\n\
             h2[\"X-B\"] = []string{\"2\"}\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003 for write through frozen peer header h2, got {:?}",
        r.diagnostics
    );
}

#[test]
fn bufio_reader_peek_freezes_foreign_receiver() {
    // Issue #4982 Reproducer 2: `bufio.Reader.Peek` returns a `[]byte` view
    // into `r`'s internal buffer. Moving `sl` must freeze `r`.
    let r = check(
        "import \"bufio\"\n\
         import \"strings\"\n\
         fn worker(b []byte, done chan<- bool) {\n\
             b[0] = 'X'\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             r := bufio.new_reader(strings.new_reader(\"hello world\"))\n\
             var sl []byte\n\
             var err error\n\
             sl, err = r.peek(5)\n\
             _ = err\n\
             done := make(chan bool, 1)\n\
             task worker(move sl, done)\n\
             r.reset(strings.new_reader(\"other data!\"))\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003 for use of frozen bufio.Reader r after moving peek slice, got {:?}",
        r.diagnostics
    );
}

#[test]
fn response_recorder_header_move_freezes_receiver_method_call() {
    // Even with a single extracted header binding, calling a method on `rec`
    // after `move h1` must reject with HYB-E3003.
    let r = check(
        "import \"net/http/httptest\"\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             rec := httptest.new_recorder()\n\
             var h1 map[string][]string = rec.header()\n\
             done := make(chan bool, 1)\n\
             task worker(move h1, done)\n\
             _ = rec.header()\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3003"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn response_recorder_header_channel_send_freezes_peer() {
    // Channel-send variant (O5.2 applies equally to `ch <- move h1`).
    let r = check(
        "import \"net/http/httptest\"\n\
         fn recv(ch <-chan map[string][]string, done chan<- bool) {\n\
             h := <-ch\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             rec := httptest.new_recorder()\n\
             var h1 map[string][]string = rec.header()\n\
             var h2 map[string][]string = rec.header()\n\
             ch := make(chan map[string][]string, 1)\n\
             done := make(chan bool, 1)\n\
             task recv(ch, done)\n\
             ch <- move h1\n\
             h2[\"X-B\"] = []string{\"2\"}\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3003"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn foreign_opaque_param_header_cannot_be_moved() {
    // Moving a typed view extracted from a `ForeignOpaque` parameter violates
    // O5.1 (caller still holds the parameter): must reject with HYB-E3004.
    let r = check(
        "import \"net/http/httptest\"\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn leak(rec httptest.response_recorder, done chan<- bool) {\n\
             var h map[string][]string = rec.header()\n\
             task worker(move h, done)\n\
         }\n\
         fn main() {\n\
             rec := httptest.new_recorder()\n\
             done := make(chan bool, 1)\n\
             leak(rec, done)\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3004"),
        "expected HYB-E3004 when moving a header extracted from a ForeignOpaque param, got {:?}",
        r.diagnostics
    );
}

#[test]
fn foreign_opaque_in_struct_wrapper_freezes_copy() {
    // A struct holding a `ForeignOpaque` field must itself be may-share so
    // copying the struct links both wrappers and their extracted views.
    let r = check(
        "import \"net/http/httptest\"\n\
         struct holder {\n\
             rec httptest.response_recorder\n\
         }\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             a := holder{rec: httptest.new_recorder()}\n\
             b := a\n\
             var h1 map[string][]string = a.rec.header()\n\
             var h2 map[string][]string = b.rec.header()\n\
             done := make(chan bool, 1)\n\
             task worker(move h1, done)\n\
             h2[\"X-B\"] = []string{\"2\"}\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3003"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn bytes_buffer_bytes_freezes_unknown_stdlib_receiver() {
    // Unmodeled stdlib constructors like `bytes.new_buffer_string` have
    // `TypeShape::Unknown`, yet `buf.bytes()` returns a mutable slice view
    // into `buf`'s internal storage.
    let r = check(
        "import \"bytes\"\n\
         fn worker(b []byte, done chan<- bool) {\n\
             b[0] = 'X'\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             buf := bytes.new_buffer_string(\"hello\")\n\
             var sl []byte = buf.bytes()\n\
             done := make(chan bool, 1)\n\
             task worker(move sl, done)\n\
             buf.reset()\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3003"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn foreign_opaque_closure_capture_header_move_freezes_outer() {
    // A closure capturing `rec` and extracting a typed header shares `rec`
    // with the outer scope.
    let r = check(
        "import \"net/http/httptest\"\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             rec := httptest.new_recorder()\n\
             var h2 map[string][]string = rec.header()\n\
             done := make(chan bool, 1)\n\
             launch := fn() {\n\
                 var h1 map[string][]string = rec.header()\n\
                 task worker(move h1, done)\n\
             }\n\
             launch()\n\
             h2[\"X-B\"] = []string{\"2\"}\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
    assert!(
        codes(&r)
            .iter()
            .any(|c| c == "HYB-E3003" || c == "HYB-E3004"),
        "{:?}",
        r.diagnostics
    );
}

#[test]
fn independent_recorders_do_not_false_positive() {
    // Negative control: moving a header from `rec1` must NOT freeze an
    // independent `rec2` or its header `h2`.
    let r = check(
        "import \"net/http/httptest\"\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             rec1 := httptest.new_recorder()\n\
             rec2 := httptest.new_recorder()\n\
             var h1 map[string][]string = rec1.header()\n\
             var h2 map[string][]string = rec2.header()\n\
             done := make(chan bool, 1)\n\
             task worker(move h1, done)\n\
             h2[\"X-B\"] = []string{\"2\"}\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn moved_header_without_post_move_receiver_use_is_accepted() {
    // Negative control: extracting a header from a locally owned recorder and
    // moving it with no subsequent use of `rec` is race-free and accepted.
    let r = check(
        "import \"net/http/httptest\"\n\
         fn worker(h map[string][]string, done chan<- bool) {\n\
             h[\"X-A\"] = []string{\"1\"}\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             rec := httptest.new_recorder()\n\
             var h1 map[string][]string = rec.header()\n\
             done := make(chan bool, 1)\n\
             task worker(move h1, done)\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn moved_peek_slice_without_post_move_reader_use_is_accepted() {
    // Negative control: peeking once, checking/discarding `err` before move,
    // and never touching `r` after `move sl` is race-free and accepted.
    let r = check(
        "import \"bufio\"\n\
         import \"strings\"\n\
         fn worker(b []byte, done chan<- bool) {\n\
             b[0] = 'X'\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             r := bufio.new_reader(strings.new_reader(\"hello world\"))\n\
             var sl []byte\n\
             var err error\n\
             sl, err = r.peek(5)\n\
             _ = err\n\
             done := make(chan bool, 1)\n\
             task worker(move sl, done)\n\
             <-done\n\
         }",
    );
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}
