//! #5014 — the builtin-method-name exemption in `is_opaque_interproc_call`
//! skipped every struct function field named `insert` / `contains` / `remove` /
//! `len` / `pop`, even when the receiver was a user struct rather than a prelude
//! `set`. An opaque field call that stores one argument inside another then
//! never recorded the share edge, so moving the destination into a spawned task
//! did not freeze the stored alias (HYB-E3003 bypass; O5.2).
use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

fn assert_e3003(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject for:\n{src}");
    assert!(
        r.diagnostics.iter().any(|d| d.code == "HYB-E3003"),
        "expected HYB-E3003, got {:?} for:\n{src}",
        r.diagnostics
    );
}

fn assert_clean(src: &str) {
    let r = check_file(&parse_file("t.hy", src).expect("snippet parses"));
    assert_eq!(
        r.verdict,
        Verdict::Accept,
        "unexpected {:?}: {:?} for:\n{src}",
        r.verdict,
        r.diagnostics
    );
}

fn worker() -> &'static str {
    "fn worker(outer map[string]map[string]int, done chan<- int) {\n\
         m := outer[\"x\"]\n\
         for i in 0..5000 { m[\"k\"] = i }\n\
         done <- 1\n\
     }\n"
}

fn write_after_move() -> &'static str {
    "    done := make(chan int, 1)\n\
     task worker(move outer, done)\n\
     for i in 0..5000 { inner[\"k\"] = i }\n\
     <-done\n"
}

#[test]
fn struct_fn_field_named_insert_stores_an_alias() {
    let src = format!(
        "import \"fmt\"\n\
         struct runner {{ insert fn(dst map[string]map[string]int, src map[string]int) }}\n{}\n\
         fn main() {{\n\
             r := runner{{ insert: fn(dst map[string]map[string]int, src map[string]int) {{ dst[\"x\"] = src }} }}\n\
             outer := map[string]map[string]int{{}}\n\
             inner := map[string]int{{\"k\": 0}}\n\
             r.insert(outer, inner)\n{}\
             fmt.println(inner[\"k\"])\n\
         }}",
        worker(),
        write_after_move(),
    );
    assert_e3003(&src);
}

#[test]
fn struct_fn_field_named_pop_stores_an_alias() {
    let src = format!(
        "import \"fmt\"\n\
         struct stack {{ pop fn(dst map[string]map[string]int, src map[string]int) }}\n{}\n\
         fn main() {{\n\
             s := stack{{ pop: fn(dst map[string]map[string]int, src map[string]int) {{ dst[\"x\"] = src }} }}\n\
             outer := map[string]map[string]int{{}}\n\
             inner := map[string]int{{\"k\": 0}}\n\
             s.pop(outer, inner)\n{}\
             fmt.println(inner[\"k\"])\n\
         }}",
        worker(),
        write_after_move(),
    );
    assert_e3003(&src);
}

#[test]
fn transitive_helper_call_through_struct_fn_field_stores_an_alias() {
    let src = format!(
        "import \"fmt\"\n\
         struct runner {{ contains fn(dst map[string]map[string]int, src map[string]int) }}\n\
         fn wire(h runner, dst map[string]map[string]int, src map[string]int) {{ h.contains(dst, src) }}\n{}\n\
         fn main() {{\n\
             r := runner{{ contains: fn(dst map[string]map[string]int, src map[string]int) {{ dst[\"x\"] = src }} }}\n\
             outer := map[string]map[string]int{{}}\n\
             inner := map[string]int{{\"k\": 0}}\n\
             wire(r, outer, inner)\n{}\
             fmt.println(inner[\"k\"])\n\
         }}",
        worker(),
        write_after_move(),
    );
    assert_e3003(&src);
}

#[test]
fn struct_fn_field_named_insert_without_a_later_move_stays_accepted() {
    let src = "struct runner { insert fn(dst map[string]map[string]int, src map[string]int) }\n\
               fn main() {\n\
                   r := runner{ insert: fn(dst map[string]map[string]int, src map[string]int) { dst[\"x\"] = src } }\n\
                   outer := map[string]map[string]int{}\n\
                   inner := map[string]int{\"k\": 0}\n\
                   r.insert(outer, inner)\n\
               }";
    assert_clean(src);
}
