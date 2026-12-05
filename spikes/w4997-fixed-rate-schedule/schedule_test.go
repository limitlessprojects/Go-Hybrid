package fixedrate

import (
	"errors"
	"math/rand"
	"reflect"
	"testing"
)

func issueRates() Rates {
	return Rates{FeedbackIn: 2, DataOut: 2, DataIn: 3, FeedbackOut: 3}
}

func TestIssueFixtureAndExhaustiveWords(t *testing.T) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		t.Fatal(err)
	}
	if cert.InitialFeedback != 4 || cert.FiringA != 3 || cert.FiringB != 2 {
		t.Fatalf("unexpected certificate: %+v", cert)
	}
	if got := stagesString(cert.Word); got != "AABAB" {
		t.Fatalf("word = %s, want AABAB", got)
	}
	if cert.FeedbackCap != 4 || cert.DataCap != 4 {
		t.Fatalf("capacities = %d/%d, want 4/4", cert.FeedbackCap, cert.DataCap)
	}
	if err := Verify(cert); err != nil {
		t.Fatal(err)
	}

	words := allWords(3, 2)
	if len(words) != 10 {
		t.Fatalf("enumerated %d words, want 10", len(words))
	}
	validFour := []string{}
	validThree := []string{}
	for _, word := range words {
		if occupanciesClose(issueRates(), 4, word) {
			validFour = append(validFour, stagesString(word))
		}
		if occupanciesClose(issueRates(), 3, word) {
			validThree = append(validThree, stagesString(word))
		}
	}
	if !reflect.DeepEqual(validFour, []string{"AABAB"}) {
		t.Fatalf("four-token schedules = %v", validFour)
	}
	if len(validThree) != 0 {
		t.Fatalf("three-token schedules = %v", validThree)
	}
}

func TestCertificateFailures(t *testing.T) {
	base, err := Compile(issueRates(), 8)
	if err != nil {
		t.Fatal(err)
	}
	tests := []struct {
		name   string
		mutate func(*Certificate)
		want   error
	}{
		{name: "negative capacity", mutate: func(c *Certificate) { c.FeedbackCap = -1 }, want: ErrBadCertificate},
		{name: "initial exceeds capacity", mutate: func(c *Certificate) { c.FeedbackCap = 3 }, want: ErrOverflow},
		{name: "wrong firing count", mutate: func(c *Certificate) { c.FiringA = 4 }, want: ErrCount},
		{name: "unknown stage", mutate: func(c *Certificate) { c.Word[0] = 9 }, want: ErrBadCertificate},
		{name: "missing A", mutate: func(c *Certificate) { c.Word = c.Word[:len(c.Word)-1] }, want: ErrCount},
		{name: "underflow prefix", mutate: func(c *Certificate) { c.Word = []Stage{StageB, StageA, StageA, StageA, StageB} }, want: ErrUnderflow},
		{name: "data overflow", mutate: func(c *Certificate) { c.DataCap = 3 }, want: ErrOverflow},
		{name: "bad stage transform count", mutate: func(c *Certificate) { c.Rates.DataIn = 4 }, want: ErrUnbalanced},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			mutated := cloneCertificate(base)
			test.mutate(&mutated)
			if err := Verify(mutated); !errors.Is(err, test.want) {
				t.Fatalf("error = %v, want %v", err, test.want)
			}
		})
	}
}

func TestRequiredCapacitiesAreExact(t *testing.T) {
	cert, err := Compile(issueRates(), 8)
	if err != nil {
		t.Fatal(err)
	}
	feedback, data, err := RequiredCapacities(cert)
	if err != nil {
		t.Fatal(err)
	}
	if feedback != cert.FeedbackCap || data != cert.DataCap {
		t.Fatalf("required capacities %d/%d, certificate %d/%d", feedback, data, cert.FeedbackCap, cert.DataCap)
	}
}

func TestRandomizedCompilerSoundness(t *testing.T) {
	rng := rand.New(rand.NewSource(4997))
	accepted, unbalanced, noSchedule := 0, 0, 0
	for iteration := 0; iteration < 10000; iteration++ {
		rates := Rates{
			FeedbackIn:  1 + rng.Intn(8),
			DataOut:     1 + rng.Intn(8),
			DataIn:      1 + rng.Intn(8),
			FeedbackOut: 1 + rng.Intn(8),
		}
		maxInitial := rng.Intn(33)
		cert, err := Compile(rates, maxInitial)
		switch {
		case err == nil:
			accepted++
			if err := Verify(cert); err != nil {
				t.Fatalf("iteration %d rates %+v returned invalid certificate %+v: %v", iteration, rates, cert, err)
			}
			feedback, data, err := RequiredCapacities(cert)
			if err != nil || feedback != cert.FeedbackCap || data != cert.DataCap {
				t.Fatalf("iteration %d capacity mismatch %d/%d vs %d/%d: %v", iteration,
					feedback, data, cert.FeedbackCap, cert.DataCap, err)
			}
		case errors.Is(err, ErrUnbalanced):
			unbalanced++
		case errors.Is(err, ErrNoSchedule):
			noSchedule++
		default:
			t.Fatalf("iteration %d unexpected error: %v", iteration, err)
		}
	}
	t.Logf("randomized: accepted=%d unbalanced=%d no-schedule=%d", accepted, unbalanced, noSchedule)
	if accepted == 0 || unbalanced == 0 || noSchedule == 0 {
		t.Fatal("randomized corpus did not exercise all outcomes")
	}
}

func cloneCertificate(c Certificate) Certificate {
	c.Word = append([]Stage(nil), c.Word...)
	return c
}

func stagesString(word []Stage) string {
	out := make([]byte, len(word))
	for i, stage := range word {
		if stage == StageA {
			out[i] = 'A'
		} else {
			out[i] = 'B'
		}
	}
	return string(out)
}

func allWords(aCount, bCount int) [][]Stage {
	var out [][]Stage
	var walk func([]Stage, int, int)
	walk = func(prefix []Stage, a, b int) {
		if a == aCount && b == bCount {
			out = append(out, append([]Stage(nil), prefix...))
			return
		}
		if a < aCount {
			walk(append(prefix, StageA), a+1, b)
		}
		if b < bCount {
			walk(append(prefix, StageB), a, b+1)
		}
	}
	walk(nil, 0, 0)
	return out
}

func occupanciesClose(rates Rates, initial int, word []Stage) bool {
	feedback, data := initial, 0
	for _, stage := range word {
		if stage == StageA {
			if feedback < rates.FeedbackIn {
				return false
			}
			feedback -= rates.FeedbackIn
			data += rates.DataOut
		} else {
			if data < rates.DataIn {
				return false
			}
			data -= rates.DataIn
			feedback += rates.FeedbackOut
		}
	}
	return feedback == initial && data == 0
}
