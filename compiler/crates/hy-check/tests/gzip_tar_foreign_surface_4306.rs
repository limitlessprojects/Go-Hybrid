//! Regression tests for #4306: curated `compress/gzip` and `archive/tar`
//! handle method surfaces (`gzip.reader`, `gzip.writer`, `tar.reader`,
//! `tar.writer`, `tar.header`) and constructor/method result shapes.

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
    check_file(&ast)
}

fn error_codes(r: &CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

fn assert_e1002(src: &str) {
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        error_codes(&r).contains(&"HYB-E1002".to_string()),
        "expected HYB-E1002 for:\n{src}\ngot: {:?}",
        r.diagnostics
    );
}

#[test]
fn gzip_and_tar_phantom_and_cross_type_methods_rejected_e1002() {
    let cases = [
        r#"import "compress/gzip"
fn inspect(r *gzip.reader) {
    _ = r.flush()
    _ = r.nope()
}"#,
        r#"import "compress/gzip"
fn inspect(w *gzip.writer) {
    _ = w.multistream(true)
    _ = w.nope()
}"#,
        r#"import "archive/tar"
fn inspect(r *tar.reader) {
    _ = r.close()
    _ = r.nope()
}"#,
        r#"import "archive/tar"
fn inspect(w *tar.writer) {
    _ = w.next()
    _ = w.nope()
}"#,
        r#"import "archive/tar"
fn inspect(h *tar.header) {
    _ = h.write_header(h)
    _ = h.nope()
}"#,
        r#"import "compress/gzip"
import "strings"
fn main() {
    r := gzip.new_reader(strings.new_reader("x"))?
    _ = r.flush()
}"#,
        r#"import "archive/tar"
import "strings"
fn main() {
    r := tar.new_reader(strings.new_reader("x"))
    h := r.next()?
    _ = h.close()
}"#,
    ];
    for src in cases {
        assert_e1002(src);
    }
}

#[test]
fn gzip_and_tar_valid_methods_accepted() {
    let src = r#"import "compress/gzip"
import "archive/tar"
fn check_handles(
    gr *gzip.reader,
    gw *gzip.writer,
    tr *tar.reader,
    tw *tar.writer,
    th *tar.header,
    buf []byte,
) error {
    gr.multistream(false)
    _ = gr.read(buf)?
    gr.close()?
    _ = gw.write(buf)?
    gw.flush()?
    gw.close()?
    hdr := tr.next()?
    _ = hdr.file_info()
    _ = th.file_info()
    tw.write_header(th)?
    _ = tw.write(buf)?
    tw.flush()?
    tw.close()?
    return nil
}
fn main() {}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
