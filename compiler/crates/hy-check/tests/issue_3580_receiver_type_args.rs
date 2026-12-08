//! #3580 — in Go, type arguments in a method receiver are *declarations*:
//! `fn (b box[int]) other() int` declares a receiver type parameter named
//! `int` that shadows the predeclared type, so the emitted Go fails to build.
//! A method receiver may only introduce fresh type-parameter names — `box[t]`,
//! `*box[u]`, `pair[_, b]` — never a predeclared name, a declared type name,
//! or a composite type in that slot.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_e1002(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E1002"),
        "expected HYB-E1002, got {:?} for:\n{src}",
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

fn program(decls: &str) -> String {
    format!(
        "import \"fmt\"\n\
         struct box[t any] {{ v t }}\n\
         {decls}\n\
         fn main() {{ fmt.println(\"hi\") }}\n"
    )
}

#[test]
fn concrete_instantiation_receiver_rejects() {
    assert_e1002(&program("fn (b box[int]) other() int { return 1 }"));
    assert_e1002(&program("fn (b *box[int]) other() int { return 1 }"));
}

#[test]
fn declared_type_argument_rejects() {
    // `point` is declared in the file; `int` is predeclared. Both are
    // shadowed by Go's receiver-declaration syntax.
    assert_e1002(&format!(
        "import \"fmt\"\nstruct point {{ x int }}\nstruct box[t any] {{ v t }}\n\
         fn (b box[point]) other() int {{ return 1 }}\n\
         fn main() {{ fmt.println(\"hi\") }}\n"
    ));
    assert_e1002(&program("fn (b box[string]) other() int { return 1 }"));
}

#[test]
fn composite_type_argument_rejects() {
    assert_e1002(&program("fn (b box[[]int]) other() int { return 1 }"));
    assert_e1002(&program("fn (b box[map[string]int]) other() int { return 1 }"));
}

#[test]
fn fresh_names_are_accepted() {
    assert_clean(&program("fn (b box[t]) get() t { return b.v }"));
    assert_clean(&program("fn (b *box[u]) set(v u) { b.v = v }"));
}

#[test]
fn underscore_argument_is_accepted() {
    assert_clean(&format!(
        "import \"fmt\"\nstruct pair[a any, b any] {{ x a y b }}\n\
         fn (p pair[_, b]) second() b {{ return p.y }}\n\
         fn main() {{ fmt.println(\"hi\") }}\n"
    ));
}
