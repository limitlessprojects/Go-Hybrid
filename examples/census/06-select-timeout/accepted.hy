struct consume_report {
	received  []int
	timed_out bool
}

fn producer(delays []int, out chan<- int) {
	defer close(out)
	for i, d in delays {
		time.sleep(time.milliseconds(d))
		out <- (i + 1) * 10
	}
}

fn consume(ch <-chan int, timeout_ms int) consume_report {
	var received []int
	loop {
		deadline := time.after(time.milliseconds(timeout_ms))
		select {
		v, ok := <-ch:
			if !ok {
				return consume_report{received: received, timed_out: false}
			}
			received = append(received, v)
		<-deadline:
			return consume_report{received: received, timed_out: true}
		}
	}
}

fn run_scenario(delays []int, timeout_ms int) consume_report {
	var owned_delays []int
	for _, d in delays {
		owned_delays = append(owned_delays, d)
	}
	ch := make(chan int, len(owned_delays))
	task producer(move owned_delays, ch)
	return consume(ch, timeout_ms)
}

fn main() {
	fast := run_scenario([]int{5, 5, 5, 5}, 40)
	fmt.printf("fast: received=%v timed_out=%v\n", fast.received, fast.timed_out)

	stalled := run_scenario([]int{5, 5, 120, 5}, 40)
	fmt.printf("stalled: received=%v timed_out=%v\n", stalled.received, stalled.timed_out)
}
