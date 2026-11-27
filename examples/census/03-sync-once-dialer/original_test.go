package main

import "testing"

func TestSingleInitialization(t *testing.T) {
	for iter := 0; iter < 10; iter++ {
		s := runDialer(16, 8)
		if s.Dials != 1 {
			t.Fatalf("iter %d: expected dial_count=1, got %d", iter, s.Dials)
		}
		if s.Served != 128 {
			t.Fatalf("iter %d: expected requests_served=128, got %d", iter, s.Served)
		}
		if s.Endpoint != "tcp://127.0.0.1:9000" {
			t.Fatalf("iter %d: unexpected endpoint %q", iter, s.Endpoint)
		}
	}
}
