package streamboundary

import (
	"errors"
	"fmt"
	"slices"
)

type Transition struct {
	Next   uint8
	Emit   bool
	Output byte
}

// Kernel is a dense finite transducer over the supplied input alphabet.
type Kernel struct {
	Name    string
	States  uint8
	Initial uint8
	Inputs  []byte
	Table   [][]Transition // Table[state][input-column]
}

type Result struct {
	State  uint8
	Output []byte
}

type Witness struct {
	Sequence []byte
	Blocks   [][]byte
	Want     Result
	Got      Result
}

type BoundaryResult struct {
	Cases   int
	Witness *Witness
}

var ErrInvalidKernel = errors.New("invalid finite transducer")

func (k Kernel) Validate() error {
	if k.Name == "" || k.States == 0 || k.Initial >= k.States || len(k.Inputs) == 0 {
		return fmt.Errorf("%w: missing name, state, initial, or alphabet", ErrInvalidKernel)
	}
	seen := make(map[byte]struct{}, len(k.Inputs))
	for _, input := range k.Inputs {
		if _, exists := seen[input]; exists {
			return fmt.Errorf("%w: duplicate input %d", ErrInvalidKernel, input)
		}
		seen[input] = struct{}{}
	}
	if len(k.Table) != int(k.States) {
		return fmt.Errorf("%w: table has %d states, want %d", ErrInvalidKernel, len(k.Table), k.States)
	}
	for state, row := range k.Table {
		if len(row) != len(k.Inputs) {
			return fmt.Errorf("%w: state %d row has %d columns, want %d", ErrInvalidKernel, state, len(row), len(k.Inputs))
		}
		for column, transition := range row {
			if transition.Next >= k.States {
				return fmt.Errorf("%w: state %d column %d points to state %d", ErrInvalidKernel, state, column, transition.Next)
			}
			if !transition.Emit && transition.Output != 0 {
				return fmt.Errorf("%w: state %d column %d sets output while Emit is false", ErrInvalidKernel, state, column)
			}
		}
	}
	return nil
}

func (k Kernel) inputColumn(input byte) (int, error) {
	for i, candidate := range k.Inputs {
		if candidate == input {
			return i, nil
		}
	}
	return 0, fmt.Errorf("%w: input %d is outside the alphabet", ErrInvalidKernel, input)
}

func Batch(k Kernel, input []byte) (Result, error) {
	if err := k.Validate(); err != nil {
		return Result{}, err
	}
	state := k.Initial
	output := make([]byte, 0)
	for _, symbol := range input {
		column, err := k.inputColumn(symbol)
		if err != nil {
			return Result{}, err
		}
		transition := k.Table[state][column]
		state = transition.Next
		if transition.Emit {
			output = append(output, transition.Output)
		}
	}
	return Result{State: state, Output: output}, nil
}

func RunBlocks(k Kernel, initial uint8, blocks [][]byte) (Result, error) {
	if initial >= k.States {
		return Result{}, fmt.Errorf("%w: initial state %d", ErrInvalidKernel, initial)
	}
	if err := k.Validate(); err != nil {
		return Result{}, err
	}
	return runBlocks(k, initial, blocks, false)
}

func RunBlocksReset(k Kernel, blocks [][]byte) (Result, error) {
	if err := k.Validate(); err != nil {
		return Result{}, err
	}
	return runBlocks(k, k.Initial, blocks, true)
}

func runBlocks(k Kernel, initial uint8, blocks [][]byte, reset bool) (Result, error) {
	state := initial
	output := make([]byte, 0)
	for _, block := range blocks {
		if reset {
			state = k.Initial
		}
		for _, input := range block {
			column, err := k.inputColumn(input)
			if err != nil {
				return Result{}, err
			}
			transition := k.Table[state][column]
			state = transition.Next
			if transition.Emit {
				output = append(output, transition.Output)
			}
		}
	}
	return Result{State: state, Output: output}, nil
}

// CheckExhaustive tests every binary-alphabet sequence through maxLength and
// every nonempty adjacent-block partition. Empty input is excluded because the
// 43,690 reference count starts at length one.
func CheckExhaustive(k Kernel, maxLength int) (BoundaryResult, error) {
	if err := k.Validate(); err != nil {
		return BoundaryResult{}, err
	}
	if maxLength < 0 || maxLength > 12 {
		return BoundaryResult{}, fmt.Errorf("%w: maxLength outside 0..12", ErrInvalidKernel)
	}
	cases := 0
	for length := 1; length <= maxLength; length++ {
		sequenceCount := 1
		for range length {
			sequenceCount *= len(k.Inputs)
		}
		for code := 0; code < sequenceCount; code++ {
			sequence := make([]byte, length)
			value := code
			for i := range sequence {
				sequence[i] = k.Inputs[value%len(k.Inputs)]
				value /= len(k.Inputs)
			}
			batch, err := Batch(k, sequence)
			if err != nil {
				return BoundaryResult{}, err
			}
			for mask := 0; mask < 1<<(length-1); mask++ {
				blocks := splitSequence(sequence, mask)
				got, err := RunBlocks(k, k.Initial, blocks)
				if err != nil {
					return BoundaryResult{}, err
				}
				cases++
				if got.State != batch.State || !slices.Equal(got.Output, batch.Output) {
					return BoundaryResult{Cases: cases, Witness: &Witness{
						Sequence: append([]byte(nil), sequence...),
						Blocks:   cloneBlocks(blocks),
						Want:     cloneResult(batch),
						Got:      cloneResult(got),
					}}, nil
				}
			}
		}
	}
	return BoundaryResult{Cases: cases}, nil
}

// CheckResetExhaustive applies the same finite model while deliberately
// resetting state at every callback. It exists to produce the shortest
// counterexample for the invalid reset-phase implementation.
func CheckResetExhaustive(k Kernel, maxLength int) (BoundaryResult, error) {
	if err := k.Validate(); err != nil {
		return BoundaryResult{}, err
	}
	if maxLength < 0 || maxLength > 12 {
		return BoundaryResult{}, fmt.Errorf("%w: maxLength outside 0..12", ErrInvalidKernel)
	}
	cases := 0
	for length := 1; length <= maxLength; length++ {
		sequenceCount := 1
		for range length {
			sequenceCount *= len(k.Inputs)
		}
		for code := 0; code < sequenceCount; code++ {
			sequence := make([]byte, length)
			value := code
			for i := range sequence {
				sequence[i] = k.Inputs[value%len(k.Inputs)]
				value /= len(k.Inputs)
			}
			batch, err := Batch(k, sequence)
			if err != nil {
				return BoundaryResult{}, err
			}
			for mask := 0; mask < 1<<(length-1); mask++ {
				blocks := splitSequence(sequence, mask)
				got, err := RunBlocksReset(k, blocks)
				if err != nil {
					return BoundaryResult{}, err
				}
				cases++
				if got.State != batch.State || !slices.Equal(got.Output, batch.Output) {
					return BoundaryResult{Cases: cases, Witness: &Witness{
						Sequence: append([]byte(nil), sequence...),
						Blocks:   cloneBlocks(blocks),
						Want:     cloneResult(batch),
						Got:      cloneResult(got),
					}}, nil
				}
			}
		}
	}
	return BoundaryResult{Cases: cases}, nil
}

func VerifyWitness(k Kernel, witness Witness) (bool, error) {
	batch, err := Batch(k, witness.Sequence)
	if err != nil {
		return false, err
	}
	got, err := RunBlocks(k, k.Initial, witness.Blocks)
	if err != nil {
		return false, err
	}
	return batch.State == got.State && slices.Equal(batch.Output, got.Output), nil
}

func splitSequence(sequence []byte, mask int) [][]byte {
	if len(sequence) == 0 {
		return nil
	}
	blocks := make([][]byte, 0, len(sequence))
	start := 0
	for position := 1; position < len(sequence); position++ {
		if mask&(1<<(position-1)) != 0 {
			blocks = append(blocks, append([]byte(nil), sequence[start:position]...))
			start = position
		}
	}
	blocks = append(blocks, append([]byte(nil), sequence[start:]...))
	return blocks
}

func cloneBlocks(blocks [][]byte) [][]byte {
	out := make([][]byte, len(blocks))
	for i, block := range blocks {
		out[i] = append([]byte(nil), block...)
	}
	return out
}

func cloneResult(result Result) Result {
	return Result{State: result.State, Output: append([]byte(nil), result.Output...)}
}
