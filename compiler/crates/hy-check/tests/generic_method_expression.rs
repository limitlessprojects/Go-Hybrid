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

/// `BOX` plus a pointer-receiver method and a two-parameter struct.
const PRELUDE: &str = r#"struct box[t any] {
    v t
}

fn (b box[t]) get() t {
    return b.v
}

fn (b *box[t]) set(x t) {
    b.v = x
}

struct pair[a any, b any] {
    x a
    y b
}

fn (p pair[a, b]) first() a {
    return p.x
}

"#;

fn check(rest: &str) -> hy_check::CheckResult {
    check_file(&parse_file("t.hy", &format!("{PRELUDE}{rest}")).expect("parses"))
}

fn in_main(body: &str) -> hy_check::CheckResult {
    check(&format!("fn main() {{\n{body}\n}}\n"))
}

/// Every program here is refused by `go build`, so `hyb check` must reject.
#[test]
fn invalid_generic_method_expressions_reject() {
    let cases: &[(&str, &str)] = &[
        // pointer receiver: needs `(*box[int]).set`
        (
            "ptr_bound",
            "    f := box[int].set\n    b := box[int]{v: 1}\n    f(&b, 2)",
        ),
        (
            "ptr_call",
            "    b := box[int]{v: 1}\n    box[int].set(&b, 2)",
        ),
        // call arity / receiver and argument types
        ("no_args", "    fmt.println(box[int].get())"),
        (
            "extra_arg",
            "    fmt.println(box[int].get(box[int]{v: 1}, 2))",
        ),
        ("int_recv", "    fmt.println(box[int].get(5))"),
        (
            "wrong_inst_recv",
            "    fmt.println(box[int].get(box[string]{v: \"s\"}))",
        ),
        (
            "bound_no_args",
            "    f := box[int].get\n    fmt.println(f())",
        ),
        (
            "bound_bad_arg",
            "    f := box[int].get\n    fmt.println(f(\"x\"))",
        ),
        (
            "result_type",
            "    var s string = box[int].get(box[int]{v: 1})\n    fmt.println(s)",
        ),
        (
            "bound_result_type",
            "    f := box[int].get\n    var s string = f(box[int]{v: 1})\n    fmt.println(s)",
        ),
        (
            "result_concat",
            "    fmt.println(box[int].get(box[int]{v: 4}) + \"x\")",
        ),
        // the index is not a type argument
        ("lit_index", "    f := box[0].get\n    fmt.println(f)"),
        ("str_index", "    f := box[\"x\"].get\n    fmt.println(f)"),
        ("expr_index", "    f := box[1 + 2].get\n    fmt.println(f)"),
        (
            "local_index",
            "    n := 3\n    f := box[n].get\n    fmt.println(f, n)",
        ),
        ("fn_index", "    f := box[main].get\n    fmt.println(f)"),
        ("generic_index", "    f := box[box].get\n    fmt.println(f)"),
        (
            "hybrid_scalar_index",
            "    f := box[i64].get\n    fmt.println(f)",
        ),
        (
            "slice_lit_index",
            "    f := box[[]int].get\n    fmt.println(f)",
        ),
        (
            "type_arg_count",
            "    f := pair[int].first\n    fmt.println(f)",
        ),
        // no such method / not a method / not instantiated / not used
        (
            "unknown_method",
            "    f := box[int].nope\n    fmt.println(f)",
        ),
        ("field_selector", "    fmt.println(box[int].v)"),
        ("uninstantiated", "    f := box.get\n    fmt.println(f)"),
        ("bare_statement", "    box[int].get"),
        (
            "func_compare",
            "    fmt.println(box[int].get == box[int].get)",
        ),
    ];
    for (name, body) in cases {
        let r = in_main(body);
        assert_eq!(r.verdict, Verdict::Reject, "{name}: {:?}", r.diagnostics);
    }
    // A fn-typed parameter of a different instantiation.
    let r = check(
        "fn apply(f fn(b box[string]) string, b box[string]) string {\n    return f(b)\n}\n\nfn main() {\n    fmt.println(apply(box[int].get, box[string]{v: \"s\"}))\n}\n",
    );
    assert_eq!(r.verdict, Verdict::Reject, "fn_param: {:?}", r.diagnostics);
    // A local slice shadowing the struct: `box[t]` is an index read, and a
    // type parameter is not a value.
    let r = check(
        "struct item {\n    k int\n}\n\nfn pick[t any](xs []item) int {\n    box := xs\n    return box[t].k\n}\n\nfn main() {\n    fmt.println(pick[int]([]item{item{k: 7}}))\n}\n",
    );
    assert_eq!(
        r.verdict,
        Verdict::Reject,
        "shadowed_type_param: {:?}",
        r.diagnostics
    );
}

/// Valid Go spellings: type parameters, nested and `option` instantiations,
/// aliases, and a curated foreign type whose import the index uses.
#[test]
fn generic_method_expression_type_arguments_accept() {
    for (name, src) in [
        (
            "type_param",
            "fn via[t any](x box[t]) t {\n    f := box[t].get\n    fmt.println(f(x))\n    return box[t].get(x)\n}\n\nfn main() {\n    fmt.println(via(box[int]{v: 4}))\n}\n",
        ),
        (
            "option",
            "fn main() {\n    f := box[option[int]].get\n    fmt.println(f(box[option[int]]{v: some(3)}).unwrap())\n}\n",
        ),
        (
            "nested",
            "fn main() {\n    fmt.println(box[box[string]].get(box[box[string]]{v: box[string]{v: \"n\"}}).v)\n}\n",
        ),
        (
            "alias",
            "type ib = int\n\nfn main() {\n    b := box[ib]{v: 1}\n    fmt.println(box[ib].get(box[int]{v: 6}), box[ib].get(b))\n    f := box[ib].get\n    fmt.println(f(b))\n}\n",
        ),
        (
            "set",
            "fn main() {\n    b := box[set[int]]{}\n    f := box[set[int]].get\n    fmt.println(f(b), box[set[int]].get(b))\n}\n",
        ),
        (
            "foreign",
            "import \"time\"\n\nfn main() {\n    f := box[time.duration].get\n    fmt.println(f)\n}\n",
        ),
    ] {
        let r = check(src);
        assert_eq!(r.verdict, Verdict::Accept, "{name}: {:?}", r.diagnostics);
    }
}

/// Valid Go that `main` accepted: calls through fn-typed locals must not be
/// refused by spelling (receiver substitution, aliases, generic fn results)
/// or by an untyped constant meeting a foreign named scalar, and
/// self-typed generic methods must substitute their receiver arguments.
#[test]
fn fn_value_calls_and_self_typed_methods_accept() {
    const EXTRA: &str = r#"fn (b box[t]) merge(o box[t]) box[t] {
    return o
}

struct pt {
    x int
}

type ib = int

type p2 = pt

struct stack[t any] {
    xs []t
}

fn (s stack[t]) with(x t) stack[t] {
    return s
}

fn (s stack[t]) join(o stack[t]) stack[t] {
    return o
}

fn getter[t any]() fn(b box[t]) t {
    return fn(b box[t]) t {
        return b.v
    }
}

"#;
    for (name, body) in [
        (
            "method_value_subst",
            "    b := box[int]{v: 1}\n    h := b.merge\n    fmt.println(h(box[int]{v: 2}).v)",
        ),
        (
            "generic_fn_result",
            "    g := getter[int]()\n    fmt.println(g(box[int]{v: 1}))",
        ),
        (
            "alias_args",
            "    b := box[ib]{v: 1}\n    g := fn(x box[int]) int {\n        return x.v\n    }\n    fmt.println(g(b))\n    h := fn(x box[pt]) int {\n        return x.v.x\n    }\n    fmt.println(h(box[p2]{v: pt{x: 2}}))\n    k := fn(x box[i64]) i64 {\n        return x.v\n    }\n    fmt.println(k(box[int64]{v: 3}))",
        ),
        (
            "untyped_const_to_foreign",
            "    f := fn(d time.duration) time.duration {\n        return d\n    }\n    fmt.println(f(5), f(0))\n    h := fn(m time.month) time.month {\n        return m\n    }\n    fmt.println(h(3))\n    j := fn(c os.file_mode) os.file_mode {\n        return c\n    }\n    fmt.println(j(0644))",
        ),
        (
            "self_typed",
            "    s := stack[string]{}\n    s = stack[string].with(s, \"a\")\n    s = stack[string].join(s, s)\n    j := stack[string].join\n    s = j(s, s)\n    fmt.println(len(s.xs))",
        ),
    ] {
        let imports = if body.contains("time.") {
            "import \"time\"\nimport \"os\"\n\n"
        } else {
            ""
        };
        let src = format!("{imports}{PRELUDE}{EXTRA}fn main() {{\n{body}\n}}\n");
        let r = check_file(&parse_file("t.hy", &src).expect("parses"));
        assert_eq!(r.verdict, Verdict::Accept, "{name}: {:?}", r.diagnostics);
    }
}
