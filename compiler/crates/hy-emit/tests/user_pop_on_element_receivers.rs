//! A user `pop()` method called on a collection ELEMENT stays a method
//! call: `hs[0].pop()`, `a[0].pop()`, `x.arr[0].pop()`, `m["a"].pop()` and
//! a range value `p.pop()` used to lower to the slice helper
//! `hy_pop(&…)` and fail `go build`. A real slice `q.pop()` still does.
use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

fn go_run(tag: &str, src: &str) -> String {
    let go_src = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let go_file =
        std::env::temp_dir().join(format!("hy_user_pop_elems_{tag}_{}.go", std::process::id()));
    std::fs::write(&go_file, &go_src).expect("write go");
    let out = Command::new("go")
        .args(["run", go_file.to_str().unwrap()])
        .output()
        .expect("go run");
    let _ = std::fs::remove_file(&go_file);
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        go_src
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn user_pop_on_element_receivers_is_a_method_call() {
    let src = r#"package main

struct stack {
    items []int
}

fn (s *stack) pop() int {
    n := len(s.items)
    v := s.items[n - 1]
    s.items = s.items[:n - 1]
    return v * 10
}

struct holder {
    arr [1]stack
}

fn first(hs []stack) int {
    return hs[0].pop()
}

fn main() {
    hs := []stack{stack{items: []int{1, 2}}}
    fmt.println(hs[0].pop())
    var a [1]stack
    a[0].items = []int{3}
    fmt.println(a[0].pop())
    x := holder{}
    x.arr[0].items = []int{4}
    fmt.println(x.arr[0].pop())
    for i, _ in hs {
        fmt.println(hs[i].pop())
    }
    ps := []*stack{&stack{items: []int{5}}}
    for _, p in ps {
        fmt.println(p.pop())
    }
    m := map[string]*stack{"a": &stack{items: []int{6}}}
    fmt.println(m["a"].pop())
    hs[0].items = []int{7}
    fmt.println(first(hs))
    q := []int{8, 9}
    fmt.println(q.pop(), len(q))
}
"#;
    assert_eq!(go_run("a", src), "20\n30\n40\n10\n50\n60\n70\n9 1\n");
}

/// The element struct also flows through `make`, copies, `append`,
/// reslices, untyped and inline literals, a slot loan `&hs[0]`, and a
/// range value that shadows its own collection.
#[test]
fn user_pop_element_struct_flows_through_values() {
    let src = r#"package main

struct vs { n int }

fn (v vs) pop() int {
    return v.n
}

fn main() {
    hs := []vs{vs{n: 1}}
    w := &hs[0]
    fmt.println(w.pop())
    vv := []vs{vs{n: 2}}
    for _, vv in vv {
        fmt.println(vv.pop())
    }
    a := make([]vs, 1)
    a[0].n = 3
    fmt.println(a[0].pop())
    m := make(map[string]vs{})
    m["k"] = vs{n: 4}
    fmt.println(m["k"].pop())
    h2 := hs
    fmt.println(h2[0].pop())
    u := [vs{n: 5}]
    fmt.println(u[0].pop())
    h3 := append(hs, vs{n: 6})
    fmt.println(h3[1].pop(), hs[0:][0].pop())
    for _, p in []vs{vs{n: 7}} {
        fmt.println(p.pop())
    }
}
"#;
    assert_eq!(go_run("b", src), "1\n2\n3\n4\n1\n5\n6 1\n7\n");
}

/// `arr []t` in `holder[t any]` and the result `[]t` of `wrap[t any]` name
/// the type param, not the declared struct `t`: `x.arr[0]` and
/// `wrap(…)[0]` are `[]int`, and `.pop()` is the slice helper.
#[test]
fn type_param_shadowing_a_struct_is_not_its_element() {
    let src = r#"package main

struct t { n int }
struct holder[t any] { arr []t }

fn wrap[t any](x t) []t {
    return []t{x}
}

fn main() {
    x := holder[[]int]{arr: [][]int{[]int{1, 2}}}
    fmt.println(x.arr[0].pop())
    fmt.println(wrap([]int{3, 4})[0].pop())
    _ = t{n: 1}
}
"#;
    assert_eq!(go_run("c", src), "2\n4\n");
}

/// Element types flow through fn/method results (single and multi-value),
/// nested collections, range rows, chan ranges and a generic struct
/// instance's field; `[][]int` and a `[]int` field keep the slice helper.
#[test]
fn user_pop_element_types_flow_through_calls_and_nesting() {
    let src = r#"package main

struct stack {
    items []int
}

fn (s *stack) pop() int {
    n := len(s.items)
    v := s.items[n - 1]
    s.items = s.items[:n - 1]
    return v
}

struct vs { n int }

fn (v vs) pop() int {
    return v.n
}

struct holder[t any] { arr []t }

fn mk() []stack {
    return []stack{stack{items: []int{1}}}
}

fn mk2() []vs {
    return []vs{vs{n: 2}}
}

fn pair() ([]stack, int) {
    return []stack{stack{items: []int{3}}}, 1
}

fn main() {
    a := make([]stack, 1)
    a[0].items = []int{4}
    fmt.println(a[0].pop())
    hs := mk()
    fmt.println(hs[0].pop(), mk()[0].pop())
    ps, n := pair()
    fmt.println(ps[0].pop(), n)
    h2 := hs
    h2[0].items = []int{5}
    fmt.println(h2[0].pop())
    h3 := append(hs, stack{items: []int{6}})
    fmt.println(h3[1].pop())
    hs[0].items = []int{7}
    fmt.println(hs[0:][0].pop())
    g := [][]stack{[]stack{stack{items: []int{8}}}}
    fmt.println(g[0][0].pop())
    for _, row in g {
        row[0].items = []int{9}
        fmt.println(row[0].pop())
    }
    m := map[string][]stack{"a": []stack{stack{items: []int{10}}}}
    fmt.println(m["a"][0].pop())
    for _, p in []vs{vs{n: 11}} {
        fmt.println(p.pop())
    }
    for _, p in mk2() {
        fmt.println(p.pop())
    }
    ch := make(chan vs, 1)
    ch <- vs{n: 12}
    close(ch)
    for v in ch {
        fmt.println(v.pop())
    }
    u := [vs{n: 13}]
    fmt.println(u[0].pop())
    y := holder[vs]{arr: []vs{vs{n: 14}}}
    fmt.println(y.arr[0].pop())
    q := [][]int{[]int{1, 2}}
    fmt.println(q[0].pop())
    hs[0].items = []int{15, 16}
    fmt.println(hs[0].items.pop())
}
"#;
    assert_eq!(
        go_run("d", src),
        "4\n1 1\n3 1\n5\n6\n7\n8\n9\n10\n11\n2\n12\n13\n14\n2\n16\n"
    );
}

/// A method `(b box) get() result` and an associated fn `box.get() int`
/// type their calls apart: `r := b.get(); r.pop()` is `result`'s method.
#[test]
fn a_method_and_an_assoc_fn_sharing_a_name_type_apart() {
    let src = r#"package main

struct result {
    n int
}

fn (r result) pop() int {
    return r.n
}

struct box {
    v int
}

fn (b box) get() result {
    return result{n: b.v}
}

fn box.get() int {
    return 3
}

fn main() {
    b := box{v: 7}
    r := b.get()
    fmt.println(r.pop())
}
"#;
    assert_eq!(go_run("e", src), "7\n");
}

/// Generic results instantiate: inferred (`identity(t{…})`) and explicit
/// (`identity[t](…)`) fn type args, and a generic receiver's instantiation
/// (`box[guarded].get()` keeps `mu.Lock()` casing).
#[test]
fn generic_results_instantiate_from_type_args_and_receivers() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

fn identity[a any](x a) a {
    return x
}

struct guarded {
    mu sync.mutex
    n int
}

struct box[u any] {
    v u
}

fn (b *box[u]) get() u {
    return b.v
}

fn main() {
    x := identity(t{n: 7})
    fmt.println(x.pop())
    y := identity[t](t{n: 8})
    fmt.println(y.pop())
    b := &box[guarded]{v: guarded{n: 9}}
    g := b.get()
    g.mu.lock()
    fmt.println(g.n)
    g.mu.unlock()
}
"#;
    assert_eq!(go_run("f", src), "7\n8\n9\n");
}

/// `wrap[[]int](…)` returns `holder[[]int]`, not `holder[t]` (a declared
/// struct `t`): its `arr[0]` is a real slice and `pop()` stays the slice
/// helper.
#[test]
fn type_params_inside_named_generic_results_are_substituted() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

struct holder[a any] {
    arr []a
}

fn wrap[t any](x t) holder[t] {
    return holder[t]{arr: []t{x}}
}

fn main() {
    fmt.println(wrap[[]int]([]int{1, 2}).arr[0].pop())
}
"#;
    assert_eq!(go_run("g", src), "2\n");
}

/// A generic field casing/range lowering uses the instantiated type, not
/// a same-named global alias of the param (`type t = sync.mutex`).
#[test]
fn generic_field_casing_uses_the_instantiated_type() {
    let src = r#"package main

type t = sync.mutex

struct lk {
    n int
}

fn (l *lk) lock() {
    l.n += 1
}

struct holder[t any] {
    member t
}

fn main() {
    xs := []holder[lk]{holder[lk]{member: lk{n: 1}}}
    xs[0].member.lock()
    fmt.println(xs[0].member.n)
}
"#;
    assert_eq!(go_run("h", src), "2\n");
}

#[test]
fn generic_field_range_uses_the_instantiated_type() {
    let src = r#"package main

type t = map[string]int

struct holder[t any] {
    f t
}

fn main() {
    h := holder[[]int]{f: []int{9}}
    for v in h.f {
        fmt.println(v)
    }
}
"#;
    assert_eq!(go_run("i", src), "9\n");
}

/// A generic struct's field that does not use its type params resolves
/// through any instantiation: `new(holder[int]).arr[0]` is a `vs`.
#[test]
fn a_field_independent_of_type_params_types_without_them() {
    let src = r#"package main

struct vs {
    n int
}

fn (v vs) pop() int {
    return v.n + 1
}

struct holder[t any] {
    arr [1]vs
    x t
}

fn main() {
    x := new(holder[int])
    fmt.println(x.arr[0].pop())
}
"#;
    assert_eq!(go_run("j", src), "1\n");
}

/// A method expression `box.get(b)` types as the method's result: `r.pop()`
/// is a method call and `g.mu.lock()` keeps `Lock` casing.
#[test]
fn method_expression_results_type_through_the_method() {
    let src = r#"package main

struct result {
    n int
    mu sync.mutex
}

fn (r result) pop() int {
    return r.n
}

struct box {
    v int
}

fn (b box) get() result {
    return result{n: b.v}
}

fn main() {
    b := box{v: 7}
    r := box.get(b)
    fmt.println(r.pop())
    g := box.get(b)
    g.mu.lock()
    g.mu.unlock()
}
"#;
    assert_eq!(go_run("k", src), "7\n");
}

/// A generic call whose type args are not inferred (through `box[t]`, a
/// fn-typed arg, `*t` addressing, a receive or a const) still types as
/// its declared struct result, as before instantiation.
#[test]
fn uninferred_generic_results_keep_their_declared_struct() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

struct box[u any] {
    v u
}

fn get[t any](b box[t]) t {
    return b.v
}

fn call[t any](f fn() t) t {
    return f()
}

fn main() {
    x := get(box[t]{v: t{n: 7}})
    fmt.println(x.pop())
    y := call(fn() t {
        return t{n: 8}
    })
    fmt.println(y.pop())
}
"#;
    assert_eq!(go_run("l", src), "7\n8\n");
}

#[test]
fn array_reslices_infer_as_slices() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

fn get[t any](x []t) t {
    return x[0]
}

fn main() {
    var arr [1]t
    arr[0].n = 7
    x := get(arr[:])
    fmt.println(x.pop())
}
"#;
    assert_eq!(go_run("m", src), "7\n");
}

#[test]
fn implicitly_addressed_args_keep_the_declared_result() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

fn get[t any](x *t) t {
    var z t
    return z
}

fn main() {
    var v t
    x := get(v)
    fmt.println(x.pop())
}
"#;
    assert_eq!(go_run("n", src), "0\n");
}

#[test]
fn receives_and_consts_keep_the_declared_result() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

fn id[t any](x t) t {
    return x
}

const v = t{n: 8}

fn main() {
    ch := make(chan t, 1)
    ch <- t{n: 7}
    x := id(<-ch)
    fmt.println(x.pop())
    y := id(v)
    fmt.println(y.pop())
}
"#;
    assert_eq!(go_run("o", src), "7\n8\n");
}

/// An uninferred `wrap(box[…]{…})` keeps its `*holder[t]` struct, but a
/// field typed by the unknown `t` stays unknown, not the global `t`: no
/// `.pop()` on a slice, no `Lock` casing on a user method, no map range.
#[test]
fn uninferred_generic_struct_results_leave_param_fields_unknown() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

struct holder[a any] {
    v a
}

struct box[u any] {
    v u
}

fn wrap[t any](b box[t]) *holder[t] {
    h := new(holder[t])
    h.v = b.v
    return h
}

fn main() {
    fmt.println(wrap(box[[]int]{v: []int{9}}).v.pop())
}
"#;
    assert_eq!(go_run("p", src), "9\n");
}

#[test]
fn uninferred_param_fields_keep_user_method_casing() {
    let src = r#"package main

type t = sync.mutex

struct lk {
    n int
}

fn (l *lk) lock() {
    l.n += 1
}

struct holder[a any] {
    v a
}

struct box[u any] {
    v u
}

fn wrap[t any](b box[t]) *holder[t] {
    h := new(holder[t])
    h.v = b.v
    return h
}

fn main() {
    h := wrap(box[lk]{v: lk{n: 1}})
    wrap(box[lk]{v: lk{n: 1}}).v.lock()
    h.v.lock()
    fmt.println(h.v.n)
}
"#;
    assert_eq!(go_run("q", src), "2\n");
}

#[test]
fn uninferred_param_fields_range_as_their_value() {
    let src = r#"package main

type t = map[string]int

struct holder[a any] {
    v a
}

struct box[u any] {
    v u
}

fn wrap[t any](b box[t]) *holder[t] {
    h := new(holder[t])
    h.v = b.v
    return h
}

fn main() {
    for x in wrap(box[[]int]{v: []int{9}}).v {
        fmt.println(x)
    }
}
"#;
    assert_eq!(go_run("r", src), "9\n");
}

/// `box.get(b)` calls the associated fn `box.get` (as emitted), not the
/// method `(b box) get()`: `r` is its `result`.
#[test]
fn assoc_fn_beats_same_named_method_in_typing() {
    let src = r#"package main

struct result {
    n int
}

fn (r result) pop() int {
    return r.n
}

struct box {
    v int
}

fn (b box) get() int {
    return b.v
}

fn box.get(b box) result {
    return result{n: b.v}
}

fn main() {
    b := box{v: 7}
    r := box.get(b)
    fmt.println(r.pop(), b.get())
}
"#;
    assert_eq!(go_run("s", src), "7 7\n");
}

/// `s.pop()` on a local `[][]int` is the builtin slice pop (as emitted),
/// not the associated fn `s.pop() t`: `x` is `[]int`.
#[test]
fn slice_pop_types_ahead_of_a_same_named_assoc_fn() {
    let src = r#"package main

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

fn s.pop() t {
    return t{n: 1}
}

fn main() {
    s := [][]int{[]int{1, 2}}
    x := s.pop()
    fmt.println(x.pop())
}
"#;
    assert_eq!(go_run("t", src), "2\n");
}

/// An uninferred `holder[map[int]t]` result keeps `v`'s map shape (only
/// `t` is unknown): `for k in ….v` ranges keys.
#[test]
fn unknown_params_keep_the_composite_around_them() {
    let src = r#"package main

type a = map[int]int

struct holder[a any] {
    v a
}

struct box[u any] {
    v u
}

fn wrap[t any](b box[t]) holder[map[int]t] {
    var h holder[map[int]t]
    h.v = map[int]t{3: b.v}
    return h
}

fn main() {
    for k in wrap(box[int]{v: 9}).v {
        fmt.println(k)
    }
}
"#;
    assert_eq!(go_run("u", src), "3\n");
}

/// A legal blank `struct _` / `type _ = sync.mutex` never resolves the
/// typing-only `_` that stands for an unknown type arg.
#[test]
fn a_blank_struct_is_not_the_unknown_type_arg() {
    let src = r#"package main

struct _ {
    n int
}

struct t {
    n int
}

fn (x t) pop() int {
    return x.n
}

struct holder[a any] {
    v a
}

struct box[u any] {
    v u
}

fn wrap[t any](b box[t]) *holder[t] {
    h := new(holder[t])
    h.v = b.v
    return h
}

fn main() {
    fmt.println(wrap(box[[]int]{v: []int{9}}).v.pop())
}
"#;
    assert_eq!(go_run("v", src), "9\n");
}

#[test]
fn a_blank_alias_is_not_the_unknown_type_arg() {
    let src = r#"package main

type _ = sync.mutex

struct lk {
    n int
}

fn (l *lk) lock() {
    l.n += 1
}

struct holder[a any] {
    v a
}

struct box[u any] {
    v u
}

fn wrap[t any](b box[t]) *holder[t] {
    h := new(holder[t])
    h.v = b.v
    return h
}

fn main() {
    h := wrap(box[lk]{v: lk{n: 1}})
    wrap(box[lk]{v: lk{n: 1}}).v.lock()
    h.v.lock()
    fmt.println(h.v.n)
}
"#;
    assert_eq!(go_run("w", src), "2\n");
}

/// A 40-call `n.pop()…` chain types each receiver once: exponential
/// re-typing per hop would take minutes here.
#[test]
fn long_user_pop_chains_type_in_linear_time() {
    let src = r#"package main

struct node {
    v int
}

fn (n node) pop() node {
    return node{v: n.v + 1}
}

fn main() {
    n := node{v: 0}
    fmt.println(nCHAIN.v)
}
"#
    .replace("CHAIN", &".pop()".repeat(40));
    assert_eq!(go_run("x", &src), "40\n");
}
