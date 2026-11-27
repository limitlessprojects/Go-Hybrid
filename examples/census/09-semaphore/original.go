package main

import (
	"fmt"
	"sort"
	"sync"
	"sync/atomic"
	"time"
)

const (
	numTasks = 12
	maxConc  = 3
)

func recordPeak(peak *atomic.Int64, cur int64) {
	for {
		prev := peak.Load()
		if cur <= prev {
			return
		}
		if peak.CompareAndSwap(prev, cur) {
			return
		}
	}
}

func runTask(id int, sem chan bool, wg *sync.WaitGroup, active *atomic.Int64, peak *atomic.Int64, results []int) {
	defer wg.Done()
	sem <- true

	cur := active.Add(1)
	recordPeak(peak, cur)

	delay := (id%3 + 1) * 5
	time.Sleep(time.Duration(delay) * time.Millisecond)
	results[id] = id*10 + (id % 4) + 1

	active.Add(-1)
	<-sem
}

func runBounded(totalTasks int, limit int) (int64, []int) {
	sem := make(chan bool, limit)
	var wg sync.WaitGroup
	var active atomic.Int64
	var peak atomic.Int64
	results := make([]int, totalTasks)

	for id := 0; id < totalTasks; id++ {
		wg.Add(1)
		go runTask(id, sem, &wg, &active, &peak, results)
	}
	wg.Wait()

	sort.Ints(results)
	return peak.Load(), results
}

func main() {
	peak, results := runBounded(numTasks, maxConc)
	withinLimit := peak >= 1 && peak <= maxConc
	fmt.Printf("tasks=%d max_conc=%d within_limit=%v\n", len(results), maxConc, withinLimit)
	fmt.Println("results:", results)
}
