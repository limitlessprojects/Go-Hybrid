package main

import (
	"fmt"
	"sync"
	"sync/atomic"
	"time"
)

type Dialer struct {
	ready    atomic.Bool
	once     sync.Once
	dials    atomic.Int64
	target   string
	endpoint string
}

type DialSummary struct {
	Dials    int64
	Served   int
	Endpoint string
}

func (d *Dialer) Endpoint() string {
	if d.ready.Load() {
		return d.endpoint
	}
	d.once.Do(func() {
		time.Sleep(2 * time.Millisecond)
		d.dials.Add(1)
		d.endpoint = "tcp://" + d.target
		d.ready.Store(true)
	})
	return d.endpoint
}

func worker(id int, reqs int, d *Dialer, results chan<- int) {
	served := 0
	for r := 0; r < reqs; r++ {
		ep := d.Endpoint()
		if len(ep) > 0 {
			served++
		}
		if r == 0 {
			time.Sleep(time.Duration(id%3) * time.Millisecond)
		}
	}
	results <- served
}

func runDialer(nWorkers int, reqsPerWorker int) DialSummary {
	d := Dialer{target: "127.0.0.1:9000"}
	results := make(chan int, nWorkers)
	for w := 0; w < nWorkers; w++ {
		go worker(w, reqsPerWorker, &d, results)
	}
	total := 0
	for w := 0; w < nWorkers; w++ {
		total += <-results
	}
	return DialSummary{
		Dials:    d.dials.Load(),
		Served:   total,
		Endpoint: d.Endpoint(),
	}
}

func main() {
	s := runDialer(8, 4)
	fmt.Printf("dial_count=%d requests_served=%d endpoint=%s\n", s.Dials, s.Served, s.Endpoint)
}
