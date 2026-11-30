package main

import "fmt"

// Corpus for the W-4951 heap-freedom spike. Shapes are written from
// the issue text: fixed-buffer kernels that must certify, alongside
// append past capacity, dynamic formatting, indirect calls and
// data-dependent recursion that must not. Every entry point is
// //go:noinline so the linked binary keeps a real body per entry.

// ---- positive controls: fixed-size values, caller-owned buffers ----

//go:noinline
func FillFixed(out *[32]byte, x byte) byte {
	for i := range out {
		out[i] = x + byte(i)
	}
	return out[31]
}

//go:noinline
func ChecksumFixed(buf *[256]byte) uint64 {
	var h uint64 = 1469598103934665603 // FNV-1a offset basis
	for _, b := range buf {
		h ^= uint64(b)
		h *= 1099511628211 // FNV prime
	}
	return h
}

//go:noinline
func MixColumns(state *[16]uint32) {
	for r := 0; r < 8; r++ {
		for i := range state {
			state[i] = state[i]*2654435761 + state[(i+5)&15]
			state[i] ^= state[i] >> 13
		}
	}
}

//go:noinline
func MatVec4(m *[16]int64, v *[4]int64, out *[4]int64) {
	for i := 0; i < 4; i++ {
		var s int64
		for j := 0; j < 4; j++ {
			s += m[i*4+j] * v[j]
		}
		out[i] = s
	}
}

//go:noinline
func CopyFixed(dst, src *[64]byte) {
	copy(dst[:], src[:])
}

// ---- negative controls ----

// Append with no capacity precondition: the linked body must grow
// the slice on some input, whatever a warm sample measures.

//go:noinline
func AppendOne(input []byte, value byte) []byte {
	return append(input, value)
}

// Dynamic formatting: reaches the formatting package and, through
// it, the allocator.

//go:noinline
func FormatValue(value byte) string {
	return fmt.Sprintf("value=%d", value)
}

// Call through a func value: the target set is not closed in the
// linked body, however the one concrete callback measures.

//go:noinline
func CallIndirect(fn func(byte) byte, value byte) byte {
	return fn(value)
}

type IncOp interface{ Inc(byte) byte }

type incOp struct{}

func (incOp) Inc(x byte) byte { return x + 1 }

// Call through an interface value: same unresolved-edge problem as
// the func value, through the itab.

//go:noinline
func CallIface(op IncOp, value byte) byte {
	return op.Inc(value)
}

// Data-dependent recursion: the reachable set contains the entry
// itself, so stack growth is bounded by nothing in the rule set.

//go:noinline
func SumRecursive(buf *[256]byte, i int) uint64 {
	if i >= len(buf) {
		return 0
	}
	return uint64(buf[i]) + SumRecursive(buf, i+1)
}
