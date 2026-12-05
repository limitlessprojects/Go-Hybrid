package main

import (
	"fmt"
	"runtime"
	"testing"
)

// Measurement harness (cross-check (a) in PREREGISTRATION.md). The
// counts printed here are an independent check on the verifier,
// never an input to it: AllocsPerRun warms each case and samples
// process-level counters, so a 0 here does not prove anything about
// unobserved inputs - which is exactly the gap the certificate is
// supposed to close.

var (
	buf256  [256]byte
	buf32   [32]byte
	buf64a  [64]byte
	buf64b  [64]byte
	state16 [16]uint32
	mat16   [16]int64
	vec4    [4]int64
	out4    [4]int64

	sinkU64   uint64
	sinkByte  byte
	sinkBytes []byte
	sinkText  string
	op        = func(x byte) byte { return x + 1 }
)

func main() {
	fmt.Printf("%s %s/%s\n", runtime.Version(), runtime.GOOS, runtime.GOARCH)
	cases := []struct {
		name string
		run  func()
	}{
		{"FillFixed", func() { sinkByte = FillFixed(&buf32, 1) }},
		{"ChecksumFixed", func() { sinkU64 = ChecksumFixed(&buf256) }},
		{"MixColumns", func() { MixColumns(&state16) }},
		{"MatVec4", func() { MatVec4(&mat16, &vec4, &out4) }},
		{"CopyFixed", func() { CopyFixed(&buf64a, &buf64b) }},
		{"AppendOne (room)", func() { sinkBytes = AppendOne(buf256[:0], 1) }},
		{"AppendOne (full)", func() { sinkBytes = AppendOne(buf256[:256], 1) }},
		{"FormatValue", func() { sinkText = FormatValue(7) }},
		{"CallIndirect", func() { sinkByte = CallIndirect(op, 1) }},
		{"CallIface", func() { sinkByte = CallIface(incOp{}, 1) }},
		{"SumRecursive", func() { sinkU64 = SumRecursive(&buf256, 0) }},
	}
	for _, tc := range cases {
		fmt.Printf("%-18s %.0f allocs/run\n", tc.name, testing.AllocsPerRun(200, tc.run))
	}
}
