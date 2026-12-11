//! HYB-E1002's registry fix-its name one BUILDABLE shape each. A diagnostic
//! gets only the fix-it for its own shape; other E1002 shapes (a `continue`
//! outside a loop, a non-comparable map key) get none of them.
use hy_check::check_file;
use hy_diag::Registry;
use hy_syntax::parse_file;

fn e1002_fixits(src: &str) -> Vec<Vec<String>> {
    let ast = parse_file("inline.hy", src).unwrap_or_else(|d| panic!("parse: {:?}", d));
    check_file(&ast)
        .diagnostics
        .iter()
        .filter(|d| d.code == "HYB-E1002")
        .map(|d| d.fixits.iter().map(|f| f.description.clone()).collect())
        .collect()
}

fn registry(i: usize) -> String {
    Registry::global().lookup("HYB-E1002").unwrap().fixits[i].clone()
}

#[test]
fn each_registry_shape_keeps_only_its_own_fixit() {
    let cases = [
        ("fn main() {\n    x := 5\n}\n", 0),
        ("fn main() {\n    _ := 5\n}\n", 1),
        ("import \"strings\"\n\nfn main() {\n}\n", 2),
        ("fn main() {\n    y, y := 1, 2\n    fmt.println(y)\n}\n", 3),
        (
            "fn add(a int, b int) int {\n    return a + b\n}\n\nfn main() {\n    fmt.println(add(1))\n}\n",
            4,
        ),
        (
            "fn two() (int, int) {\n    return 1\n}\n\nfn main() {\n    a, b := two()\n    fmt.println(a, b)\n}\n",
            5,
        ),
    ];
    for (src, i) in cases {
        assert_eq!(e1002_fixits(src), vec![vec![registry(i)]], "{src}");
    }
}

#[test]
fn other_e1002_shapes_get_no_registry_menu() {
    for src in [
        "fn main() {\n    continue\n}\n",
        "fn main() {\n    m := map[[]int]int{}\n    fmt.println(m)\n}\n",
        "fn main() {\n    s := \"abc\"\n    s[0] = 98\n    fmt.println(s)\n}\n",
    ] {
        let got = e1002_fixits(src);
        assert!(!got.is_empty(), "expected an E1002 for {src}");
        assert!(got.iter().all(|f| f.is_empty()), "{src}: {got:?}");
    }
}
