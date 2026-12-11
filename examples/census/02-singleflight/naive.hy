import "errors"
import "sync"
import "sync/atomic"

struct call {
    done chan bool
    val  string
    err  error
    dups int
}

struct group {
    mu sync.mutex
    m  map[string]*call
}

fn (g *group) do(key string, work fn() string error) (string, error, bool) {
    g.mu.lock()
    if g.m == nil {
        g.m = map[string]*call{}
    }
    if c, ok := g.m[key]; ok {
        c.dups++
        g.mu.unlock()
        <-c.done
        return c.val, c.err, true
    }
    c := call{done: make(chan bool)}
    g.m[key] = &c
    g.mu.unlock()
    g.do_call(&c, key, work)
    return c.val, c.err, c.dups > 0
}

fn (g *group) do_call(c *call, key string, work fn() string error) {
    defer fn() {
        if r := recover(); r != nil {
            c.err = errors.new("singleflight: panic recovered")
        }
        g.mu.lock()
        delete(g.m, key)
        close(c.done)
        g.mu.unlock()
    }()
    c.val, c.err = work()
}

struct caller_result {
    key    string
    val    string
    has_err bool
    shared bool
}

fn run_caller(g *group, key string, execs *atomic.int64, started chan<- bool, signal_start bool, release <-chan bool, should_panic bool, results chan<- caller_result) {
    val, err, shared := g.do(key, fn() (string, error) {
        n := execs.add(1)
        if signal_start {
            started <- true
        }
        <-release
        if should_panic {
            panic "boom"
        }
        return fmt.sprintf("%s#%d", key, n), nil
    })
    results <- caller_result{key: key, val: val, has_err: err != nil, shared: shared}
}

fn main() {
    g := group{m: map[string]*call{}}
    var exec_alpha atomic.int64
    var exec_beta atomic.int64
    var exec_gamma atomic.int64
    var exec_boom atomic.int64

    started := make(chan bool, 4)
    release := make(chan bool)
    results := make(chan caller_result, 13)

    task run_caller(&g, "alpha", &exec_alpha, started, true, release, false, results)
    task run_caller(&g, "beta", &exec_beta, started, true, release, false, results)
    task run_caller(&g, "gamma", &exec_gamma, started, true, release, false, results)
    task run_caller(&g, "boom", &exec_boom, started, true, release, true, results)
    for _ in 0..4 {
        <-started
    }

    for _ in 0..3 {
        task run_caller(&g, "alpha", &exec_alpha, started, false, release, false, results)
    }
    for _ in 0..2 {
        task run_caller(&g, "beta", &exec_beta, started, false, release, false, results)
    }
    task run_caller(&g, "gamma", &exec_gamma, started, false, release, false, results)
    task run_caller(&g, "boom", &exec_boom, started, false, release, true, results)

    time.sleep(time.milliseconds(50))
    close(release)

    caller_counts := map[string]int{}
    shared_counts := map[string]int{}
    err_counts := map[string]int{}
    last_val := map[string]string{}
    for _ in 0..11 {
        r := <-results
        caller_counts[r.key]++
        if r.shared {
            shared_counts[r.key]++
        }
        if r.has_err {
            err_counts[r.key]++
        }
        last_val[r.key] = r.val
    }

    closed_gate := make(chan bool)
    close(closed_gate)
    task run_caller(&g, "alpha", &exec_alpha, started, false, closed_gate, false, results)
    task run_caller(&g, "boom", &exec_boom, started, false, closed_gate, false, results)
    for _ in 0..2 {
        r := <-results
        caller_counts[r.key]++
        if r.shared {
            shared_counts[r.key]++
        }
        if r.has_err {
            err_counts[r.key]++
        }
        last_val[r.key] = r.val
    }

    exec_by_key := map[string]int64{"alpha": exec_alpha.load(), "beta": exec_beta.load(), "boom": exec_boom.load(), "gamma": exec_gamma.load()}
    keys := []string{"alpha", "beta", "boom", "gamma"}
    sort.strings(keys)

    total_callers := 0
    var total_execs int64
    for _, k in keys {
        total_callers += caller_counts[k]
        total_execs += exec_by_key[k]
        fmt.printf("key=%s callers=%d execs=%d shared=%d errs=%d val=%s\n", k, caller_counts[k], exec_by_key[k], shared_counts[k], err_counts[k], last_val[k])
    }
    fmt.printf("total callers=%d execs=%d\n", total_callers, total_execs)
}
