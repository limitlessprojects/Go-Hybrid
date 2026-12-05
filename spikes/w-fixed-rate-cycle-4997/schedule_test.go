package cycle4997

import (
	"slices"
	"testing"
)

func TestEnumerationAndTokens(t *testing.T) {
	// 4 initial feedback tokens with capacity 4 admits ONLY "AABAB"
	valid4 := EnumerateSchedules(4, 0, 4, 4, 3, 2)
	if len(valid4) != 1 {
		t.Fatalf("expected exactly 1 valid schedule for 4 tokens, got %d", len(valid4))
	}
	if string(valid4[0]) != "AABAB" {
		t.Fatalf("expected schedule AABAB, got %s", string(valid4[0]))
	}

	// 3 initial feedback tokens admits NONE, even though rate equations balance
	valid3 := EnumerateSchedules(3, 0, 4, 4, 3, 2)
	if len(valid3) != 0 {
		t.Fatalf("expected 0 valid schedules for 3 tokens, got %d", len(valid3))
	}
}

func TestDifferential100Periods(t *testing.T) {
	cert := ScheduleCertificate{
		InitFeedback: 4,
		InitData:     0,
		CapFeedback:  4,
		CapData:      4,
		FiringOrder:  []ActorOp{'A', 'A', 'B', 'A', 'B'},
	}
	initialTokens := []int{101, 202, 303, 404}
	periods := 100

	compiledOut, err := RunCompiledSchedule(cert, initialTokens, periods)
	if err != nil {
		t.Fatalf("compiled schedule failed: %v", err)
	}

	refOut, err := RunReferenceChannels(cert, initialTokens, periods)
	if err != nil {
		t.Fatalf("reference channel execution failed: %v", err)
	}

	if !slices.Equal(compiledOut, refOut) {
		t.Fatalf("output mismatch between compiled schedule and reference FIFO channels")
	}
}

func TestFalsifierCapacityReduction(t *testing.T) {
	// Reducing Data capacity by 1 (from 4 to 3) must fail at step 1 (AA overflows data buffer)
	badDataCert := ScheduleCertificate{
		InitFeedback: 4,
		InitData:     0,
		CapFeedback:  4,
		CapData:      3,
		FiringOrder:  []ActorOp{'A', 'A', 'B', 'A', 'B'},
	}
	if err := VerifyCertificate(badDataCert); err == nil {
		t.Fatal("expected certificate verification to reject CapData=3, but it passed")
	}

	// Reducing Feedback capacity by 1 (from 4 to 3) must fail at init/step 4
	badFbCert := ScheduleCertificate{
		InitFeedback: 4,
		InitData:     0,
		CapFeedback:  3,
		CapData:      4,
		FiringOrder:  []ActorOp{'A', 'A', 'B', 'A', 'B'},
	}
	if err := VerifyCertificate(badFbCert); err == nil {
		t.Fatal("expected certificate verification to reject CapFeedback=3, but it passed")
	}
}

func BenchmarkCompiledSchedule(b *testing.B) {
	cert := ScheduleCertificate{
		InitFeedback: 4,
		InitData:     0,
		CapFeedback:  4,
		CapData:      4,
		FiringOrder:  []ActorOp{'A', 'A', 'B', 'A', 'B'},
	}
	tokens := []int{1, 2, 3, 4}

	b.ResetTimer()
	for i := 0; i < b.N; i++ {
		_, err := RunCompiledSchedule(cert, tokens, 100)
		if err != nil {
			b.Fatal(err)
		}
	}
}

func BenchmarkReferenceChannels(b *testing.B) {
	cert := ScheduleCertificate{
		InitFeedback: 4,
		InitData:     0,
		CapFeedback:  4,
		CapData:      4,
		FiringOrder:  []ActorOp{'A', 'A', 'B', 'A', 'B'},
	}
	tokens := []int{1, 2, 3, 4}

	b.ResetTimer()
	for i := 0; i < b.N; i++ {
		_, err := RunReferenceChannels(cert, tokens, 100)
		if err != nil {
			b.Fatal(err)
		}
	}
}
