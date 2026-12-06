//! Go accepts a method whose receiver is an alias of a local, non-generic
//! struct (`type point = pt; func (p point) show()`): the method joins
//! `pt`'s method set. Aliases of primitives and instantiated generics are
//! still invalid receivers, and `pt.show` + `point.show` is a duplicate.

use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn check(src: &str) -> (Verdict, Vec<String>) {
    let r = check_file(&parse_file("t.hy", src).expect("parses"));
    (
        r.verdict,
        r.diagnostics.iter().map(|d| d.message.clone()).collect(),
    )
}

const METHODS: &str = "fn (p point) show() string {\n    return \"pt {p.x}\"\n}\n\nfn (p *point) bump() {\n    p.x += 1\n}\n\nfn main() {\n    a := pt{x: 1}\n    var b point = a\n    b.bump()\n    fmt.println(b.show(), a.show(), a == b)\n}\n";

#[test]
fn alias_of_local_struct_is_a_receiver() {
    let before = format!("struct pt {{\n    x int\n}}\n\ntype point = pt\n\n{METHODS}");
    let (v, d) = check(&before);
    assert_eq!(v, Verdict::Accept, "{d:?}");
    // Declaration order does not matter in Go.
    let after = format!("struct pt {{\n    x int\n}}\n\n{METHODS}\ntype point = pt\n");
    let (v, d) = check(&after);
    assert_eq!(v, Verdict::Accept, "{d:?}");
}

#[test]
fn alias_and_target_share_one_method_set() {
    let src = "struct pt {\n    x int\n}\n\ntype point = pt\n\nfn (p pt) show() string {\n    return \"a\"\n}\n\nfn (p point) show() string {\n    return \"b\"\n}\n\nfn main() {\n    fmt.println(pt{x: 1}.show())\n}\n";
    let (v, d) = check(src);
    assert_eq!(v, Verdict::Reject, "{d:?}");
    assert!(
        d.iter()
            .any(|m| m.contains("method `pt.show` already declared")),
        "{d:?}"
    );
}

#[test]
fn other_alias_receivers_stay_invalid() {
    for src in [
        "struct box[t any] {\n    v t\n}\n\ntype ib = box[int]\n\nfn (b ib) get() int {\n    return b.v\n}\n\nfn main() {\n    fmt.println(ib{v: 1}.get())\n}\n",
        "type num = int\n\nfn (n num) twice() int {\n    return 2\n}\n\nfn main() {\n    var n num = 1\n    fmt.println(n.twice())\n}\n",
    ] {
        let (v, d) = check(src);
        assert_eq!(v, Verdict::Reject, "{d:?}");
        assert!(d.iter().any(|m| m.contains("HYB-E2007")), "{d:?}");
    }
}

#[test]
fn const_sees_methods_declared_later() {
    let src = "struct pt {\n    x int\n}\n\nconst xs = []int{pt{x: 1}.add(300)}\n\nfn (p pt) add(v u8) int {\n    return p.x + int(v)\n}\n\nfn main() {\n    fmt.println(xs[0])\n}\n";
    let (v, d) = check(src);
    assert_eq!(v, Verdict::Reject, "{d:?}");
    assert!(d.iter().any(|m| m.contains("HYB-E6002")), "{d:?}");
}

#[test]
fn alias_of_fieldless_struct_is_a_receiver() {
    let src = "struct e {\n}\n\ntype ea = e\n\nfn (x ea) name() string {\n    return \"e\"\n}\n\nfn main() {\n    fmt.println(e{}.name())\n}\n";
    let (v, d) = check(src);
    assert_eq!(v, Verdict::Accept, "{d:?}");
}

#[test]
fn alias_receiver_read_keeps_map_slot_loan() {
    let src = "struct acct {\n    bal int\n}\n\nstruct eng {\n    m map[string]acct\n}\n\ntype engine = eng\n\nfn (e *engine) size() int {\n    return len(e.m)\n}\n\nfn main() {\n    e := eng{m: map[string]acct{\"a\": acct{bal: 10}}}\n    n := &e.m[\"a\"]\n    n.bal = 99\n    fmt.println(e.size())\n    n.bal = 100\n    fmt.println(e.m[\"a\"].bal)\n}\n";
    let (v, d) = check(src);
    assert_eq!(v, Verdict::Accept, "{d:?}");
}
