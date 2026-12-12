
use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let path = "inline.hy";
    let ast = parse_file(path, src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    check_file(&ast)
}

fn error_codes(r: &CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

fn rejects_with_e1001(src: &str) {
    let r = check(src);
    let cs = error_codes(&r);
    assert!(
        cs.iter().any(|c| c == "HYB-E1001"),
        "expected HYB-E1001 for {:?}, got {:?}",
        src,
        cs
    );
    assert_eq!(r.verdict, Verdict::Reject, "verdict for {:?}", src);
}

// 1. Receiver methods leak into file-scope
#[test]
fn receiver_method_leak_rejects() {
    rejects_with_e1001("struct box { n int }\nfn (b box) compute() {}\nfn main() {\n    compute()\n}\n");
}

#[test]
fn receiver_method_shadows_package_rejects() {
    rejects_with_e1001("struct box { n int }\nfn (b box) math() {}\nfn main() {\n    math.abs(1.0)\n}\n");
}

// 2. Folded bracketed index calls bypass HYB-E1001
#[test]
fn folded_bracket_index_rejects() {
    rejects_with_e1001("struct holder { fns map[string]fn(int) }\nfn main() {\n    var h holder\n    h.fns[undefined_key](42)\n}\n");
}

#[test]
fn chained_index_calls_rejects() {
    // Corrected syntax: index a map of maps.
    // Chained index: m[k1][k2]
    rejects_with_e1001("fn main() {\n    m := map[string]map[string]int{}\n    _ = m[\"k1\"][undefined_k2]\n}\n");
}

// 3. Multi-segment MatchPattern::Path bypasses HYB-E1001
#[test]
fn multi_segment_match_pattern_rejects() {
    rejects_with_e1001("fn main() {\n    match 1 {\n        undeclared_pkg.val: {}\n        _: {}\n    }\n}\n");
}
