// fx1 - adversarial fixture for issue #4899, Gate 2: the WRONG mutex.
// A worker locks the ledger's mutex and then mutates the account
// binding, whose declared guard is the account's own mutex. The
// account mutex is never held at the mutation, so a lockset witness
// must blame the managed block below.

import "sync"

struct account {
    mu      sync.mutex
    balance int
}

struct ledger {
    mu      sync.mutex
    entries int
}

fn worker(a *account, l *ledger, done chan<- bool) {
    l.mu.lock()
    a.balance++
    l.mu.unlock()
    done <- true
}

fn main() {
    managed("account balance under the account mutex", "mutex", "FX1") {
        a := account{}
        l := ledger{}
        done := make(chan bool, 1)
        task worker(&a, &l, done)
        <-done
    }
}
