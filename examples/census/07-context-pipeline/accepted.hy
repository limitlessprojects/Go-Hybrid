package main

import "fmt"

fn finish_stage(out chan<- int, exited chan<- bool) {
	close(out)
	exited <- true
}

fn run_gen(done <-chan bool, start int, count int, out chan<- int, exited chan<- bool) {
	defer finish_stage(out, exited)
	for i in 0..count {
		n := start + i
		select {
			out <- n: {}
			<-done:
				return
		}
	}
}

fn gen(done <-chan bool, start int, count int, exited chan<- bool) <-chan int {
	out := make(chan int)
	task run_gen(done, start, count, out, exited)
	return out
}

fn run_sq(done <-chan bool, in <-chan int, out chan<- int, exited chan<- bool) {
	defer finish_stage(out, exited)
	for n in in {
		select {
			out <- n * n: {}
			<-done:
				return
		}
	}
}

fn sq(done <-chan bool, in <-chan int, exited chan<- bool) <-chan int {
	out := make(chan int)
	task run_sq(done, in, out, exited)
	return out
}

fn run_filter_even(done <-chan bool, in <-chan int, out chan<- int, exited chan<- bool) {
	defer finish_stage(out, exited)
	for n in in {
		if n%2 != 0 {
			continue
		}
		select {
			out <- n: {}
			<-done:
				return
		}
	}
}

fn filter_even(done <-chan bool, in <-chan int, exited chan<- bool) <-chan int {
	out := make(chan int)
	task run_filter_even(done, in, out, exited)
	return out
}

fn run_pipeline(start int, count int, limit int) []int {
	done := make(chan bool)
	exited := make(chan bool, 3)

	c1 := gen(done, start, count, exited)
	c2 := sq(done, c1, exited)
	c3 := filter_even(done, c2, exited)

	var results []int
	for len(results) < limit {
		v, ok := <-c3
		if !ok {
			break
		}
		results = append(results, v)
	}

	close(done)
	for _ in 0..3 {
		<-exited
	}
	return results
}

fn main() {
	results := run_pipeline(1, 100, 5)
	fmt.println("prefix:", len(results), results)
}
