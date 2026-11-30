// A1 -- the corpus-16 spawn shape, but the callee takes a fn-typed
// PARAMETER, so the implicit analysis cannot resolve the callee's type and
// the checker fails closed (HYB-E3005). The program is sound; the checker
// simply cannot prove it.
//
// EXPECTED-VERDICT: REJECT HYB-E3005

fn worker(f fn()) {
    f()
}

fn main() {
    task worker(helper)
}

fn helper() {
    fmt.println("hello")
}
