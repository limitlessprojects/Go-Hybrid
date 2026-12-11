// fx2 - adversarial fixture for issue #4899, Gate 2: an escaped
// reference mutated after the managed block exits. The pool stats
// pointer is stashed in a package-level variable inside the block;
// after the block closes, main mutates through the stash without
// the guard. The owner-epoch witness must blame the managed block.

import "sync"

var stash *pool_stats

struct pool_stats {
    mu        sync.mutex
    processed int
    failures  int
}

fn worker(stats *pool_stats, done chan<- bool) {
    stats.mu.lock()
    stats.processed++
    stats.mu.unlock()
    done <- true
}

fn main() {
    managed("pool stats under the pool mutex", "mutex", "FX2") {
        stats := pool_stats{}
        done := make(chan bool, 1)
        stash = &stats
        task worker(&stats, done)
        <-done
    }
    stash.processed++
}
