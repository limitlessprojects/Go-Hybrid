import "fmt"
import "time"

struct dial_req {
    reply chan<- string
}

struct dial_summary {
    dials    int64
    served   int
    endpoint string
}

fn dialer_actor(target string, reqs <-chan dial_req, done chan<- int64) {
    var endpoint string
    var dials int64
    for req in reqs {
        if len(endpoint) == 0 {
            time.sleep(time.milliseconds(2))
            dials++
            endpoint = "tcp://" + target
        }
        req.reply <- endpoint
    }
    done <- dials
}

fn get_endpoint(reqs chan<- dial_req) string {
    reply := make(chan string, 1)
    reqs <- dial_req{reply: reply}
    return <-reply
}

fn worker(id int, reqs int, dial_ch chan<- dial_req, results chan<- int) {
    served := 0
    for r in 0..reqs {
        ep := get_endpoint(dial_ch)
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
    dial_ch := make(chan dial_req, n_workers+1)
    done := make(chan int64, 1)
    task dialer_actor("127.0.0.1:9000", dial_ch, done)

    results := make(chan int, n_workers)
    for w in 0..n_workers {
        task worker(w, reqs_per_worker, dial_ch, results)
    }
    total := 0
    for w in 0..n_workers {
        total += <-results
    }
    ep := get_endpoint(dial_ch)
    close(dial_ch)
    dials := <-done
    return dial_summary{
        dials:    dials,
        served:   total,
        endpoint: ep,
    }
}

fn main() {
    s := run_dialer(8, 4)
    fmt.printf("dial_count=%d requests_served=%d endpoint=%s\n", s.dials, s.served, s.endpoint)
}
