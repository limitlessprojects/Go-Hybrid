package main

import (
	"reflect"
	"testing"
)

func TestSemaphoreBoundedConcurrency(t *testing.T) {
	want := []int{1, 12, 23, 34, 41, 52, 63, 74, 81, 92, 103, 114}
	for iter := 0; iter < 5; iter++ {
		peak, got := runBounded(numTasks, maxConc)
		if peak < 1 || peak > maxConc {
			t.Fatalf("iter %d: peak concurrency %d out of bounds [1, %d]", iter, peak, maxConc)
		}
		if !reflect.DeepEqual(got, want) {
			t.Fatalf("iter %d: got %v, want %v", iter, got, want)
		}
	}
}

func TestSemaphoreSingleSlotSerial(t *testing.T) {
	peak, got := runBounded(6, 1)
	if peak != 1 {
		t.Fatalf("expected peak=1 for limit=1, got %d", peak)
	}
	want := []int{1, 12, 23, 34, 41, 52}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v, want %v", got, want)
	}
}
