//! Regression tests for #5198:
//! A selector on a struct type (`pt.nope`, `pt.v`) that names neither a
//! declared method nor an associated function must reject with `HYB-E1002`
//! instead of passing `hyb check` and failing `go build`.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src).expect("must parse");
    check_file(&ast)
}

fn assert_rejects_e1002(src: &str) {
    let r = check(src);
    let codes: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect();
    assert!(
        codes.contains(&"HYB-E1002"),
        "expected HYB-E1002, got {codes:?} for:\n{src}"
    );
    assert_eq!(r.verdict, Verdict::Reject);
}

fn assert_accepts(src: &str) {
    let r = check(src);
    let codes: Vec<_> = r
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect();
    assert!(
        codes.is_empty(),
        "expected 0 errors, got {codes:?} for:\n{src}"
    );
    assert_eq!(r.verdict, Verdict::Accept);
}

#[test]
fn struct_type_selector_undeclared_method_or_field_name_rejects_e1002() {
    // Repro 1 from #5198: undeclared method expression `pt.nope`
    assert_rejects_e1002(
        "struct pt {\n    v int\n}\nfn (b pt) get() int {\n    return b.v\n}\nfn main() {\n    f := pt.nope\n    _ = f\n}\n",
    );

    // Repro 2 from #5198: field name selected on the struct type `pt.v`
    assert_rejects_e1002(
        "struct pt {\n    v int\n}\nfn main() {\n    fmt.println(pt.v)\n}\n",
    );
}

#[test]
fn struct_type_selector_declared_method_and_associated_fn_accept() {
    // Declared method expression `pt.get` must still be accepted
    assert_accepts(
        "struct pt {\n    v int\n}\nfn (b pt) get() int {\n    return b.v\n}\nfn main() {\n    f := pt.get\n    fmt.println(f(pt{v: 4}))\n}\n",
    );

    // Associated function `pt.origin()` must still be accepted
    assert_accepts(
        "struct pt {\n    v int\n}\nfn pt.origin() pt {\n    return pt{v: 0}\n}\nfn main() {\n    p := pt.origin()\n    fmt.println(p.v)\n}\n",
    );
}
