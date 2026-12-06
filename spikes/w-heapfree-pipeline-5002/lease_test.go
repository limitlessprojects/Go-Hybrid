package w5002

import (
	"errors"
	"testing"
)

const seeds = 256

func off(t *testing.T, c Certificate, name string) int {
	t.Helper()
	for _, l := range c.Leases {
		if l.Name == name {
			return l.Offset
		}
	}
	t.Fatalf("no lease %q", name)
	return -1
}

func mustCert(t *testing.T, p Pipeline) Certificate {
	t.Helper()
	c, err := Plan(p)
	if err != nil {
		t.Fatal(err)
	}
	if err := Verify(p, c); err != nil {
		t.Fatal(err)
	}
	return c
}

func TestScratchSizes(t *testing.T) {
	for name, tc := range map[string]struct {
		p    Pipeline
		want int
	}{
		"linear":  {LinearPipeline(), 8192},
		"fanout":  {FanOutJoinPipeline(), 8192},
		"loop":    {LoopPipeline(), 8192},
		"carried": {CarriedLoopPipeline(), 8192 + 1024},
	} {
		if got := mustCert(t, tc.p).ScratchSize; got != tc.want {
			t.Errorf("%s: scratch %d want %d", name, got, tc.want)
		}
	}
}

func TestLinearMatchesReference(t *testing.T) {
	c := mustCert(t, LinearPipeline())
	o1, o2, o3 := off(t, c, "b1"), off(t, c, "b2"), off(t, c, "b3")
	if o3 != o1 {
		t.Fatalf("b3 should reuse b1 slot: %d %d", o3, o1)
	}
	s := make([]byte, c.ScratchSize)
	for seed := 0; seed < seeds; seed++ {
		if g, w := Linear(s, o1, o2, o3, byte(seed)), LinearRef(byte(seed)); g != w {
			t.Fatalf("seed %d: %d != %d", seed, g, w)
		}
	}
}

func TestFanOutJoinMatchesReference(t *testing.T) {
	c := mustCert(t, FanOutJoinPipeline())
	oL, oR, oT := off(t, c, "L"), off(t, c, "R"), off(t, c, "T")
	if oL == oR || oT != 0 {
		t.Fatalf("layout L=%d R=%d T=%d", oL, oR, oT)
	}
	s := make([]byte, c.ScratchSize)
	for seed := 0; seed < seeds; seed++ {
		if g, w := FanOutJoin(s, oL, oR, oT, byte(seed)), FanOutJoinRef(byte(seed)); g != w {
			t.Fatalf("seed %d: %d != %d", seed, g, w)
		}
	}
}

func TestLoopMatchesReference(t *testing.T) {
	c := mustCert(t, LoopPipeline())
	oA, oB := off(t, c, "a"), off(t, c, "b")
	s := make([]byte, c.ScratchSize)
	for seed := 0; seed < seeds; seed++ {
		if g, w := Loop(s, oA, oB, byte(seed)), LoopRef(byte(seed)); g != w {
			t.Fatalf("seed %d: %d != %d", seed, g, w)
		}
	}
}

func TestCarriedLoopMatchesReference(t *testing.T) {
	c := mustCert(t, CarriedLoopPipeline())
	oS, oA, oB := off(t, c, "state"), off(t, c, "a"), off(t, c, "b")
	s := make([]byte, c.ScratchSize)
	for seed := 0; seed < seeds; seed++ {
		if g, w := CarriedLoop(s, oS, oA, oB, byte(seed)), CarriedLoopRef(byte(seed)); g != w {
			t.Fatalf("seed %d: %d != %d", seed, g, w)
		}
	}
}

func TestZeroAllocsAllFixtures(t *testing.T) {
	s := make([]byte, 8192+1024)
	cl, cf, cp, cc := mustCert(t, LinearPipeline()), mustCert(t, FanOutJoinPipeline()), mustCert(t, LoopPipeline()), mustCert(t, CarriedLoopPipeline())
	var sink uint64
	for name, f := range map[string]func(){
		"linear": func() { sink += Linear(s, off(t, cl, "b1"), off(t, cl, "b2"), off(t, cl, "b3"), 7) },
		"fanout": func() { sink += FanOutJoin(s, off(t, cf, "L"), off(t, cf, "R"), off(t, cf, "T"), 7) },
		"loop":   func() { sink += Loop(s, off(t, cp, "a"), off(t, cp, "b"), 7) },
		"carried": func() {
			sink += CarriedLoop(s, off(t, cc, "state"), off(t, cc, "a"), off(t, cc, "b"), 7)
		},
	} {
		if a := testing.AllocsPerRun(100, f); a != 0 {
			t.Errorf("%s: %v allocs/run", name, a)
		}
	}
	_ = sink
}

// Negative control: a bad layout is invisible to allocation counting
// but visible to output comparison and to the checker.
func TestBadLayoutNeedsMoreThanAllocCounting(t *testing.T) {
	s := make([]byte, 8192)
	var bad int
	allocs := testing.AllocsPerRun(100, func() { FanOutJoin(s, 0, 0, 0, 3) })
	for seed := 0; seed < seeds; seed++ {
		if FanOutJoin(s, 0, 0, 0, byte(seed)) != FanOutJoinRef(byte(seed)) {
			bad++
		}
	}
	if allocs != 0 || bad != seeds {
		t.Fatalf("allocs=%v disagreeing=%d/%d", allocs, bad, seeds)
	}
	c := mustCert(t, FanOutJoinPipeline())
	for i := range c.Leases {
		c.Leases[i].Offset = 0
	}
	if err := Check(c); !errors.Is(err, ErrOverlap) {
		t.Fatalf("checker accepted (0,0,0): %v", err)
	}
}

func TestMutatedOverlapRejected(t *testing.T) {
	for _, p := range []Pipeline{LinearPipeline(), FanOutJoinPipeline(), LoopPipeline(), CarriedLoopPipeline()} {
		c := mustCert(t, p)
		a, b := c.Leases[0], c.Leases[1]
		_ = a
		for i := range c.Leases {
			for j := range c.Leases {
				if i != j && lifeOverlap(c.Leases[i], c.Leases[j]) {
					m := cloneCert(c)
					m.Leases[j].Offset = m.Leases[i].Offset
					if err := Check(m); !errors.Is(err, ErrOverlap) {
						t.Fatalf("mutation %s/%s accepted: %v", c.Leases[i].Name, c.Leases[j].Name, err)
					}
				}
			}
		}
		_ = b
	}
}

func TestSubsliceReturnRejected(t *testing.T) {
	p := EscapingPipeline()
	c, err := Plan(p)
	if err != nil {
		t.Fatal(err)
	}
	if err := Check(c); !errors.Is(err, ErrEscape) {
		t.Fatalf("want ErrEscape, got %v", err)
	}
}

func TestEarlyReleaseRejected(t *testing.T) {
	p := FanOutJoinPipeline()
	c := mustCert(t, p)
	for i := range c.Leases {
		if c.Leases[i].Name == "L" {
			c.Leases[i].End--
		}
	}
	if err := Verify(p, c); !errors.Is(err, ErrEarlyRelease) {
		t.Fatalf("want ErrEarlyRelease, got %v", err)
	}
}

func TestUnaccountedCallsRejected(t *testing.T) {
	p := LinearPipeline()
	p.Steps[1].Calls = []Call{{Name: "mystery", Known: false}}
	c, _ := Plan(p)
	if err := Check(c); !errors.Is(err, ErrAlloc) {
		t.Fatalf("unknown callee: %v", err)
	}
	p = LinearPipeline()
	p.Steps[1].Calls = []Call{{Name: "make", Known: true, Allocs: 1}}
	c, _ = Plan(p)
	if err := Check(c); !errors.Is(err, ErrAlloc) {
		t.Fatalf("allocating callee: %v", err)
	}
	p = LinearPipeline()
	p.Steps[1].Calls = []Call{{Name: "copy", Known: true}}
	c, _ = Plan(p)
	if err := Check(c); err != nil {
		t.Fatalf("known zero-alloc callee rejected: %v", err)
	}
}

func TestBoundsAlignAndReadBeforeWrite(t *testing.T) {
	c := mustCert(t, FanOutJoinPipeline())
	m := cloneCert(c)
	m.ScratchSize = 4096
	if err := Check(m); !errors.Is(err, ErrBounds) {
		t.Fatalf("bounds: %v", err)
	}
	m = cloneCert(c)
	m.Leases[0].Offset++
	if err := Check(m); !errors.Is(err, ErrAlign) {
		t.Fatalf("align: %v", err)
	}
	p := LinearPipeline()
	p.Steps[0].Reads = []string{"b2"}
	if _, err := Plan(p); !errors.Is(err, ErrReadBeforeWrite) {
		t.Fatalf("read-before-write: %v", err)
	}
}
