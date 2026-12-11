//! Regression tests for #4004: a local binding or parameter that shadows an
//! imported package qualifier must reject the *qualified* type that follows.
//!
//! `TypeExpr::Named`'s shadow check split on every non-alphanumeric except
//! `'_'` and `'.'`, so `"sync.Mutex"` never split at the dot — the lookup key
//! was the whole qualified string, which no local can ever be, and
//! `sync := 1; var m sync.Mutex` passed `hyb check` with 0 diagnostics and
//! died at `go build` (`sync (variable) is not a package`).
//!
//! Note: Hybrid's lexer already normalizes foreign member names to snake_case
//! (LX2 rejects `Mutex`), so qualified types are written `sync.mutex` /
//! `os.file` / `net.ip`; the package head is the part that can collide with a
//! local binding.

use hy_check::check_file;
use hy_syntax::parse_file;

fn codes(src: &str) -> Vec<String> {
    check_file(&parse_file("t.hy", src).unwrap())
        .diagnostics
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn qualified_type_shadowed_by_local_package_name_rejects_e1002() {
    for src in [
        "import \"sync\"\nfn main() { sync := 1\n var m sync.mutex\n _ = sync\n _ = m }",
        "import \"os\"\nfn f(os int) { var file os.file\n _ = os\n _ = file }\nfn main() { f(1) }",
        "import \"net\"\nfn main() { net := \"local\"\n var ip net.ip\n _ = net\n _ = ip }",
    ] {
        let d = codes(src);
        assert!(d.iter().any(|x| x == "HYB-E1002"), "{src}: {d:?}");
    }
}

#[test]
fn qualified_type_with_unshadowed_package_and_local_member_name_accepts() {
    // The package head is free; only the *package* token may collide.
    for src in [
        "import \"sync\"\nfn main() { mutex := 1\n var m sync.mutex\n _ = mutex\n _ = m }",
        "import \"os\"\nfn main() { file := 1\n var f os.file\n _ = file\n _ = f }",
    ] {
        let d = codes(src);
        assert!(
            d.iter().all(|x| x != "HYB-E1002"),
            "{src}: unexpected E1002: {d:?}"
        );
    }
}

#[test]
fn unqualified_shadowed_type_name_still_rejects_e1002() {
    // Control: the pre-existing bare-type shadow rule must not regress.
    let d = codes("fn main() { int := 1\n var y int = 2\n _ = int\n _ = y }");
    assert!(d.iter().any(|x| x == "HYB-E1002"), "{d:?}");
}

#[test]
fn generic_qualifier_type_arg_shadow_rejects_e1002() {
    // A local shadowing a *type argument* inside the qualifier's brackets
    // collides: `int := 1; var p sync.pool[int]` — Go rejects the variable
    // as a type (args_opt token scan in the fix).
    let d = codes("import \"sync\"\nfn main() { int := 1\n var p sync.pool[int]\n _ = int\n _ = p }");
    assert!(d.iter().any(|x| x == "HYB-E1002"), "{d:?}");
}

#[test]
fn local_matching_a_member_name_does_not_shadow_the_package() {
    // `pool := 1; var p sync.pool` is legal Go — the member resolves through
    // the package, so a local equal to the member name must accept.
    let d = codes("import \"sync\"\nfn main() { pool := 1\n var p sync.pool\n _ = pool\n _ = p }");
    assert!(d.iter().all(|x| x != "HYB-E1002"), "{d:?}");
}
