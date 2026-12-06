//! A top-level fn may share its name with a curated package root (`log`,
//! `sort`, `path`, `errors`) when that package is not imported; Go builds
//! `func log(msg string)` next to `import "fmt"`. Calls to it used to be
//! checked as conversions to a foreign type named `log`.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

#[test]
fn calls_to_fns_named_like_package_roots_accept() {
    let src = "fn log(msg string) {\n    fmt.println(msg)\n}\n\nfn path(a string, b string) string {\n    return a + b\n}\n\nfn sort(xs []int) int {\n    return len(xs)\n}\n\nfn errors() int {\n    return 7\n}\n\nfn main() {\n    log(\"hi\")\n    fmt.println(path(\"a\", \"b\"), sort([]int{1, 2}), errors())\n}\n";
    let r = check_file(&parse_file("t.hy", src).expect("parses"));
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn curated_dotted_types_still_resolve() {
    let src = "import \"os\"\n\nfn main() {\n    var f os.file\n    var n int = f\n    fmt.println(n)\n}\n";
    let r = check_file(&parse_file("t.hy", src).expect("parses"));
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
}

/// The fn and the package cannot both live in one Go file: a dotted use of
/// the root (the emitter imports it) or an explicit import collides.
#[test]
fn fn_named_like_a_used_package_rejects() {
    for src in [
        "fn sort(xs []int) int {\n    return len(xs)\n}\n\nfn main() {\n    xs := []int{2, 1}\n    sort.ints(xs)\n    fmt.println(sort(xs), xs)\n}\n",
        "import \"sort\"\n\nfn sort(xs []int) int {\n    return len(xs)\n}\n\nfn main() {\n    fmt.println(sort([]int{1}))\n}\n",
    ] {
        let r = check_file(&parse_file("t.hy", src).expect("parses"));
        assert_eq!(r.verdict, Verdict::Reject, "{src}\n{:?}", r.diagnostics);
        assert!(
            r.diagnostics.iter().any(|d| d.message.contains("already declared through import of package sort")),
            "{:?}",
            r.diagnostics
        );
    }
}
