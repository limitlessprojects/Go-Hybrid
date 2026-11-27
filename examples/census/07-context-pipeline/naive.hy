package main

import "context"
import "fmt"
import "sync"

fn gen(ctx context.context, start int, count int, wg *sync.wait_group) <-chan int {
	out := make(chan int)
	wg.add(1)
	task fn() {
		defer wg.done()
		defer close(out)
		for i in 0..count {
			n := start + i
			select {
				out <- n: {}
				<-ctx.done():
					return
			}
		}
	}()
	return out
}

fn sq(ctx context.context, in <-chan int, wg *sync.wait_group) <-chan int {
	out := make(chan int)
	wg.add(1)
	task fn() {
		defer wg.done()
		defer close(out)
		for n in in {
			select {
				out <- n * n: {}
				<-ctx.done():
					return
			}
		}
	}()
	return out
}

fn filter_even(ctx context.context, in <-chan int, wg *sync.wait_group) <-chan int {
	out := make(chan int)
	wg.add(1)
	task fn() {
		defer wg.done()
		defer close(out)
		for n in in {
			if n%2 != 0 {
				continue
			}
			select {
				out <- n: {}
				<-ctx.done():
					return
			}
		}
	}()
	return out
}

fn run_pipeline(start int, count int, limit int) []int {
	ctx, cancel := context.with_cancel(context.background())
	defer cancel()

	var wg sync.wait_group
	c1 := gen(ctx, start, count, &wg)
	c2 := sq(ctx, c1, &wg)
	c3 := filter_even(ctx, c2, &wg)

	var results []int
	for len(results) < limit {
		v, ok := <-c3
		if !ok {
			break
		}
		results = append(results, v)
	}

	cancel()
	wg.wait()
	return results
}

fn main() {
	results := run_pipeline(1, 100, 5)
	fmt.println("prefix:", len(results), results)
}
