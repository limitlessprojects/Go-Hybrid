package rollbackbudget

import (
	"bytes"
	"go/format"
	"go/parser"
	"go/token"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func TestGeneratedAdaptersBuildAndMatch(t *testing.T) {
	m := fiveTagMapping()
	m.New = append(m.New, Tag{ID: 400, Name: "NewOnly"})
	plan, err := Compile(m)
	if err != nil {
		t.Fatal(err)
	}
	generated, err := GenerateGo("adapters", plan)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := parser.ParseFile(token.NewFileSet(), "adapters.go", generated, parser.AllErrors); err != nil {
		t.Fatalf("generated source does not parse: %v\n%s", err, generated)
	}
	formatted, err := format.Source(generated)
	if err != nil {
		t.Fatalf("generated source does not format: %v", err)
	}
	if !bytes.Equal(formatted, generated) {
		t.Fatalf("generated source is not gofmt-clean\n--- generated ---\n%s\n--- gofmt ---\n%s", generated, formatted)
	}

	dir := t.TempDir()
	writeTestFile(t, filepath.Join(dir, "go.mod"), "module example.com/w5082adapters\n\ngo 1.22\n")
	writeTestFile(t, filepath.Join(dir, "adapters.go"), string(generated))
	writeTestFile(t, filepath.Join(dir, "adapters_test.go"), generatedAdapterTests)

	cmd := exec.Command("go", "test", "-v", "./...")
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "GOWORK=off")
	output, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("generated package failed: %v\n%s\nsource:\n%s", err, output, generated)
	}
	if !strings.Contains(string(output), "PASS") {
		t.Fatalf("generated tests produced no PASS:\n%s", output)
	}
}

func TestGeneratorRejectsInvalidPackage(t *testing.T) {
	plan := fiveTagPlan(t)
	for _, name := range []string{"", "123bad", "two words"} {
		if _, err := GenerateGo(name, plan); err == nil {
			t.Fatalf("GenerateGo accepted %q", name)
		}
	}
	if _, err := GenerateGo("adapters", nil); err == nil {
		t.Fatal("GenerateGo accepted a nil plan")
	}
}

func writeTestFile(t *testing.T, path, contents string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(contents), 0o600); err != nil {
		t.Fatal(err)
	}
}

const generatedAdapterTests = `package adapters

import "testing"

type upgradeCase struct {
	old   uint16
	newID uint16
	rank  uint16
	width uint8
}

func TestUpgradeAndDowngrade(t *testing.T) {
	cases := []upgradeCase{
		{old: 10, newID: 100, rank: 0, width: 2},
		{old: 20, newID: 100, rank: 1, width: 2},
		{old: 30, newID: 100, rank: 2, width: 2},
		{old: 40, newID: 200, rank: 0, width: 0},
		{old: 50, newID: 300, rank: 0, width: 0},
	}
	for _, tc := range cases {
		got, err := Upgrade(tc.old)
		if err != nil {
			t.Fatalf("Upgrade(%d): %v", tc.old, err)
		}
		if got != (UpgradeResult{New: tc.newID, Rank: tc.rank, Width: tc.width}) {
			t.Fatalf("Upgrade(%d)=%+v", tc.old, got)
		}
		down, err := Downgrade(tc.newID, tc.rank)
		if err != nil || down != tc.old {
			t.Fatalf("Downgrade(%d,%d)=%d,%v", tc.newID, tc.rank, down, err)
		}
	}
}

func TestGeneratedFailures(t *testing.T) {
	if _, err := Upgrade(99); err == nil { t.Fatal("unknown old ID accepted") }
	if _, err := Downgrade(100, 3); err == nil { t.Fatal("out-of-range rank accepted") }
	if _, err := Downgrade(400, 0); err == nil { t.Fatal("new-only tag downgraded") }
	if width, err := RollbackWidth(100); err != nil || width != 2 { t.Fatalf("width=%d err=%v", width, err) }
	if width, err := RollbackWidth(400); err != nil || width != 0 { t.Fatalf("new-only width=%d err=%v", width, err) }
}

func TestMetadataPinned(t *testing.T) {
	if OldSchemaID == "" || NewSchemaID == "" || MappingDigest == "" { t.Fatal("missing generated metadata") }
}
`
