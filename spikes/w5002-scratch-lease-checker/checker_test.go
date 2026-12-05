package w5002scratchlease

import (
	"math/rand"
	"testing"
)

func TestPositiveFixtures(t *testing.T) {
	fixtures := []struct {
		name    string
		program Program
		cert    Certificate
	}{
		{
			name: "linear slot reuse",
			program: Program{
				ScratchSize: 4096, ScratchAlign: 64,
				Requirements: []Requirement{
					{Name: "parse", Size: 4096, Align: 64, Start: 0, End: 1},
					{Name: "transform", Size: 4096, Align: 64, Start: 1, End: 2},
				},
				Calls: []CallEffect{{Site: "parse", Known: true}},
			},
			cert: Certificate{Placements: []Placement{
				{Name: "parse", Offset: 0, Size: 4096, Align: 64, Start: 0, End: 1},
				{Name: "transform", Offset: 0, Size: 4096, Align: 64, Start: 1, End: 2},
			}},
		},
		{
			name: "fan out and join",
			program: Program{
				ScratchSize: 8192, ScratchAlign: 64,
				Requirements: []Requirement{
					{Name: "left", Size: 4096, Align: 64, Start: 0, End: 2},
					{Name: "right", Size: 4096, Align: 64, Start: 0, End: 2},
					{Name: "target", Size: 4096, Align: 64, Start: 2, End: 3},
				},
				Calls: []CallEffect{{Site: "join", Known: true}},
			},
			cert: Certificate{Placements: []Placement{
				{Name: "left", Offset: 0, Size: 4096, Align: 64, Start: 0, End: 2},
				{Name: "right", Offset: 4096, Size: 4096, Align: 64, Start: 0, End: 2},
				{Name: "target", Offset: 0, Size: 4096, Align: 64, Start: 2, End: 3},
			}},
		},
		{
			name: "bounded loop",
			program: Program{
				ScratchSize: 1024, ScratchAlign: 64,
				Requirements: []Requirement{
					{Name: "iter0", Size: 1024, Align: 64, Start: 0, End: 1},
					{Name: "iter1", Size: 1024, Align: 64, Start: 1, End: 2},
					{Name: "iter2", Size: 1024, Align: 64, Start: 2, End: 3},
				},
			},
			cert: Certificate{Placements: []Placement{
				{Name: "iter0", Offset: 0, Size: 1024, Align: 64, Start: 0, End: 1},
				{Name: "iter1", Offset: 0, Size: 1024, Align: 64, Start: 1, End: 2},
				{Name: "iter2", Offset: 0, Size: 1024, Align: 64, Start: 2, End: 3},
			}},
		},
	}

	for _, fixture := range fixtures {
		t.Run(fixture.name, func(t *testing.T) {
			plan, diagnostics := Certify(fixture.program, fixture.cert)
			if len(diagnostics) != 0 {
				t.Fatalf("unexpected diagnostics: %+v", diagnostics)
			}
			if plan.ScratchSize != fixture.program.ScratchSize {
				t.Fatalf("plan scratch=%d want=%d", plan.ScratchSize, fixture.program.ScratchSize)
			}
		})
	}
}

func TestDeclaredMutationsAreRejected(t *testing.T) {
	baseProgram := Program{
		ScratchSize: 8192, ScratchAlign: 64,
		Requirements: []Requirement{
			{Name: "left", Size: 4096, Align: 64, Start: 0, End: 2},
			{Name: "right", Size: 4096, Align: 64, Start: 0, End: 2},
			{Name: "target", Size: 4096, Align: 64, Start: 2, End: 3},
		},
		Calls: []CallEffect{{Site: "join", Known: true}},
	}
	baseCert := Certificate{Placements: []Placement{
		{Name: "left", Offset: 0, Size: 4096, Align: 64, Start: 0, End: 2},
		{Name: "right", Offset: 4096, Size: 4096, Align: 64, Start: 0, End: 2},
		{Name: "target", Offset: 0, Size: 4096, Align: 64, Start: 2, End: 3},
	}}

	tests := []struct {
		name     string
		mutate   func(*Program, *Certificate)
		wantCode string
	}{
		{name: "live overlap", mutate: func(_ *Program, cert *Certificate) { cert.Placements[1].Offset = 0 }, wantCode: CodeLiveOverlap},
		{name: "misaligned", mutate: func(_ *Program, cert *Certificate) { cert.Placements[1].Offset = 1 }, wantCode: CodeMisaligned},
		{name: "out of bounds", mutate: func(_ *Program, cert *Certificate) { cert.Placements[1].Offset = 4097 }, wantCode: CodeOutOfBounds},
		{name: "missing", mutate: func(_ *Program, cert *Certificate) { cert.Placements = cert.Placements[:2] }, wantCode: CodeMissingPlacement},
		{name: "shape mismatch", mutate: func(_ *Program, cert *Certificate) { cert.Placements[2].Start = 1 }, wantCode: CodeShapeMismatch},
		{name: "escaped lease", mutate: func(program *Program, _ *Certificate) { program.Escaped = []string{"target"} }, wantCode: CodeEscapedLease},
		{name: "unknown effect", mutate: func(program *Program, _ *Certificate) { program.Calls[0].Known = false }, wantCode: CodeUnknownEffect},
		{name: "nonzero allocation", mutate: func(program *Program, _ *Certificate) { program.Calls[0].HeapAllocs = 1 }, wantCode: CodeNonzeroAllocation},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			program := baseProgram
			program.Requirements = append([]Requirement(nil), baseProgram.Requirements...)
			program.Calls = append([]CallEffect(nil), baseProgram.Calls...)
			cert := Certificate{Placements: append([]Placement(nil), baseCert.Placements...)}
			test.mutate(&program, &cert)
			_, diagnostics := Certify(program, cert)
			if !hasCode(diagnostics, test.wantCode) {
				t.Fatalf("diagnostics=%+v want code %s", diagnostics, test.wantCode)
			}
		})
	}
}

func TestConflictOracle(t *testing.T) {
	random := rand.New(rand.NewSource(5002))
	for iteration := 0; iteration < 100_000; iteration++ {
		a := Placement{Offset: int64(random.Intn(11)), Size: int64(random.Intn(6)), Start: int64(random.Intn(5)), End: int64(random.Intn(5))}
		if a.End < a.Start {
			a.Start, a.End = a.End, a.Start
		}
		b := Placement{Offset: int64(random.Intn(11)), Size: int64(random.Intn(6)), Start: int64(random.Intn(5)), End: int64(random.Intn(5))}
		if b.End < b.Start {
			b.Start, b.End = b.End, b.Start
		}
		if got, want := spansConflict(a, b), oracleConflict(a, b); got != want {
			t.Fatalf("iteration=%d got=%v want=%v a=%+v b=%+v", iteration, got, want, a, b)
		}
	}
}

func TestRuntimeFixture(t *testing.T) {
	scratch := make([]byte, 8192)
	referenceScratch := make([]byte, 8192)
	mismatches := 0
	for seedValue := 0; seedValue < 256; seedValue++ {
		seed := byte(seedValue)
		want := FanOutJoinReference(seed)
		if got := FanOutJoinGood(scratch, seed); got != want {
			t.Fatalf("good layout seed=%d got=%d want=%d", seed, got, want)
		}
		if got := FanOutJoinOverlap(referenceScratch, seed); got != want {
			mismatches++
		}
	}
	if mismatches != 256 {
		t.Fatalf("overlap control disagreed for %d/256 seeds; expected all 256", mismatches)
	}

	got := uint64(0)
	allocs := testing.AllocsPerRun(100, func() {
		got = FanOutJoinGood(scratch, byte(len(scratch)))
	})
	if allocs != 0 || got == 0 {
		t.Fatalf("kernel allocations=%g result=%d; want 0 allocations and nonzero result", allocs, got)
	}
}

func hasCode(diagnostics []Diagnostic, code string) bool {
	for _, diagnostic := range diagnostics {
		if diagnostic.Code == code {
			return true
		}
	}
	return false
}

func oracleConflict(a, b Placement) bool {
	for tick := int64(0); tick < 8; tick++ {
		aLive := a.Start <= tick && tick < a.End
		bLive := b.Start <= tick && tick < b.End
		if !aLive || !bLive {
			continue
		}
		for address := int64(0); address < 24; address++ {
			aPresent := a.Offset <= address && address < a.Offset+a.Size
			bPresent := b.Offset <= address && address < b.Offset+b.Size
			if aPresent && bPresent {
				return true
			}
		}
	}
	return false
}

func FuzzCertify(f *testing.F) {
	f.Add(int64(0), int64(4096), int64(0), int64(2), int64(4096), int64(4096), int64(0), int64(2))
	f.Add(int64(0), int64(4096), int64(0), int64(2), int64(4096), int64(4096), int64(1), int64(3))
	f.Fuzz(func(t *testing.T, leftOffset, leftSize, leftStart, leftEnd, rightOffset, rightSize, rightStart, rightEnd int64) {
		small := func(value uint64, modulus uint64) int64 { return int64(value % modulus) }
		leftOffset, leftSize = small(uint64(leftOffset), 21), small(uint64(leftSize), 6)
		rightOffset, rightSize = small(uint64(rightOffset), 21), small(uint64(rightSize), 6)
		leftStart, leftEnd = small(uint64(leftStart), 5), small(uint64(leftEnd), 5)
		rightStart, rightEnd = small(uint64(rightStart), 5), small(uint64(rightEnd), 5)
		normalize := func(start, end int64) (int64, int64) {
			if end < start {
				return end, start
			}
			return start, end
		}
		leftStart, leftEnd = normalize(leftStart, leftEnd)
		rightStart, rightEnd = normalize(rightStart, rightEnd)
		program := Program{
			ScratchSize: 8192, ScratchAlign: 64,
			Requirements: []Requirement{
				{Name: "left", Size: leftSize, Align: 1, Start: leftStart, End: leftEnd},
				{Name: "right", Size: rightSize, Align: 1, Start: rightStart, End: rightEnd},
			},
		}
		cert := Certificate{Placements: []Placement{
			{Name: "left", Offset: leftOffset, Size: leftSize, Align: 1, Start: leftStart, End: leftEnd},
			{Name: "right", Offset: rightOffset, Size: rightSize, Align: 1, Start: rightStart, End: rightEnd},
		}}
		_, diagnostics := Certify(program, cert)
		overlap := hasCode(diagnostics, CodeLiveOverlap)
		if overlap != oracleConflict(cert.Placements[0], cert.Placements[1]) {
			t.Fatalf("left=%+v right=%+v diagnostics=%+v", cert.Placements[0], cert.Placements[1], diagnostics)
		}
	})
}
