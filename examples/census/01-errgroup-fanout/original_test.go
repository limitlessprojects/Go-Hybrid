package main

import (
	"reflect"
	"strings"
	"testing"
)

func TestRunParallelSuccess(t *testing.T) {
	items := []string{
		"https://example.com/charlie",
		"https://example.com/alpha",
		"https://example.com/bravo",
	}
	got, err := RunParallel(items)
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	want := []string{
		"https://example.com/alpha -> ok",
		"https://example.com/bravo -> ok",
		"https://example.com/charlie -> ok",
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v, want %v", got, want)
	}
}

func TestRunParallelEmpty(t *testing.T) {
	got, err := RunParallel([]string{})
	if err != nil {
		t.Fatalf("unexpected error on empty input: %v", err)
	}
	if len(got) != 0 {
		t.Fatalf("expected empty slice, got %v", got)
	}
}

func TestRunParallelSingleError(t *testing.T) {
	items := []string{
		"https://example.com/one",
		"http://insecure.example/two",
		"https://example.com/three",
	}
	got, err := RunParallel(items)
	if err == nil {
		t.Fatalf("expected error, got nil (results=%v)", got)
	}
	if got != nil {
		t.Fatalf("expected nil results on error, got %v", got)
	}
	wantSub := "invalid url: http://insecure.example/two"
	if !strings.Contains(err.Error(), wantSub) {
		t.Fatalf("expected error containing %q, got %q", wantSub, err.Error())
	}
}

func TestRunParallelMultipleErrors(t *testing.T) {
	items := []string{
		"ftp://bad.example/a",
		"https://example.com/ok",
		"http://bad.example/b",
	}
	_, err := RunParallel(items)
	if err == nil {
		t.Fatalf("expected error when multiple items fail, got nil")
	}
	if !strings.Contains(err.Error(), "invalid url:") {
		t.Fatalf("unexpected error message: %v", err)
	}
}
