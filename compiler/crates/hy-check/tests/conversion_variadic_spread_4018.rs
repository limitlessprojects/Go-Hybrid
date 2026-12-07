#[test]
fn conversion_with_variadic_spread_rejects_with_e1002_4018() {
    let cases = [
        (
            "int(xs...)",
            "fn main() {\n    xs := []int{1, 2}\n    _ = int(xs...)\n}\n",
        ),
        (
            "string(bs...)",
            "fn main() {\n    bs := []byte{65, 66}\n    _ = string(bs...)\n}\n",
        ),
        (
            "uint64(xs...)",
            "fn main() {\n    xs := []int{1}\n    _ = uint64(xs...)\n}\n",
        ),
        (
            "named type alias conversion",
            "type my_int = int\nfn main() {\n    xs := []int{1}\n    _ = my_int(xs...)\n}\n",
        ),
    ];

    for (label, src) in cases {
        let parsed = hy_syntax::parse_file("repro.hy", src).expect("parse");
        let rep = hy_check::check_file(&parsed);
        assert!(
            rep.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
            "expected HYB-E1002 for {label}, got {:?}",
            rep.diagnostics
        );
    }

    let ok_src = "\
fn main() {\n    x := 42\n    _ = float64(x)\n    bs := []byte{65, 66}\n    _ = string(bs)\n}\n";
    let parsed_ok = hy_syntax::parse_file("ok.hy", ok_src).expect("parse ok");
    let rep_ok = hy_check::check_file(&parsed_ok);
    assert!(
        rep_ok.diagnostics.is_empty(),
        "expected plain conversions without spread to pass, got {:?}",
        rep_ok.diagnostics
    );
}
