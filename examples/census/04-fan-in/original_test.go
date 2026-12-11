package main

import (
	"reflect"
	"testing"
)

func TestFanInReceivesAllItems(t *testing.T) {
	got := collectFanIn(numProducers, itemsPerProducer)
	var want []int
	for id := 0; id < numProducers; id++ {
		for i := 0; i < itemsPerProducer; i++ {
			want = append(want, id*100+i)
		}
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v, want %v", got, want)
	}
}

func TestFanInEmpty(t *testing.T) {
	got := collectFanIn(0, itemsPerProducer)
	if len(got) != 0 {
		t.Fatalf("expected 0 items, got %v", got)
	}
}
