package main

import (
	"reflect"
	"testing"
)

func TestMapReduceWordFrequencies(t *testing.T) {
	lines := []string{
		"Go Hybrid go",
		"parallel map reduce",
		"Map Reduce GO",
		"hybrid parallel",
		"map",
	}
	want := map[string]int{
		"go":       3,
		"hybrid":   2,
		"parallel": 2,
		"map":      3,
		"reduce":   2,
	}

	for _, workers := range []int{1, 2, 4, 8} {
		got := mapReduce(lines, workers)
		if !reflect.DeepEqual(got, want) {
			t.Fatalf("workers=%d: got %v, want %v", workers, got, want)
		}
	}
}

func TestMapReduceEmptyAndSingleLine(t *testing.T) {
	empty := mapReduce([]string{}, 4)
	if len(empty) != 0 {
		t.Fatalf("expected empty map, got %v", empty)
	}

	single := mapReduce([]string{"Alpha beta ALPHA"}, 4)
	want := map[string]int{"alpha": 2, "beta": 1}
	if !reflect.DeepEqual(single, want) {
		t.Fatalf("single line: got %v, want %v", single, want)
	}
}

func TestFormatCountsSorted(t *testing.T) {
	counts := map[string]int{"zeta": 1, "alpha": 3, "mid": 2}
	got := formatCounts(counts)
	want := []string{"alpha: 3", "mid: 2", "zeta: 1"}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v, want %v", got, want)
	}
}
