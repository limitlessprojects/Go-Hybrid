//! #5056 — `package_mutated_arg` missed curated stdlib calls that write into
//! a caller-supplied destination: `json.unmarshal(data, &v)`, `hex.encode(dst, src)`,
//! `fmt.append(b, ..)`, `strconv.append_*(dst, ..)`, `errors.as(err, &target)`.
//! Before the fix these passed `hy-check` with 0 HYB-E3006/E3013 diagnostics
//! despite a real `go test -race` data race and const-struct writes.

use hy_check::{check_file, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> hy_check::CheckResult {
    let ast = parse_file("t.hy", src)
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

fn assert_e3006(src: &str, what: &str) {
    let r = check(src);
    let cs = codes(&r);
    assert!(
        cs.iter().any(|c| c == "HYB-E3006"),
        "{}: expected HYB-E3006, got {:?}",
        what,
        cs
    );
    assert_eq!(r.verdict, Verdict::Reject, "{}", what);
}

fn assert_accept(src: &str, what: &str) {
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "{}: got {:?}", what, codes(&r));
}

// ---- E3006: const-root writes through the previously-missing APIs ----

#[test]
fn json_unmarshal_into_const_is_e3006() {
    assert_e3006(
        "struct user { name string }\n\
         const shared = user{name: \"x\"}\n\
         fn main() {\n\
             raw := []byte(`{}`)\n\
             _ = json.unmarshal(raw, &shared)\n\
         }\n",
        "json.unmarshal(data, &shared) writes the const struct",
    );
}

#[test]
fn hex_encode_into_const_slice_is_e3006() {
    assert_e3006(
        "import \"encoding/hex\"\n\
         const out = []byte{0, 0}\n\
         fn main() {\n\
             _ = hex.decode(out, []byte{48, 48})\n\
         }\n",
        "hex.decode(dst, src) writes the const slice",
    );
}

#[test]
fn hex_decode_into_const_slice_is_e3006() {
    assert_e3006(
        "import \"encoding/hex\"\n\
         const out = []byte{0, 0}\n\
         fn main() {\n\
             _ = hex.decode(out, []byte(\"0a0b\"))\n\
         }\n",
        "hex.decode(dst, src) writes the const slice",
    );
}

#[test]
fn fmt_append_into_const_slice_is_e3006() {
    assert_e3006(
        "const out = make([]byte, 8)\n\
         fn main() {\n\
             _ = fmt.append(out, \"x\")\n\
         }\n",
        "fmt.append(b, ..) writes the const slice",
    );
}

#[test]
fn strconv_append_int_into_const_slice_is_e3006() {
    assert_e3006(
        "const out = make([]byte, 8)\n\
         fn main() {\n\
             _ = strconv.append_int(out, 7, 10)\n\
         }\n",
        "strconv.append_int(dst, i, base) writes the const slice",
    );
}

// ---- E3013: captured-binding writes escaping into foreign calls ----

#[test]
fn json_unmarshal_in_capturing_closure_rejects_e3013() {
    let r = check(
        "import \"net/http\"\n\
         struct user { name string }\n\
         fn main() {\n\
             var v user\n\
             mux := http.new_serve_mux()\n\
             mux.handle(\"/u\", http.handler(fn() { _ = json.unmarshal([]byte(`{}`), &v) }))\n\
         }\n",
    );
    assert!(
        codes(&r).iter().any(|c| c == "HYB-E3013"),
        "json.unmarshal into captured binding escaped: got {:?}",
        codes(&r)
    );
    assert_eq!(r.verdict, Verdict::Reject);
}

// ---- Negative controls: const roots that are NOT mutated stay accepted ----

#[test]
fn json_unmarshal_into_fresh_local_accepts() {
    assert_accept(
        "struct user { name string }\n\
         fn main() {\n\
             raw := []byte(`{}`)\n\
             var v user\n\
             _ = json.unmarshal(raw, &v)\n\
         }\n",
        "fresh local destination is not const",
    );
}

#[test]
fn hex_encode_into_fresh_local_accepts() {
    assert_accept(
        "import \"encoding/hex\"\n\
         fn main() {\n\
             out := make([]byte, 4)\n\
             n := hex.decode(out, []byte{48, 48})\n\
             _ = n\n\
         }\n",
        "fresh local destination is not const",
    );
}

#[test]
fn read_only_calls_on_const_accepts() {
    assert_accept(
        "const cells = [3, 1, 2]\n\
         fn main() {\n\
             idx := sort.search_ints(cells, 2)\n\
             _ = idx\n\
         }\n",
        "read-only foreign call on const slice stays accepted",
    );
}
