package main

import (
	"testing"
)

func TestGenerateAllTagCombinations(t *testing.T) {
	tests := []struct {
		name     string
		input    []string
		expected [][]string
	}{
		{
			name:    "Single tag",
			input:   []string{"a"},
			expected: [][]string{{"a"}},
		},
		{
			name:    "Two tags",
			input:   []string{"a", "b"},
			expected: [][]string{{"a"}, {"b"}, {"a", "b"}},
		},
		{
			name:    "Three tags",
			input:   []string{"a", "b", "c"},
			expected: [][]string{
				{"a"}, {"b"}, {"c"}, {"a", "b"}, {"a", "c"}, {"b", "c"}, {"a", "b", "c"},
			},
		},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			result := generateAllTagCombinations(test.input)
			if len(result) != len(test.expected) {
				t.Fatalf("Expected %d combinations, got %d", len(test.expected), len(result))
			}

			for i := range result {
				if !equal(result[i], test.expected[i]) {
					t.Errorf("Combination %d mismatch: got %v, want %v", i, result[i], test.expected[i])
				}
			}
		})
	}
}

func equal(a, b []string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}