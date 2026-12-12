//! Regression tests for #4177: curated `bufio` package calls.
//! Non-callable symbols and arity mismatches must be rejected with HYB-E1002.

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
fn bufio_non_callable_members_rejected_e1002() {
    for m in [
        "reader",
        "writer",
        "read_writer",
        "scanner",
        "split_func",
        "max_scan_token_size",
        "err_buffer_full",
        "err_too_long",
        "err_negative_advance",
        "err_advance_too_far",
    ] {
        assert_e1002(&format!(
            "import \"bufio\"\nfn main() {{\n    _ = bufio.{m}()\n}}\n"
        ));
    }
}

#[test]
fn bufio_arity_mismatch_and_spread_rejected_e1002() {
    let cases = [
        "import \"bufio\"\nfn main() {\n    _ = bufio.new_reader()\n}\n",
        "import \"bufio\"\nfn main() {\n    _ = bufio.new_writer()\n}\n",
        "import \"bufio\"\nfn main() {\n    _ = bufio.new_scanner()\n}\n",
        "import \"bufio\"\nfn main() {\n    _ = bufio.new_reader_size()\n}\n",
        "import \"bufio\"\nfn main() {\n    _ = bufio.new_writer_size(1)\n}\n",
        "import \"bufio\"\nfn main() {\n    _ = bufio.new_read_writer()\n}\n",
        "import \"bufio\"\nfn main() {\n    _, _, _ = bufio.scan_lines()\n}\n",
        "import \"bufio\"\nfn main() {\n    xs := []byte{1}\n    _ = bufio.new_reader(xs...)\n}\n",
    ];
    for src in cases {
        assert_e1002(src);
    }
}

#[test]
fn bufio_valid_calls_and_constants_accepted() {
    let src = r#"import "bufio"
import "strings"
fn main() {
    r := bufio.new_reader(strings.new_reader("hi"))
    _ = r
    rs := bufio.new_reader_size(strings.new_reader("hi"), 128)
    _ = rs
    sc := bufio.new_scanner(strings.new_reader("a b"))
    _ = sc
    _ = bufio.max_scan_token_size
    _ = bufio.err_buffer_full
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diagnostics: {:?}", r.diagnostics);
}
