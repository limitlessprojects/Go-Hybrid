//! Numeric type aliases must preserve the concrete scalar width (BUILDABLE, #3125).
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(source: &str) -> hy_check::CheckResult {
    let source = source.replace(';', "\n");
    let ast = parse_file("numeric_alias.hy", &source).expect("valid Hybrid syntax");
    check_file(&ast)
}

#[test]
fn aliases_cannot_erase_numeric_widths() {
    let cases = [
        ("source", "var a narrow = 1; var b int64 = a; _ = b"),
        ("target", "var a int64 = 1; var b narrow = a; _ = b"),
        ("chain", "var a user_id = 1; var b int64 = a; _ = b"),
        ("conversion source", "var b int64 = narrow(1); _ = b"),
        ("conversion chain", "var b int64 = user_id(1); _ = b"),
        ("binary", "var a narrow = 1; var b int64 = 2; _ = a + b"),
        (
            "comparison",
            "var a narrow = 1; var b int64 = 2; _ = a == b",
        ),
        ("call", "var a narrow = 1; take(a)"),
        ("call alias target", "var a int64 = 1; take_alias(a)"),
        ("return", "var b int64 = result(); _ = b"),
        ("slice source", "var a narrow = 1; _ = []int64{a}"),
        ("slice target", "var a int64 = 1; _ = []narrow{a}"),
        (
            "map key",
            "var a narrow = 1; _ = map[int64]string{a: \"x\"}",
        ),
        (
            "map value",
            "var a narrow = 1; _ = map[string]int64{\"x\": a}",
        ),
        (
            "append source",
            "var a narrow = 1; var s []int64; s = append(s, a); _ = s",
        ),
        (
            "append target",
            "var a int64 = 1; var s []narrow; s = append(s, a); _ = s",
        ),
        (
            "compound",
            "var a narrow = 1; var b int64 = 2; a += b; _ = a",
        ),
        ("field", "var a int64 = 1; _ = holder{value: a}"),
    ];
    let mut failures = Vec::new();
    for (label, body) in cases {
        let source = format!(
            "type narrow = int8\ntype user_id = narrow\nstruct holder {{ value narrow }}\n\
             fn take(x int64) {{ _ = x }}\nfn take_alias(x narrow) {{ _ = x }}\n\
             fn result() narrow {{ return 1 }}\nfn main() {{ {body} }}\n"
        );
        let result = check(&source);
        if result.verdict != Verdict::Reject
            || !result.diagnostics.iter().any(|d| d.code == "HYB-E1002")
        {
            failures.push(format!("{label}: {:?}", result.diagnostics));
        }
    }
    assert!(
        failures.is_empty(),
        "missing width checks:\n{}",
        failures.join("\n")
    );
}

#[test]
fn equivalent_aliases_literals_and_explicit_conversions_are_accepted() {
    let result = check(
        "type narrow = int8
         type user_id = narrow
         type byte_alias = byte
         type rune_alias = rune
         type min = int8
         type max = int8
         fn take(x narrow) { _ = x }
         fn main() {
             var mi int8 = min(1)
             var ma int8 = max(1)
             _ = mi
             _ = ma
             var a narrow = 1
             var b user_id = a
             var c int8 = b
             var wide int64 = int64(c)
             take(user_id(2))
             var s []user_id
             s = append(s, a, user_id(3), 4)
             _ = []narrow{a, b, c, 5}
             _ = map[narrow]user_id{a: b, 2: 3}
             var octet byte_alias = 1
             var u uint8 = octet
             var r rune_alias = 1
             var i int32 = r
             _ = wide
             _ = s
             _ = u
             _ = i
         }",
    );
    assert_eq!(result.verdict, Verdict::Accept, "{:?}", result.diagnostics);
}

#[test]
fn aliases_of_non_numeric_types_do_not_become_numeric() {
    let result = check(
        "struct int8 { value int64 }
         type narrow = int8
         type text = string
         fn main() {
             var a narrow = narrow{value: 1}
             var b text = \"ok\"
             _ = a
             _ = b
         }",
    );
    assert_eq!(result.verdict, Verdict::Accept, "{:?}", result.diagnostics);
}

#[test]
fn local_conversion_name_is_shadowed() {
    let result = check(
        "type narrow = int8
         fn main() {
             narrow := fn(x int64) int64 { return x }
             var b int64 = narrow(1)
             _ = b
         }",
    );
    assert_eq!(result.verdict, Verdict::Accept, "{:?}", result.diagnostics);
}

#[test]
fn float_unsigned_and_shadowed_predeclared_aliases_keep_their_widths() {
    for source in [
        "type real = float32\nfn main() { var a real = 1; var b float64 = a; _ = b }",
        "type octet = uint8\nfn main() { var a octet = 1; var b int8 = a; _ = b }",
        "type int8 = int64\nfn main() { var a int8 = 1; var b int32 = a; _ = b }",
        "type min = int8\nfn main() { var a int64 = min(1); _ = a }",
        "type max = int8\nfn main() { var a int64 = max(1); _ = a }",
    ] {
        let result = check(source);
        assert_eq!(result.verdict, Verdict::Reject, "{:?}", result.diagnostics);
        assert!(result.diagnostics.iter().any(|d| d.code == "HYB-E1002"));
    }
}

#[test]
fn long_alias_chains_resolve_and_cycles_terminate() {
    let mut source = String::from("type alias_0 = int8\n");
    for i in 1..20 {
        source.push_str(&format!("type alias_{i} = alias_{}\n", i - 1));
    }
    source.push_str("fn main() { var a alias_19 = 1; var b int64 = a; _ = b }");
    let result = check(&source);
    assert_eq!(result.verdict, Verdict::Reject, "{:?}", result.diagnostics);
    assert!(result.diagnostics.iter().any(|d| d.code == "HYB-E1002"));

    // No numeric claim can be made for a cyclic alias. The scalar lookup
    // must return instead of walking the cycle forever, independent of
    // the other type/shape checks' verdict.
    let _ = check("type a = b\ntype b = a\nfn main() { var x a; _ = x }");
}
