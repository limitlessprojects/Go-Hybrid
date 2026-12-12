package pipeline

import (
	"testing"
)

func TestAt(t *testing.T) {
	// Test case from issue description: 3-to-2 stage
	stages := []Stage{
		{
			Name:        "Stage1",
			InputArity:  3,
			OutputArity: 2,
			Dependencies: [][]int{
				{0, 1}, // Output lane 0 depends on input lanes 0 and 1
				{2},    // Output lane 1 depends on input lane 2
			},
		},
	}

	// Mock source that returns input values 0, 1, 2, ..., N
	mockSource := &MockReaderAt{
		inputs: []uint32{0, 1, 2, 3, 4, 5, 6, 7, 8},
	}

	pipeline := NewPipeline(mockSource, stages...)

	tests := []struct {
		name     string
		k        int
		expected []uint32
	}{
		{
			name:     "Input 0-8, output 0",
			k:        0,
			expected: []uint32{0, 1},
		},
		{
			name:     "Input 0-8, output 1",
			k:        1,
			expected: []uint32{2, 3},
		},
		{
			name:     "Input 0-8, output 2",
			k:        2,
			expected: []uint32{4, 5},
		},
		{
			name:     "Input 0-8, output 3",
			k:        3,
			expected: []uint32{6, 7},
		},
		{
			name:     "Input 0-8, output 4",
			k:        4,
			expected: []uint32{8, 0}, // Wrap around
		},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			result, err := pipeline.At(test.k)
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if len(result) != len(test.expected) {
				t.Fatalf("wrong result length: got %d, want %d", len(result), len(test.expected))
			}
			for i := range result {
				if result[i] != test.expected[i] {
					t.Errorf("result[%d] = %d, want %d", i, result[i], test.expected[i])
				}
			}
		})
	}
}

// MockReaderAt is a test double for ReaderAt
type MockReaderAt struct {
	inputs []uint32
}

func (m *MockReaderAt) ReadAt(pos int) (uint32, error) {
	if pos < 0 || pos >= len(m.inputs) {
		return 0, fmt.Errorf("out of bounds: %d", pos)
	}
	return m.inputs[pos], nil
}