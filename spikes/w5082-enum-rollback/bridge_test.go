package enumrollback

import (
	"bytes"
	"reflect"
	"testing"
)

func fixture(t *testing.T, reverse bool, version string) *Bridge {
	t.Helper()
	old := []WireID{10, 20, 30, 40, 50}
	newIDs := []WireID{100, 200, 300, 400}
	m := []Mapping{{10, 100}, {20, 100}, {30, 100}, {40, 200}, {50, 300}}
	if reverse {
		old = []WireID{50, 30, 10, 40, 20}
		newIDs = []WireID{400, 300, 100, 200}
		m = []Mapping{m[4], m[2], m[1], m[3], m[0]}
	}
	b, e := Compile("v1", version, old, newIDs, m)
	if e != nil {
		t.Fatal(e)
	}
	return b
}
func TestFixture(t *testing.T) {
	a := fixture(t, false, "v2")
	b := fixture(t, true, "v2")
	if !reflect.DeepEqual(a.Report(), b.Report()) {
		t.Fatal("unstable report")
	}
	r := a.Report()
	if r[0].Bits != 2 || r[1].Bits != 0 || r[2].Bits != 0 || len(r[3].Old) != 0 {
		t.Fatal(r)
	}
	if a.RequireZeroBits() == nil {
		t.Fatal("ambiguous bridge accepted")
	}
	old := []WireID{30, 10, 20, 40, 50, 30, 20}
	tags, frame, e := a.Upgrade(old)
	if e != nil {
		t.Fatal(e)
	}
	got, e := b.Downgrade(tags, frame)
	if e != nil || !reflect.DeepEqual(old, got) {
		t.Fatal(got, e)
	}
	_, frame2, _ := b.Upgrade(old)
	if !bytes.Equal(frame, frame2) {
		t.Fatal("unstable encoding")
	}
	t.Logf("7 records: %d rank bits, %d payload bytes, %d total bytes including fingerprint; old uint32 IDs %d bytes", 10, len(frame)-32, len(frame), 4*len(old))
}
func TestRejectMalformed(t *testing.T) {
	b := fixture(t, false, "v2")
	tags, frame, _ := b.Upgrade([]WireID{20})
	bad := func(f []byte, ids []WireID) {
		t.Helper()
		if _, e := b.Downgrade(ids, f); e == nil {
			t.Fatal("accepted invalid frame")
		}
	}
	c := append([]byte(nil), frame...)
	c[32] = 0xc0
	bad(c, tags)
	c = append([]byte(nil), frame...)
	c[32] |= 1
	bad(c, tags)
	bad(frame[:32], tags)
	bad(append(frame, 0), tags)
	bad(frame, []WireID{400})
	bad(frame, []WireID{999})
	c = append([]byte(nil), frame...)
	c[0] ^= 1
	bad(c, tags)
	other := fixture(t, false, "v3")
	if _, e := other.Downgrade(tags, frame); e == nil {
		t.Fatal("wrong schema pair")
	}
	if _, _, e := b.Upgrade([]WireID{999}); e == nil {
		t.Fatal("unknown old ID")
	}
}
func TestInvalidMaps(t *testing.T) {
	cases := []struct {
		old, new []WireID
		m        []Mapping
	}{{[]WireID{1, 1}, []WireID{2}, []Mapping{{1, 2}}}, {[]WireID{1}, []WireID{2, 2}, []Mapping{{1, 2}}}, {[]WireID{1}, []WireID{2}, nil}, {[]WireID{1}, []WireID{2}, []Mapping{{1, 2}, {1, 2}}}, {[]WireID{1}, []WireID{2}, []Mapping{{3, 2}}}, {[]WireID{1}, []WireID{2}, []Mapping{{1, 3}}}}
	for _, c := range cases {
		if _, e := Compile("a", "b", c.old, c.new, c.m); e == nil {
			t.Fatal("accepted", c)
		}
	}
}
func TestZeroBits(t *testing.T) {
	b, e := Compile("a", "b", []WireID{1, 2}, []WireID{3, 4}, []Mapping{{1, 3}, {2, 4}})
	if e != nil || b.RequireZeroBits() != nil {
		t.Fatal(e)
	}
	ids, f, e := b.Upgrade([]WireID{2, 1})
	if e != nil || len(f) != 32 {
		t.Fatal(e, len(f))
	}
	old, e := b.Downgrade(ids, f)
	if e != nil || !reflect.DeepEqual(old, []WireID{2, 1}) {
		t.Fatal(old, e)
	}
}
func TestExhaustive(t *testing.T) {
	count, values := 0, 0
	for n := 1; n <= 6; n++ {
		for m := 1; m <= 4; m++ {
			old := make([]WireID, n)
			dest := make([]WireID, m)
			for i := range old {
				old[i] = WireID(100 + 3*i)
			}
			for i := range dest {
				dest[i] = WireID(200 + 5*i)
			}
			mapping := make([]Mapping, n)
			var walk func(int)
			walk = func(i int) {
				if i < n {
					for _, d := range dest {
						mapping[i] = Mapping{old[i], d}
						walk(i + 1)
					}
					return
				}
				a, e := Compile("a", "b", old, dest, mapping)
				if e != nil {
					t.Fatal(e)
				}
				rev := append([]Mapping(nil), mapping...)
				for l, r := 0, len(rev)-1; l < r; l, r = l+1, r-1 {
					rev[l], rev[r] = rev[r], rev[l]
				}
				b, e := Compile("a", "b", old, dest, rev)
				if e != nil {
					t.Fatal(e)
				}
				tags, f, e := a.Upgrade(old)
				if e != nil {
					t.Fatal(e)
				}
				restored, e := b.Downgrade(tags, f)
				if e != nil || !reflect.DeepEqual(restored, old) {
					t.Fatal(e, restored, old)
				}
				for _, g := range a.Report() {
					k := len(g.Old)
					if k > 0 && (1<<g.Bits < k || (g.Bits > 0 && 1<<(g.Bits-1) >= k)) {
						t.Fatal("bad bound", g)
					}
				}
				count++
				values += n
			}
			walk(0)
		}
	}
	if count != 6684 {
		t.Fatal(count)
	}
	t.Logf("%d maps, %d old-tag round trips", count, values)
}
