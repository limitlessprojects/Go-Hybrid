//! A method expression on an instantiated generic type (`box[int].get`) is
//! legal Go: the selector base is a type, not an index read of a value.
//! It used to be rejected with "`box` is a type, not a value".

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

const BOX: &str =
    "struct box[t any] {\n    v t\n}\n\nfn (b box[t]) get() t {\n    return b.v\n}\n\n";

#[test]
fn generic_method_expression_accepts() {
    let src = format!(
        "{BOX}fn main() {{\n    f := box[int].get\n    fmt.println(f(box[int]{{v: 4}}))\n    fmt.println(box[string].get(box[string]{{v: \"s\"}}))\n}}\n"
    );
    let r = check_file(&parse_file("t.hy", &src).expect("parses"));
    assert_eq!(r.verdict, Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn bare_generic_type_name_still_rejects_as_value() {
    let src = format!("{BOX}fn main() {{\n    x := box\n    fmt.println(x)\n}}\n");
    let r = check_file(&parse_file("t.hy", &src).expect("parses"));
    assert_eq!(r.verdict, Verdict::Reject, "{:?}", r.diagnostics);
}
