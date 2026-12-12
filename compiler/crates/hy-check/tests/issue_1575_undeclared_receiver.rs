//! #1575 — a method's receiver base type is never resolved. An undeclared
//! name (`fn (x *missing) m()`), or a type declared after the method, passes
//! `hyb check` and fails `go build` with `undefined: missing`; a dotted
//! receiver (`fn (x *serde_json.value) m()`) names a foreign type, which Go
//! refuses with `cannot define new methods on non-local type`. Both are Row 13
//! BUILDABLE. The new pass-2 arm in `emit_guard` closes them without rejecting
//! a receiver on a later-declared struct, a pointer/value receiver on a local
//! struct, a generic receiver, or a receiver on an enum.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_e2007(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E2007"),
        "expected HYB-E2007, got {:?} for:\n{src}",
        r.diagnostics
    );
}

fn assert_clean(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "unexpected {:?}: {:?} for:\n{src}",
        r.verdict,
        r.diagnostics
    );
}

fn program(decl: &str) -> String {
    format!(
        "import \"fmt\"\n\
         {decl}\n\
         fn main() {{ fmt.println(\"hi\") }}\n"
    )
}

#[test]
fn undeclared_receiver_rejects() {
    assert_e2007(&program("fn (x *missing) m() int { return 1 }"));
    assert_e2007(&program("fn (x missing) m() int { return 1 }"));
}

#[test]
fn foreign_dotted_receiver_rejects() {
    assert_e2007(&program("fn (x *serde_json.value) m() int { return 1 }"));
    assert_e2007(&program("fn (x serde_json.value) m() int { return 1 }"));
}

#[test]
fn receiver_on_later_declared_struct_is_accepted() {
    assert_clean(&program(
        "fn (x *later) m() int { return x.a }\nstruct later { a int }",
    ));
}

#[test]
fn local_struct_receivers_are_accepted() {
    assert_clean(&program(
        "struct box { a int }\nfn (b *box) inc() { b.a = b.a + 1 }\nfn (b box) get() int { return b.a }",
    ));
}

#[test]
fn generic_and_enum_receivers_are_accepted() {
    assert_clean(&program(
        "struct box[t] { v t }\nfn (b *box[t]) get() t { return b.v }",
    ));
    assert_clean(&program(
        "enum color { red, green }\nfn (c color) code() int { return 1 }",
    ));
}

#[test]
fn existing_e2007_rejects_still_reject() {
    // primitive, pointer-to-pointer, alias, and anonymous receiver types.
    assert_e2007(&program("fn (x *int) m() int { return 1 }"));
    assert_e2007(&program(
        "struct box { a int }\nfn (x **box) m() int { return 1 }",
    ));
    assert_e2007(&program(
        "struct holder { a int }\ntype h = holder\nfn (x *h) m() int { return 1 }",
    ));
    assert_e2007(&program("fn (x []int) m() int { return 1 }"));
}
