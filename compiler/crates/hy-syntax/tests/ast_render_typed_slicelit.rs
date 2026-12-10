use hy_syntax::{parse_file, Decl, Stmt};

fn first_local_rhs_render(src: &str) -> String {
    let file = parse_file("test.hy", src).expect("parses");
    let Decl::Fn(f) = &file.decls[0] else {
        panic!("expected fn decl");
    };
    let body = f.body.as_ref().expect("fn body");
    let Stmt::Local(l) = &body.stmts[0] else {
        panic!("expected local stmt");
    };
    l.values[0].render()
}

#[test]
fn typed_slice_literal_renders_element_type() {
    assert_eq!(
        first_local_rhs_render("fn main() { xs := []int{1, 2} }"),
        "[]int{...}"
    );
    assert_eq!(
        first_local_rhs_render("fn main() { xs := []string{} }"),
        "[]string{...}"
    );
    assert_eq!(
        first_local_rhs_render("fn main() { xs := [][2]int{} }"),
        "[][2]int{...}"
    );
}

#[test]
fn untyped_slice_and_array_literals_preserve_rendering() {
    assert_eq!(
        first_local_rhs_render("fn main() { xs := [1, 2] }"),
        "[...]"
    );
    assert_eq!(
        first_local_rhs_render("fn main() { xs := [2]int{1, 2} }"),
        "[2]int{...}"
    );
}
