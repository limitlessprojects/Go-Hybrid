package main

import (
	"fmt"
	"sort"
	"strings"
	"sync"
)

const numWorkers = 4

func mapWorker(id int, shard []string, partials []map[string]int, wg *sync.WaitGroup) {
	defer wg.Done()
	local := make(map[string]int)
	for _, line := range shard {
		for _, tok := range strings.Fields(line) {
			word := strings.ToLower(tok)
			local[word]++
		}
	}
	partials[id] = local
}

func mergePartials(partials []map[string]int) map[string]int {
	merged := make(map[string]int)
	for _, partial := range partials {
		for k, v := range partial {
			merged[k] += v
		}
	}
	return merged
}

func mapReduce(lines []string, workers int) map[string]int {
	if len(lines) == 0 {
		return make(map[string]int)
	}
	if workers <= 0 {
		workers = 1
	}
	if workers > len(lines) {
		workers = len(lines)
	}

	partials := make([]map[string]int, workers)
	var wg sync.WaitGroup
	chunk := (len(lines) + workers - 1) / workers

	for id := 0; id < workers; id++ {
		start := id * chunk
		if start >= len(lines) {
			break
		}
		end := start + chunk
		if end > len(lines) {
			end = len(lines)
		}
		shard := lines[start:end]
		wg.Add(1)
		go mapWorker(id, shard, partials, &wg)
	}

	wg.Wait()
	return mergePartials(partials)
}

func formatCounts(counts map[string]int) []string {
	var keys []string
	for k := range counts {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	var out []string
	for _, k := range keys {
		out = append(out, fmt.Sprintf("%s: %d", k, counts[k]))
	}
	return out
}

func main() {
	lines := []string{
		"Go Hybrid parallel map reduce",
		"Map workers count tokens locally",
		"Reduce merges partial word maps",
		"Hybrid checks ownership across tasks",
		"Parallel shards avoid shared map writes",
		"Go channels transfer owned results",
		"Word counts stay deterministic and sorted",
		"Map reduce scales across worker shards",
		"Clean ownership prevents data races",
		"Hybrid builds safe concurrent Go",
	}
	counts := mapReduce(lines, numWorkers)
	formatted := formatCounts(counts)
	fmt.Println("unique words:", len(formatted))
	for _, entry := range formatted {
		fmt.Println(entry)
	}
}
