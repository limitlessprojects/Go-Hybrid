package rollbackbudget

import (
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"errors"
	"fmt"
	"math"
	"math/bits"
	"sort"
	"strings"
)

// SchemaID is a stable identifier for one enum schema. It is deliberately not
// derived from a package version, because multiple names or versions can
// publish the same wire schema.
type SchemaID [8]byte

// Tag is one closed-enum variant. ID is the serialized wire value; Name is
// only used to make diagnostics and the canonical mapping digest unambiguous.
type Tag struct {
	ID   uint16
	Name string
}

// Mapping describes one old-to-new upgrade. OldToNew is keyed by old wire ID.
// New tags absent from all values are new-only and cannot be downgraded.
type Mapping struct {
	OldSchema SchemaID
	NewSchema SchemaID
	Old       []Tag
	New       []Tag
	OldToNew  map[uint16]uint16
}

// Group is the complete rollback domain for one new tag. OldIDs is sorted by
// stable wire ID, not source declaration order.
type Group struct {
	NewID  uint16
	OldIDs []uint16
	Width  uint8
}

// Rollback is the information retained for one upgraded value. Width is the
// minimal fixed width for this new tag's group; Rank is the value's position in
// the group sorted by old wire ID.
type Rollback struct {
	NewID uint16
	Rank  uint16
	Width uint8
}

// Plan is an immutable, validated upgrade mapping.
type Plan struct {
	OldSchema SchemaID
	NewSchema SchemaID
	MapDigest [8]byte
	OldIDs    []uint16
	NewIDs    []uint16

	oldToNew map[uint16]uint16
	groups   map[uint16]Group
	oldNames map[uint16]string
	newNames map[uint16]string
}

var (
	ErrInvalidMapping = errors.New("invalid enum mapping")
	ErrUnknownOldTag  = errors.New("unknown old enum tag")
	ErrUnknownNewTag  = errors.New("unknown new enum tag")
	ErrNewOnlyTag     = errors.New("new-only enum tag has no rollback")
	ErrRankOutOfRange = errors.New("rollback rank is out of range")
)

// Compile validates a mapping and assigns each new tag the minimal fixed-width
// rollback budget ceil(log2(group size)).
func Compile(m Mapping) (*Plan, error) {
	if len(m.Old) == 0 || len(m.New) == 0 {
		return nil, fmt.Errorf("%w: old and new schemas must be non-empty", ErrInvalidMapping)
	}
	if len(m.Old) > math.MaxUint16 || len(m.New) > math.MaxUint16 {
		return nil, fmt.Errorf("%w: schema has more than 65535 tags", ErrInvalidMapping)
	}

	old := append([]Tag(nil), m.Old...)
	newTags := append([]Tag(nil), m.New...)
	sort.Slice(old, func(i, j int) bool { return old[i].ID < old[j].ID })
	sort.Slice(newTags, func(i, j int) bool { return newTags[i].ID < newTags[j].ID })

	oldIDs := make([]uint16, len(old))
	newIDs := make([]uint16, len(newTags))
	newSet := make(map[uint16]struct{}, len(newTags))
	oldNames := make(map[string]struct{}, len(old))
	newNames := make(map[string]struct{}, len(newTags))
	for i, tag := range old {
		if tag.Name == "" {
			return nil, fmt.Errorf("%w: old tag %d has an empty name", ErrInvalidMapping, tag.ID)
		}
		if len(tag.Name) > math.MaxUint16 {
			return nil, fmt.Errorf("%w: old tag %d name is too long", ErrInvalidMapping, tag.ID)
		}
		if i > 0 && old[i-1].ID == tag.ID {
			return nil, fmt.Errorf("%w: duplicate old wire ID %d", ErrInvalidMapping, tag.ID)
		}
		if _, exists := oldNames[tag.Name]; exists {
			return nil, fmt.Errorf("%w: duplicate old tag name %q", ErrInvalidMapping, tag.Name)
		}
		oldNames[tag.Name] = struct{}{}
		oldIDs[i] = tag.ID
	}
	for i, tag := range newTags {
		if tag.Name == "" {
			return nil, fmt.Errorf("%w: new tag %d has an empty name", ErrInvalidMapping, tag.ID)
		}
		if len(tag.Name) > math.MaxUint16 {
			return nil, fmt.Errorf("%w: new tag %d name is too long", ErrInvalidMapping, tag.ID)
		}
		if i > 0 && newTags[i-1].ID == tag.ID {
			return nil, fmt.Errorf("%w: duplicate new wire ID %d", ErrInvalidMapping, tag.ID)
		}
		if _, exists := newNames[tag.Name]; exists {
			return nil, fmt.Errorf("%w: duplicate new tag name %q", ErrInvalidMapping, tag.Name)
		}
		newNames[tag.Name] = struct{}{}
		newIDs[i] = tag.ID
		newSet[tag.ID] = struct{}{}
	}

	oldToNew := make(map[uint16]uint16, len(oldIDs))
	for oldID, newID := range m.OldToNew {
		if !containsID(oldIDs, oldID) {
			return nil, fmt.Errorf("%w: mapping names unknown old wire ID %d", ErrInvalidMapping, oldID)
		}
		if _, ok := newSet[newID]; !ok {
			return nil, fmt.Errorf("%w: old wire ID %d maps to unknown new wire ID %d", ErrInvalidMapping, oldID, newID)
		}
		oldToNew[oldID] = newID
	}
	for _, oldID := range oldIDs {
		if _, ok := oldToNew[oldID]; !ok {
			return nil, fmt.Errorf("%w: old wire ID %d has no new tag", ErrInvalidMapping, oldID)
		}
	}

	members := make(map[uint16][]uint16, len(newIDs))
	for _, oldID := range oldIDs {
		newID := oldToNew[oldID]
		members[newID] = append(members[newID], oldID)
	}

	groups := make(map[uint16]Group, len(newIDs))
	for _, newID := range newIDs {
		oldIDsForNew := append([]uint16(nil), members[newID]...)
		sort.Slice(oldIDsForNew, func(i, j int) bool { return oldIDsForNew[i] < oldIDsForNew[j] })
		width := uint8(0)
		if len(oldIDsForNew) > 1 {
			width = uint8(bits.Len(uint(len(oldIDsForNew) - 1)))
		}
		groups[newID] = Group{NewID: newID, OldIDs: oldIDsForNew, Width: width}
	}

	p := &Plan{
		OldSchema: m.OldSchema,
		NewSchema: m.NewSchema,
		OldIDs:    oldIDs,
		NewIDs:    newIDs,
		oldToNew:  oldToNew,
		groups:    groups,
		oldNames:  make(map[uint16]string, len(old)),
		newNames:  make(map[uint16]string, len(newTags)),
	}
	for _, tag := range old {
		p.oldNames[tag.ID] = tag.Name
	}
	for _, tag := range newTags {
		p.newNames[tag.ID] = tag.Name
	}
	p.MapDigest = digestMapping(p, old, newTags)
	return p, nil
}

func digestMapping(p *Plan, old, newTags []Tag) [8]byte {
	h := sha256.New()
	_, _ = h.Write([]byte("hybrid-enum-map-v1\x00"))
	_, _ = h.Write(p.OldSchema[:])
	_, _ = h.Write(p.NewSchema[:])
	var word [4]byte
	for _, tag := range old {
		binary.LittleEndian.PutUint16(word[:2], tag.ID)
		binary.LittleEndian.PutUint16(word[2:], p.oldToNew[tag.ID])
		_, _ = h.Write(word[:])
		binary.LittleEndian.PutUint32(word[:], uint32(len(tag.Name)))
		_, _ = h.Write(word[:])
		_, _ = h.Write([]byte(tag.Name))
	}
	for _, tag := range newTags {
		binary.LittleEndian.PutUint16(word[:2], tag.ID)
		binary.LittleEndian.PutUint16(word[2:], uint16(len(tag.Name)))
		_, _ = h.Write(word[:])
		_, _ = h.Write([]byte(tag.Name))
	}
	sum := h.Sum(nil)
	var out [8]byte
	copy(out[:], sum[:8])
	return out
}

func containsID(ids []uint16, want uint16) bool {
	i := sort.Search(len(ids), func(i int) bool { return ids[i] >= want })
	return i < len(ids) && ids[i] == want
}

// Upgrade returns the new tag and the rollback metadata that must accompany it.
func (p *Plan) Upgrade(oldID uint16) (Rollback, error) {
	newID, ok := p.oldToNew[oldID]
	if !ok {
		return Rollback{}, fmt.Errorf("%w: %d", ErrUnknownOldTag, oldID)
	}
	group, ok := p.groups[newID]
	if !ok {
		return Rollback{}, fmt.Errorf("%w: %d", ErrUnknownNewTag, newID)
	}
	for rank, id := range group.OldIDs {
		if id == oldID {
			return Rollback{NewID: newID, Rank: uint16(rank), Width: group.Width}, nil
		}
	}
	return Rollback{}, fmt.Errorf("%w: old %d mapped to new %d without a group member", ErrInvalidMapping, oldID, newID)
}

// Downgrade maps a retained rank back to the original old wire ID.
func (p *Plan) Downgrade(newID uint16, rank uint16) (uint16, error) {
	group, ok := p.groups[newID]
	if !ok {
		return 0, fmt.Errorf("%w: %d", ErrUnknownNewTag, newID)
	}
	if len(group.OldIDs) == 0 {
		return 0, fmt.Errorf("%w: %d", ErrNewOnlyTag, newID)
	}
	if int(rank) >= len(group.OldIDs) || (group.Width < 16 && uint32(rank) >= uint32(1)<<group.Width) {
		return 0, fmt.Errorf("%w: new %d rank %d, group size %d width %d", ErrRankOutOfRange, newID, rank, len(group.OldIDs), group.Width)
	}
	return group.OldIDs[rank], nil
}

// RollbackWidth returns the published budget for a new tag, including zero for
// new-only tags. Downgrade separately rejects a new-only tag.
func (p *Plan) RollbackWidth(newID uint16) (uint8, error) {
	group, ok := p.groups[newID]
	if !ok {
		return 0, fmt.Errorf("%w: %d", ErrUnknownNewTag, newID)
	}
	return group.Width, nil
}

// Group returns a defensive copy of one rollback group.
func (p *Plan) Group(newID uint16) (Group, bool) {
	group, ok := p.groups[newID]
	if !ok {
		return Group{}, false
	}
	group.OldIDs = append([]uint16(nil), group.OldIDs...)
	return group, true
}

// Groups returns every new tag's rollback group in stable wire-ID order.
func (p *Plan) Groups() []Group {
	groups := make([]Group, 0, len(p.NewIDs))
	for _, newID := range p.NewIDs {
		group, _ := p.Group(newID)
		groups = append(groups, group)
	}
	return groups
}

// Report renders the reviewable release artifact described by the proposal.
func (p *Plan) Report() string {
	var b strings.Builder
	fmt.Fprintf(&b, "old_schema=%s\n", hex.EncodeToString(p.OldSchema[:]))
	fmt.Fprintf(&b, "new_schema=%s\n", hex.EncodeToString(p.NewSchema[:]))
	fmt.Fprintf(&b, "mapping_digest=%s\n", hex.EncodeToString(p.MapDigest[:]))
	for _, group := range p.Groups() {
		fmt.Fprintf(&b, "new=%d name=%q width=%d", group.NewID, p.newNames[group.NewID], group.Width)
		if len(group.OldIDs) == 0 {
			fmt.Fprintln(&b, " old_tags=[] downgrade=new-only")
			continue
		}
		b.WriteString(" old_tags=[")
		for i, oldID := range group.OldIDs {
			if i > 0 {
				b.WriteString(", ")
			}
			fmt.Fprintf(&b, "%q(%d)", p.oldNames[oldID], oldID)
		}
		b.WriteString("]\n")
	}
	return b.String()
}
