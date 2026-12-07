use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("main.hy", src).expect("snippet parses");
    check_file(&ast)
}

#[test]
fn top_level_fn_named_log_one_arg_accepted() {
    let src = r#"
fn log(msg string) {
    fmt.println("[log] {msg}")
}

fn main() {
    log("hi")
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diags: {:?}", r.diagnostics);
}

#[test]
fn top_level_fn_named_path_two_args_accepted() {
    let src = r#"
fn path(a string, b string) string {
    return "{a}/{b}"
}

fn main() {
    fmt.println(path("dir", "file"))
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diags: {:?}", r.diagnostics);
}

#[test]
fn top_level_fn_named_log_zero_args_accepted() {
    let src = r#"
fn log() {
    fmt.println("ping")
}

fn main() {
    log()
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diags: {:?}", r.diagnostics);
}

#[test]
fn top_level_fn_named_sort_slice_arg_accepted() {
    let src = r#"
fn sort(xs []int) int {
    return len(xs)
}

fn main() {
    xs := []int{3, 1, 2}
    fmt.println(sort(xs))
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "unexpected diags: {:?}", r.diagnostics);
}
