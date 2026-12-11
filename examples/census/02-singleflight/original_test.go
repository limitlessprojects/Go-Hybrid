package main

import (
	"errors"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func TestDoCoalescing(t *testing.T) {
	var g group
	var execs atomic.Int64
	started := make(chan bool, 1)
	release := make(chan bool)

	const n = 32
	var wg sync.WaitGroup
	vals := make([]string, n)
	errs := make([]error, n)
	shareds := make([]bool, n)

	wg.Add(1)
	go func() {
		defer wg.Done()
		vals[0], errs[0], shareds[0] = g.do("hot-key", func() (string, error) {
			execs.Add(1)
			started <- true
			<-release
			return "computed", nil
		})
	}()
	<-started

	for i := 1; i < n; i++ {
		wg.Add(1)
		go func(idx int) {
			defer wg.Done()
			vals[idx], errs[idx], shareds[idx] = g.do("hot-key", func() (string, error) {
				execs.Add(1)
				return "should-not-run", nil
			})
		}(i)
	}

	time.Sleep(30 * time.Millisecond)
	close(release)
	wg.Wait()

	if got := execs.Load(); got != 1 {
		t.Fatalf("expected 1 execution, got %d", got)
	}
	for i := 0; i < n; i++ {
		if errs[i] != nil {
			t.Fatalf("caller %d unexpected error: %v", i, errs[i])
		}
		if vals[i] != "computed" {
			t.Fatalf("caller %d got %q, want %q", i, vals[i], "computed")
		}
		if !shareds[i] {
			t.Fatalf("caller %d expected shared=true", i)
		}
	}
}

func TestDoDistinctKeysAndReuse(t *testing.T) {
	var g group
	v1, err1, s1 := g.do("k1", func() (string, error) { return "v1", nil })
	v2, err2, s2 := g.do("k2", func() (string, error) { return "v2", nil })
	v3, err3, s3 := g.do("k1", func() (string, error) { return "v1-again", nil })

	if err1 != nil || err2 != nil || err3 != nil {
		t.Fatalf("unexpected errors: %v %v %v", err1, err2, err3)
	}
	if v1 != "v1" || v2 != "v2" || v3 != "v1-again" {
		t.Fatalf("unexpected values: %q %q %q", v1, v2, v3)
	}
	if s1 || s2 || s3 {
		t.Fatalf("expected shared=false for sequential calls, got %v %v %v", s1, s2, s3)
	}
}

func TestDoPanicRecovery(t *testing.T) {
	var g group
	var execs atomic.Int64
	started := make(chan bool, 1)
	release := make(chan bool)

	var wg sync.WaitGroup
	errs := make([]error, 2)
	wg.Add(1)
	go func() {
		defer wg.Done()
		_, errs[0], _ = g.do("boom", func() (string, error) {
			execs.Add(1)
			started <- true
			<-release
			panic("kaboom")
		})
	}()
	<-started

	wg.Add(1)
	go func() {
		defer wg.Done()
		_, errs[1], _ = g.do("boom", func() (string, error) {
			execs.Add(1)
			return "unexpected", nil
		})
	}()

	time.Sleep(20 * time.Millisecond)
	close(release)
	wg.Wait()

	if execs.Load() != 1 {
		t.Fatalf("expected 1 panicked execution, got %d", execs.Load())
	}
	for i, e := range errs {
		if e == nil {
			t.Fatalf("caller %d expected recovered error, got nil", i)
		}
	}

	val, err, shared := g.do("boom", func() (string, error) {
		return "recovered-next", errors.New("soft-err")
	})
	if val != "recovered-next" || err == nil || err.Error() != "soft-err" || shared {
		t.Fatalf("unexpected post-panic result: val=%q err=%v shared=%v", val, err, shared)
	}
}
