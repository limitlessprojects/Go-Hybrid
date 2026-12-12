use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src).expect("snippet parses");
    check_file(&ast)
}

#[test]
fn const_complex_real_imag_conversion_and_overflow_rejected() {
    let e6006_cases = [
        "fn main() {\n    b := u8(real(complex(1.5, 0)))\n    _ = b\n}\n",
        "fn main() {\n    b := u8(imag(complex(0, 1.5)))\n    _ = b\n}\n",
        "fn main() {\n    b := u8(real(complex(300, 0)))\n    _ = b\n}\n",
        "fn main() {\n    b := u8(imag(complex(0, 300)))\n    _ = b\n}\n",
        "fn main() {\n    f := float32(real(complex(1e300, 0)))\n    _ = f\n}\n",
        "const z = complex(1.5, 2.5)\nfn main() {\n    b := u8(real(z))\n    _ = b\n}\n",
        "const z = complex(1.5, 2.5)\nfn main() {\n    b := u8(imag(-z))\n    _ = b\n}\n",
    ];
    for src in e6006_cases {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Reject, "expected HYB-E6006 reject for:\n{src}");
        assert!(
            r.diagnostics.iter().any(|d| d.code == "HYB-E6006"),
            "expected HYB-E6006 diagnostic, got {:?} for:\n{src}",
            r.diagnostics
        );
    }

    let e6002_cases = [
        "fn main() {\n    var f float32 = real(complex(1e300, 0))\n    _ = f\n}\n",
        "fn main() {\n    var f float32 = imag(complex(0, 1e300))\n    _ = f\n}\n",
        "fn main() {\n    var n int = real(complex(1.5, 0))\n    _ = n\n}\n",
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
        "fn main() {\n    b := u8(real(complex(42, 0)))\n    _ = b\n}\n",
        "fn main() {\n    var x float64 = real(complex(1.5, 0))\n    _ = x\n}\n",
        "fn main() {\n    var y float32 = imag(complex(0, 2.5))\n    _ = y\n}\n",
        "fn real(z complex128) float64 { return 1.5 }\nfn main() {\n    b := u8(real(complex(1.5, 0)))\n    _ = b\n}\n",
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
