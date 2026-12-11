//! `o := some(3)` is `option[int]` in Go (the untyped literal takes its
//! default type), so its payload is an integer range bound — it used to be
//! typed `option[any]` and rejected with HYB-E2009.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn verdict(src: &str) -> (Verdict, Vec<String>) {
    let r = check_file(&parse_file("t.hy", src).expect("parses"));
    (
        r.verdict,
        r.diagnostics.iter().map(|d| d.message.clone()).collect(),
    )
}

#[test]
fn untyped_int_payload_is_an_integer_bound() {
    let src = "fn main() {\n    o := some(3)\n    match o {\n        some(v): {\n            for i in 0..v {\n                fmt.println(i)\n            }\n        }\n        none: fmt.println(\"none\")\n    }\n}\n";
    let (v, d) = verdict(src);
    assert_eq!(v, Verdict::Accept, "{d:?}");
}

#[test]
fn untyped_float_payload_is_still_not_an_integer_bound() {
    let src = "fn main() {\n    o := some(1.5)\n    match o {\n        some(v): {\n            for i in 0..v {\n                fmt.println(i)\n            }\n        }\n        none: fmt.println(\"none\")\n    }\n}\n";
    let (v, d) = verdict(src);
    assert_eq!(v, Verdict::Reject, "{d:?}");
    assert!(d.iter().any(|m| m.contains("float64")), "{d:?}");
}
