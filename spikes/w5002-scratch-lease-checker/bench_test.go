package w5002scratchlease

import "testing"

var benchmarkResult uint64

func BenchmarkFanOutJoinGood(b *testing.B) {
	scratch := make([]byte, 8192)
	b.ReportAllocs()
	b.ResetTimer()
	for index := 0; index < b.N; index++ {
		benchmarkResult = FanOutJoinGood(scratch, byte(index))
	}
}
