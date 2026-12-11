package streamboundary

import (
	"errors"
	"math/rand"
	"slices"
	"testing"
)

func decimator() Kernel {
	return Kernel{
		Name:    "phase-carry decimator",
		States:  3,
		Initial: 0,
		Inputs:  []byte{0, 1},
		Table: [][]Transition{
			{{Next: 1, Emit: true, Output: 0}, {Next: 1, Emit: true, Output: 1}},
			{{Next: 2}, {Next: 2}},
			{{Next: 0}, {Next: 0}},
		},
	}
}

func TestIssueExhaustiveCount(t *testing.T) {
	result, err := CheckExhaustive(decimator(), 8)
	if err != nil {
		t.Fatal(err)
	}
	if result.Witness != nil {
		t.Fatalf("carry-phase witness: %+v", result.Witness)
	}
	if result.Cases != 43690 {
		t.Fatalf("cases = %d, want 43690", result.Cases)
	}
}

func TestResetPhaseShortestWitness(t *testing.T) {
	result, err := CheckResetExhaustive(decimator(), 8)
	if err != nil {
		t.Fatal(err)
	}
	if result.Witness == nil {
		t.Fatal("reset-phase kernel was accepted")
	}
	witness := *result.Witness
	if len(witness.Sequence) != 2 {
		t.Fatalf("shortest sequence length = %d, want 2: %v", len(witness.Sequence), witness.Sequence)
	}
	if len(witness.Blocks) != 2 || !slices.Equal(append(append([]byte(nil), witness.Blocks[0]...), witness.Blocks[1]...), witness.Sequence) {
		t.Fatalf("shortest two-block witness = %v for %v", witness.Blocks, witness.Sequence)
	}
	if slices.Equal(witness.Want.Output, witness.Got.Output) || witness.Want.State == witness.Got.State {
		t.Fatalf("witness does not distinguish results: want=%+v got=%+v", witness.Want, witness.Got)
	}
	equal, err := VerifyWitness(decimator(), witness)
	if err != nil {
		t.Fatal(err)
	}
	if !equal {
		t.Fatal("carry implementation did not match the batch witness oracle")
	}
}

func TestEmptyCallbacksAreNoOps(t *testing.T) {
	kernel := decimator()
	input := []byte{0, 1, 1, 0, 1, 0, 0, 1}
	want, err := Batch(kernel, input)
	if err != nil {
		t.Fatal(err)
	}
	blocks := [][]byte{{}, {0, 1}, {}, {}, {1}, {0}, {}, {1, 0, 0}, {}, {1}, {}}
	got, err := RunBlocks(kernel, kernel.Initial, blocks)
	if err != nil {
		t.Fatal(err)
	}
	if got.State != want.State || !slices.Equal(got.Output, want.Output) {
		t.Fatalf("empty callbacks changed result: want=%+v got=%+v", want, got)
	}
}

func TestRampBlockWidths(t *testing.T) {
	kernel := decimator()
	const samples = 48000
	ramp := make([]byte, samples)
	for i := range ramp {
		ramp[i] = byte(i & 1)
	}
	batch, err := Batch(kernel, ramp)
	if err != nil {
		t.Fatal(err)
	}
	if len(batch.Output) != 16000 || batch.State != 0 {
		t.Fatalf("batch output=%d state=%d", len(batch.Output), batch.State)
	}

	wantResetCounts := map[int]int{96: 16000, 127: 16252, 128: 16125, 1024: 16031}
	for width, wantReset := range wantResetCounts {
		blocks := fixedBlocks(ramp, width)
		carry, err := RunBlocks(kernel, kernel.Initial, blocks)
		if err != nil {
			t.Fatal(err)
		}
		if carry.State != batch.State || !slices.Equal(carry.Output, batch.Output) {
			t.Fatalf("carry width %d diverged", width)
		}
		reset, err := RunBlocksReset(kernel, blocks)
		if err != nil {
			t.Fatal(err)
		}
		if len(reset.Output) != wantReset {
			t.Fatalf("reset width %d emitted %d, want %d", width, len(reset.Output), wantReset)
		}
	}
}

func TestKernelValidation(t *testing.T) {
	tests := []struct {
		name   string
		mutate func(*Kernel)
	}{
		{name: "zero states", mutate: func(k *Kernel) { k.States = 0 }},
		{name: "bad initial", mutate: func(k *Kernel) { k.Initial = 9 }},
		{name: "duplicate input", mutate: func(k *Kernel) { k.Inputs = []byte{1, 1} }},
		{name: "short table", mutate: func(k *Kernel) { k.Table = k.Table[:2] }},
		{name: "short row", mutate: func(k *Kernel) { k.Table[0] = k.Table[0][:1] }},
		{name: "bad next", mutate: func(k *Kernel) { k.Table[0][0].Next = 9 }},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			kernel := decimator()
			kernel.Table = cloneTable(kernel.Table)
			test.mutate(&kernel)
			if err := kernel.Validate(); !errors.Is(err, ErrInvalidKernel) {
				t.Fatalf("error = %v", err)
			}
		})
	}
}

func TestRandomizedBoundedChecker(t *testing.T) {
	rng := rand.New(rand.NewSource(4926))
	carryAccepted, resetAccepted, resetRejected := 0, 0, 0
	for iteration := 0; iteration < 500; iteration++ {
		states := uint8(1 + rng.Intn(4))
		kernel := Kernel{Name: "random", States: states, Initial: uint8(rng.Intn(int(states))), Inputs: []byte{0, 1}}
		for state := uint8(0); state < states; state++ {
			row := make([]Transition, 2)
			for column := range row {
				emit := rng.Intn(2) == 0
				row[column] = Transition{Next: uint8(rng.Intn(int(states))), Emit: emit}
				if emit {
					row[column].Output = byte(rng.Intn(2))
				}
			}
			kernel.Table = append(kernel.Table, row)
		}
		result, err := CheckExhaustive(kernel, 4)
		if err != nil {
			t.Fatalf("iteration %d: %v", iteration, err)
		}
		if result.Witness == nil {
			carryAccepted++
		} else {
			t.Fatalf("deterministic carry execution rejected iteration %d: %+v", iteration, result.Witness)
		}
		resetResult, err := CheckResetExhaustive(kernel, 4)
		if err != nil {
			t.Fatalf("reset iteration %d: %v", iteration, err)
		}
		if resetResult.Witness == nil {
			resetAccepted++
		} else {
			resetRejected++
		}
	}
	t.Logf("randomized: carry-accepted=%d reset-accepted=%d reset-rejected=%d", carryAccepted, resetAccepted, resetRejected)
	if carryAccepted != 500 || resetRejected == 0 {
		t.Fatal("randomized corpus did not exercise the expected carry/reset outcomes")
	}
}

func FuzzCheckNeverPanics(f *testing.F) {
	f.Add(uint8(3), uint8(0), []byte{0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11}, uint8(4))
	f.Fuzz(func(t *testing.T, states, initial uint8, transitions []byte, maxLength uint8) {
		states = 1 + states%8
		initial %= states
		if len(transitions) > 256 {
			t.Skip()
		}
		kernel := Kernel{Name: "fuzz", States: states, Initial: initial, Inputs: []byte{0, 1}}
		for state := uint8(0); state < states; state++ {
			row := make([]Transition, 2)
			for column := range row {
				value := byte(state*17 + uint8(column)*31)
				if len(transitions) > 0 {
					value = transitions[(int(state)*2+column)%len(transitions)]
				}
				row[column] = Transition{Next: value % states, Emit: value&1 != 0, Output: value & 1}
			}
			kernel.Table = append(kernel.Table, row)
		}
		_, _ = CheckExhaustive(kernel, int(maxLength%6))
		_, _ = CheckResetExhaustive(kernel, int((maxLength/6)%6))
	})
}

func fixedBlocks(input []byte, width int) [][]byte {
	var blocks [][]byte
	for len(input) > 0 {
		n := min(width, len(input))
		blocks = append(blocks, append([]byte(nil), input[:n]...))
		input = input[n:]
	}
	return blocks
}

func cloneTable(table [][]Transition) [][]Transition {
	out := make([][]Transition, len(table))
	for i, row := range table {
		out[i] = append([]Transition(nil), row...)
	}
	return out
}
