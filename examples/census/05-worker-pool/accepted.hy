package main

import "fmt"
import "sort"
import "sync"
import "time"

const num_workers = 3

struct job {
	id       int
	input    int
	delay_ms int
}

struct result {
	id    int
	value int
}

fn worker(id int, jobs <-chan job, results chan<- result, wg *sync.wait_group) {
	defer wg.done()
	for j in jobs {
		time.sleep(time.milliseconds(j.delay_ms))
		results <- result{id: j.id, value: j.input*2 + id*0}
	}
}

fn run_pool(inputs []int) []int {
	jobs := make(chan job, 4)
	results := make(chan result, len(inputs))

	var wg sync.wait_group
	managed("WaitGroup counter is internally synchronized across worker tasks", "atomic") {
		for i in 0..num_workers {
			wg.add(1)
			task worker(i, jobs, results, &wg)
		}
	}

	managed("closer task waits on WaitGroup and closes results after all workers exit", "actor") {
		task fn() {
			wg.wait()
			close(results)
		}()
	}

	for i, v in inputs {
		jobs <- job{id: i, input: v, delay_ms: v % 3}
	}
	close(jobs)

	var got []int
	for r in results {
		got = append(got, r.value)
	}
	sort.ints(got)
	return got
}

fn main() {
	inputs := []int{3, 1, 4, 1, 5, 9, 2, 6}
	got := run_pool(inputs)
	fmt.println(got)
}
