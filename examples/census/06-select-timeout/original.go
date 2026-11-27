package main

import (
	"fmt"
	"time"
)

type consumeReport struct {
	received []int
	timedOut bool
}

func producer(delays []int, out chan<- int) {
	defer close(out)
	for i, d := range delays {
		time.Sleep(time.Duration(d) * time.Millisecond)
		out <- (i + 1) * 10
	}
}

func consume(ch <-chan int, timeoutMs int) consumeReport {
	var received []int
	for {
		deadline := time.After(time.Duration(timeoutMs) * time.Millisecond)
		select {
		case v, ok := <-ch:
			if !ok {
				return consumeReport{received: received, timedOut: false}
			}
			received = append(received, v)
		case <-deadline:
			return consumeReport{received: received, timedOut: true}
		}
	}
}

func runScenario(delays []int, timeoutMs int) consumeReport {
	ch := make(chan int, len(delays))
	go producer(delays, ch)
	return consume(ch, timeoutMs)
}

func main() {
	fast := runScenario([]int{5, 5, 5, 5}, 40)
	fmt.Printf("fast: received=%v timed_out=%v\n", fast.received, fast.timedOut)

	stalled := runScenario([]int{5, 5, 120, 5}, 40)
	fmt.Printf("stalled: received=%v timed_out=%v\n", stalled.received, stalled.timedOut)
}
