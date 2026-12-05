package sortedorder

import (
	"cmp"
	"fmt"
	"math"
	"slices"
)

type Order uint8

const (
	OrderGoCmp Order = 1 + iota
	OrderIeeeTotal
)

func (o Order) String() string {
	switch o {
	case OrderGoCmp:
		return "go-cmp"
	case OrderIeeeTotal:
		return "ieee-total"
	default:
		return fmt.Sprintf("order-%d", o)
	}
}

func ParseOrder(text string) (Order, error) {
	switch text {
	case "go-cmp":
		return OrderGoCmp, nil
	case "ieee-total":
		return OrderIeeeTotal, nil
	default:
		return 0, fmt.Errorf("unknown order %q", text)
	}
}

// FixtureBits deliberately includes both infinities, finite values, both
// signed zeros, subnormals, and several NaN encodings.
var FixtureBits = []uint64{
	0x7ff8000000000000, // positive quiet NaN
	0xfff8000000000001, // negative quiet NaN, different payload
	0x7ff0000000000001, // positive signalling NaN
	0xfff0000000000001, // negative signalling NaN
	0xfff0000000000000, // -Inf
	0xbff0000000000000, // -1
	0x8000000000000001, // negative minimum subnormal
	0x8000000000000000, // -0
	0x0000000000000000, // +0
	0x0000000000000001, // positive minimum subnormal
	0x3ff0000000000000, // +1
	0x4000000000000000, // +2
	0x7ff0000000000000, // +Inf
}

func EnumerateRuns(length int) [][]uint64 {
	if length == 0 {
		return [][]uint64{{}}
	}
	var out [][]uint64
	var walk func([]uint64)
	walk = func(prefix []uint64) {
		if len(prefix) == length {
			out = append(out, append([]uint64(nil), prefix...))
			return
		}
		for _, bits := range FixtureBits {
			walk(append(prefix, bits))
		}
	}
	walk(nil)
	return out
}

func AllRuns() [][]uint64 {
	var runs [][]uint64
	for length := 0; length <= 3; length++ {
		runs = append(runs, EnumerateRuns(length)...)
	}
	return runs
}

// SortBits applies the named order to raw binary64 encodings. It returns a new
// slice so the producer's source backing storage remains unchanged.
func SortBits(order Order, input []uint64) ([]uint64, error) {
	if err := validateOrder(order); err != nil {
		return nil, err
	}
	out := append([]uint64(nil), input...)
	slices.SortStableFunc(out, func(a, b uint64) int { return CompareBits(order, a, b) })
	return out, nil
}

func CompareBits(order Order, a, b uint64) int {
	switch order {
	case OrderGoCmp:
		return cmp.Compare(math.Float64frombits(a), math.Float64frombits(b))
	case OrderIeeeTotal:
		return cmp.Compare(totalOrderKey(a), totalOrderKey(b))
	default:
		panic("invalid order")
	}
}

// totalOrderKey maps binary64 bits to an unsigned integer whose natural order
// is the IEEE total order used by Rust's f64::total_cmp.
func totalOrderKey(bits uint64) uint64 {
	if bits&(1<<63) != 0 {
		return ^bits
	}
	return bits | (1 << 63)
}

func validateOrder(order Order) error {
	if order != OrderGoCmp && order != OrderIeeeTotal {
		return fmt.Errorf("unsupported order %d", order)
	}
	return nil
}
