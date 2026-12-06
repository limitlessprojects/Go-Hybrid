//! A loan whose store-back target is part of a temporary value (call result,
//! composite literal, channel receive) rejects as HYB-E2010. The diagnostic
//! must name the temporary, not "the map element", and must not offer the
//! map fix-it `n := &<temporary>`, which is itself an unaddressable loan.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn e2010(src: &str) -> Vec<hy_diag::Diagnostic> {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    let r = check_file(&ast);
    assert_eq!(r.verdict, Verdict::Reject, "src:\n{}", src);
    r.diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error && d.code == "HYB-E2010")
        .collect()
}

#[test]
fn temporary_loans_name_the_temporary_not_a_map_element() {
    let ds = e2010(
        "struct pt {\n    x int\n}\n\
         fn mk() pt {\n    return pt{x: 1}\n}\n\
         fn main() {\n\
             ch := make(chan pt, 1)\n\
             ch <- pt{x: 2}\n\
             a := &mk().x\n\
             b := &pt{x: 3}.x\n\
             c := &(<-ch).x\n\
             d := &[2]int{1, 2}[0]\n\
             fmt.println(a, b, c, d)\n\
         }\n",
    );
    assert_eq!(ds.len(), 4, "{:#?}", ds);
    for (d, elem) in ds.iter().zip(["mk(...)", "pt{...}", "<-ch", "[2]int{...}"]) {
        assert!(
            d.message.contains(&format!("temporary value `{}`", elem)),
            "{}",
            d.message
        );
        assert!(!d.message.contains("map element"), "{}", d.message);
        assert!(
            d.fixits.iter().all(|f| !f.description.contains("m[k]")),
            "temporary fix-its must not suggest map routes: {:?}",
            d.fixits
        );
        assert!(
            d.fixits
                .iter()
                .any(|f| f.description.contains(&format!("v := {}", elem))),
            "{:?}",
            d.fixits
        );
    }
}

#[test]
fn map_element_loans_keep_the_map_wording() {
    let ds = e2010(
        "struct acct {\n    bal int\n}\n\
         fn main() {\n\
             m := map[string]acct{\"a\": acct{bal: 1}}\n\
             q := &m[\"a\"].bal\n\
             fmt.println(\"{q}\")\n\
         }\n",
    );
    assert_eq!(ds.len(), 1, "{:#?}", ds);
    assert!(ds[0].message.contains("map element"), "{}", ds[0].message);
}
