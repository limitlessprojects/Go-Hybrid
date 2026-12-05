package w4992floatthreshold

import (
	"math"
	"testing"
)

var benchmarkSink bool

func benchmarkValues() []float64 {
	const n = 1_000_000
	values := make([]float64, n)
	for index := range values {
		// A deterministic mixed-sign signal with magnitudes up to 1. Its source
		// order sum is nonzero, while chunking changes the addition tree.
		values[index] = float64((index*7919)%2001-1000) / 1000
	}
	return values
}

func benchmarkThresholds(values []float64) (float64, float64) {
	source := 0.0
	for _, value := range values {
		source += value
	}
	return source, math.Nextafter(source, math.Inf(1))
}

func BenchmarkSourceOrder(b *testing.B) {
	values := benchmarkValues()
	nearLower, nearUpper := benchmarkThresholds(values)
	cases := []struct {
		name      string
		threshold float64
	}{
		{name: "far_negative", threshold: -1000},
		{name: "near_lower", threshold: nearLower},
		{name: "near_upper", threshold: nearUpper},
		{name: "far_positive", threshold: 1000},
	}
	for _, test := range cases {
		b.Run(test.name, func(b *testing.B) {
			b.ReportAllocs()
			for index := 0; index < b.N; index++ {
				benchmarkSink = SourceDecision(values, test.threshold)
			}
		})
	}
}

func BenchmarkGuardedDecision(b *testing.B) {
	values := benchmarkValues()
	nearLower, nearUpper := benchmarkThresholds(values)
	thresholds := []struct {
		name      string
		threshold float64
	}{
		{name: "far_negative", threshold: -1000},
		{name: "near_lower", threshold: nearLower},
		{name: "near_upper", threshold: nearUpper},
		{name: "far_positive", threshold: 1000},
	}
	for _, workers := range []int{2, 4, 8} {
		for _, test := range thresholds {
			b.Run(test.name+"/workers_"+string(rune('0'+workers)), func(b *testing.B) {
				b.ReportAllocs()
				for index := 0; index < b.N; index++ {
					result := GuardedDecision(values, test.threshold, workers)
					benchmarkSink = result.Value
				}
			})
		}
	}
}
