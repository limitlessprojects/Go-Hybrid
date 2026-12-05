package w4992floatthreshold

import (
	"math"
	"math/big"
	"math/bits"
	"sync"
)

// Result describes one guarded threshold decision.
type Result struct {
	Value     bool
	Certified bool
	Candidate float64
	Radius2   float64
}

type workerStats struct {
	sum      float64
	maxAbs   float64
	finiteOK bool
}

// SourceDecision evaluates the source-order loop exactly as proposed in #4992.
func SourceDecision(values []float64, limit float64) bool {
	total := 0.0
	for _, value := range values {
		total += value
	}
	return total > limit
}

// GuardedDecision computes an alternate addition tree with workers, and only
// returns its comparison when a conservative radius covers every source-order
// result. Any uncertain or unsupported case replays SourceDecision.
func GuardedDecision(values []float64, limit float64, workers int) Result {
	if workers < 1 || len(values) == 0 || !isFinite(limit) {
		return Result{Value: SourceDecision(values, limit)}
	}

	candidate, maxAbs, ok := parallelSum(values, workers)
	if !ok || !isFinite(candidate) {
		return Result{Value: SourceDecision(values, limit)}
	}

	radius2, ok := conservativeRadius2(len(values), maxAbs)
	if !ok || !isFinite(radius2) {
		return Result{Value: SourceDecision(values, limit)}
	}

	// Widen by one ULP after each operation so float64 evaluation cannot turn a
	// strict proof into an optimistic comparison through rounding.
	lower := math.Nextafter(candidate-radius2, math.Inf(-1))
	upper := math.Nextafter(candidate+radius2, math.Inf(1))
	if lower > limit {
		return Result{Value: true, Certified: true, Candidate: candidate, Radius2: radius2}
	}
	if upper <= limit {
		return Result{Value: false, Certified: true, Candidate: candidate, Radius2: radius2}
	}
	return Result{Value: SourceDecision(values, limit), Candidate: candidate, Radius2: radius2}
}

func parallelSum(values []float64, workers int) (float64, float64, bool) {
	if workers > len(values) {
		workers = len(values)
	}
	if workers > 64 {
		workers = 64
	}

	var stats [64]workerStats
	var wg sync.WaitGroup
	for worker := 0; worker < workers; worker++ {
		start := worker * len(values) / workers
		end := (worker + 1) * len(values) / workers
		wg.Add(1)
		go func(index, left, right int) {
			defer wg.Done()
			local := workerStats{finiteOK: true}
			for _, value := range values[left:right] {
				if !isFinite(value) {
					local.finiteOK = false
				}
				local.sum += value
				abs := math.Abs(value)
				if abs > local.maxAbs {
					local.maxAbs = abs
				}
			}
			stats[index] = local
		}(worker, start, end)
	}
	wg.Wait()

	total := 0.0
	maxAbs := 0.0
	for index := 0; index < workers; index++ {
		if !stats[index].finiteOK {
			return 0, 0, false
		}
		total += stats[index].sum
		if stats[index].maxAbs > maxAbs {
			maxAbs = stats[index].maxAbs
		}
	}
	return total, maxAbs, true
}

// conservativeRadius2 computes a binary64 upper bound for twice the declared
// rounding radius E=(n-1)*ulp(B)/2, where B is a power of two greater than
// n*maxAbs+E. The returned value is the width of the interval around an
// alternate result that can contain a source-order result.
func conservativeRadius2(n int, maxAbs float64) (float64, bool) {
	if n < 1 || !isFinite(maxAbs) || maxAbs < 0 {
		return 0, false
	}
	if n == 1 || maxAbs == 0 {
		return 0, true
	}

	_, exponent := math.Frexp(maxAbs)
	ceilLog2 := bits.Len64(uint64(n - 1))
	boundExponent := exponent + ceilLog2 + 2
	if boundExponent > 1023 {
		return 0, false
	}

	const precision = 256
	one := new(big.Float).SetPrec(precision).SetInt64(1)
	bound := new(big.Float).SetPrec(precision).SetMantExp(one, boundExponent)

	ulpExponent := boundExponent - 52
	if ulpExponent < -1074 {
		ulpExponent = -1074
	}
	ulp := new(big.Float).SetPrec(precision).SetMantExp(one, ulpExponent)

	errorBound := new(big.Float).SetPrec(precision).SetInt64(int64(n - 1))
	errorBound.Mul(errorBound, ulp)
	errorBound.Quo(errorBound, new(big.Float).SetPrec(precision).SetInt64(2))

	inputs := new(big.Float).SetPrec(precision).SetInt64(int64(n))
	inputs.Mul(inputs, new(big.Float).SetPrec(precision).SetFloat64(maxAbs))
	required := new(big.Float).SetPrec(precision).Add(inputs, errorBound)
	if required.Cmp(bound) >= 0 {
		return 0, false
	}

	radius2 := new(big.Float).SetPrec(precision).Mul(errorBound, new(big.Float).SetPrec(precision).SetInt64(2))
	value, accuracy := radius2.Float64()
	if accuracy == big.Below && !math.IsInf(value, 0) {
		value = math.Nextafter(value, math.Inf(1))
	}
	if !isFinite(value) || value < 0 {
		return 0, false
	}
	return value, true
}

func isFinite(value float64) bool {
	return !math.IsNaN(value) && !math.IsInf(value, 0)
}
