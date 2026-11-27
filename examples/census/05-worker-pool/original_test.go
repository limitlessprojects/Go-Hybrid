package main

import (
	"reflect"
	"testing"
)

func TestRunPoolDeterministic(t *testing.T) {
	inputs := []int{3, 1, 4, 1, 5, 9, 2, 6}
	want := []int{2, 2, 4, 6, 8, 10, 12, 18}

	for iter := 0; iter < 10; iter++ {
		got := runPool(inputs)
		if !reflect.DeepEqual(got, want) {
			t.Fatalf("iter %d: got %v, want %v", iter, got, want)
		}
	}
}
