import "fmt"
import "sort"
import "strings"

const num_workers = 4

fn map_worker(shard []string, out chan<- map[string]int) {
    local := map[string]int{}
    for _, line in shard {
        for _, tok in strings.fields(line) {
            word := strings.to_lower(tok)
            local[word]++
        }
    }
    out <- move local
}

fn merge_partials(partials []map[string]int) map[string]int {
    merged := map[string]int{}
    for _, partial in partials {
        for k, v in partial {
            merged[k] += v
        }
    }
    return merged
}

fn map_reduce(lines []string, workers int) map[string]int {
    if len(lines) == 0 {
        return map[string]int{}
    }
    if workers <= 0 {
        workers = 1
    }
    if workers > len(lines) {
        workers = len(lines)
    }

    out := make(chan map[string]int, workers)
    chunk := (len(lines) + workers - 1) / workers
    launched := 0

    for id in 0..workers {
        start := id * chunk
        if start >= len(lines) {
            break
        }
        end := start + chunk
        if end > len(lines) {
            end = len(lines)
        }
        shard := make([]string, end-start)
        for j in 0..(end - start) {
            line := lines[start+j]
            shard[j] = line
        }
        launched++
        task map_worker(move shard, out)
    }

    partials := make([]map[string]int, launched)
    for i in 0..launched {
        partials[i] = <-out
    }
    return merge_partials(partials)
}

fn format_counts(counts map[string]int) []string {
    var keys []string
    for k, _ in counts {
        keys = append(keys, k)
    }
    sort.strings(keys)
    var out []string
    for _, k in keys {
        out = append(out, fmt.sprintf("%s: %d", k, counts[k]))
    }
    return out
}

fn main() {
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
    counts := map_reduce(lines, num_workers)
    formatted := format_counts(counts)
    fmt.println("unique words:", len(formatted))
    for _, entry in formatted {
        fmt.println(entry)
    }
}
