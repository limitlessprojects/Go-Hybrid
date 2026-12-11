package main

import (
	"fmt"
	"sort"
	"sync"
	"time"
)

const (
	numProducers     = 4
	itemsPerProducer = 5
)

func runProducer(id int, count int, out chan<- int) {
	defer close(out)
	for i := 0; i < count; i++ {
		delay := (id+i)%3 + 1
		time.Sleep(time.Duration(delay) * time.Millisecond)
		out <- id*100 + i
	}
}

func produce(id int, count int) <-chan int {
	out := make(chan int, 2)
	go runProducer(id, count, out)
	return out
}

func forward(ch <-chan int, out chan<- int, wg *sync.WaitGroup) {
	defer wg.Done()
	for v := range ch {
		out <- v
	}
}

func closeWhenDone(wg *sync.WaitGroup, out chan<- int) {
	wg.Wait()
	close(out)
}

func fanIn(inputs []<-chan int) <-chan int {
	out := make(chan int, len(inputs)*2)
	var wg sync.WaitGroup
	wg.Add(len(inputs))
	for _, ch := range inputs {
		go forward(ch, out, &wg)
	}
	go closeWhenDone(&wg, out)
	return out
}

func collectFanIn(nProducers int, perProducer int) []int {
	inputs := make([]<-chan int, nProducers)
	for i := 0; i < nProducers; i++ {
		inputs[i] = produce(i, perProducer)
	}

	merged := fanIn(inputs)
	var results []int
	for v := range merged {
		results = append(results, v)
	}
	sort.Ints(results)
	return results
}

func main() {
	results := collectFanIn(numProducers, itemsPerProducer)
	fmt.Println("collected", len(results), results)
}
