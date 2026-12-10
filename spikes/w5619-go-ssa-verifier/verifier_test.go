package hyverify

import (
	"slices"
	"testing"
	"time"
)

func hasCode(fs []Finding, code string) bool {
	for _, f := range fs {
		if f.Code == code {
			return true
		}
	}
	return false
}

func TestH1_Soundness_Catches5612_5613_5615(t *testing.T) {
	v := NewVerifier()

	cases := []struct {
		name string
		code string
		src  string
	}{
		{
			name: "issue5612_map_hex_key",
			code: "HYB-E3013",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	cbs := map[int]func(){1: func() { shared["k"] = 1 }}
	_ = time.AfterFunc(0, cbs[0x1])
	shared["k"] = 2
}
`,
		},
		{
			name: "issue5612_slice_store_hex_index",
			code: "HYB-E3013",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	cbs := make([]func(), 2)
	cbs[1] = func() { shared["k"] = 1 }
	_ = time.AfterFunc(0, cbs[0x1])
	shared["k"] = 2
}
`,
		},
		{
			name: "issue5612_foreign_callee_map_hex_key",
			code: "HYB-E3013",
			src: `package main
import "net/http"
type regFn func(string, func(http.ResponseWriter, *http.Request))
func main() {
	shared := map[string]int{"k": 0}
	regs := map[int]regFn{1: http.HandleFunc}
	regs[0x1]("/x", func(w http.ResponseWriter, r *http.Request) {
		shared["k"] = 1
	})
	shared["k"] = 2
}
`,
		},
		{
			name: "issue5613_closure_loop_backedge_rebind",
			code: "HYB-E3013",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	_ = time.AfterFunc(0, func() {
		alias := map[string]int{}
		for i := 0; i < 2; i++ {
			if i == 1 {
				alias["k"] = 1
			}
			alias = shared
		}
	})
	shared["k"] = 2
}
`,
		},
		{
			name: "issue5613_closure_two_hop_alias_chain",
			code: "HYB-E3013",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	_ = time.AfterFunc(0, func() {
		a := map[string]int{}
		b := map[string]int{}
		for i := 0; i < 3; i++ {
			if i == 2 {
				a["k"] = 1
			}
			a = b
			b = shared
		}
	})
	shared["k"] = 2
}
`,
		},
		{
			name: "issue5615_float_1_0_vs_1_00",
			code: "HYB-E3102",
			src: `package main
type acct struct{ x, y int }
func main() {
	m := map[float64]acct{1.0: {x: 1, y: 1}}
	a := m[1.0]
	b := m[1.00]
	_, _ = a, b
}
`,
		},
		{
			name: "issue5615_float_int_vs_hexfloat_0x1p0",
			code: "HYB-E3102",
			src: `package main
type acct struct{ x, y int }
func main() {
	m := map[float64]acct{1: {x: 1, y: 1}}
	a := m[1]
	b := m[0x1p0]
	_, _ = a, b
}
`,
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			fs, err := v.VerifySource(tc.name+".go", tc.src)
			if err != nil {
				t.Fatalf("VerifySource error: %v", err)
			}
			if !hasCode(fs, tc.code) {
				t.Fatalf("expected %s, got %+v", tc.code, fs)
			}
		})
	}
}

func TestH2_Precision_AcceptsDisjointAndManaged(t *testing.T) {
	v := NewVerifier()

	cases := []struct {
		name string
		src  string
	}{
		{
			name: "disjoint_hex_map_key",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	cbs := map[int]func(){1: func() { shared["k"] = 1 }, 2: func() {}}
	_ = time.AfterFunc(0, cbs[0x2])
	shared["k"] = 2
}
`,
		},
		{
			name: "disjoint_hex_slice_index",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	cbs := []func(){func() {}, func() { shared["k"] = 1 }}
	_ = time.AfterFunc(0, cbs[0x0])
	shared["k"] = 2
}
`,
		},
		{
			name: "local_only_loop_alias",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	_ = time.AfterFunc(0, func() {
		alias := map[string]int{}
		other := map[string]int{}
		for i := 0; i < 2; i++ {
			if i == 1 {
				alias["k"] = 1
			}
			alias = other
		}
	})
	shared["k"] = 2
}
`,
		},
		{
			name: "managed_escape_exempt",
			src: `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	//hy:managed interop
	_ = time.AfterFunc(0, func() { shared["k"] = 1 })
	shared["k"] = 2
}
`,
		},
		{
			name: "disjoint_float_slots",
			src: `package main
type acct struct{ x, y int }
func main() {
	m := map[float64]acct{1.0: {x: 1, y: 1}, 2.0: {x: 2, y: 2}}
	a := m[1.0]
	b := m[2.0]
	_, _ = a, b
}
`,
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			fs, err := v.VerifySource(tc.name+".go", tc.src)
			if err != nil {
				t.Fatalf("VerifySource error: %v", err)
			}
			if len(fs) != 0 {
				t.Fatalf("expected 0 findings (Accept), got %+v", fs)
			}
		})
	}
}

func TestH3_Latency_WarmMedianUnder150ms(t *testing.T) {
	v := NewVerifier()
	sample := `package main
import "time"
func main() {
	shared := map[string]int{"k": 0}
	cbs := map[int]func(){1: func() { shared["k"] = 1 }}
	_ = time.AfterFunc(0, cbs[0x1])
	shared["k"] = 2
}
`
	coldStart := time.Now()
	if _, err := v.VerifySource("cold.go", sample); err != nil {
		t.Fatalf("cold VerifySource: %v", err)
	}
	coldDur := time.Since(coldStart)

	const runs = 20
	durs := make([]time.Duration, 0, runs)
	for i := 0; i < runs; i++ {
		st := time.Now()
		if _, err := v.VerifySource("warm.go", sample); err != nil {
			t.Fatalf("warm VerifySource: %v", err)
		}
		durs = append(durs, time.Since(st))
	}
	slices.Sort(durs)
	p50 := durs[len(durs)/2]
	maxD := durs[len(durs)-1]
	t.Logf("H3_METRICS cold=%v warm_p50=%v warm_max=%v (runs=%d)", coldDur, p50, maxD, runs)
	if p50 > 150*time.Millisecond {
		t.Fatalf("H3 falsifier fired: warm p50 %v > 150ms", p50)
	}
}

func TestH4_Falsifier_DynamicInterfaceBoundary(t *testing.T) {
	// Pre-registered falsifier H4: calling a purely local synchronous callback
	// through an erased interface{}/any value forces fail-closed StrictDynamic
	// mode to emit a conservative false positive (HYB-E3013-DYN).
	v := NewVerifier()
	v.StrictDynamic = true
	src := `package main
func runLocal(cb func()) { cb() }
func main() {
	shared := map[string]int{"k": 0}
	var erased any = runLocal
	erased.(func(func()))(func() { shared["k"] = 1 })
	shared["k"] = 2
}
`
	fs, err := v.VerifySource("h4_dynamic.go", src)
	if err != nil {
		t.Fatalf("VerifySource: %v", err)
	}
	if !hasCode(fs, "HYB-E3013-DYN") {
		t.Fatalf("expected H4 falsifier to fire HYB-E3013-DYN, got %+v", fs)
	}
	t.Logf("H4_FALSIFIER_CONFIRMED: fail-closed dynamic interface dispatch flags synchronous local runner: %+v", fs)
}
