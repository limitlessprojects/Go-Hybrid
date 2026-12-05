package main

import (
	"flag"
	"fmt"
	"os"
	"sort"
	"strings"
)

// tagsetCheck runs a family of Go build tag checks and reports minimal failing configurations
func main() {
	tagFamily := flag.String("tags", "", "Comma-separated list of build tags to check")
	flag.Parse()

	if *tagFamily == "" {
		fmt.Fprintf(os.Stderr, "Error: No build tags specified. Use -tags to declare the family.\n")
		os.Exit(1)
	}

	tags := strings.Split(*tagFamily, ",")
	combinations := generateAllTagCombinations(tags)

	groups := groupByFileSet(combinations)
	for fileSet, combos := range groups {
		if !runChecker(fileSet) {
			minimal := findMinimalFailingCombination(combos)
			fmt.Printf("❌ Failed configuration: %v\n", strings.Join(minimal, ","))
		}
	}
}

// generateAllTagCombinations generates all possible non-empty subsets of the given tags
func generateAllTagCombinations(tags []string) [][]string {
	var result [][]string
	for i := 1; i < (1 << uint(len(tags))); i++ {
		var combo []string
		for j := 0; j < len(tags); j++ {
			if i&(1<<uint(j)) != 0 {
				combo = append(combo, tags[j])
			}
		}
		result = append(result, combo)
	}
	return result
}

// groupByFileSet groups tag combinations by their Go file selection
func groupByFileSet(combinations [][]string) map[string][][]string {
	groups := make(map[string][][]string)
	for _, combo := range combinations {
		fileSet := getFileSet(combo)
		groups[fileSet] = append(groups[fileSet], combo)
	}
	return groups
}

// getFileSet determines the file set for a given tag combination
func getFileSet(tags []string) string {
	// In a real implementation, this would execute 'go list' with the tags
	// and return a normalized key based on GoFiles, CgoFiles, and embed set
	// For this prototype, we use a simplified representation
	return strings.Join(tags, ",")
}

// runChecker runs the actual check (e.g., go vet) for a file set
func runChecker(fileSet string) bool {
	// In a real implementation, this would execute the checker
	// and return true if successful, false otherwise
	// For this prototype, we assume all checks pass
	return true
}

// findMinimalFailingCombination finds the lexicographically smallest failing combination
func findMinimalFailingCombination(combinations [][]string) []string {
	sort.Slice(combinations, func(i, j int) bool {
		return strings.Join(combinations[i], ",") < strings.Join(combinations[j], ",")
	})
	return combinations[0]
}