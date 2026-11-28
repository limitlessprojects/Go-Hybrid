//! package_var_write.rs — HYB-E3014 (issue #4930): a write rooted at a
//! curated package variable (`os.args`, `io.eof`, `os.stdout`,
//! `http.default_client`, ...) lowers to Go package-level state that every
//! task body reaches ambiently. Nothing crosses a spawn/send site, so the
//! O4 check-sites never see the state — before this fix every form below
//! checked `OK (0 diagnostics)` while the emitted Go raced (the issue #37
//! class with a foreign root). Reads stay legal; `managed(...)` is the
//! explicit hatch.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let path = "inline.hy";
    let ast = parse_file(path, src)
        .unwrap_or_else(|diags| panic!("must parse (parser contract): {:?}", diags));
    check_file(&ast)
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

fn assert_e3014(src: &str, what: &str) {
    let r = check(src);
    let cs = codes(&r);
    assert!(
        cs.iter().any(|c| c == "HYB-E3014"),
        "{}: expected HYB-E3014, got {:?}",
        what,
        cs
    );
    assert_eq!(r.verdict, Verdict::Reject, "{}", what);
}

fn assert_accept(src: &str, what: &str) {
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "{}: got {:?}", what, codes(&r));
}

#[test]
fn element_store_in_task_body_is_e3014() {
    // The issue's minimal repro: two tasks race on `os.Args` with zero
    // spawn-site evidence.
    assert_e3014(
        "fn worker(id string, done chan<- bool) {\n    os.args[0] = id\n    done <- true\n}\n\nfn main() {\n    done := make(chan bool, 2)\n    task worker(\"a\", done)\n    task worker(\"b\", done)\n    <-done\n    <-done\n}\n",
        "element store os.args[0] inside a task body",
    );
}

#[test]
fn rebind_of_package_var_is_e3014() {
    assert_e3014(
        "fn main() {\n    io.eof = errors.new(\"boom\")\n}\n",
        "rebind io.eof",
    );
    assert_e3014(
        "fn main() {\n    os.stdout = os.stderr\n}\n",
        "rebind os.stdout",
    );
}

#[test]
fn field_store_through_package_var_is_e3014() {
    assert_e3014(
        "fn main() {\n    http.default_client.timeout = time.second\n}\n",
        "field store http.default_client.timeout",
    );
}

#[test]
fn package_var_passed_to_writing_param_is_e3014() {
    assert_e3014(
        "fn set_first(xs []string, v string) {\n    xs[0] = v\n}\n\nfn main() {\n    set_first(os.args, \"x\")\n}\n",
        "os.args passed to a parameter the callee writes through",
    );
}

#[test]
fn package_var_passed_to_foreign_mutator_is_e3014() {
    assert_e3014(
        "fn main() {\n    sort.strings(os.args)\n}\n",
        "os.args passed to sort.strings (in-place foreign mutator)",
    );
}

#[test]
fn package_var_write_inside_closure_is_e3014() {
    assert_e3014(
        "fn main() {\n    f := fn() { os.args[0] = \"x\" }\n    f()\n}\n",
        "element store inside a closure body",
    );
}

#[test]
fn copy_into_package_var_is_e3014() {
    assert_e3014(
        "fn main() {\n    src := []string{\"a\"}\n    copy(os.args, src)\n}\n",
        "copy(os.args, src) writes the package variable's backing store",
    );
}

#[test]
fn addr_of_package_var_element_is_e3014() {
    // `&os.args[0]` lowers to a copy plus an unconditional store-back.
    assert_e3014(
        "fn main() {\n    p := &os.args[0]\n    _ = p\n}\n",
        "index loan of os.args (store-back write)",
    );
}

#[test]
fn reads_of_package_vars_stay_accepted() {
    assert_accept(
        "fn count(xs []string) int {\n    return len(xs)\n}\n\nfn main() {\n    n := count(os.args)\n    first := os.args[0]\n    e := io.eof\n    _ = n\n    _ = first\n    _ = e\n}\n",
        "reads: len/index/rebind-source and passing to a read-only helper",
    );
}

#[test]
fn package_var_write_inside_managed_is_accepted() {
    assert_accept(
        "fn main() {\n    managed(\"one-time CLI setup before any task spawns\", \"interop\", \"SETUP-1\") {\n        os.args[0] = \"x\"\n    }\n}\n",
        "the managed hatch takes the write explicitly",
    );
}

#[test]
fn plain_local_writes_stay_accepted() {
    assert_accept(
        "fn main() {\n    xs := []string{\"a\", \"b\"}\n    xs[0] = \"z\"\n    xs = []string{\"q\"}\n    _ = xs\n}\n",
        "element store and rebind of a plain local slice",
    );
}
