package w5002scratchlease

const fixtureBufferSize = 4096

// FanOutJoinGood executes the motivating fixture using the accepted placement:
// L and R are live together in distinct halves; T reuses L after the join.
func FanOutJoinGood(scratch []byte, seed byte) uint64 {
	if len(scratch) < 2*fixtureBufferSize {
		panic("scratch too small")
	}
	left := scratch[:fixtureBufferSize]
	right := scratch[fixtureBufferSize : 2*fixtureBufferSize]
	for index := 0; index < fixtureBufferSize; index++ {
		left[index] = byte(index) ^ seed
		right[index] = byte(index>>4) + seed
	}
	total := pairProduct(left, right)
	target := scratch[:fixtureBufferSize]
	for index := range target {
		target[index] = byte(total >> uint(index%8))
	}
	for _, value := range target {
		total += uint64(value)
	}
	return total
}

// FanOutJoinOverlap is the deliberate invalid layout where both live branch
// leases start at offset zero in the same scratch buffer.
func FanOutJoinOverlap(scratch []byte, seed byte) uint64 {
	if len(scratch) < fixtureBufferSize {
		panic("scratch too small")
	}
	left := scratch[:fixtureBufferSize]
	right := scratch[:fixtureBufferSize]
	for index := 0; index < fixtureBufferSize; index++ {
		left[index] = byte(index) ^ seed
		right[index] = byte(index>>4) + seed
	}
	total := pairProduct(left, right)
	target := scratch[:fixtureBufferSize]
	for index := range target {
		target[index] = byte(total >> uint(index%8))
	}
	for _, value := range target {
		total += uint64(value)
	}
	return total
}

// FanOutJoinReference uses three independent arrays and never aliases them.
func FanOutJoinReference(seed byte) uint64 {
	left := make([]byte, fixtureBufferSize)
	right := make([]byte, fixtureBufferSize)
	target := make([]byte, fixtureBufferSize)
	for index := 0; index < fixtureBufferSize; index++ {
		left[index] = byte(index) ^ seed
		right[index] = byte(index>>4) + seed
	}
	total := pairProduct(left, right)
	for index := range target {
		target[index] = byte(total >> uint(index%8))
	}
	for _, value := range target {
		total += uint64(value)
	}
	return total
}

func pairProduct(left, right []byte) uint64 {
	total := uint64(0)
	for index := 0; index < fixtureBufferSize; index++ {
		total += uint64(left[index]) * uint64(right[index])
	}
	return total
}
