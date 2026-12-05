package fixedrate

import (
	"errors"
	"slices"
	"testing"
)

func TestRingAndReferenceAgreement(t *testing.T) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		t.Fatal(err)
	}
	initial := []int{41, 43, 47, 53}
	runner, err := NewRunner(cert, initial)
	if err != nil {
		t.Fatal(err)
	}
	for period := 0; period < 100; period++ {
		if err := runner.Period(); err != nil {
			t.Fatalf("period %d: %v", period, err)
		}
	}
	feedback, data, ringTrace := runner.Snapshot()
	reference, err := RunReference(cert, initial, 100)
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(feedback, reference.Feedback) || !slices.Equal(data, reference.Data) || ringTrace != reference.Trace {
		t.Fatalf("ring result feedback=%v data=%v trace=%x; reference feedback=%v data=%v trace=%x",
			feedback, data, ringTrace, reference.Feedback, reference.Data, reference.Trace)
	}
}

func TestRingRejectsBrokenCertificateAndBadSetup(t *testing.T) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := NewRunner(cert, []int{1, 2, 3}); !errors.Is(err, ErrBadCertificate) {
		t.Fatalf("initial token mismatch error = %v", err)
	}
	broken := cloneCertificate(cert)
	broken.Word[1] = StageB
	if _, err := NewRunner(broken, []int{1, 2, 3, 4}); !errors.Is(err, ErrUnderflow) {
		t.Fatalf("broken certificate error = %v", err)
	}
	unsupported := cert
	unsupported.Rates.DataIn = 4
	if _, err := NewRunner(unsupported, []int{1, 2, 3, 4}); err == nil {
		t.Fatal("unsupported transform was accepted")
	}
}

func TestRunnerSteadyStateAllocations(t *testing.T) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		t.Fatal(err)
	}
	runner, err := NewRunner(cert, []int{1, 2, 3, 4})
	if err != nil {
		t.Fatal(err)
	}
	allocs := testing.AllocsPerRun(1000, func() {
		if err := runner.Period(); err != nil {
			t.Fatal(err)
		}
	})
	if allocs != 0 {
		t.Fatalf("steady-state period allocates %.3f objects", allocs)
	}
}

func BenchmarkRunnerPeriod(b *testing.B) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		b.Fatal(err)
	}
	runner, err := NewRunner(cert, []int{1, 2, 3, 4})
	if err != nil {
		b.Fatal(err)
	}
	b.ReportAllocs()
	b.ResetTimer()
	for range b.N {
		if err := runner.Period(); err != nil {
			b.Fatal(err)
		}
	}
}

func FuzzVerifyNeverPanics(f *testing.F) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		f.Fatal(err)
	}
	seed := make([]byte, len(cert.Word))
	for i, stage := range cert.Word {
		seed[i] = byte(stage)
	}
	f.Add(seed, uint8(cert.InitialFeedback), uint8(cert.FeedbackCap), uint8(cert.DataCap), uint8(cert.Rates.FeedbackIn))
	f.Add([]byte{}, uint8(0), uint8(0), uint8(0), uint8(0))
	f.Fuzz(func(t *testing.T, encoded []byte, initial, feedbackCap, dataCap, rateSeed uint8) {
		if len(encoded) > 1024 {
			t.Skip()
		}
		word := make([]Stage, len(encoded))
		for i, value := range encoded {
			word[i] = Stage(value % 3)
		}
		rates := Rates{
			FeedbackIn:  1 + int(rateSeed%8),
			DataOut:     1 + int((rateSeed>>1)%8),
			DataIn:      1 + int((rateSeed>>2)%8),
			FeedbackOut: 1 + int((rateSeed>>3)%8),
		}
		_ = Verify(Certificate{
			Rates:           rates,
			InitialFeedback: int(initial % 32),
			FiringA:         int(rateSeed % 8),
			FiringB:         int((rateSeed >> 1) % 8),
			Word:            word,
			FeedbackCap:     int(feedbackCap % 32),
			DataCap:         int(dataCap % 32),
		})
	})
}
