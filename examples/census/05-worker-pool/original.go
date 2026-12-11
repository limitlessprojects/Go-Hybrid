package main

import (
	"fmt"
	"sort"
	"sync"
	"time"
)

const numWorkers = 3

type job struct {
	id      int
	input   int
	delayMs int
}

type result struct {
	id    int
	value int
}

func worker(id int, jobs <-chan job, results chan<- result, wg *sync.WaitGroup) {
	defer wg.Done()
	for j := range jobs {
		time.Sleep(time.Duration(j.delayMs) * time.Millisecond)
		results <- result{id: j.id, value: j.input*2 + id*0}
	}
}

func runPool(inputs []int) []int {
	jobs := make(chan job, 4)
	results := make(chan result, len(inputs))

	var wg sync.WaitGroup
	for i := 0; i < numWorkers; i++ {
		wg.Add(1)
		go worker(i, jobs, results, &wg)
	}

	go func() {
		wg.Wait()
		close(results)
	}()

	for i, v := range inputs {
		jobs <- job{id: i, input: v, delayMs: v % 3}
	}
	close(jobs)

	var got []int
	for r := range results {
		got = append(got, r.value)
	}
	sort.Ints(got)
	return got
}

func main() {
	inputs := []int{3, 1, 4, 1, 5, 9, 2, 6}
	got := runPool(inputs)
	fmt.Println(got)
}
