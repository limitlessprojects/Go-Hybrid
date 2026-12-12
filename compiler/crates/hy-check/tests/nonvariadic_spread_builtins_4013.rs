#[test]
fn nonvariadic_builtins_reject_spread_with_e1002_4013() {
    let cases = [
        (
            "panic(msg...)",
            "fn main() {\n    msg := []string{\"boom\"}\n    panic(msg...)\n}\n",
        ),
        (
            "print(xs...)",
            "fn main() {\n    xs := []int{1, 2}\n    print(xs...)\n}\n",
        ),
        (
            "println(xs...)",
            "fn main() {\n    xs := []int{1, 2}\n    println(xs...)\n}\n",
        ),
        (
            "make([]int, n...)",
            "fn main() {\n    n := []int{4}\n    _ = make([]int, n...)\n}\n",
        ),
        (
            "new(int...)",
            "fn main() {\n    _ = new(int...)\n}\n",
        ),
        (
            "recover(xs...)",
            "fn main() {\n    xs := []int{1}\n    _ = recover(xs...)\n}\n",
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
fn main() {
    xs := []int{1}
    ys := []int{2, 3}
    _ = append(xs, ys...)
    println(\"ok\")
}
";
    let parsed_ok = hy_syntax::parse_file("ok.hy", ok_src).expect("parse ok");
    let rep_ok = hy_check::check_file(&parsed_ok);
    assert!(
        rep_ok.diagnostics.is_empty(),
        "expected append(..., ys...) and plain println to pass, got {:?}",
        rep_ok.diagnostics
    );
}
