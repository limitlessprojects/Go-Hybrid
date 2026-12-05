package fixedrate

import "fmt"

// Verify replays the word independently of the schedule search. Capacities may
// exceed the observed peaks, but no admitted prefix may underflow or overflow.
func Verify(c Certificate) error {
	if err := validateRates(c.Rates); err != nil {
		return err
	}
	if c.InitialFeedback < 0 || c.FeedbackCap < 0 || c.DataCap < 0 {
		return fmt.Errorf("%w: negative occupancy or capacity", ErrBadCertificate)
	}
	if c.InitialFeedback > c.FeedbackCap {
		return fmt.Errorf("%w: initial feedback %d exceeds capacity %d", ErrOverflow, c.InitialFeedback, c.FeedbackCap)
	}
	if len(c.Word) > 1024 {
		return fmt.Errorf("%w: firing word too large", ErrBadCertificate)
	}

	g := gcd(c.Rates.DataOut, c.Rates.DataIn)
	wantA := c.Rates.DataIn / g
	wantB := c.Rates.DataOut / g
	if wantA*c.Rates.FeedbackIn != wantB*c.Rates.FeedbackOut {
		return ErrUnbalanced
	}
	if c.FiringA != wantA || c.FiringB != wantB {
		return fmt.Errorf("%w: certificate says A=%d B=%d, rates require A=%d B=%d", ErrCount,
			c.FiringA, c.FiringB, wantA, wantB)
	}

	feedback, data := c.InitialFeedback, 0
	firedA, firedB := 0, 0
	peakFeedback, peakData := feedback, data
	for index, stage := range c.Word {
		switch stage {
		case StageA:
			if firedA == c.FiringA {
				return fmt.Errorf("%w: extra A at index %d", ErrCount, index)
			}
			if feedback < c.Rates.FeedbackIn {
				return fmt.Errorf("%w: A at index %d needs %d feedback, has %d", ErrUnderflow, index, c.Rates.FeedbackIn, feedback)
			}
			feedback -= c.Rates.FeedbackIn
			data += c.Rates.DataOut
			firedA++
		case StageB:
			if firedB == c.FiringB {
				return fmt.Errorf("%w: extra B at index %d", ErrCount, index)
			}
			if data < c.Rates.DataIn {
				return fmt.Errorf("%w: B at index %d needs %d data, has %d", ErrUnderflow, index, c.Rates.DataIn, data)
			}
			data -= c.Rates.DataIn
			feedback += c.Rates.FeedbackOut
			firedB++
		default:
			return fmt.Errorf("%w: unknown stage %d at index %d", ErrBadCertificate, stage, index)
		}
		if data > c.DataCap {
			return fmt.Errorf("%w: data %d exceeds capacity %d at index %d", ErrOverflow, data, c.DataCap, index)
		}
		if feedback > c.FeedbackCap {
			return fmt.Errorf("%w: feedback %d exceeds capacity %d at index %d", ErrOverflow, feedback, c.FeedbackCap, index)
		}
		peakFeedback = max(peakFeedback, feedback)
		peakData = max(peakData, data)
	}
	if firedA != c.FiringA || firedB != c.FiringB {
		return fmt.Errorf("%w: word contains A=%d B=%d", ErrCount, firedA, firedB)
	}
	if feedback != c.InitialFeedback || data != 0 {
		return fmt.Errorf("%w: final occupancy feedback=%d data=%d, want %d/0", ErrBadCertificate,
			feedback, data, c.InitialFeedback)
	}
	if peakFeedback > c.FeedbackCap || peakData > c.DataCap {
		return fmt.Errorf("%w: observed peaks exceed capacities", ErrOverflow)
	}
	return nil
}

// RequiredCapacities returns the exact observed peaks. It is useful for
// checking Compile's certificate and for reducing a supplied capacity safely.
func RequiredCapacities(c Certificate) (feedback, data int, err error) {
	feedback, data = c.InitialFeedback, 0
	firedA, firedB := 0, 0
	peakFeedback, peakData := feedback, data
	for index, stage := range c.Word {
		switch stage {
		case StageA:
			if firedA >= c.FiringA || feedback < c.Rates.FeedbackIn {
				return 0, 0, fmt.Errorf("%w: invalid A prefix at index %d", ErrUnderflow, index)
			}
			feedback -= c.Rates.FeedbackIn
			data += c.Rates.DataOut
			firedA++
		case StageB:
			if firedB >= c.FiringB || data < c.Rates.DataIn {
				return 0, 0, fmt.Errorf("%w: invalid B prefix at index %d", ErrUnderflow, index)
			}
			data -= c.Rates.DataIn
			feedback += c.Rates.FeedbackOut
			firedB++
		default:
			return 0, 0, ErrBadCertificate
		}
		peakFeedback = max(peakFeedback, feedback)
		peakData = max(peakData, data)
	}
	if firedA != c.FiringA || firedB != c.FiringB || feedback != c.InitialFeedback || data != 0 {
		return 0, 0, fmt.Errorf("%w: word does not close the cycle", ErrBadCertificate)
	}
	return peakFeedback, peakData, nil
}
