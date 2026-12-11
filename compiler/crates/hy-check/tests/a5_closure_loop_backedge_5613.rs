//! Regression tests for issue #5613: closure_writes_captured must replay
//! loop back-edges so loop-carried aliases/closures cannot bypass HYB-E3013.
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

#[test]
fn a5_loop_carried_alias_rebind_rejects_e3013() {
    let src = concat!(
        "import \"time\"\n",
        "fn main() {\n",
        "    shared := map[string]int{\"k\": 0}\n",
        "    _ = time.after_func(0, fn() {\n",
        "        alias := map[string]int{}\n",
        "        for i in 0..2 {\n",
        "            if i == 1 {\n",
        "                alias[\"k\"] = 1\n",
        "            }\n",
        "            alias = shared\n",
        "        }\n",
        "    })\n",
        "    shared[\"k\"] = 2\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert!(
        r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_loop_carried_two_hop_alias_chain_rejects_e3013() {
    let src = concat!(
        "import \"time\"\n",
        "fn main() {\n",
        "    shared := map[string]int{\"k\": 0}\n",
        "    _ = time.after_func(0, fn() {\n",
        "        a := map[string]int{}\n",
        "        b := map[string]int{}\n",
        "        for i in 0..3 {\n",
        "            if i == 2 {\n",
        "                a[\"k\"] = 1\n",
        "            }\n",
        "            a = b\n",
        "            b = shared\n",
        "        }\n",
        "    })\n",
        "    shared[\"k\"] = 2\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert!(
        r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_loop_carried_local_fn_rebind_rejects_e3013() {
    let src = concat!(
        "import \"time\"\n",
        "fn main() {\n",
        "    shared := map[string]int{\"k\": 0}\n",
        "    _ = time.after_func(0, fn() {\n",
        "        f := fn() {}\n",
        "        for i in 0..2 {\n",
        "            _ = i\n",
        "            f()\n",
        "            f = fn() { shared[\"k\"] = 1 }\n",
        "        }\n",
        "    })\n",
        "    shared[\"k\"] = 2\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert!(
        r.verdict == Verdict::Reject && r.diagnostics.iter().any(|d| d.code == "HYB-E3013"),
        "expected HYB-E3013, got {:?}",
        r.diagnostics
    );
}

#[test]
fn a5_loop_local_only_alias_remains_accepted() {
    let src = concat!(
        "import \"time\"\n",
        "fn main() {\n",
        "    shared := map[string]int{\"k\": 0}\n",
        "    _ = time.after_func(0, fn() {\n",
        "        alias := map[string]int{}\n",
        "        other := map[string]int{}\n",
        "        for i in 0..2 {\n",
        "            if i == 1 {\n",
        "                alias[\"k\"] = 1\n",
        "            }\n",
        "            alias = other\n",
        "        }\n",
        "    })\n",
        "    shared[\"k\"] = 2\n",
        "}\n",
    );
    let r = check_file(&parse_file("repro.hy", src).expect("parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "expected Accept for local-only alias, got {:?}",
        r.diagnostics
    );
}
