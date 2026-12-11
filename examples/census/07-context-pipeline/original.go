package main

import (
	"context"
	"fmt"
	"sync"
)

func gen(ctx context.Context, start int, count int, wg *sync.WaitGroup) <-chan int {
	out := make(chan int)
	wg.Add(1)
	go func() {
		defer wg.Done()
		defer close(out)
		for i := 0; i < count; i++ {
			n := start + i
			select {
			case out <- n:
			case <-ctx.Done():
				return
			}
		}
	}()
	return out
}

func sq(ctx context.Context, in <-chan int, wg *sync.WaitGroup) <-chan int {
	out := make(chan int)
	wg.Add(1)
	go func() {
		defer wg.Done()
		defer close(out)
		for n := range in {
			select {
			case out <- n * n:
			case <-ctx.Done():
				return
			}
		}
	}()
	return out
}

func filterEven(ctx context.Context, in <-chan int, wg *sync.WaitGroup) <-chan int {
	out := make(chan int)
	wg.Add(1)
	go func() {
		defer wg.Done()
		defer close(out)
		for n := range in {
			if n%2 != 0 {
				continue
			}
			select {
			case out <- n:
			case <-ctx.Done():
				return
			}
		}
	}()
	return out
}

func runPipeline(start int, count int, limit int) []int {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	var wg sync.WaitGroup
	c1 := gen(ctx, start, count, &wg)
	c2 := sq(ctx, c1, &wg)
	c3 := filterEven(ctx, c2, &wg)

	var results []int
	for len(results) < limit {
		v, ok := <-c3
		if !ok {
			break
		}
		results = append(results, v)
	}

	cancel()
	wg.Wait()
	return results
}

func main() {
	results := runPipeline(1, 100, 5)
	fmt.Println("prefix:", len(results), results)
}
