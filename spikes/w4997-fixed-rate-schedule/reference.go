package fixedrate

import "fmt"

// ReferenceResult is produced by an interpreter that uses ordinary slices
// rather than the ring lowering under test.
type ReferenceResult struct {
	Feedback []int
	Data     []int
	Trace    uint64
}

func RunReference(cert Certificate, initialFeedbackTokens []int, periods int) (ReferenceResult, error) {
	if err := Verify(cert); err != nil {
		return ReferenceResult{}, err
	}
	if !exampleTransformRates(cert.Rates) {
		return ReferenceResult{}, ErrUnsupportedTransform
	}
	if periods < 0 {
		return ReferenceResult{}, fmt.Errorf("%w: negative period count", ErrBadCertificate)
	}
	if len(initialFeedbackTokens) != cert.InitialFeedback {
		return ReferenceResult{}, fmt.Errorf("%w: got %d initial tokens, need %d", ErrBadCertificate, len(initialFeedbackTokens), cert.InitialFeedback)
	}
	feedback := append([]int(nil), initialFeedbackTokens...)
	data := make([]int, 0, cert.DataCap)
	trace := uint64(0)
	for _, token := range feedback {
		trace = mixTrace(trace, 0, 2, token)
	}

	pop := func(tokens *[]int, stage, operation uint64) (int, error) {
		if len(*tokens) == 0 {
			return 0, ErrUnderflow
		}
		token := (*tokens)[0]
		*tokens = (*tokens)[1:]
		trace = mixTrace(trace, stage, operation, token)
		return token, nil
	}
	push := func(tokens *[]int, capacity int, stage uint64, token int) error {
		if len(*tokens) == capacity {
			return ErrOverflow
		}
		*tokens = append(*tokens, token)
		trace = mixTrace(trace, stage, 1, token)
		return nil
	}

	for period := 0; period < periods; period++ {
		for _, stage := range cert.Word {
			switch stage {
			case StageA:
				first, err := pop(&feedback, 1, 0)
				if err != nil {
					return ReferenceResult{}, err
				}
				second, err := pop(&feedback, 1, 0)
				if err != nil {
					return ReferenceResult{}, err
				}
				if err := push(&data, cert.DataCap, 1, second); err != nil {
					return ReferenceResult{}, err
				}
				if err := push(&data, cert.DataCap, 1, first); err != nil {
					return ReferenceResult{}, err
				}
			case StageB:
				first, err := pop(&data, 2, 0)
				if err != nil {
					return ReferenceResult{}, err
				}
				second, err := pop(&data, 2, 0)
				if err != nil {
					return ReferenceResult{}, err
				}
				third, err := pop(&data, 2, 0)
				if err != nil {
					return ReferenceResult{}, err
				}
				if err := push(&feedback, cert.FeedbackCap, 2, second); err != nil {
					return ReferenceResult{}, err
				}
				if err := push(&feedback, cert.FeedbackCap, 2, third); err != nil {
					return ReferenceResult{}, err
				}
				if err := push(&feedback, cert.FeedbackCap, 2, first); err != nil {
					return ReferenceResult{}, err
				}
			default:
				return ReferenceResult{}, ErrBadCertificate
			}
		}
		if len(feedback) != cert.InitialFeedback || len(data) != 0 {
			return ReferenceResult{}, fmt.Errorf("%w: reference period ended with %d/%d", ErrBadCertificate, len(feedback), len(data))
		}
	}
	return ReferenceResult{Feedback: append([]int(nil), feedback...), Data: append([]int(nil), data...), Trace: trace}, nil
}

func mixTrace(current, stage, operation uint64, token int) uint64 {
	current ^= uint64(token) + stage*0x9e3779b185ebca87 + operation*0xc2b2ae3d27d4eb4f
	current *= 0x165667b19e3779f9
	return current
}
