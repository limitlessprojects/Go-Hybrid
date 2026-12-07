#[test]
fn pointer_to_non_struct_field_selector_rejects_with_e1002_4403() {
    let cases = [
        (
            "*int read",
            "fn main() {\n    x := 1\n    p := &x\n    _ = p.foo\n}\n",
        ),
        (
            "*[]int store",
            "fn main() {\n    s := []int{1}\n    ps := &s\n    ps.len = 3\n}\n",
        ),
        (
            "*string read",
            "fn main() {\n    s := \"hi\"\n    ps := &s\n    _ = ps.size\n}\n",
        ),
        (
            "*map[string]int read",
            "fn main() {\n    m := map[string]int{\"a\": 1}\n    pm := &m\n    _ = pm.k\n}\n",
        ),
        (
            "**struct read",
            "struct pt {\n    x int\n}\nfn main() {\n    v := pt{x: 1}\n    p := &v\n    pp := &p\n    _ = pp.x\n}\n",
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
struct pt {
    x int
}
struct box[t] {
    v t
}
fn main() {
    p := &pt{x: 1}
    p.x = 2
    _ = p.x
    b := &box[int]{v: 3}
    b.v = 4
    _ = b.v
}
";
    let parsed_ok = hy_syntax::parse_file("ok.hy", ok_src).expect("parse ok");
    let rep_ok = hy_check::check_file(&parsed_ok);
    assert!(
        rep_ok.diagnostics.is_empty(),
        "expected pointer-to-struct and generic pointer-to-struct selectors to pass, got {:?}",
        rep_ok.diagnostics
    );
}
