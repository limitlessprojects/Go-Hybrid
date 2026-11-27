package main

import (
	"reflect"
	"testing"
)

func TestSelectTimeoutHappyPath(t *testing.T) {
	got := runScenario([]int{5, 5, 5, 5}, 40)
	want := []int{10, 20, 30, 40}
	if got.timedOut {
		t.Fatalf("expected timedOut=false, got true (received=%v)", got.received)
	}
	if !reflect.DeepEqual(got.received, want) {
		t.Fatalf("received mismatch: got %v, want %v", got.received, want)
	}
}

func TestSelectTimeoutStalledProducer(t *testing.T) {
	got := runScenario([]int{5, 5, 120, 5}, 40)
	want := []int{10, 20}
	if !got.timedOut {
		t.Fatalf("expected timedOut=true, got false (received=%v)", got.received)
	}
	if !reflect.DeepEqual(got.received, want) {
		t.Fatalf("received mismatch: got %v, want %v", got.received, want)
	}
}

func TestSelectTimeoutImmediateStall(t *testing.T) {
	got := runScenario([]int{120, 5}, 40)
	if !got.timedOut {
		t.Fatalf("expected timedOut=true, got false (received=%v)", got.received)
	}
	if len(got.received) != 0 {
		t.Fatalf("expected 0 items before immediate stall, got %v", got.received)
	}
}
