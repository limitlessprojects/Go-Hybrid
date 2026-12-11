package main

import (
	"errors"
	"fmt"
	"sort"
	"strings"
	"sync"
	"time"
)

// errGroup mirrors golang.org/x/sync/errgroup's Parallel pattern:
// tracks a WaitGroup of tasks and records the first non-nil error.
type errGroup struct {
	wg  sync.WaitGroup
	mu  sync.Mutex
	err error
}

func (g *errGroup) setError(e error) {
	g.mu.Lock()
	if g.err == nil {
		g.err = e
	}
	g.mu.Unlock()
}

func (g *errGroup) wait() error {
	g.wg.Wait()
	return g.err
}

func fetchItem(idx int, url string) (string, error) {
	time.Sleep(time.Duration(2+(idx%3)) * time.Millisecond)
	if !strings.HasPrefix(url, "https://") {
		return "", errors.New("invalid url: " + url)
	}
	return fmt.Sprintf("%s -> ok", url), nil
}

func fetchWorker(idx int, url string, g *errGroup, results []string) {
	defer g.wg.Done()
	val, err := fetchItem(idx, url)
	if err != nil {
		g.setError(err)
		return
	}
	results[idx] = val
}

// RunParallel fans out parallel fetches across items, returning sorted
// results on full success or the first error encountered.
func RunParallel(items []string) ([]string, error) {
	var g errGroup
	results := make([]string, len(items))
	for i, url := range items {
		g.wg.Add(1)
		go fetchWorker(i, url, &g, results)
	}
	if err := g.wait(); err != nil {
		return nil, err
	}
	sort.Strings(results)
	return results, nil
}

func main() {
	okItems := []string{
		"https://example.com/charlie",
		"https://example.com/alpha",
		"https://example.com/bravo",
	}
	res, err := RunParallel(okItems)
	if err != nil {
		fmt.Println("unexpected error:", err)
	} else {
		fmt.Println("success count:", len(res))
		for _, line := range res {
			fmt.Println(line)
		}
	}

	badItems := []string{
		"https://example.com/one",
		"http://insecure.example/two",
		"https://example.com/three",
	}
	_, badErr := RunParallel(badItems)
	if badErr != nil {
		fmt.Println("expected error:", badErr)
	}
}
