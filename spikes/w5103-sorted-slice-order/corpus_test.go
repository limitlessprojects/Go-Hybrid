package sortedorder

import (
	"bytes"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
)

func TestCorpusGeneration(t *testing.T) {
	runs := AllRuns()
	if len(runs) != 2380 {
		t.Fatalf("runs = %d, want 2380", len(runs))
	}
	records := 0
	for _, run := range runs {
		records += len(run)
	}
	if records != 6942 {
		t.Fatalf("stored-key records = %d, want 6942", records)
	}

	for _, order := range []Order{OrderGoCmp, OrderIeeeTotal} {
		sortedRuns := sortAll(t, order, runs)
		for i, run := range runs {
			assertPermutation(t, run, sortedRuns[i])
		}
		path := filepath.Join(t.TempDir(), order.String()+".bin")
		if err := WriteCorpus(path, order, sortedRuns); err != nil {
			t.Fatal(err)
		}
		file, err := os.Open(path)
		if err != nil {
			t.Fatal(err)
		}
		gotOrder, gotRuns, err := ReadCorpus(file)
		_ = file.Close()
		if err != nil {
			t.Fatal(err)
		}
		equal := len(gotRuns) == len(sortedRuns)
		for i := 0; equal && i < len(gotRuns); i++ {
			equal = slices.Equal(gotRuns[i], sortedRuns[i])
		}
		if gotOrder != order || !equal {
			t.Fatalf("%s corpus did not round trip", order)
		}
	}
}

func TestRustConsumerCheckedAndCrossOrder(t *testing.T) {
	consumer := buildRustConsumer(t)
	for _, producerOrder := range []Order{OrderGoCmp, OrderIeeeTotal} {
		runs := sortAll(t, producerOrder, AllRuns())
		path := filepath.Join(t.TempDir(), producerOrder.String()+".bin")
		if err := WriteCorpus(path, producerOrder, runs); err != nil {
			t.Fatal(err)
		}

		matching := runConsumer(t, consumer, producerOrder.String(), path, "")
		assertStat(t, matching, "runs", 2380)
		assertStat(t, matching, "accepted_runs", 2380)
		assertStat(t, matching, "rejected_runs", 0)
		assertStat(t, matching, "sorted_under_expected", 2380)
		assertStat(t, matching, "all_store_total", 6942)
		assertStat(t, matching, "all_store_hits", 6942)
		assertStat(t, matching, "absent_total", 4760)
		assertStat(t, matching, "absent_hits", 0)

		other := OrderIeeeTotal
		if producerOrder == OrderIeeeTotal {
			other = OrderGoCmp
		}
		runConsumerError(t, consumer, other.String(), path, "")
		cross := runConsumer(t, consumer, other.String(), path, "--force-order")
		assertStat(t, cross, "all_store_total", 6942)
		if hits := mustStat(t, cross, "all_store_hits"); hits >= 6942 {
			t.Fatalf("cross-order lookup under %s found every stored key: %d", producerOrder, hits)
		}
		assertStat(t, cross, "absent_hits", 0)

		audited := runConsumer(t, consumer, other.String(), path, "--audit-adjacent")
		sortedRuns := mustStat(t, audited, "sorted_under_expected")
		accepted := mustStat(t, audited, "accepted_runs")
		rejected := mustStat(t, audited, "rejected_runs")
		if accepted != sortedRuns || accepted+rejected != 2380 {
			t.Fatalf("audit partition accepted=%d rejected=%d sorted=%d", accepted, rejected, sortedRuns)
		}
		if mustStat(t, audited, "accepted_store_hits") != mustStat(t, audited, "accepted_store_total") {
			t.Fatalf("audited same-backing lookup missed a stored key: %s", audited)
		}

		t.Logf("producer=%s matching=%s cross=%s audit=%s", producerOrder, matching, cross, audited)
	}
}

func assertPermutation(t *testing.T, before, after []uint64) {
	t.Helper()
	if len(before) != len(after) {
		t.Fatalf("sort changed run length %d -> %d", len(before), len(after))
	}
	counts := make(map[uint64]int, len(before))
	for _, bits := range before {
		counts[bits]++
	}
	for _, bits := range after {
		counts[bits]--
	}
	for bits, count := range counts {
		if count != 0 {
			t.Fatalf("sort changed bit pattern %016x by %d", bits, count)
		}
	}
}

func sortAll(t *testing.T, order Order, runs [][]uint64) [][]uint64 {
	t.Helper()
	out := make([][]uint64, len(runs))
	for i, run := range runs {
		sorted, err := SortBits(order, run)
		if err != nil {
			t.Fatal(err)
		}
		out[i] = sorted
	}
	return out
}

var buildState struct {
	once   sync.Once
	binary string
	output []byte
	err    error
}

func buildRustConsumer(t *testing.T) string {
	t.Helper()
	buildState.once.Do(func() {
		cmd := exec.Command("cargo", "build", "--quiet", "--manifest-path", "rust-consumer/Cargo.toml")
		buildState.output, buildState.err = cmd.CombinedOutput()
		buildState.binary = filepath.Join("rust-consumer", "target", "debug", "sorted-consumer")
	})
	if buildState.err != nil {
		t.Fatalf("build Rust consumer: %v\n%s", buildState.err, buildState.output)
	}
	return buildState.binary
}

var statPattern = regexp.MustCompile(`([a-z_]+)=([0-9]+)`)

func runConsumer(t *testing.T, binary, expected, path string, extra string) string {
	t.Helper()
	args := []string{"--expect", expected}
	if extra != "" {
		args = append(args, extra)
	}
	args = append(args, path)
	output, err := exec.Command(binary, args...).CombinedOutput()
	if err != nil {
		t.Fatalf("consumer %v: %v\n%s", args, err, output)
	}
	return string(bytes.TrimSpace(output))
}

func runConsumerError(t *testing.T, binary, expected, path string, extra string) {
	t.Helper()
	args := []string{"--expect", expected}
	if extra != "" {
		args = append(args, extra)
	}
	args = append(args, path)
	output, err := exec.Command(binary, args...).CombinedOutput()
	if err == nil {
		t.Fatalf("consumer %v accepted a descriptor mismatch:\n%s", args, output)
	}
	if !strings.Contains(string(output), "descriptor mismatch") {
		t.Fatalf("consumer %v failed without descriptor mismatch:\n%s", args, output)
	}
}

func FuzzReadCorpusNeverPanics(f *testing.F) {
	path := filepath.Join(f.TempDir(), "seed.bin")
	if err := WriteCorpus(path, OrderGoCmp, [][]uint64{{0, 1}, {}}); err != nil {
		f.Fatal(err)
	}
	seed, err := os.ReadFile(path)
	if err != nil {
		f.Fatal(err)
	}
	f.Add(seed)
	f.Add([]byte("SORD"))
	f.Fuzz(func(t *testing.T, data []byte) {
		if len(data) > 1<<20 {
			t.Skip()
		}
		_, _, _ = ReadCorpus(bytes.NewReader(data))
	})
}

func mustStat(t *testing.T, line, key string) int {
	t.Helper()
	for _, match := range statPattern.FindAllStringSubmatch(line, -1) {
		if match[1] == key {
			value, err := strconv.Atoi(match[2])
			if err != nil {
				t.Fatal(err)
			}
			return value
		}
	}
	t.Fatalf("missing %s in %q", key, line)
	return 0
}

func assertStat(t *testing.T, line, key string, want int) {
	t.Helper()
	if got := mustStat(t, line, key); got != want {
		t.Fatalf("%s=%d, want %d in %s", key, got, want, fmt.Sprint(line))
	}
}
