//! `n := &f()[k]` is a slot-loan binding on a temporary map. It rejects as
//! HYB-E3104, but the diagnostic must say the map is a temporary, not that
//! the borrow sits outside a binding, and its fix-it must not be the
//! `n := &m[k]` binding the author already wrote.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn e3104(src: &str) -> Vec<hy_diag::Diagnostic> {
    let ast = parse_file("inline.hy", src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    let r = check_file(&ast);
    assert_eq!(r.verdict, Verdict::Reject, "src:\n{}", src);
    r.diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error && d.code == "HYB-E3104")
        .collect()
}

#[test]
fn temporary_map_slot_loan_names_the_temporary() {
    let ds = e3104(
        "struct pt {\n    x int\n}\n\
         fn mk() map[string]pt {\n    return map[string]pt{\"a\": pt{x: 1}}\n}\n\
         fn main() {\n\
             ch := make(chan map[string]pt, 1)\n\
             ch <- mk()\n\
             a := &mk()[\"a\"]\n\
             b := &map[string]pt{\"a\": pt{x: 1}}[\"a\"]\n\
             c := &(<-ch)[\"a\"]\n\
             d := &mk()[\"a\"]\n\
             d = &mk()[\"a\"]\n\
             a.x = 1\n\
             b.x = 1\n\
             c.x = 1\n\
             d.x = 1\n\
         }\n",
    );
    assert_eq!(ds.len(), 5, "{:#?}", ds);
    for d in &ds {
        assert!(
            d.message.contains("the map is a temporary"),
            "{}",
            d.message
        );
        assert!(
            d.fixits
                .iter()
                .all(|f| f.description.contains("bind the map to a variable first")),
            "{:?}",
            d.fixits
        );
    }
}

#[test]
fn operand_position_and_named_map_keep_their_behaviour() {
    let ds = e3104(
        "struct pt {\n    x int\n}\n\
         fn mk() map[string]pt {\n    return map[string]pt{\"a\": pt{x: 1}}\n}\n\
         fn take(p *pt) {\n    p.x = 1\n}\n\
         fn main() {\n\
             m := mk()\n\
             n := &m[\"a\"]\n\
             n.x = 2\n\
             take(&mk()[\"a\"])\n\
         }\n",
    );
    assert_eq!(ds.len(), 1, "{:#?}", ds);
    assert!(
        ds[0].message.contains("whole value of a binding"),
        "{}",
        ds[0].message
    );
}
