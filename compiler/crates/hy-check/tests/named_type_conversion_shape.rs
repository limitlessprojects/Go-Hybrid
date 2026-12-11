//! named_type_conversion_shape.rs — a conversion to a named type used to leave
//! the result shape `Unknown`, so `j := jobs(ch)` (`type jobs = chan int`) failed
//! closed at its next use: `HYB-E3005: cannot prove `j` is a channel`. The type
//! resolves; only the conversion spelling did not, because `call_shape`'s
//! `Expr::Ident` arm falls through to the `fns` lookup for anything it does not
//! recognise as a builtin and returns `TypeShape::Unknown`.
//!
//! `make(jobs, 1)` was already accepted (the `make` arm resolves the alias), so
//! the two spellings of the same value disagreed. Fixing the conversion shape
//! must not weaken the boundary rules: an alias of a container is still not
//! sendable, and a binding created by an identity conversion still aliases what
//! it was converted from.

use hy_check::check_file;
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("inline.hy", src).unwrap_or_else(|diags| panic!("must parse: {:?}", diags));
    check_file(&ast)
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// ACCEPT — a channel through an alias is a channel: send and receive work, and
// it is sendable by type at a spawn without a `move`.
// ---------------------------------------------------------------------------

#[test]
fn accept_channel_alias_conversion_send_and_recv() {
    let r = check(
        r#"
type jobs = chan int

fn main() {
    ch := make(chan int, 1)
    j := jobs(ch)
    j <- 1
    x := <-j
    fmt.println(x)
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn accept_channel_alias_conversion_at_spawn() {
    let r = check(
        r#"
type jobs = chan int

fn worker(j jobs) {
    for x in j { fmt.println(x) }
}

fn main() {
    ch := make(chan int, 1)
    j := jobs(ch)
    task worker(j)
    ch <- 1
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Accept, "{:?}", r.diagnostics);
}

// ---------------------------------------------------------------------------
// ACCEPT — class-1 conversions (`int`, `string`) through an alias, at a spawn.
// ---------------------------------------------------------------------------

#[test]
fn accept_int_alias_conversion_at_spawn() {
    let r = check(
        r#"
type node_id = int

fn worker(i node_id) { fmt.println(i) }

fn main() {
    x := 42
    id := node_id(x)
    task worker(id)
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Accept, "{:?}", r.diagnostics);
}

#[test]
fn accept_string_alias_conversion_at_spawn() {
    let r = check(
        r#"
type name = string

fn worker(s name) { fmt.println(s) }

fn main() {
    base := "hello"
    n := name(base)
    task worker(n)
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Accept, "{:?}", r.diagnostics);
}

// ---------------------------------------------------------------------------
// REJECT — the fix must not turn an alias of a container into a sendable value,
// and the diagnostic is now the accurate one (`HYB-E3001`, not `HYB-E3005`).
// ---------------------------------------------------------------------------

#[test]
fn reject_map_alias_conversion_at_spawn_e3001() {
    let r = check(
        r#"
type tally = map[string]int

fn worker(t tally) { fmt.println(len(t)) }

fn main() {
    m := map[string]int{"a": 1}
    t := tally(m)
    task worker(t)
    fmt.println(m)
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Reject, "{:?}", r.diagnostics);
    assert_eq!(codes(&r), vec!["HYB-E3001"]);
}

#[test]
fn reject_slice_alias_conversion_at_spawn_e3001() {
    let r = check(
        r#"
type row = []int

fn worker(r row) { for x in r { fmt.println(x) } }

fn main() {
    xs := []int{1, 2, 3}
    r := row(xs)
    task worker(r)
    xs[0] = 9
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Reject, "{:?}", r.diagnostics);
    assert_eq!(codes(&r), vec!["HYB-E3001"]);
}

// ---------------------------------------------------------------------------
// REJECT — the alias edge itself is unchanged: the binding created by the
// conversion still aliases the converted value, so writing it after that value
// is moved into a task stays HYB-E3003.
// ---------------------------------------------------------------------------

#[test]
fn reject_write_through_alias_conversion_after_move() {
    let r = check(
        r#"
type tally = map[string]int

fn worker(t map[string]int) { fmt.println(len(t)) }

fn main() {
    m := map[string]int{"a": 1}
    t := tally(m)
    task worker(move m)
    t["b"] = 2
    fmt.println(t)
}
"#,
    );
    assert_eq!(r.verdict, hy_check::Verdict::Reject, "{:?}", r.diagnostics);
    // both the write and the later read of the alias report the same freeze
    assert!(!codes(&r).is_empty());
    assert!(codes(&r).iter().all(|c| c == "HYB-E3003"), "{:?}", r.diagnostics);
}
