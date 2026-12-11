import "sync/atomic"

struct dialer {
    ready    atomic.bool
    dials    atomic.int64
    target   string
    endpoint string
}

struct dial_summary {
    dials    int64
    served   int
    endpoint string
}

struct dial_req {
    reply chan<- string
}

fn (d *dialer) get_endpoint() string {
    if !d.ready.load() {
        time.sleep(time.milliseconds(2))
        d.dials.add(1)
        d.endpoint = "tcp://" + d.target
        d.ready.store(true)
    }
    return d.endpoint
}

fn dialer_actor(target string, reqs <-chan dial_req, dials *atomic.int64, done chan<- string) {
    d := dialer{target: target}
    for req in reqs {
        req.reply <- d.get_endpoint()
    }
    dials.store(d.dials.load())
    done <- d.get_endpoint()
}

fn worker(id int, reqs int, dial_reqs chan<- dial_req, results chan<- int) {
    served := 0
    reply := make(chan string, 1)
    for r in 0..reqs {
        dial_reqs <- dial_req{reply: reply}
        ep := <-reply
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
    var dials atomic.int64
    dial_reqs := make(chan dial_req, n_workers)
    actor_done := make(chan string, 1)
    task dialer_actor("127.0.0.1:9000", dial_reqs, &dials, actor_done)

    results := make(chan int, n_workers)
    for w in 0..n_workers {
        task worker(w, reqs_per_worker, dial_reqs, results)
    }
    total := 0
    for _ in 0..n_workers {
        total += <-results
    }
    close(dial_reqs)
    ep := <-actor_done
    return dial_summary{
        dials:    dials.load(),
        served:   total,
        endpoint: ep,
    }
}

fn main() {
    s := run_dialer(8, 4)
    fmt.printf("dial_count=%d requests_served=%d endpoint=%s\n", s.dials, s.served, s.endpoint)
}
