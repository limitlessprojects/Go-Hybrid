import "errors"
import "sync/atomic"

struct sf_output {
    val    string
    shared bool
}

struct sf_result {
    val     string
    err_msg string
    shared  bool
}

struct lookup_req {
    key     string
    role_ch chan<- bool
    res_ch  chan<- sf_result
}

struct complete_req {
    key     string
    val     string
    err_msg string
}

struct group {
    reqs  chan lookup_req
    dones chan complete_req
}

fn coordinator(reqs <-chan lookup_req, dones <-chan complete_req) {
    in_flight := map[string][]chan<- sf_result{}
    loop {
        select {
            r, ok := <-reqs:
                if !ok {
                    return
                }
                if waiters, exists := in_flight[r.key]; exists {
                    in_flight[r.key] = append(waiters, r.res_ch)
                    r.role_ch <- false
                } else {
                    in_flight[r.key] = []chan<- sf_result{r.res_ch}
                    r.role_ch <- true
                }
            d := <-dones:
                waiters := in_flight[d.key]
                delete(in_flight, d.key)
                shared := len(waiters) > 1
                for _, w in waiters {
                    w <- sf_result{val: d.val, err_msg: d.err_msg, shared: shared}
                }
        }
    }
}

fn new_group() group {
    g := group{
        reqs:  make(chan lookup_req, 16),
        dones: make(chan complete_req, 16),
    }
    task coordinator(g.reqs, g.dones)
    return g
}

fn sf_do(reqs chan<- lookup_req, dones chan<- complete_req, key string, work fn() string error) (sf_output, error) {
    role_ch := make(chan bool, 1)
    res_ch := make(chan sf_result, 1)
    reqs <- lookup_req{key: key, role_ch: role_ch, res_ch: res_ch}
    is_leader := <-role_ch
    if is_leader {
        run_leader(dones, key, work)
    }
    res := <-res_ch
    var err error
    if res.err_msg != "" {
        err = errors.new(res.err_msg)
    }
    return sf_output{val: res.val, shared: res.shared}, err
}

fn run_leader(dones chan<- complete_req, key string, work fn() string error) {
    var val string
    var err_msg string
    defer fn() {
        if r := recover(); r != nil {
            err_msg = "singleflight: panic recovered"
        }
        dones <- complete_req{key: key, val: val, err_msg: err_msg}
    }()
    var err error
    val, err = work()
    if err != nil {
        err_msg = fmt.sprintf("%v", err)
    }
}

struct caller_result {
    key     string
    val     string
    has_err bool
    shared  bool
}

fn run_caller(reqs chan<- lookup_req, dones chan<- complete_req, key string, execs *atomic.int64, started chan<- bool, signal_start bool, release <-chan bool, should_panic bool, results chan<- caller_result) {
    out, err := sf_do(reqs, dones, key, fn() (string, error) {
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
    results <- caller_result{key: key, val: out.val, has_err: err != nil, shared: out.shared}
}

fn main() {
    g := new_group()
    var exec_alpha atomic.int64
    var exec_beta atomic.int64
    var exec_gamma atomic.int64
    var exec_boom atomic.int64

    started := make(chan bool, 4)
    release := make(chan bool)
    results := make(chan caller_result, 13)

    task run_caller(g.reqs, g.dones, "alpha", &exec_alpha, started, true, release, false, results)
    task run_caller(g.reqs, g.dones, "beta", &exec_beta, started, true, release, false, results)
    task run_caller(g.reqs, g.dones, "gamma", &exec_gamma, started, true, release, false, results)
    task run_caller(g.reqs, g.dones, "boom", &exec_boom, started, true, release, true, results)
    for _ in 0..4 {
        <-started
    }

    for _ in 0..3 {
        task run_caller(g.reqs, g.dones, "alpha", &exec_alpha, started, false, release, false, results)
    }
    for _ in 0..2 {
        task run_caller(g.reqs, g.dones, "beta", &exec_beta, started, false, release, false, results)
    }
    task run_caller(g.reqs, g.dones, "gamma", &exec_gamma, started, false, release, false, results)
    task run_caller(g.reqs, g.dones, "boom", &exec_boom, started, false, release, true, results)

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
    task run_caller(g.reqs, g.dones, "alpha", &exec_alpha, started, false, closed_gate, false, results)
    task run_caller(g.reqs, g.dones, "boom", &exec_boom, started, false, closed_gate, false, results)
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
    close(g.reqs)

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
