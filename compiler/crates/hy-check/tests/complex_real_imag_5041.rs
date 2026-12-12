#[test]
fn real_imag_complex_reject_non_complex_non_float_and_mismatched_floats_5041() {
    let reject_cases = [
        (
            "real(int)",
            "fn main() {\n    var x int = 1\n    _ = real(x)\n}\n",
        ),
        (
            "imag(float64)",
            "fn main() {\n    var f float64 = 1.5\n    _ = imag(f)\n}\n",
        ),
        (
            "real(real(c))",
            "fn main() {\n    var c complex128 = complex(1.0, 2.0)\n    _ = real(real(c))\n}\n",
        ),
        (
            "complex(int, 2)",
            "fn main() {\n    var x int = 1\n    _ = complex(x, 2)\n}\n",
        ),
        (
            "complex(c, 0)",
            "fn main() {\n    var c complex128 = complex(1.0, 2.0)\n    _ = complex(c, 0)\n}\n",
        ),
        (
            "complex(float32, float64)",
            "fn main() {\n    var a float32 = 1.0\n    var f float64 = 2.0\n    _ = complex(a, f)\n}\n",
        ),
    ];

    for (label, src) in reject_cases {
        let parsed = hy_syntax::parse_file("repro.hy", src).expect("parse");
        let rep = hy_check::check_file(&parsed);
        assert!(
            rep.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
            "expected HYB-E1002 for {label}, got {:?}",
            rep.diagnostics
        );
    }

    let ok_src = "\
fn main() {
    _ = real(1)
    _ = imag(1.5)
    _ = complex(1, 2)
    var a float32 = 1.0
    _ = complex(a, 2)
    c64 := complex(a, 2)
    _ = real(c64)
    _ = imag(c64)
    var b float64 = 2.0
    c128 := complex(b, 3)
    _ = real(c128)
    _ = imag(c128)
}
";
    let parsed_ok = hy_syntax::parse_file("ok.hy", ok_src).expect("parse ok");
    let rep_ok = hy_check::check_file(&parsed_ok);
    assert!(
        rep_ok.diagnostics.is_empty(),
        "expected valid real/imag/complex calls to pass, got {:?}",
        rep_ok.diagnostics
    );
}
