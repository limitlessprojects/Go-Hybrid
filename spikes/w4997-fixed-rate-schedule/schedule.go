package fixedrate

import (
	"errors"
	"fmt"
)

// Stage is one firing in a certificate.
type Stage uint8

const (
	StageA Stage = iota
	StageB
)

// Rates describes the closed two-stage feedback cycle from the proposal.
// A consumes feedback and emits data; B consumes data and emits feedback.
type Rates struct {
	FeedbackIn  int
	DataOut     int
	DataIn      int
	FeedbackOut int
}

// Certificate is independently replayable. It names the fixed rates, initial
// occupancies, repetition counts, firing word, and the exact observed capacity
// of each FIFO edge.
type Certificate struct {
	Rates           Rates
	InitialFeedback int
	FiringA         int
	FiringB         int
	Word            []Stage
	FeedbackCap     int
	DataCap         int
}

var (
	ErrUnbalanced     = errors.New("fixed-rate graph is unbalanced")
	ErrNoSchedule     = errors.New("no firing word fits the initial occupancy")
	ErrBadCertificate = errors.New("invalid fixed-rate certificate")
	ErrUnderflow      = errors.New("firing underflows an input channel")
	ErrOverflow       = errors.New("firing overflows an output capacity")
	ErrCount          = errors.New("firing word has the wrong repetition count")
)

// Compile derives the repetition vector, searches initial feedback occupancies
// from zero through maxInitialTokens, and returns the accepted word with the
// smallest total peak occupancy before token transformations are considered.
func Compile(rates Rates, maxInitialTokens int) (Certificate, error) {
	if err := validateRates(rates); err != nil {
		return Certificate{}, err
	}
	if maxInitialTokens < 0 || maxInitialTokens > 4096 {
		return Certificate{}, fmt.Errorf("%w: initial-token bound %d is outside 0..4096", ErrBadCertificate, maxInitialTokens)
	}

	g := gcd(rates.DataOut, rates.DataIn)
	firingA := rates.DataIn / g
	firingB := rates.DataOut / g
	if firingA*rates.FeedbackIn != firingB*rates.FeedbackOut {
		return Certificate{}, fmt.Errorf("%w: A %d*%d feedback != B %d*%d feedback", ErrUnbalanced,
			firingA, rates.FeedbackIn, firingB, rates.FeedbackOut)
	}
	if firingA+firingB > 512 {
		return Certificate{}, fmt.Errorf("%w: repetition vector too large", ErrNoSchedule)
	}

	for initial := 0; initial <= maxInitialTokens; initial++ {
		if word, feedbackCap, dataCap, ok := searchWord(rates, firingA, firingB, initial); ok {
			return Certificate{
				Rates:           rates,
				InitialFeedback: initial,
				FiringA:         firingA,
				FiringB:         firingB,
				Word:            word,
				FeedbackCap:     feedbackCap,
				DataCap:         dataCap,
			}, nil
		}
	}
	return Certificate{}, fmt.Errorf("%w: bound %d, repetition A=%d B=%d", ErrNoSchedule, maxInitialTokens, firingA, firingB)
}

func validateRates(rates Rates) error {
	values := []int{rates.FeedbackIn, rates.DataOut, rates.DataIn, rates.FeedbackOut}
	for _, value := range values {
		if value <= 0 || value > 256 {
			return fmt.Errorf("%w: rates must be in 1..256", ErrBadCertificate)
		}
	}
	return nil
}

type searchState struct {
	firedA, firedB int
	feedback, data int
}

type memoValue struct {
	peak int
}

func searchWord(rates Rates, wantA, wantB, initialFeedback int) ([]Stage, int, int, bool) {
	start := searchState{feedback: initialFeedback}
	path := make([]Stage, 0, wantA+wantB)
	memo := make(map[searchState]memoValue)

	var best []Stage
	bestFeedbackCap, bestDataCap := 0, 0
	var walk func(searchState, int, int) bool
	walk = func(state searchState, feedbackCap, dataCap int) bool {
		if state.firedA == wantA && state.firedB == wantB && state.feedback == initialFeedback && state.data == 0 {
			if best == nil || feedbackCap+dataCap < bestFeedbackCap+bestDataCap {
				best = append([]Stage(nil), path...)
				bestFeedbackCap, bestDataCap = feedbackCap, dataCap
			}
			return true
		}
		if state.firedA > wantA || state.firedB > wantB {
			return false
		}
		if prior, ok := memo[state]; ok && prior.peak <= feedbackCap+dataCap {
			return false
		}
		memo[state] = memoValue{peak: feedbackCap + dataCap}

		if state.firedA < wantA && state.feedback >= rates.FeedbackIn {
			next := searchState{
				firedA:   state.firedA + 1,
				firedB:   state.firedB,
				feedback: state.feedback - rates.FeedbackIn,
				data:     state.data + rates.DataOut,
			}
			path = append(path, StageA)
			walk(next, max(feedbackCap, next.feedback), max(dataCap, next.data))
			path = path[:len(path)-1]
		}
		if state.firedB < wantB && state.data >= rates.DataIn {
			next := searchState{
				firedA:   state.firedA,
				firedB:   state.firedB + 1,
				feedback: state.feedback + rates.FeedbackOut,
				data:     state.data - rates.DataIn,
			}
			path = append(path, StageB)
			walk(next, max(feedbackCap, next.feedback), max(dataCap, next.data))
			path = path[:len(path)-1]
		}
		return false
	}

	// Tokens can only be produced within one repetition, so these are finite
	// state bounds; DFS plus the memo table is sufficient for the admitted size.
	walk(start, initialFeedback, 0)
	if best == nil {
		return nil, 0, 0, false
	}
	return best, bestFeedbackCap, bestDataCap, true
}

func gcd(a, b int) int {
	for b != 0 {
		a, b = b, a%b
	}
	return a
}
