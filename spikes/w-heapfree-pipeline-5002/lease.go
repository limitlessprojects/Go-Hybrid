// Package w5002 is a spike for wildcard #5002: heap-free pipelines checked via
// a placement certificate over caller-owned scratch space.
//
// Layers, independently testable:
//
//	Derive  - step IR -> lease lifetimes (first touch .. last touch)
//	Place   - optimizer: first-fit offsets (untrusted)
//	Check   - certificate checker: bounds, alignment, escape, allocation
//	          effects, and no time-overlap + memory-overlap (trusted, small)
//	Verify  - re-derives lifetimes from the pipeline and rejects any
//	          certificate that releases a lease early, then runs Check.
package w5002

import (
	"errors"
	"fmt"
	"sort"
)

var (
	ErrOverlap         = errors.New("live leases overlap in memory")
	ErrEscape          = errors.New("reference escapes scratch space")
	ErrAlloc           = errors.New("unaccounted allocation effect")
	ErrBounds          = errors.New("lease outside scratch space")
	ErrAlign           = errors.New("lease misaligned")
	ErrEarlyRelease    = errors.New("lease released before its last use")
	ErrReadBeforeWrite = errors.New("buffer read before write")
	ErrUnknownBuffer   = errors.New("unknown buffer")
)

type Buf struct {
	Name        string
	Size, Align int
}

// Call is an explicit allocation summary for a callee. Unknown callees and
// callees with Allocs > 0 are rejected in the admitted region.
type Call struct {
	Name   string
	Known  bool
	Allocs int
}

type Step struct {
	Name          string
	Reads, Writes []string
	Calls         []Call
	Returns       []string // buffers (or subslices of them) returned to the caller
}

// Pipeline is a single-threaded schedule of bounded monomorphic stages.
// With Loop set, Steps form one iteration body; a buffer whose first access is
// a read is loop-carried and live for the whole body.
type Pipeline struct {
	Bufs  []Buf
	Steps []Step
	Loop  bool
}

type Lease struct {
	Name        string
	Size, Align int
	Offset      int
	Start, End  int // inclusive step indices
	Carried     bool
	Escapes     bool
}

type Certificate struct {
	ScratchSize int
	Leases      []Lease
	Calls       []Call
}

func cloneCert(c Certificate) Certificate {
	return Certificate{c.ScratchSize, append([]Lease(nil), c.Leases...), append([]Call(nil), c.Calls...)}
}

func lifeOverlap(a, b Lease) bool { return a.Start <= b.End && b.Start <= a.End }

func alignUp(x, a int) int {
	if a <= 1 {
		return x
	}
	return (x + a - 1) / a * a
}

// Derive computes lease lifetimes from the step IR.
func Derive(p Pipeline) (Certificate, error) {
	idx := map[string]int{}
	leases := make([]Lease, len(p.Bufs))
	first := make([]int, len(p.Bufs))
	firstIsRead := make([]bool, len(p.Bufs))
	for i, b := range p.Bufs {
		al := b.Align
		if al == 0 {
			al = 8
		}
		idx[b.Name] = i
		leases[i] = Lease{Name: b.Name, Size: b.Size, Align: al, Start: -1, End: -1}
		first[i] = -1
	}
	var calls []Call
	touch := func(name string, s int, read bool) error {
		i, ok := idx[name]
		if !ok {
			return fmt.Errorf("%w: %s", ErrUnknownBuffer, name)
		}
		if first[i] < 0 {
			first[i], leases[i].Start, firstIsRead[i] = s, s, read
		}
		leases[i].End = s
		return nil
	}
	for s, st := range p.Steps {
		for _, n := range st.Reads {
			if err := touch(n, s, true); err != nil {
				return Certificate{}, err
			}
		}
		for _, n := range st.Writes {
			if err := touch(n, s, false); err != nil {
				return Certificate{}, err
			}
		}
		for _, n := range st.Returns {
			if err := touch(n, s, true); err != nil {
				return Certificate{}, err
			}
			leases[idx[n]].Escapes = true
		}
		calls = append(calls, st.Calls...)
	}
	last := len(p.Steps) - 1
	for i := range leases {
		if first[i] < 0 {
			leases[i].Start, leases[i].End = 0, -1 // never used: empty lifetime
			continue
		}
		if firstIsRead[i] {
			if !p.Loop {
				return Certificate{}, fmt.Errorf("%w: %s", ErrReadBeforeWrite, leases[i].Name)
			}
			leases[i].Carried, leases[i].Start, leases[i].End = true, 0, last
		}
	}
	return Certificate{Leases: leases, Calls: calls}, nil
}

// Place assigns first-fit offsets (the untrusted optimizer).
func Place(c Certificate) Certificate {
	out := cloneCert(c)
	order := make([]int, len(out.Leases))
	for i := range order {
		order[i] = i
	}
	sort.SliceStable(order, func(x, y int) bool {
		a, b := out.Leases[order[x]], out.Leases[order[y]]
		if a.Start != b.Start {
			return a.Start < b.Start
		}
		return a.Name < b.Name
	})
	var placed []int
	for _, i := range order {
		l := &out.Leases[i]
		if l.End < l.Start {
			continue
		}
		cands := []int{0}
		for _, j := range placed {
			cands = append(cands, alignUp(out.Leases[j].Offset+out.Leases[j].Size, l.Align))
		}
		sort.Ints(cands)
		for _, o := range cands {
			ok := true
			for _, j := range placed {
				m := out.Leases[j]
				if lifeOverlap(*l, m) && o < m.Offset+m.Size && m.Offset < o+l.Size {
					ok = false
					break
				}
			}
			if ok {
				l.Offset = o
				break
			}
		}
		placed = append(placed, i)
		if e := l.Offset + l.Size; e > out.ScratchSize {
			out.ScratchSize = e
		}
	}
	return out
}

func Plan(p Pipeline) (Certificate, error) {
	c, err := Derive(p)
	if err != nil {
		return Certificate{}, err
	}
	return Place(c), nil
}

// Check is the trusted certificate checker.
func Check(c Certificate) error {
	for _, l := range c.Leases {
		if l.End < l.Start {
			continue
		}
		if l.Offset < 0 || l.Offset+l.Size > c.ScratchSize {
			return fmt.Errorf("%w: %s [%d,%d) of %d", ErrBounds, l.Name, l.Offset, l.Offset+l.Size, c.ScratchSize)
		}
		if l.Align > 1 && l.Offset%l.Align != 0 {
			return fmt.Errorf("%w: %s offset %d align %d", ErrAlign, l.Name, l.Offset, l.Align)
		}
		if l.Escapes {
			return fmt.Errorf("%w: %s", ErrEscape, l.Name)
		}
	}
	for _, k := range c.Calls {
		if !k.Known {
			return fmt.Errorf("%w: unknown callee %s", ErrAlloc, k.Name)
		}
		if k.Allocs != 0 {
			return fmt.Errorf("%w: %s allocates %d", ErrAlloc, k.Name, k.Allocs)
		}
	}
	for i, a := range c.Leases {
		for _, b := range c.Leases[i+1:] {
			if a.End < a.Start || b.End < b.Start {
				continue
			}
			if lifeOverlap(a, b) && a.Offset < b.Offset+b.Size && b.Offset < a.Offset+a.Size {
				return fmt.Errorf("%w: %s and %s", ErrOverlap, a.Name, b.Name)
			}
		}
	}
	return nil
}

// Verify checks a certificate against the pipeline it claims to place.
func Verify(p Pipeline, c Certificate) error {
	d, err := Derive(p)
	if err != nil {
		return err
	}
	byName := map[string]Lease{}
	for _, l := range c.Leases {
		byName[l.Name] = l
	}
	merged := cloneCert(c)
	merged.Calls = append(merged.Calls, d.Calls...)
	for _, dl := range d.Leases {
		cl, ok := byName[dl.Name]
		if !ok {
			return fmt.Errorf("%w: %s missing from certificate", ErrUnknownBuffer, dl.Name)
		}
		if dl.End >= dl.Start && (cl.Start > dl.Start || cl.End < dl.End || cl.Size < dl.Size || cl.Align < dl.Align) {
			return fmt.Errorf("%w: %s certified [%d,%d] derived [%d,%d]", ErrEarlyRelease, dl.Name, cl.Start, cl.End, dl.Start, dl.End)
		}
		if dl.Escapes {
			for i := range merged.Leases {
				if merged.Leases[i].Name == dl.Name {
					merged.Leases[i].Escapes = true
				}
			}
		}
	}
	return Check(merged)
}
