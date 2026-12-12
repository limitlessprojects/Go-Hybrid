//! A method expression must name a method the type declares: Go refuses
//! `pt.nope undefined (type pt has no method nope)`. Declared methods and
//! associated fns (`fn pt.origin()`) still select.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

const PT: &str = "struct pt {\n    v int\n}\n\nfn (p pt) get() int {\n    return p.v\n}\n\nfn pt.origin() pt {\n    return pt{v: 0}\n}\n\n";

fn verdict(main_body: &str) -> Verdict {
    let src = format!("{PT}fn main() {{\n{main_body}}}\n");
    check_file(&parse_file("t.hy", &src).expect("parses")).verdict
}

#[test]
fn undefined_method_expression_rejects() {
    assert_eq!(
        verdict("    f := pt.nope\n    fmt.println(f(pt{v: 4}))\n"),
        Verdict::Reject
    );
    assert_eq!(verdict("    fmt.println(pt.v)\n"), Verdict::Reject);
    // A store target selects the same way.
    assert_eq!(verdict("    pt.v = 3\n"), Verdict::Reject);
    // A field-less struct has no methods either.
    let src = "struct e {\n}\n\nfn main() {\n    f := e.nope\n    fmt.println(f)\n}\n";
    let r = check_file(&parse_file("t.hy", src).expect("parses"));
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
}

#[test]
fn declared_method_and_associated_fn_accept() {
    assert_eq!(
        verdict("    f := pt.get\n    fmt.println(f(pt.origin()), pt.get(pt{v: 2}))\n"),
        Verdict::Accept
    );
    // A local named like the type is a value: `pt.v` reads its field.
    assert_eq!(
        verdict("    pt := pt{v: 5}\n    pt.v = 6\n    fmt.println(pt.v)\n"),
        Verdict::Accept
    );
}
