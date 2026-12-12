// Package enumrollback prototypes a versioned bridge for closed payload-free enums.
package enumrollback

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"math/bits"
	"sort"
)

type WireID uint32

type Mapping struct{ Old, New WireID }
type Budget struct {
	New  WireID
	Old  []WireID
	Bits int
}
type Bridge struct {
	pair    [32]byte
	forward map[WireID]WireID
	groups  map[WireID][]WireID
}

// Compile checks totality and wire-ID uniqueness. Versions must be immutable
// schema identifiers, not mutable labels such as "latest".
func Compile(oldVersion, newVersion string, oldIDs, newIDs []WireID, mappings []Mapping) (*Bridge, error) {
	if oldVersion == "" || newVersion == "" || oldVersion == newVersion || len(oldIDs) == 0 || len(newIDs) == 0 {
		return nil, errors.New("distinct nonempty versions and nonempty enums required")
	}
	old := append([]WireID(nil), oldIDs...)
	newTags := append([]WireID(nil), newIDs...)
	sort.Slice(old, func(i, j int) bool { return old[i] < old[j] })
	sort.Slice(newTags, func(i, j int) bool { return newTags[i] < newTags[j] })
	b := &Bridge{forward: make(map[WireID]WireID), groups: make(map[WireID][]WireID)}
	knownOld := make(map[WireID]bool)
	for _, id := range old {
		if knownOld[id] {
			return nil, fmt.Errorf("duplicate old ID %d", id)
		}
		knownOld[id] = true
	}
	for _, id := range newTags {
		if _, ok := b.groups[id]; ok {
			return nil, fmt.Errorf("duplicate new ID %d", id)
		}
		b.groups[id] = nil
	}
	for _, m := range mappings {
		if !knownOld[m.Old] {
			return nil, fmt.Errorf("unknown old ID %d", m.Old)
		}
		if _, ok := b.groups[m.New]; !ok {
			return nil, fmt.Errorf("unknown new ID %d", m.New)
		}
		if _, ok := b.forward[m.Old]; ok {
			return nil, fmt.Errorf("duplicate map for %d", m.Old)
		}
		b.forward[m.Old] = m.New
	}
	var canonical bytes.Buffer
	canonical.WriteString("enum-rollback-v1\x00")
	put := func(n uint64) { var p [8]byte; binary.BigEndian.PutUint64(p[:], n); canonical.Write(p[:]) }
	for _, s := range []string{oldVersion, newVersion} {
		put(uint64(len(s)))
		canonical.WriteString(s)
	}
	put(uint64(len(newTags)))
	for _, id := range newTags {
		put(uint64(id))
	}
	put(uint64(len(old)))
	for _, id := range old {
		dest, ok := b.forward[id]
		if !ok {
			return nil, fmt.Errorf("missing map for %d", id)
		}
		b.groups[dest] = append(b.groups[dest], id)
		put(uint64(id))
		put(uint64(dest))
	}
	b.pair = sha256.Sum256(canonical.Bytes())
	return b, nil
}
func width(n int) int {
	if n <= 1 {
		return 0
	}
	return bits.Len(uint(n - 1))
}
func (b *Bridge) Report() []Budget {
	out := make([]Budget, 0, len(b.groups))
	for id, g := range b.groups {
		out = append(out, Budget{id, append([]WireID(nil), g...), width(len(g))})
	}
	sort.Slice(out, func(i, j int) bool { return out[i].New < out[j].New })
	return out
}
func (b *Bridge) RequireZeroBits() error {
	for _, g := range b.Report() {
		if g.Bits != 0 {
			return fmt.Errorf("new tag %d has %d preimages %v; requires %d bits", g.New, len(g.Old), g.Old, g.Bits)
		}
	}
	return nil
}

// Upgrade packs ranks MSB first. Frame is a 32-byte pair fingerprint plus
// ceil(sum of per-result widths / 8) bytes, padded with zero bits.
// Record count and order come from the unchanged upgraded records.
func (b *Bridge) Upgrade(old []WireID) ([]WireID, []byte, error) {
	tags := make([]WireID, len(old))
	frame := append([]byte(nil), b.pair[:]...)
	used := 0
	for i, id := range old {
		dest, ok := b.forward[id]
		if !ok {
			return nil, nil, fmt.Errorf("unknown old ID %d", id)
		}
		tags[i] = dest
		g := b.groups[dest]
		rank := sort.Search(len(g), func(j int) bool { return g[j] >= id })
		for j := width(len(g)) - 1; j >= 0; j-- {
			if used%8 == 0 {
				frame = append(frame, 0)
			}
			if (rank>>j)&1 != 0 {
				frame[len(frame)-1] |= 1 << uint(7-used%8)
			}
			used++
		}
	}
	return tags, frame, nil
}
func (b *Bridge) Downgrade(tags []WireID, frame []byte) ([]WireID, error) {
	if len(frame) < 32 || !bytes.Equal(frame[:32], b.pair[:]) {
		return nil, errors.New("wrong or missing schema pair fingerprint")
	}
	payload := frame[32:]
	used := 0
	out := make([]WireID, len(tags))
	for i, id := range tags {
		g := b.groups[id]
		if len(g) == 0 {
			return nil, fmt.Errorf("new ID %d has no preimage", id)
		}
		rank := 0
		for j := 0; j < width(len(g)); j++ {
			if used/8 >= len(payload) {
				return nil, errors.New("truncated rank stream")
			}
			rank = rank*2 + int((payload[used/8]>>uint(7-used%8))&1)
			used++
		}
		if rank >= len(g) {
			return nil, fmt.Errorf("invalid rank %d for new ID %d", rank, id)
		}
		out[i] = g[rank]
	}
	if len(payload) != (used+7)/8 {
		return nil, errors.New("extra rank bytes")
	}
	if used%8 != 0 && payload[len(payload)-1]&byte((1<<uint(8-used%8))-1) != 0 {
		return nil, errors.New("nonzero padding")
	}
	return out, nil
}
