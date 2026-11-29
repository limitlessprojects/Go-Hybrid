// A3 -- NEGATIVE: a shared mutable map across a task boundary.
// Must stay rejected under any contract.
//
// EXPECTED-VERDICT: REJECT HYB-E3001

fn worker(m map[string]int) {
    fmt.println("len: {len(m)}")
}

fn main() {
    m := map[string]int{"a": 1}
    task worker(m)
}
