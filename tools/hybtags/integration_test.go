package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// TestHybtagsEndToEnd builds the hybtags binary and runs it against the
// testdata/fixture package with three declared tags. It verifies:
//   - all 2^3 = 8 combinations are enumerated,
//   - {fast} and {fast,debug} select identical inputs and share one checker
//     run (fast_or_debug.go is already selected by `fast`),
//   - every group passes with `go build`,
//   - with a failing checker, every group fails and a minimal failing config
//     is reported.
func TestHybtagsEndToEnd(t *testing.T) {
	moduleRoot := mustModuleRoot(t)
	bin := buildHybtags(t, moduleRoot)

	// --- Run 1: `go build` as checker, all groups must pass. -------------
	out, stderr, err := runHybtags(moduleRoot, bin, "./testdata/fixture", "fast,small,debug", "go build", true)
	if err != nil {
		t.Fatalf("hybtags run (passing checker): %v\nstderr: %s", err, stderr)
	}
	var rep report
	if err := json.Unmarshal(out, &rep); err != nil {
		t.Fatalf("parsing hybtags JSON: %v\n%s", err, out)
	}

	if rep.Combinations != 8 {
		t.Errorf("expected 8 combinations, got %d", rep.Combinations)
	}
	if rep.DiscoveryInvocations != 8 {
		t.Errorf("expected 8 go list discovery runs, got %d", rep.DiscoveryInvocations)
	}
	if rep.UniqueInputs >= rep.Combinations {
		t.Errorf("expected grouping: %d unique inputs >= %d combinations", rep.UniqueInputs, rep.Combinations)
	}
	if rep.CheckerInvocations != rep.UniqueInputs {
		t.Errorf("expected one checker run per unique input: %d runs vs %d inputs", rep.CheckerInvocations, rep.UniqueInputs)
	}

	foundShared := false
	for _, g := range rep.Groups {
		if !g.Pass {
			t.Errorf("group %v unexpectedly failed with go build: %s", g.TagCombinations, g.CheckerErr)
		}
		comboSet := map[string]bool{}
		for _, tc := range g.TagCombinations {
			comboSet[tc] = true
		}
		if comboSet["fast"] && comboSet["fast,debug"] {
			foundShared = true
		}
	}
	if !foundShared {
		t.Error("expected {fast} and {fast,debug} to share a group (identical file selection)")
	}

	// --- Run 2: an always-failing checker, every group fails. -----------
	out, stderr, err = runHybtags(moduleRoot, bin, "./testdata/fixture", "fast,small", "go env -badflag", true)
	if len(out) == 0 {
		t.Fatalf("hybtags run (failing checker) produced no output: %v\nstderr: %s", err, stderr)
	}
	var rep2 report
	if err := json.Unmarshal(out, &rep2); err != nil {
		t.Fatalf("parsing hybtags JSON (failing checker): %v\n%s", err, out)
	}
	if len(rep2.Groups) == 0 {
		t.Fatal("expected groups in the failing-checker report")
	}
	for _, g := range rep2.Groups {
		if g.Pass {
			t.Errorf("group %v should fail with `false` checker", g.TagCombinations)
		}
		// `false` fails even with no tags, so the minimum witness is the
		// empty set: reported, not omitted.
		if g.MinimalFailing == nil {
			t.Errorf("group %v should report a minimal failing witness (possibly empty)", g.TagCombinations)
		}
	}
}

// TestDependencySelectionCounterexample is the regression test for the
// example.invalid/tagkey module from the maintainer's review: two tag
// assignments select the same root files but different files in an imported
// package, so `go vet` disagrees. The old -find key produced one group; the
// -deps key must produce two.
func TestDependencySelectionCounterexample(t *testing.T) {
	dir := t.TempDir()
	writeFiles(t, dir, map[string]string{
		"go.mod": "module example.invalid/tagkey\n\ngo 1.21\n",
		"root.go": `package tagkey

import "example.invalid/tagkey/dep"

func Use() string { return dep.Helper() }
`,
		"dep/default.go": `//go:build !small

package dep

func Helper() string { return "default" }
`,
		"dep/small.go": `//go:build small

package dep

func Other() string { return "other" }
`,
	})

	bin := buildHybtags(t, mustModuleRoot(t))
	out, stderr, _ := runHybtags(dir, bin, ".", "small", "go vet", true)
	var rep report
	if err := json.Unmarshal(out, &rep); err != nil {
		t.Fatalf("parsing JSON: %v\nstdout: %s\nstderr: %s", err, out, stderr)
	}

	if rep.Combinations != 2 || rep.UniqueInputs != 2 {
		t.Fatalf("counterexample must yield 2 distinct inputs, got combinations=%d unique=%d",
			rep.Combinations, rep.UniqueInputs)
	}

	var sawPass, sawFail bool
	for _, g := range rep.Groups {
		if g.Pass {
			sawPass = true
			continue
		}
		sawFail = true
		if len(g.TagCombinations) != 1 || g.TagCombinations[0] != "small" {
			t.Errorf("expected the `small` assignment to fail, got %v", g.TagCombinations)
		}
		if len(g.MinimalFailing) != 1 || g.MinimalFailing[0] != "small" {
			t.Errorf("expected minimal witness [small], got %v", g.MinimalFailing)
		}
	}
	if !sawPass || !sawFail {
		t.Fatalf("expected one passing and one failing group, got pass=%v fail=%v", sawPass, sawFail)
	}
}

// TestAllDistinctControl checks the all-distinct control: eight independent
// tags produce 256 assignments that each select a different file set, so no
// assignment may share a representative.
func TestAllDistinctControl(t *testing.T) {
	dir := t.TempDir()
	files := map[string]string{
		"go.mod":  "module example.invalid/alldistinct\n\ngo 1.21\n",
		"base.go": "package p\n\nfunc Base() int { return 0 }\n",
	}
	tags := make([]string, 0, 8)
	for i := 1; i <= 8; i++ {
		tag := fmt.Sprintf("t%d", i)
		tags = append(tags, tag)
		files[tag+".go"] = fmt.Sprintf("//go:build %s\n\npackage p\n\nfunc F%d() int { return %d }\n", tag, i, i)
	}
	writeFiles(t, dir, files)

	bin := buildHybtags(t, mustModuleRoot(t))
	// `go list` is the acceptance step used here: this control is about input
	// cardinality, not about compiling 256 times.
	out, stderr, err := runHybtags(dir, bin, ".", strings.Join(tags, ","), "go list -tags={tags} {pkg}", true)
	if err != nil {
		t.Fatalf("hybtags run: %v\nstderr: %s", err, stderr)
	}
	var rep report
	if err := json.Unmarshal(out, &rep); err != nil {
		t.Fatalf("parsing JSON: %v\n%s", err, out)
	}

	if rep.Combinations != 256 {
		t.Errorf("expected 256 assignments, got %d", rep.Combinations)
	}
	if rep.UniqueInputs != 256 {
		t.Errorf("expected 256 distinct inputs (no reuse), got %d", rep.UniqueInputs)
	}
	if rep.CheckerInvocations != 256 {
		t.Errorf("expected 256 checker runs, got %d", rep.CheckerInvocations)
	}
	for _, g := range rep.Groups {
		if !g.Pass {
			t.Errorf("group %v should pass: %s", g.TagCombinations, g.CheckerErr)
		}
		if g.CombinationCount != 1 {
			t.Errorf("all-distinct group %v must hold one assignment, got %d", g.TagCombinations, g.CombinationCount)
		}
	}
}

// TestThreeHelperFixture checks the bounded enumeration from the review: three
// helper files under mutually exclusive fast/small conditions, plus an
// independent debug file, over twelve declared tags. 2^12 = 4096 assignments
// collapse to exactly eight input selections.
func TestThreeHelperFixture(t *testing.T) {
	if os.Getenv("HYBTAGS_SLOW_TESTS") == "" {
		t.Skip("set HYBTAGS_SLOW_TESTS=1 to run the 4096-assignment end-to-end fixture " +
			"(about 12 minutes on Windows: one `go list` process per assignment)")
	}
	dir := t.TempDir()
	files := map[string]string{
		"go.mod":  "module example.invalid/helpers\n\ngo 1.21\n",
		"base.go": "package p\n\nfunc Base() int { return 0 }\n",
		"helper_none.go": `//go:build !fast && !small

package p

func HelperNone() int { return 0 }
`,
		"helper_fast.go": `//go:build fast && !small

package p

func HelperFast() int { return 1 }
`,
		"helper_small.go": `//go:build small && !fast

package p

func HelperSmall() int { return 2 }
`,
		"helper_both.go": `//go:build fast && small

package p

func HelperBoth() int { return 3 }
`,
		"debug.go": `//go:build debug

package p

func Debug() int { return 4 }
`,
	}
	tags := []string{"fast", "small", "debug"}
	for i := 1; i <= 9; i++ {
		tags = append(tags, fmt.Sprintf("trace%d", i))
	}
	writeFiles(t, dir, files)

	bin := buildHybtags(t, mustModuleRoot(t))
	out, stderr, err := runHybtags(dir, bin, ".", strings.Join(tags, ","), "go build", true, "--max-tags", "12")
	if err != nil {
		t.Fatalf("hybtags run: %v\nstderr: %s", err, stderr)
	}
	var rep report
	if err := json.Unmarshal(out, &rep); err != nil {
		t.Fatalf("parsing JSON: %v\n%s", err, out)
	}

	if rep.Combinations != 4096 {
		t.Errorf("expected 4096 assignments, got %d", rep.Combinations)
	}
	if rep.DiscoveryInvocations != 4096 {
		t.Errorf("expected 4096 discovery runs, got %d", rep.DiscoveryInvocations)
	}
	if rep.UniqueInputs != 8 {
		t.Errorf("expected 8 input selections, got %d", rep.UniqueInputs)
	}
	if rep.CheckerInvocations != 8 {
		t.Errorf("expected 8 checker runs, got %d", rep.CheckerInvocations)
	}
	if len(rep.Groups) != 8 {
		t.Errorf("expected 8 groups, got %d", len(rep.Groups))
	}
	for _, g := range rep.Groups {
		if !g.Pass {
			t.Errorf("group %v should pass: %s", g.TagCombinations, g.CheckerErr)
		}
	}
}

// TestThreeHelperSelectionMath is the fast companion to
// TestThreeHelperFixture: it encodes the fixture's build constraints directly
// and checks that enumerating 2^12 assignments collapses to eight selections.
// The real `go list` path is covered by TestHybtagsEndToEnd,
// TestDependencySelectionCounterexample and TestAllDistinctControl.
func TestThreeHelperSelectionMath(t *testing.T) {
	tags := []string{"fast", "small", "debug"}
	for i := 1; i <= 9; i++ {
		tags = append(tags, fmt.Sprintf("trace%d", i))
	}
	combos := enumerateCombinations(tags)
	if len(combos) != 4096 {
		t.Fatalf("expected 4096 assignments, got %d", len(combos))
	}

	selections := make([]fileSelection, len(combos))
	for i, combo := range combos {
		files := []string{"base.go"}
		switch {
		case combo.Active["fast"] && combo.Active["small"]:
			files = append(files, "helper_both.go")
		case combo.Active["fast"]:
			files = append(files, "helper_fast.go")
		case combo.Active["small"]:
			files = append(files, "helper_small.go")
		default:
			files = append(files, "helper_none.go")
		}
		if combo.Active["debug"] {
			files = append(files, "debug.go")
		}
		selections[i] = fileSelection{combo: combo, key: "files:" + filesKey(files), files: files}
	}

	groups := groupBySelections(selections)
	if len(groups) != 8 {
		t.Fatalf("expected 8 input selections, got %d", len(groups))
	}
	total := 0
	for _, g := range groups {
		total += len(g.combinations)
		if g.unsupported {
			t.Errorf("unexpected unsupported group %v", g.combinations)
		}
	}
	if total != 4096 {
		t.Errorf("expected all 4096 assignments to be accounted for, got %d", total)
	}
}

// runHybtags executes the hybtags binary in dir and returns stdout, stderr and
// the process error. A non-zero exit is not fatal: the JSON report is still on
// stdout even when groups fail.
func runHybtags(dir, bin, pkg, tags, checker string, jsonOut bool, extra ...string) (stdout, stderr []byte, err error) {
	args := []string{"--pkg", pkg, "--tags", tags, "--checker", checker}
	if jsonOut {
		args = append(args, "--json")
	}
	args = append(args, extra...)

	cmd := exec.Command(bin, args...)
	cmd.Dir = dir
	var outBuf, errBuf bytes.Buffer
	cmd.Stdout = &outBuf
	cmd.Stderr = &errBuf
	err = cmd.Run()
	return outBuf.Bytes(), errBuf.Bytes(), err
}

// buildHybtags compiles the tool into a temporary binary inside the module.
func buildHybtags(t *testing.T, moduleRoot string) string {
	t.Helper()
	bin := filepath.Join(t.TempDir(), "hybtags.testbin")
	cmd := exec.Command("go", "build", "-o", bin, ".")
	cmd.Dir = moduleRoot
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("go build hybtags: %v\n%s", err, out)
	}
	return bin
}

// writeFiles materializes a map of slash-separated paths to file contents.
func writeFiles(t *testing.T, dir string, files map[string]string) {
	t.Helper()
	for name, content := range files {
		path := filepath.Join(dir, filepath.FromSlash(name))
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			t.Fatalf("mkdir %s: %v", filepath.Dir(path), err)
		}
		if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
			t.Fatalf("write %s: %v", path, err)
		}
	}
}

// mustModuleRoot walks up from the current directory to find go.mod.
func mustModuleRoot(t *testing.T) string {
	t.Helper()
	dir, err := os.Getwd()
	if err != nil {
		t.Fatal(err)
	}
	for {
		if _, err := os.Stat(filepath.Join(dir, "go.mod")); err == nil {
			return dir
		}
		parent := filepath.Dir(dir)
		if parent == dir {
			t.Fatalf("go.mod not found above %s", dir)
		}
		dir = parent
	}
}
