package cycle4997

import (
	"errors"
	"fmt"
)

// RingBuffer implements a bounded, allocation-free FIFO queue.
type RingBuffer[T any] struct {
	buf   []T
	head  int
	tail  int
	count int
	cap   int
}

func NewRingBuffer[T any](capacity int) (*RingBuffer[T], error) {
	if capacity <= 0 {
		return nil, errors.New("capacity must be positive")
	}
	return &RingBuffer[T]{
		buf: make([]T, capacity),
		cap: capacity,
	}, nil
}

func (r *RingBuffer[T]) Push(val T) error {
	if r.count == r.cap {
		return errors.New("ring buffer overflow")
	}
	r.buf[r.tail] = val
	r.tail = (r.tail + 1) % r.cap
	r.count++
	return nil
}

func (r *RingBuffer[T]) Pop() (T, error) {
	var zero T
	if r.count == 0 {
		return zero, errors.New("ring buffer underflow")
	}
	val := r.buf[r.head]
	r.buf[r.head] = zero
	r.head = (r.head + 1) % r.cap
	r.count--
	return val, nil
}

func (r *RingBuffer[T]) Len() int {
	return r.count
}

// ActorOp represents a single actor execution step in the schedule.
type ActorOp rune

const (
	ActorA ActorOp = 'A'
	ActorB ActorOp = 'B'
)

// ScheduleCertificate holds the replayable proof for a periodic SDF schedule.
type ScheduleCertificate struct {
	InitFeedback int
	InitData     int
	CapFeedback  int
	CapData      int
	FiringOrder  []ActorOp
}

// VerifyCertificate statically checks every prefix for underflow/overflow
// and ensures the final state matches the initial occupancy.
func VerifyCertificate(cert ScheduleCertificate) error {
	if cert.InitFeedback < 0 || cert.InitData < 0 {
		return errors.New("negative initial occupancy")
	}
	if cert.InitFeedback > cert.CapFeedback || cert.InitData > cert.CapData {
		return errors.New("initial occupancy exceeds capacity")
	}

	fb := cert.InitFeedback
	dt := cert.InitData

	for step, op := range cert.FiringOrder {
		switch op {
		case ActorA:
			// A reads 2 feedback tokens, writes 2 data tokens
			if fb < 2 {
				return fmt.Errorf("step %d (A): feedback underflow (%d < 2)", step, fb)
			}
			fb -= 2
			if dt+2 > cert.CapData {
				return fmt.Errorf("step %d (A): data overflow (%d > %d)", step, dt+2, cert.CapData)
			}
			dt += 2

		case ActorB:
			// B reads 3 data tokens, writes 3 feedback tokens
			if dt < 3 {
				return fmt.Errorf("step %d (B): data underflow (%d < 3)", step, dt)
			}
			dt -= 3
			if fb+3 > cert.CapFeedback {
				return fmt.Errorf("step %d (B): feedback overflow (%d > %d)", step, fb+3, cert.CapFeedback)
			}
			fb += 3

		default:
			return fmt.Errorf("step %d: unknown actor %q", step, op)
		}
	}

	if fb != cert.InitFeedback || dt != cert.InitData {
		return fmt.Errorf("periodicity check failed: final (%d,%d) != initial (%d,%d)",
			fb, dt, cert.InitFeedback, cert.InitData)
	}

	return nil
}

// EnumerateSchedules searches all firing words of length (countA + countB)
// and returns those admitted by the certificate capacities.
func EnumerateSchedules(initFB, initDT, capFB, capDT, countA, countB int) [][]ActorOp {
	var valid [][]ActorOp
	total := countA + countB
	current := make([]ActorOp, total)

	var backtrack func(idx, remA, remB int)
	backtrack = func(idx, remA, remB int) {
		if idx == total {
			cert := ScheduleCertificate{
				InitFeedback: initFB,
				InitData:     initDT,
				CapFeedback:  capFB,
				CapData:      capDT,
				FiringOrder:  current,
			}
			if VerifyCertificate(cert) == nil {
				cp := make([]ActorOp, total)
				copy(cp, current)
				valid = append(valid, cp)
			}
			return
		}
		if remA > 0 {
			current[idx] = ActorA
			backtrack(idx+1, remA-1, remB)
		}
		if remB > 0 {
			current[idx] = ActorB
			backtrack(idx+1, remA, remB-1)
		}
	}

	backtrack(0, countA, countB)
	return valid
}

// RunCompiledSchedule executes the lowered, channel-free sequential loop
// over bounded FIFO rings for the specified number of periods.
func RunCompiledSchedule(cert ScheduleCertificate, initialTokens []int, periods int) ([]int, error) {
	if err := VerifyCertificate(cert); err != nil {
		return nil, err
	}
	if len(initialTokens) != cert.InitFeedback {
		return nil, errors.New("initial token count mismatch")
	}

	fbRing, err := NewRingBuffer[int](cert.CapFeedback)
	if err != nil {
		return nil, err
	}
	dtRing, err := NewRingBuffer[int](cert.CapData)
	if err != nil {
		return nil, err
	}

	for _, tok := range initialTokens {
		if err := fbRing.Push(tok); err != nil {
			return nil, err
		}
	}

	var trace []int

	for p := 0; p < periods; p++ {
		for _, op := range cert.FiringOrder {
			switch op {
			case ActorA:
				// Two-sample swap: reads (x0, x1) -> writes (x1, x0)
				x0, err := fbRing.Pop()
				if err != nil {
					return nil, err
				}
				x1, err := fbRing.Pop()
				if err != nil {
					return nil, err
				}
				if err := dtRing.Push(x1); err != nil {
					return nil, err
				}
				if err := dtRing.Push(x0); err != nil {
					return nil, err
				}
				trace = append(trace, x1, x0)

			case ActorB:
				// Three-sample rotate: reads (y0, y1, y2) -> writes (y1, y2, y0)
				y0, err := dtRing.Pop()
				if err != nil {
					return nil, err
				}
				y1, err := dtRing.Pop()
				if err != nil {
					return nil, err
				}
				y2, err := dtRing.Pop()
				if err != nil {
					return nil, err
				}
				if err := fbRing.Push(y1); err != nil {
					return nil, err
				}
				if err := fbRing.Push(y2); err != nil {
					return nil, err
				}
				if err := fbRing.Push(y0); err != nil {
					return nil, err
				}
				trace = append(trace, y1, y2, y0)
			}
		}
	}

	return trace, nil
}

// RunReferenceChannels runs the exact same actor network using standard Go channels
// and goroutines for differential verification.
func RunReferenceChannels(cert ScheduleCertificate, initialTokens []int, periods int) ([]int, error) {
	if err := VerifyCertificate(cert); err != nil {
		return nil, err
	}

	fbCh := make(chan int, cert.CapFeedback)
	dtCh := make(chan int, cert.CapData)

	for _, tok := range initialTokens {
		fbCh <- tok
	}

	var traceA []int
	var traceB []int
	doneA := make(chan struct{})
	doneB := make(chan struct{})

	// Count total A and B firings across all periods
	totalA, totalB := 0, 0
	for _, op := range cert.FiringOrder {
		if op == ActorA {
			totalA += periods
		} else {
			totalB += periods
		}
	}

	go func() {
		defer close(doneA)
		for i := 0; i < totalA; i++ {
			x0 := <-fbCh
			x1 := <-fbCh
			dtCh <- x1
			dtCh <- x0
			traceA = append(traceA, x1, x0)
		}
	}()

	go func() {
		defer close(doneB)
		for i := 0; i < totalB; i++ {
			y0 := <-dtCh
			y1 := <-dtCh
			y2 := <-dtCh
			fbCh <- y1
			fbCh <- y2
			fbCh <- y0
			traceB = append(traceB, y1, y2, y0)
		}
	}()

	<-doneA
	<-doneB

	// Reconstruct interleaved trace matching the deterministic schedule order
	var combined []int
	idxA, idxB := 0, 0
	for p := 0; p < periods; p++ {
		for _, op := range cert.FiringOrder {
			if op == ActorA {
				combined = append(combined, traceA[idxA], traceA[idxA+1])
				idxA += 2
			} else {
				combined = append(combined, traceB[idxB], traceB[idxB+1], traceB[idxB+2])
				idxB += 3
			}
		}
	}

	return combined, nil
}
