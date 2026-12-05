package sortedorder

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func TestCompileTimeOrderPairing(t *testing.T) {
	pairingBinding, err := GenerateRustLookupBinding(OrderGoCmp)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := GenerateRustLookupBinding(OrderIeeeTotal); err == nil {
		t.Fatal("generator emitted a GoCmp lookup for IEEE total order")
	}
	dir := t.TempDir()
	positive := pairingBinding + `
fn main() {
    let sorted = Sorted::<GoCmp>::from_bits(&[1.0f64.to_bits(), 2.0f64.to_bits()]);
    assert_eq!(GoCmpLookup.search(&sorted, 1.0), Some(0));
}
`
	negative := pairingBinding + `
fn main() {
    let sorted = Sorted::<IeeeTotal>::from_bits(&[1.0f64.to_bits(), 2.0f64.to_bits()]);
    let _ = GoCmpLookup.search(&sorted, 1.0);
}
`
	positivePath := filepath.Join(dir, "positive.rs")
	negativePath := filepath.Join(dir, "negative.rs")
	if err := os.WriteFile(positivePath, []byte(positive), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(negativePath, []byte(negative), 0o600); err != nil {
		t.Fatal(err)
	}
	positiveBinary := filepath.Join(dir, "positive")
	if output, err := exec.Command("rustc", "--edition=2021", positivePath, "-o", positiveBinary).CombinedOutput(); err != nil {
		t.Fatalf("positive pairing did not compile: %v\n%s", err, output)
	}
	if output, err := exec.Command(positiveBinary).CombinedOutput(); err != nil {
		t.Fatalf("positive pairing built but failed: %v\n%s", err, output)
	}
	output, err := exec.Command("rustc", "--edition=2021", negativePath, "-o", filepath.Join(dir, "negative")).CombinedOutput()
	if err == nil {
		t.Fatal("IeeeTotal view compiled into GoCmp lookup")
	}
	if !strings.Contains(string(output), "mismatched types") {
		t.Fatalf("negative pairing failed without a type mismatch:\n%s", output)
	}
}
