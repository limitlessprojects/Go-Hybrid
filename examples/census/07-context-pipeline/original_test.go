package main

import (
	"reflect"
	"runtime"
	"testing"
	"time"
)

func TestContextPipelineBoundedPrefix(t *testing.T) {
	want := []int{4, 16, 36, 64, 100}
	for iter := 0; iter < 10; iter++ {
		got := runPipeline(1, 100, 5)
		if !reflect.DeepEqual(got, want) {
			t.Fatalf("iter %d: got %v, want %v", iter, got, want)
		}
	}
}

func TestContextPipelineFullDrainAndZeroLimit(t *testing.T) {
	full := runPipeline(1, 6, 100)
	wantFull := []int{4, 16, 36}
	if !reflect.DeepEqual(full, wantFull) {
		t.Fatalf("full drain: got %v, want %v", full, wantFull)
	}

	zero := runPipeline(1, 100, 0)
	if len(zero) != 0 {
		t.Fatalf("zero limit: got %v, want empty", zero)
	}
}

func TestContextPipelineNoGoroutineLeak(t *testing.T) {
	runtime.GC()
	time.Sleep(10 * time.Millisecond)
	before := runtime.NumGoroutine()

	for i := 0; i < 20; i++ {
		got := runPipeline(1, 1000, 3)
		want := []int{4, 16, 36}
		if !reflect.DeepEqual(got, want) {
			t.Fatalf("got %v, want %v", got, want)
		}
	}

	runtime.GC()
	time.Sleep(20 * time.Millisecond)
	after := runtime.NumGoroutine()
	if after > before+1 {
		t.Fatalf("goroutine leak suspected: before=%d after=%d", before, after)
	}
}
