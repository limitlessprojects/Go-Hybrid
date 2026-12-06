package fixedrate

import (
	"errors"
	"fmt"
)

var ErrUnsupportedTransform = errors.New("token transform requires A(2->2), B(3->3)")

type intRing struct {
	buf  []int
	head int
	size int
}

func newIntRing(capacity int, initial []int) (*intRing, error) {
	if capacity < 0 || len(initial) > capacity {
		return nil, ErrOverflow
	}
	ring := &intRing{buf: make([]int, capacity)}
	for _, token := range initial {
		if !ring.push(token) {
			return nil, ErrOverflow
		}
	}
	return ring, nil
}

func (r *intRing) push(token int) bool {
	if r.size == len(r.buf) {
		return false
	}
	r.buf[(r.head+r.size)%len(r.buf)] = token
	r.size++
	return true
}

func (r *intRing) pop() (int, bool) {
	if r.size == 0 {
		return 0, false
	}
	token := r.buf[r.head]
	r.head = (r.head + 1) % len(r.buf)
	r.size--
	return token, true
}

func (r *intRing) snapshot() []int {
	out := make([]int, r.size)
	for i := range out {
		out[i] = r.buf[(r.head+i)%len(r.buf)]
	}
	return out
}

// Runner lowers a certified repetition into bounded rings. NewRunner performs
// all payload allocation; Period is allocation-free in steady state.
type Runner struct {
	cert     Certificate
	feedback *intRing
	data     *intRing
	trace    uint64
}

func NewRunner(cert Certificate, initialFeedbackTokens []int) (*Runner, error) {
	if err := Verify(cert); err != nil {
		return nil, err
	}
	if !exampleTransformRates(cert.Rates) {
		return nil, ErrUnsupportedTransform
	}
	if len(initialFeedbackTokens) != cert.InitialFeedback {
		return nil, fmt.Errorf("%w: got %d initial tokens, need %d", ErrBadCertificate, len(initialFeedbackTokens), cert.InitialFeedback)
	}
	feedback, err := newIntRing(cert.FeedbackCap, initialFeedbackTokens)
	if err != nil {
		return nil, err
	}
	data, err := newIntRing(cert.DataCap, nil)
	if err != nil {
		return nil, err
	}
	runner := &Runner{cert: cert, feedback: feedback, data: data}
	for _, token := range initialFeedbackTokens {
		runner.traceToken(0, 2, token)
	}
	return runner, nil
}

func exampleTransformRates(rates Rates) bool {
	return rates.FeedbackIn == 2 && rates.DataOut == 2 && rates.DataIn == 3 && rates.FeedbackOut == 3
}

func (r *Runner) Period() error {
	for _, stage := range r.cert.Word {
		switch stage {
		case StageA:
			first, ok := r.feedback.pop()
			if !ok {
				return ErrUnderflow
			}
			r.traceToken(1, 0, first)
			second, ok := r.feedback.pop()
			if !ok {
				return ErrUnderflow
			}
			r.traceToken(1, 0, second)
			if !r.data.push(second) {
				return ErrOverflow
			}
			r.traceToken(1, 1, second)
			if !r.data.push(first) {
				return ErrOverflow
			}
			r.traceToken(1, 1, first)
		case StageB:
			first, ok := r.data.pop()
			if !ok {
				return ErrUnderflow
			}
			r.traceToken(2, 0, first)
			second, ok := r.data.pop()
			if !ok {
				return ErrUnderflow
			}
			r.traceToken(2, 0, second)
			third, ok := r.data.pop()
			if !ok {
				return ErrUnderflow
			}
			r.traceToken(2, 0, third)
			if !r.feedback.push(second) {
				return ErrOverflow
			}
			r.traceToken(2, 1, second)
			if !r.feedback.push(third) {
				return ErrOverflow
			}
			r.traceToken(2, 1, third)
			if !r.feedback.push(first) {
				return ErrOverflow
			}
			r.traceToken(2, 1, first)
		default:
			return ErrBadCertificate
		}
	}
	if r.feedback.size != r.cert.InitialFeedback || r.data.size != 0 {
		return fmt.Errorf("%w: period ended at feedback=%d data=%d", ErrBadCertificate, r.feedback.size, r.data.size)
	}
	return nil
}

func (r *Runner) traceToken(stage, operation uint64, token int) {
	r.trace ^= uint64(token) + stage*0x9e3779b185ebca87 + operation*0xc2b2ae3d27d4eb4f
	r.trace *= 0x165667b19e3779f9
}

func (r *Runner) Snapshot() (feedback, data []int, trace uint64) {
	return r.feedback.snapshot(), r.data.snapshot(), r.trace
}
