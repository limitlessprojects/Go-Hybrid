// Command hybtags checks a declared family of Go build tags and returns a
// minimal failing configuration for each failing combination.
//
// Given a package and a finite set of user build tags (e.g. fast, small),
// hybtags enumerates every 2^n tag assignment, asks `go list -deps` which
// package/file inputs each assignment selects, groups assignments that select
// identical inputs (they share one checker run), runs the checker once per
// group, and reports — for every failing group — a minimum-cardinality tag
// subset that still fails.
//
// This implements the Wildcard Track proposal in issue #4726:
// "Check a declared family of Go build tags and return a minimal failing
// configuration."
//
// The grouping key is derived from `go list -deps -e -json`, which exposes
// dependency-level file selection changes. A key built only from the root
// package's GoFiles is insufficient: two assignments can agree on the root
// files while selecting different files in an imported package.
//
// Usage:
//
//	hybtags --pkg ./mypkg --tags fast,small,debug
//	hybtags --pkg ./mypkg --tags fast,small --checker "go vet"
//	hybtags --pkg ./mypkg --tags fast,small --json
//	hybtags --pkg ./mypkg --tags a,b,c --max-tags 10
//
// --checker accepts a command template. `{tags}` and `{pkg}` are replaced with
// the comma-separated active tags and the package argument. When the template
// contains no placeholders, `-tags` and the package are appended (the legacy
// behaviour).
//
// Exit code is 0 when every group passes, 1 when at least one group fails or
// cannot be resolved, and 2 on usage errors.
package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"os"
	"os/exec"
	"runtime"
	"sort"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

// Combination is one assignment of the declared build tags: the tags that are
// active ("on") for that build.
type Combination struct {
	Tags   []string        // active tags, in declared order
	Active map[string]bool // membership lookup
}

// Label renders the active tags for reports. The all-off assignment prints as
// "<none>" so it is never confused with an empty field.
func (c Combination) Label() string {
	if len(c.Tags) == 0 {
		return "<none>"
	}
	return strings.Join(c.Tags, ",")
}

// fileSelection is the result of asking `go list -deps` which package/file
// inputs a tag assignment selects.
type fileSelection struct {
	combo Combination
	key   string   // hash of the full dependency selection
	files []string // root package files (sorted), for human-readable reports
	err   error    // non-nil when the selection cannot be resolved
}

// group clusters combinations that select identical inputs, plus the checker
// outcome for that shared input. Unsupported selections never share a group.
type group struct {
	key            string        // canonical selection fingerprint
	files          []string      // root package files (sorted)
	combinations   []Combination // all tag assignments mapping to this input
	unsupported    bool          // selection could not be resolved
	unsupportedErr string        // why the selection is unsupported
	pass           bool          // checker result for the group
	checkerOut     string        // checker stdout+stderr
	checkerErr     string        // checker failure detail
	minimalFailing []string      // minimum failing tag subset (only when !pass)
}

// pkgView is the subset of `go list -json` output that participates in the
// selection key. Slices are canonicalized (sorted) before hashing.
type pkgView struct {
	ImportPath     string   `json:"ImportPath"`
	GoFiles        []string `json:"GoFiles"`
	CgoFiles       []string `json:"CgoFiles"`
	EmbedFiles     []string `json:"EmbedFiles"`
	IgnoredGoFiles []string `json:"IgnoredGoFiles"`
	Error          *struct {
		Err string `json:"Err"`
	} `json:"Error,omitempty"`
}

// flags
var (
	pkgFlag     = flag.String("pkg", ".", "package directory to check")
	tagsFlag    = flag.String("tags", "", "comma-separated declared user build tags")
	checkerFlag = flag.String("checker", "go build", "checker command template ({tags} and {pkg} are substituted)")
	jsonFlag    = flag.Bool("json", false, "emit a JSON report")
	verboseFlag = flag.Bool("v", false, "log each checker invocation")
	maxTagsFlag = flag.Int("max-tags", 8, "maximum number of declared tags (2^n assignments)")
	jobsFlag    = flag.Int("jobs", 0, "parallel discovery workers (0 = number of CPUs, capped at 16)")
)

func main() {
	flag.Parse()

	tagList := parseTags(*tagsFlag)
	if len(tagList) == 0 {
		fmt.Fprintln(os.Stderr, "hybtags: no build tags declared (use --tags fast,small,...)")
		os.Exit(2)
	}
	if *maxTagsFlag < 1 {
		fmt.Fprintln(os.Stderr, "hybtags: --max-tags must be at least 1")
		os.Exit(2)
	}
	if len(tagList) > *maxTagsFlag {
		fmt.Fprintf(os.Stderr, "hybtags: %d declared tags exceed --max-tags=%d (2^%d assignments)\n",
			len(tagList), *maxTagsFlag, len(tagList))
		os.Exit(2)
	}

	env := environmentInfo()
	start := time.Now()

	// 1. Enumerate every 2^n tag assignment.
	combos := enumerateCombinations(tagList)

	// 2. For each assignment, ask `go list -deps` which inputs it selects.
	discoveryStart := time.Now()
	selections, discoveryInv := discoverAll(*pkgFlag, combos, discoveryWorkers(*jobsFlag))
	discoveryTime := time.Since(discoveryStart)

	// 3. Group assignments that select identical inputs. Unsupported
	//    selections are isolated so they can never share a representative.
	groups := groupBySelections(selections)

	// 4. Run the checker once per supported input (one run per group).
	checkerStart := time.Now()
	checkerInv := 0
	for i := range groups {
		g := groups[i]
		if g.unsupported {
			continue
		}
		rep := g.combinations[0]
		pass, out, errOut := runCheckerTemplate(*checkerFlag, *pkgFlag, rep.Tags)
		checkerInv++
		g.pass = pass
		g.checkerOut = out
		g.checkerErr = errOut
		if *verboseFlag {
			fmt.Fprintf(os.Stderr, "hybtags: checker %q -> %v (tags=%s)\n", *checkerFlag, pass, rep.Label())
		}

		// 5. For each failing group, find a minimum-cardinality failing
		//    tag subset, exhaustive over increasing cardinality.
		if !pass {
			min, used := findMinimalFailing(rep.Tags, func(tags []string) (bool, string, string) {
				return runCheckerTemplate(*checkerFlag, *pkgFlag, tags)
			})
			checkerInv += used
			g.minimalFailing = min
		}
	}
	checkerTime := time.Since(checkerStart)
	wall := time.Since(start)

	unsupportedInputs := 0
	for _, g := range groups {
		if g.unsupported {
			unsupportedInputs++
		}
	}

	// 6. Emit the report.
	rep := report{
		Package:              *pkgFlag,
		DeclaredTags:         tagList,
		MaxTags:              *maxTagsFlag,
		Combinations:         len(combos),
		UniqueInputs:         len(groups) - unsupportedInputs,
		UnsupportedInputs:    unsupportedInputs,
		DiscoveryInvocations: int(discoveryInv),
		DiscoveryTime:        discoveryTime.String(),
		CheckerInvocations:   checkerInv,
		CheckerTime:          checkerTime.String(),
		Checker:              *checkerFlag,
		Environment:          env,
		WallTime:             wall.String(),
		Groups:               make([]groupReport, 0, len(groups)),
	}
	for _, g := range groups {
		rep.Groups = append(rep.Groups, groupReport{
			Key:              g.key,
			Files:            g.files,
			CombinationCount: len(g.combinations),
			TagCombinations:  tagCombos(g.combinations),
			Unsupported:      g.unsupported,
			UnsupportedError: g.unsupportedErr,
			Pass:             g.pass,
			CheckerOut:       g.checkerOut,
			CheckerErr:       g.checkerErr,
			MinimalFailing:   g.minimalFailing,
		})
	}

	if *jsonFlag {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", "  ")
		if err := enc.Encode(rep); err != nil {
			fmt.Fprintf(os.Stderr, "hybtags: encoding report: %v\n", err)
			os.Exit(1)
		}
	} else {
		printReport(rep)
	}

	for _, g := range rep.Groups {
		if g.Unsupported || !g.Pass {
			os.Exit(1)
		}
	}
}

// parseTags splits a comma-separated tag list, trimming whitespace and
// dropping empty entries. Duplicate tags are collapsed, preserving first
// occurrence order.
func parseTags(s string) []string {
	seen := make(map[string]bool)
	var out []string
	for _, t := range strings.Split(s, ",") {
		t = strings.TrimSpace(t)
		if t == "" || seen[t] {
			continue
		}
		seen[t] = true
		out = append(out, t)
	}
	return out
}

// enumerateCombinations returns every 2^n assignment of the declared tags,
// ordered so that the all-off assignment comes first and tags are added in
// declared order.
func enumerateCombinations(tags []string) []Combination {
	n := len(tags)
	total := 1 << n
	combos := make([]Combination, total)
	for mask := 0; mask < total; mask++ {
		active := make(map[string]bool, n)
		var activeTags []string
		for i := 0; i < n; i++ {
			if mask&(1<<i) != 0 {
				active[tags[i]] = true
				activeTags = append(activeTags, tags[i])
			}
		}
		combos[mask] = Combination{Tags: activeTags, Active: active}
	}
	return combos
}

// discoveryWorkers resolves the worker count for parallel discovery.
func discoveryWorkers(jobs int) int {
	if jobs > 0 {
		return jobs
	}
	n := runtime.NumCPU()
	if n < 1 {
		n = 1
	}
	if n > 16 {
		n = 16
	}
	return n
}

// discoverAll asks `go list -deps` for every combination. Results are stored
// by index so grouping stays deterministic despite parallel discovery.
func discoverAll(pkg string, combos []Combination, workers int) ([]fileSelection, int64) {
	selections := make([]fileSelection, len(combos))
	var invocations int64
	if workers < 1 {
		workers = 1
	}
	index := make(chan int)
	var wg sync.WaitGroup
	for w := 0; w < workers; w++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for i := range index {
				key, files, err := listSelection(pkg, combos[i].Tags)
				selections[i] = fileSelection{combo: combos[i], key: key, files: files, err: err}
				atomic.AddInt64(&invocations, 1)
			}
		}()
	}
	for i := range combos {
		index <- i
	}
	close(index)
	wg.Wait()
	return selections, atomic.LoadInt64(&invocations)
}

// listSelection runs `go list -deps -e -json -tags <tags> <pkg>` and returns a
// canonical fingerprint of the selected package/file sets plus the root
// package's Go files. -e keeps a single broken assignment from aborting the
// enumeration; a package with a load error is reported as an error so it can
// be marked unsupported.
func listSelection(pkg string, tags []string) (string, []string, error) {
	args := []string{"list", "-deps", "-e", "-json"}
	if len(tags) > 0 {
		args = append(args, "-tags", strings.Join(tags, ","))
	}
	args = append(args, pkg)

	cmd := exec.Command("go", args...)
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	out, runErr := cmd.Output()
	if len(out) == 0 {
		if runErr != nil {
			return "", nil, fmt.Errorf("go list failed: %v: %s", runErr, strings.TrimSpace(stderr.String()))
		}
		return "", nil, fmt.Errorf("go list returned no output")
	}

	dec := json.NewDecoder(bytes.NewReader(out))
	views := make([]pkgView, 0, 16)
	for {
		var v pkgView
		err := dec.Decode(&v)
		if err == io.EOF {
			break
		}
		if err != nil {
			return "", nil, fmt.Errorf("parsing go list output: %w", err)
		}
		if v.Error != nil && v.Error.Err != "" {
			return "", nil, fmt.Errorf("cannot resolve %s: %s", v.ImportPath, v.Error.Err)
		}
		sort.Strings(v.GoFiles)
		sort.Strings(v.CgoFiles)
		sort.Strings(v.EmbedFiles)
		sort.Strings(v.IgnoredGoFiles)
		views = append(views, v)
	}
	if len(views) == 0 {
		return "", nil, fmt.Errorf("go list returned no packages")
	}

	// `go list -deps` emits dependencies before the named package.
	root := views[len(views)-1]
	files := append([]string(nil), root.GoFiles...)
	files = append(files, root.CgoFiles...)
	files = append(files, root.EmbedFiles...)
	sort.Strings(files)

	sort.Slice(views, func(i, j int) bool { return views[i].ImportPath < views[j].ImportPath })
	canonical, err := json.Marshal(views)
	if err != nil {
		return "", nil, fmt.Errorf("encoding selection key: %w", err)
	}
	sum := sha256.Sum256(canonical)
	return hex.EncodeToString(sum[:]), files, nil
}

// groupBySelections clusters selections by identical input fingerprints.
// Selections that errored are each placed in their own group, marked
// unsupported, so they never share a representative or a checker run.
func groupBySelections(selections []fileSelection) []*group {
	byKey := make(map[string]*group)
	var ordered []*group

	for i, sel := range selections {
		if sel.err != nil {
			ordered = append(ordered, &group{
				key:            fmt.Sprintf("unsupported:%d", i),
				files:          sel.files,
				combinations:   []Combination{sel.combo},
				unsupported:    true,
				unsupportedErr: sel.err.Error(),
			})
			continue
		}
		g, ok := byKey[sel.key]
		if !ok {
			g = &group{key: sel.key, files: sel.files}
			byKey[sel.key] = g
			ordered = append(ordered, g)
		}
		g.combinations = append(g.combinations, sel.combo)
	}
	return ordered
}

// groupByFiles is kept for tests and callers that only have file lists; it
// derives a key from the sorted file set before grouping.
func groupByFiles(selections []fileSelection) []*group {
	for i := range selections {
		if selections[i].key == "" && selections[i].err == nil {
			selections[i].key = "files:" + filesKey(selections[i].files)
		}
	}
	return groupBySelections(selections)
}

// filesKey returns a canonical, order-independent fingerprint for a file list.
func filesKey(files []string) string {
	canonical := append([]string(nil), files...)
	sort.Strings(canonical)
	return strings.Join(canonical, "\x00")
}

// checkerCommand expands a checker template into a binary and arguments.
// `{tags}` becomes the comma-separated active tags and `{pkg}` the package.
// Without placeholders, -tags and the package are appended (legacy shape).
func checkerCommand(template, pkg string, tags []string) (string, []string) {
	joined := strings.Join(tags, ",")
	expanded := strings.ReplaceAll(template, "{tags}", joined)
	expanded = strings.ReplaceAll(expanded, "{pkg}", pkg)
	parts := strings.Fields(expanded)
	if len(parts) == 0 {
		return "", nil
	}
	if strings.Contains(template, "{tags}") || strings.Contains(template, "{pkg}") {
		return parts[0], parts[1:]
	}

	bin := parts[0]
	args := append([]string(nil), parts[1:]...)
	hasTags := false
	for _, a := range args {
		if a == "-tags" || strings.HasPrefix(a, "-tags=") {
			hasTags = true
			break
		}
	}
	if len(tags) > 0 && !hasTags {
		args = append(args, "-tags", joined)
	}
	args = append(args, pkg)
	return bin, args
}

// runCheckerTemplate executes the checker for one tag assignment. It returns
// pass=true when the command exits 0.
func runCheckerTemplate(template, pkg string, tags []string) (bool, string, string) {
	bin, args := checkerCommand(template, pkg, tags)
	if bin == "" {
		return false, "", "empty checker command"
	}
	cmd := exec.Command(bin, args...)
	out, err := cmd.CombinedOutput()
	if err != nil {
		detail := strings.TrimSpace(string(out))
		if detail == "" {
			detail = err.Error()
		}
		return false, string(out), detail
	}
	return true, string(out), ""
}

// findMinimalFailing returns a minimum-cardinality subset of tags that still
// fails, searching exhaustively by increasing subset size and breaking ties
// lexicographically. It also returns the number of checker invocations used.
func findMinimalFailing(tags []string, run func([]string) (bool, string, string)) ([]string, int) {
	sorted := append([]string(nil), tags...)
	sort.Strings(sorted)

	invocations := 0
	for size := 0; size <= len(sorted); size++ {
		var found []string
		foundAny := false
		eachTagCombination(sorted, size, func(subset []string) bool {
			pass, _, _ := run(subset)
			invocations++
			if !pass {
				found = append([]string{}, subset...)
				foundAny = true
				return false // stop the scan for this size
			}
			return true
		})
		if foundAny {
			return found, invocations
		}
	}
	return nil, invocations
}

// eachTagCombination calls visit with every size-element subset of tags in
// lexicographic order. visit returns false to stop early.
func eachTagCombination(tags []string, size int, visit func([]string) bool) {
	indices := make([]int, size)
	for i := range indices {
		indices[i] = i
	}
	for {
		subset := make([]string, size)
		for i, idx := range indices {
			subset[i] = tags[idx]
		}
		if !visit(subset) {
			return
		}
		if size == 0 {
			return
		}
		i := size - 1
		for i >= 0 && indices[i] == len(tags)-size+i {
			i--
		}
		if i < 0 {
			return
		}
		indices[i]++
		for j := i + 1; j < size; j++ {
			indices[j] = indices[j-1] + 1
		}
	}
}

// tagCombos renders the active tags of each combination as strings.
func tagCombos(combos []Combination) []string {
	out := make([]string, len(combos))
	for i, c := range combos {
		out[i] = c.Label()
	}
	return out
}

// ---------- environment ----------

type envReport struct {
	GoVersion  string `json:"go_version"`
	GOOS       string `json:"goos"`
	GOARCH     string `json:"goarch"`
	CGOEnabled string `json:"cgo_enabled"`
}

// environmentInfo records the pinned toolchain facts the maintainer asked to
// see in the report. It never fails: a missing `go` falls back to runtime data.
func environmentInfo() envReport {
	env := envReport{
		GoVersion: runtime.Version(),
		GOOS:      runtime.GOOS,
		GOARCH:    runtime.GOARCH,
		CGOEnabled: func() string {
			if v := os.Getenv("CGO_ENABLED"); v != "" {
				return v
			}
			if out, err := exec.Command("go", "env", "CGO_ENABLED").Output(); err == nil {
				return strings.TrimSpace(string(out))
			}
			return "unknown"
		}(),
	}
	if out, err := exec.Command("go", "version").Output(); err == nil {
		if v := strings.TrimSpace(string(out)); v != "" {
			env.GoVersion = v
		}
	}
	return env
}

// ---------- report structures ----------

type report struct {
	Package              string        `json:"package"`
	DeclaredTags         []string      `json:"declared_tags"`
	MaxTags              int           `json:"max_tags"`
	Combinations         int           `json:"combinations"`
	UniqueInputs         int           `json:"unique_inputs"`
	UnsupportedInputs    int           `json:"unsupported_inputs"`
	DiscoveryInvocations int           `json:"discovery_invocations"`
	DiscoveryTime        string        `json:"discovery_time"`
	CheckerInvocations   int           `json:"checker_invocations"`
	CheckerTime          string        `json:"checker_time"`
	Checker              string        `json:"checker"`
	Environment          envReport     `json:"environment"`
	WallTime             string        `json:"wall_time"`
	Groups               []groupReport `json:"groups"`
}

type groupReport struct {
	Key              string   `json:"key"`
	Files            []string `json:"files"`
	CombinationCount int      `json:"combination_count"`
	TagCombinations  []string `json:"tag_combinations"`
	Unsupported      bool     `json:"unsupported"`
	UnsupportedError string   `json:"unsupported_error,omitempty"`
	Pass             bool     `json:"pass"`
	CheckerOut       string   `json:"checker_out,omitempty"`
	CheckerErr       string   `json:"checker_err,omitempty"`
	MinimalFailing   []string `json:"minimal_failing"`
}

func printReport(r report) {
	fmt.Printf("hybtags report for package %q\n", r.Package)
	fmt.Printf("  declared tags:     %v (max %d)\n", r.DeclaredTags, r.MaxTags)
	fmt.Printf("  combinations:      %d\n", r.Combinations)
	fmt.Printf("  unique inputs:     %d (%d unsupported)\n", r.UniqueInputs, r.UnsupportedInputs)
	fmt.Printf("  discovery:         %d go list runs in %s\n", r.DiscoveryInvocations, r.DiscoveryTime)
	fmt.Printf("  checker runs:      %d in %s (%s)\n", r.CheckerInvocations, r.CheckerTime, r.Checker)
	fmt.Printf("  environment:       %s %s/%s cgo=%s\n", r.Environment.GoVersion, r.Environment.GOOS, r.Environment.GOARCH, r.Environment.CGOEnabled)
	fmt.Printf("  wall time:         %s\n", r.WallTime)
	fmt.Println()

	anyFail := false
	for _, g := range r.Groups {
		status := "PASS"
		if g.Unsupported {
			status = "UNSUPPORTED"
			anyFail = true
		} else if !g.Pass {
			status = "FAIL"
			anyFail = true
		}
		fmt.Printf("  [%s] %d combo(s): %v\n", status, g.CombinationCount, g.TagCombinations)
		fmt.Printf("         files: %v\n", g.Files)
		if g.Unsupported {
			fmt.Printf("         unsupported: %s\n", g.UnsupportedError)
			continue
		}
		if !g.Pass {
			fmt.Printf("         minimal failing tags: %v\n", g.MinimalFailing)
			if g.CheckerErr != "" {
				fmt.Printf("         checker error: %s\n", strings.TrimSpace(g.CheckerErr))
			}
		}
	}
	fmt.Println()
	if anyFail {
		fmt.Println("hybtags: at least one build-tag combination fails or is unsupported.")
	} else {
		fmt.Println("hybtags: all build-tag combinations pass.")
	}
}
