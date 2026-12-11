//! #5017 — a static `0..1` loop is only single-iteration when the induction
//! variable cannot change. An assignment target's index subexpression can
//! mutate it (`buf[i = -1] = 1`, `buf[(fn() int { i = -1; 0 })()] = 1`) or
//! auto-address it into a pointer parameter (`buf[rewind(i)] = 1`); both make
//! the loop run a second iteration and move the same map into two tasks.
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

fn program(mutation: &str) -> String {
    format!(
        "import \"fmt\"\n\
         struct svc {{ v int }}\n\
         fn rewind(p *int) {{ _, _ = fmt.sscan(\"-1\", p) }}\n\
         fn worker(m map[string]int, done chan int) {{\n\
             for j in 0..5000 {{ m[\"hits\"] = j }}\n\
             done <- 1\n\
         }}\n\
         fn main() {{\n\
             m := map[string]int{{\"hits\": 0}}\n\
             buf := []int{{0}}\n\
             done := make(chan int, 2)\n\
             rewound := false\n\
             for i in 0..1 {{\n\
                 if !rewound {{\n\
                     rewound = true\n\
                     {mutation}\n\
                 }}\n\
                 task worker(move m, done)\n\
             }}\n\
             _ = <-done\n\
             fmt.println(buf[0])\n\
         }}\n"
    )
}

#[test]
fn induction_var_mutated_in_assignment_target_rejects_backedge_move() {
    for mutation in [
        "buf[(fn() int { i = -1; return 0 })()] = 1",
        "buf[i = -1] = 1",
        "x := 0\n            x, buf[(fn() int { i = -1; return 0 })()] = 1, 2",
        "cs := []svc{{v: 1}}\n            cs[(fn() int { i = -1; return 0 })()].v = 1",
    ] {
        assert_e3003(&program(mutation));
    }
}

#[test]
fn induction_var_auto_addressed_in_assignment_target_rejects_backedge_move() {
    assert_e3003(&program("buf[rewind(i)] = 1"));
}

#[test]
fn unrelated_assignment_target_subexpression_stays_accepted() {
    assert_clean(&program("buf[0] = 1\n            k := 2\n            buf[k] = 3"));
}
