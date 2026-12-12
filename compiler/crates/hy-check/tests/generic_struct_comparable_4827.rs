#[test]
fn incomparable_type_args_on_comparable_generic_structs_reject_with_e1002_4827() {
    let bad = "\
struct holder[t comparable] {
    v t
}

struct cache[k, v] {
    m map[k]v
}

struct seen[t] {
    s set[t]
}

struct wrap[t] {
    h holder[t]
}

fn main() {
    h := holder[[]int]{v: []int{1}}
    var c cache[[]int, int]
    var s seen[map[string]int]
    var w wrap[[]string]
    _ = h
    _ = c
    _ = s
    _ = w
}
";
    let parsed = hy_syntax::parse_file("repro.hy", bad).expect("parse");
    let rep = hy_check::check_file(&parsed);
    let e1002_count = rep.diagnostics.iter().filter(|d| d.code == "HYB-E1002").count();
    assert!(
        e1002_count >= 4,
        "expected >=4 HYB-E1002 diagnostics (holder, cache, seen, wrap), got {}: {:?}",
        e1002_count,
        rep.diagnostics
    );

    let ok = "\
struct holder[t comparable] {
    v t
}

struct cache[k, v] {
    m map[k]v
}

struct seen[t] {
    s set[t]
}

fn main() {
    h := holder[int]{v: 1}
    var c cache[string, []int]
    var s seen[int]
    _ = h
    _ = c
    _ = s
}
";
    let rep_ok = hy_check::check_file(&hy_syntax::parse_file("ok.hy", ok).unwrap());
    assert!(
        rep_ok.diagnostics.is_empty(),
        "expected comparable type arguments to pass, got {:?}",
        rep_ok.diagnostics
    );
}
