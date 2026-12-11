package main

import (
	"errors"
	"fmt"
	"sort"
	"sync"
	"sync/atomic"
	"time"
)

type call struct {
	done chan bool
	val  string
	err  error
	dups int
}

type group struct {
	mu sync.Mutex
	m  map[string]*call
}

func (g *group) do(key string, work func() (string, error)) (string, error, bool) {
	g.mu.Lock()
	if g.m == nil {
		g.m = make(map[string]*call)
	}
	if c, ok := g.m[key]; ok {
		c.dups++
		g.mu.Unlock()
		<-c.done
		return c.val, c.err, true
	}
	c := call{done: make(chan bool)}
	g.m[key] = &c
	g.mu.Unlock()
	g.doCall(&c, key, work)
	return c.val, c.err, c.dups > 0
}

func (g *group) doCall(c *call, key string, work func() (string, error)) {
	defer func() {
		if r := recover(); r != nil {
			c.err = errors.New("singleflight: panic recovered")
		}
		g.mu.Lock()
		delete(g.m, key)
		close(c.done)
		g.mu.Unlock()
	}()
	c.val, c.err = work()
}

type callerResult struct {
	key    string
	val    string
	hasErr bool
	shared bool
}

func runCaller(g *group, key string, execs *atomic.Int64, started chan<- bool, signalStart bool, release <-chan bool, shouldPanic bool, results chan<- callerResult) {
	val, err, shared := g.do(key, func() (string, error) {
		n := execs.Add(1)
		if signalStart {
			started <- true
		}
		<-release
		if shouldPanic {
			panic("boom")
		}
		return fmt.Sprintf("%s#%d", key, n), nil
	})
	results <- callerResult{key: key, val: val, hasErr: err != nil, shared: shared}
}

func main() {
	g := group{m: make(map[string]*call)}
	var execAlpha, execBeta, execGamma, execBoom atomic.Int64

	started := make(chan bool, 4)
	release := make(chan bool)
	results := make(chan callerResult, 13)

	go runCaller(&g, "alpha", &execAlpha, started, true, release, false, results)
	go runCaller(&g, "beta", &execBeta, started, true, release, false, results)
	go runCaller(&g, "gamma", &execGamma, started, true, release, false, results)
	go runCaller(&g, "boom", &execBoom, started, true, release, true, results)
	for i := 0; i < 4; i++ {
		<-started
	}

	for i := 0; i < 3; i++ {
		go runCaller(&g, "alpha", &execAlpha, started, false, release, false, results)
	}
	for i := 0; i < 2; i++ {
		go runCaller(&g, "beta", &execBeta, started, false, release, false, results)
	}
	go runCaller(&g, "gamma", &execGamma, started, false, release, false, results)
	go runCaller(&g, "boom", &execBoom, started, false, release, true, results)

	time.Sleep(50 * time.Millisecond)
	close(release)

	callerCounts := make(map[string]int)
	sharedCounts := make(map[string]int)
	errCounts := make(map[string]int)
	lastVal := make(map[string]string)
	for i := 0; i < 11; i++ {
		r := <-results
		callerCounts[r.key]++
		if r.shared {
			sharedCounts[r.key]++
		}
		if r.hasErr {
			errCounts[r.key]++
		}
		lastVal[r.key] = r.val
	}

	closedGate := make(chan bool)
	close(closedGate)
	go runCaller(&g, "alpha", &execAlpha, started, false, closedGate, false, results)
	go runCaller(&g, "boom", &execBoom, started, false, closedGate, false, results)
	for i := 0; i < 2; i++ {
		r := <-results
		callerCounts[r.key]++
		if r.shared {
			sharedCounts[r.key]++
		}
		if r.hasErr {
			errCounts[r.key]++
		}
		lastVal[r.key] = r.val
	}

	execByKey := map[string]int64{"alpha": execAlpha.Load(), "beta": execBeta.Load(), "boom": execBoom.Load(), "gamma": execGamma.Load()}
	keys := []string{"alpha", "beta", "boom", "gamma"}
	sort.Strings(keys)

	totalCallers := 0
	var totalExecs int64
	for _, k := range keys {
		totalCallers += callerCounts[k]
		totalExecs += execByKey[k]
		fmt.Printf("key=%s callers=%d execs=%d shared=%d errs=%d val=%s\n", k, callerCounts[k], execByKey[k], sharedCounts[k], errCounts[k], lastVal[k])
	}
	fmt.Printf("total callers=%d execs=%d\n", totalCallers, totalExecs)
}
