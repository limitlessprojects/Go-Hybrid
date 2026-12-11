import "fmt"
import "sync"
import "sync/atomic"
import "time"

struct dialer {
    ready    atomic.bool
    once     sync.once
    dials    atomic.int64
    target   string
    endpoint string
}

struct dial_summary {
    dials    int64
    served   int
    endpoint string
}

fn (d *dialer) get_endpoint() string {
    if d.ready.load() {
        return d.endpoint
    }
    d.once.do(fn() {
        time.sleep(time.milliseconds(2))
        d.dials.add(1)
        d.endpoint = "tcp://" + d.target
        d.ready.store(true)
    })
    return d.endpoint
}

fn worker(id int, reqs int, d *dialer, results chan<- int) {
    served := 0
    for r in 0..reqs {
        ep := d.get_endpoint()
        if len(ep) > 0 {
            served++
        }
        if r == 0 {
            time.sleep(time.milliseconds(id % 3))
        }
    }
    results <- served
}

fn run_dialer(n_workers int, reqs_per_worker int) dial_summary {
    d := dialer{target: "127.0.0.1:9000"}
    results := make(chan int, n_workers)
    for w in 0..n_workers {
        task worker(w, reqs_per_worker, &d, results)
    }
    total := 0
    for w in 0..n_workers {
        total += <-results
    }
    return dial_summary{
        dials:    d.dials.load(),
        served:   total,
        endpoint: d.get_endpoint(),
    }
}

fn main() {
    s := run_dialer(8, 4)
    fmt.printf("dial_count=%d requests_served=%d endpoint=%s\n", s.dials, s.served, s.endpoint)
}
