package w4992floatthreshold

import (
	"math"
	"math/rand"
	"testing"
)

func TestCancellationAndNearThresholdReplay(t *testing.T) {
	const large = float64(1 << 53)
	values := []float64{large, 1, 1, -large}
	source := SourceDecision(values, 0.5)
	naive := false
	maxAbs := 0.0
	for _, value := range values {
		maxAbs = math.Max(maxAbs, math.Abs(value))
	}
	radius2, ok := conservativeRadius2(len(values), maxAbs)
	if !ok {
		t.Fatal("expected a radius for the cancellation witness")
	}
	candidate, _, ok := parallelSum(values, 2)
	if !ok {
		t.Fatal("parallel sum rejected finite inputs")
	}
	naive = candidate > 0.5
	if naive == source {
		t.Fatalf("negative control did not diverge: source=%v candidate=%v radius2=%g", source, candidate, radius2)
	}

	for _, limit := range []float64{
		math.Nextafter(0, math.Inf(-1)),
		0,
		math.Nextafter(0, math.Inf(1)),
	} {
		result := GuardedDecision(values, limit, 2)
		if result.Value != SourceDecision(values, limit) {
			t.Fatalf("limit=%g got %v want %v", limit, result.Value, SourceDecision(values, limit))
		}
		if result.Certified {
			t.Fatalf("limit=%g inside the uncertain band was certified", limit)
		}
	}

	if far := GuardedDecision(values, 1e6, 2); !far.Certified || far.Value {
		t.Fatalf("far positive threshold should certify false: %+v", far)
	}
	if far := GuardedDecision(values, -1e6, 2); !far.Certified || !far.Value {
		t.Fatalf("far negative threshold should certify true: %+v", far)
	}
}

func TestAllOrderedCancellationTriples(t *testing.T) {
	alphabet := []float64{-(1 << 53), -1, 0, 1, 1 << 53}
	thresholds := []float64{-64, -1, -0.5, 0, 0.5, 1, 64}
	workerCounts := []int{1, 2, 3, 8}
	certified, replayed, wrongNaive := 0, 0, 0

	for _, a := range alphabet {
		for _, b := range alphabet {
			for _, c := range alphabet {
				values := []float64{a, b, c}
				for _, workers := range workerCounts {
					candidate, _, ok := parallelSum(values, workers)
					if !ok {
						t.Fatalf("finite values rejected: %v", values)
					}
					for _, limit := range thresholds {
						want := SourceDecision(values, limit)
						got := GuardedDecision(values, limit, workers)
						if got.Value != want {
							t.Fatalf("workers=%d values=%v limit=%g got=%v want=%v result=%+v", workers, values, limit, got.Value, want, got)
						}
						if got.Certified {
							certified++
						} else {
							replayed++
						}
						if candidate > limit != want {
							wrongNaive++
						}
					}
				}
			}
		}
	}
	if certified == 0 || replayed == 0 {
		t.Fatalf("corpus must exercise both paths: certified=%d replayed=%d", certified, replayed)
	}
	t.Logf("ordered triples: certified=%d replayed=%d unguarded_wrong=%d", certified, replayed, wrongNaive)
}

func TestDeterministicRandomCorpus(t *testing.T) {
	random := rand.New(rand.NewSource(4992))
	special := []float64{
		0,
		math.Copysign(0, -1),
		math.SmallestNonzeroFloat64,
		-math.SmallestNonzeroFloat64,
		math.MaxFloat64 / 4,
		-math.MaxFloat64 / 4,
		9007199254740992,
		-9007199254740992,
		1,
		-1,
		0.5,
		-0.5,
	}
	certified, replayed := 0, 0
	for caseIndex := 0; caseIndex < 5000; caseIndex++ {
		length := random.Intn(65)
		values := make([]float64, length)
		for index := range values {
			if random.Intn(3) == 0 {
				values[index] = special[random.Intn(len(special))]
			} else {
				values[index] = (random.Float64()*2 - 1) * math.Ldexp(1, random.Intn(80)-40)
			}
		}
		workers := 1 + random.Intn(8)
		limit := (random.Float64()*2 - 1) * math.Ldexp(1, random.Intn(40)-20)
		want := SourceDecision(values, limit)
		got := GuardedDecision(values, limit, workers)
		if got.Value != want {
			t.Fatalf("case=%d workers=%d limit=%g values=%v got=%v want=%v result=%+v", caseIndex, workers, limit, values, got.Value, want, got)
		}
		if got.Certified {
			certified++
		} else {
			replayed++
		}
	}
	if certified == 0 || replayed == 0 {
		t.Fatalf("random corpus must exercise both paths: certified=%d replayed=%d", certified, replayed)
	}
	t.Logf("random corpus: certified=%d replayed=%d", certified, replayed)
}

func TestFallbackControls(t *testing.T) {
	cases := []struct {
		name   string
		values []float64
		limit  float64
	}{
		{name: "empty", values: nil, limit: 0},
		{name: "nan input", values: []float64{1, math.NaN(), 3}, limit: 2},
		{name: "infinity input", values: []float64{1, math.Inf(1)}, limit: 2},
		{name: "nan threshold", values: []float64{1, 2}, limit: math.NaN()},
		{name: "infinity threshold", values: []float64{1, 2}, limit: math.Inf(-1)},
	}
	for _, test := range cases {
		t.Run(test.name, func(t *testing.T) {
			got := GuardedDecision(test.values, test.limit, 4)
			if got.Value != SourceDecision(test.values, test.limit) {
				t.Fatalf("got=%+v want=%v", got, SourceDecision(test.values, test.limit))
			}
			if got.Certified {
				t.Fatalf("unsupported or degenerate case was certified: %+v", got)
			}
		})
	}
}

func TestExactDegenerateCases(t *testing.T) {
	cases := []struct {
		name   string
		values []float64
		limit  float64
	}{
		{name: "singleton true", values: []float64{4}, limit: 3},
		{name: "singleton false", values: []float64{4}, limit: 5},
		{name: "all zero", values: []float64{0, math.Copysign(0, -1)}, limit: -1},
	}
	for _, test := range cases {
		t.Run(test.name, func(t *testing.T) {
			got := GuardedDecision(test.values, test.limit, 8)
			if want := SourceDecision(test.values, test.limit); got.Value != want || !got.Certified {
				t.Fatalf("got=%+v want=%v and certified", got, want)
			}
		})
	}
}

func TestRadiusIsFiniteOnRepresentativeBounds(t *testing.T) {
	values := []float64{1, -1, math.SmallestNonzeroFloat64, 0.25, -0.125}
	for length := 1; length <= len(values); length++ {
		maxAbs := 0.0
		for _, value := range values[:length] {
			maxAbs = math.Max(maxAbs, math.Abs(value))
		}
		radius, ok := conservativeRadius2(length, maxAbs)
		if !ok || !isFinite(radius) || radius < 0 {
			t.Fatalf("length=%d maxAbs=%g radius=%g ok=%v", length, maxAbs, radius, ok)
		}
	}
}

func FuzzGuardedDecision(f *testing.F) {
	seeds := [][5]uint64{
		{0, 0, 0, 0, 1},
		{0x4340000000000000, 0x3ff0000000000000, 0x3ff0000000000000, 0xc340000000000000, 2},
		{0x7ff0000000000000, 1, 2, 3, 4},
		{0x7ff8000000000000, 1, 2, 3, 9},
		{0x8000000000000000, 0x8000000000000000, 0, 0, 8},
		{0x7fefffffffffffff, 0xbff0000000000000, 0x3ff0000000000000, 0x7fefffffffffffff, 3},
	}
	for _, seed := range seeds {
		f.Add(seed[0], seed[1], seed[2], seed[3], seed[4])
	}
	f.Fuzz(func(t *testing.T, aBits, bBits, cBits, limitBits, workerSeed uint64) {
		values := []float64{
			math.Float64frombits(aBits),
			math.Float64frombits(bBits),
			math.Float64frombits(cBits),
		}
		limit := math.Float64frombits(limitBits)
		workers := int(workerSeed%16) + 1
		want := SourceDecision(values, limit)
		got := GuardedDecision(values, limit, workers)
		if got.Value != want {
			t.Fatalf("workers=%d values=%v limit=%g got=%+v want=%v", workers, values, limit, got, want)
		}
	})
}
