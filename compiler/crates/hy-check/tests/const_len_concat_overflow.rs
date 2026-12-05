use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    check_file(&ast)
}

#[test]
fn const_len_string_and_concat_overflow_rejected() {
    let e6002_cases = [
        "fn main() {\n    var b u8 = len(\"a\" + \"b\") + 300\n    _ = b\n}\n",
        "fn main() {\n    var b u8 = len(\"ab\") + 300\n    _ = b\n}\n",
        "const prefix = \"ab\"\nfn main() {\n    var b u8 = len(prefix + \"cd\") + 300\n    _ = b\n}\n",
        "fn main() {\n    var b int8\n    b = len(\"hello\" + \"world\") + 200\n    _ = b\n}\n",
    ];
    for src in e6002_cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected HYB-E6002 reject for:\n{src}");
        assert!(
            r.diagnostics.iter().any(|d| d.code == "HYB-E6002"),
            "expected HYB-E6002 diagnostic, got {:?} for:\n{src}",
            r.diagnostics
        );
    }

    let ok_cases = [
        "fn main() {\n    var b int = len(\"a\" + \"b\")\n    _ = b\n}\n",
        "fn main() {\n    var b int = len(\"ab\") + 10\n    _ = b\n}\n",
        "fn len(s string) int { return 1 }\nfn main() {\n    var b int = len(\"a\" + \"b\")\n    _ = b\n}\n",
    ];
    for src in ok_cases {
        let r = check(src);
        assert_eq!(
            r.verdict,
            Verdict::Accept,
            "expected Accept, got {:?} for:\n{src}",
            r.diagnostics
        );
    }
}
