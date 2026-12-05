package rollbackbudget

import (
	"errors"
	"math/bits"
	"reflect"
	"strings"
	"testing"
)

func TestExhaustiveFiniteModel(t *testing.T) {
	mappingCount := 0
	recordCount := 0
	for oldCount := 1; oldCount <= 6; oldCount++ {
		for newCount := 1; newCount <= 4; newCount++ {
			total := 1
			for range oldCount {
				total *= newCount
			}
			for code := 0; code < total; code++ {
				assignment := make([]int, oldCount)
				value := code
				for i := range assignment {
					assignment[i] = value % newCount
					value /= newCount
				}

				mapping := finiteMapping(oldCount, newCount, assignment)
				plan, err := Compile(mapping)
				if err != nil {
					t.Fatalf("compile old=%d new=%d code=%d: %v", oldCount, newCount, code, err)
				}

				reordered := mapping
				reordered.Old = rotated(mapping.Old, (code+oldCount)%len(mapping.Old))
				reordered.New = rotated(mapping.New, (code+newCount)%len(mapping.New))
				reorderedPlan, err := Compile(reordered)
				if err != nil {
					t.Fatalf("compile reordered old=%d new=%d code=%d: %v", oldCount, newCount, code, err)
				}
				if plan.MappingDigest() != reorderedPlan.MappingDigest() {
					t.Fatalf("declaration order changed map digest: old=%d new=%d code=%d", oldCount, newCount, code)
				}
				for _, newID := range plan.NewWireIDs() {
					group, _ := plan.Group(newID)
					reorderedGroup, _ := reorderedPlan.Group(newID)
					if !reflect.DeepEqual(group, reorderedGroup) {
						t.Fatalf("declaration order changed group for new %d: %#v vs %#v", newID, group, reorderedGroup)
					}
					wantWidth := uint8(0)
					if len(group.OldIDs) > 1 {
						wantWidth = uint8(bits.Len(uint(len(group.OldIDs) - 1)))
					}
					if group.Width != wantWidth {
						t.Fatalf("non-minimal width for group %#v", group)
					}
					if group.Width > 0 && uint(len(group.OldIDs)) <= 1<<(group.Width-1) {
						t.Fatalf("width is not minimal for group %#v", group)
					}
				}

				planOldIDs := plan.OldWireIDs()
				oldIDs := make([]uint16, 0, len(planOldIDs))
				roundTripped := make([]uint16, 0, len(planOldIDs))
				newIDs := make([]uint16, 0, len(planOldIDs))
				for _, oldID := range planOldIDs {
					oldIDs = append(oldIDs, oldID)
					rollback, err := plan.Upgrade(oldID)
					if err != nil {
						t.Fatalf("upgrade old=%d: %v", oldID, err)
					}
					if int(rollback.Rank) >= len(plan.groups[rollback.NewID].OldIDs) {
						t.Fatalf("rank outside group: %#v", rollback)
					}
					newIDs = append(newIDs, rollback.NewID)
					down, err := plan.Downgrade(rollback.NewID, rollback.Rank)
					if err != nil || down != oldID {
						t.Fatalf("downgrade old=%d got=%d err=%v", oldID, down, err)
					}
					roundTripped = append(roundTripped, down)
				}
				if !reflect.DeepEqual(oldIDs, roundTripped) {
					t.Fatalf("rank round trip mismatch: %v vs %v", oldIDs, roundTripped)
				}

				sidecar, err := plan.Encode(oldIDs)
				if err != nil {
					t.Fatalf("encode: %v", err)
				}
				decoded, err := plan.Decode(newIDs, sidecar)
				if err != nil {
					t.Fatalf("decode: %v", err)
				}
				if !reflect.DeepEqual(oldIDs, decoded) {
					t.Fatalf("sidecar round trip mismatch: %v vs %v", oldIDs, decoded)
				}
				mappingCount++
				recordCount += len(oldIDs)
			}
		}
	}
	if mappingCount != 6684 {
		t.Fatalf("mapping count = %d, want 6684", mappingCount)
	}
	t.Logf("exhaustive: %d mappings, %d encoded records, 0 mismatches", mappingCount, recordCount)
}

func finiteMapping(oldCount, newCount int, assignment []int) Mapping {
	oldSchema := SchemaID{1, 1, 1, 1, 1, 1, 1, byte(oldCount)}
	newSchema := SchemaID{2, 2, 2, 2, 2, 2, 2, byte(newCount)}
	m := Mapping{OldSchema: oldSchema, NewSchema: newSchema, OldToNew: make(map[uint16]uint16, oldCount)}
	for i := 0; i < oldCount; i++ {
		oldID := uint16(10 + i*11)
		newID := uint16(1000 + assignment[i]*100)
		m.Old = append(m.Old, Tag{ID: oldID, Name: "old_" + string(rune('A'+i))})
		m.OldToNew[oldID] = newID
	}
	for i := 0; i < newCount; i++ {
		m.New = append(m.New, Tag{ID: uint16(1000 + i*100), Name: "new_" + string(rune('A'+i))})
	}
	return m
}

func rotated[T any](input []T, by int) []T {
	out := append([]T(nil), input...)
	if len(out) == 0 {
		return out
	}
	by %= len(out)
	return append(out[by:], out[:by]...)
}

func TestValidationAndDefensiveCopies(t *testing.T) {
	base := finiteMapping(3, 2, []int{0, 0, 1})
	tests := []struct {
		name   string
		mutate func(*Mapping)
	}{
		{name: "empty old", mutate: func(m *Mapping) { m.Old = nil }},
		{name: "duplicate old ID", mutate: func(m *Mapping) { m.Old[1].ID = m.Old[0].ID }},
		{name: "duplicate old name", mutate: func(m *Mapping) { m.Old[2].Name = m.Old[0].Name }},
		{name: "unknown old key", mutate: func(m *Mapping) { m.OldToNew[999] = 1000 }},
		{name: "unknown new target", mutate: func(m *Mapping) { m.OldToNew[m.Old[0].ID] = 999 }},
		{name: "incomplete mapping", mutate: func(m *Mapping) { delete(m.OldToNew, m.Old[0].ID) }},
		{name: "empty new name", mutate: func(m *Mapping) { m.New[0].Name = "" }},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			m := cloneMapping(base)
			test.mutate(&m)
			if _, err := Compile(m); !errors.Is(err, ErrInvalidMapping) {
				t.Fatalf("error = %v, want ErrInvalidMapping", err)
			}
		})
	}

	plan, err := Compile(base)
	if err != nil {
		t.Fatal(err)
	}
	group, ok := plan.Group(1000)
	if !ok {
		t.Fatal("missing group")
	}
	group.OldIDs[0] = 0
	groupAgain, _ := plan.Group(1000)
	if groupAgain.OldIDs[0] == 0 {
		t.Fatal("Group returned mutable internal storage")
	}
	groups := plan.Groups()
	groups[0].OldIDs[0] = 0
	groupsAgain := plan.Groups()
	if groupsAgain[0].OldIDs[0] == 0 {
		t.Fatal("Groups returned mutable internal storage")
	}
	oldIDs := plan.OldWireIDs()
	newIDs := plan.NewWireIDs()
	oldIDs[0], newIDs[0] = 0, 0
	if plan.OldWireIDs()[0] == 0 || plan.NewWireIDs()[0] == 0 {
		t.Fatal("wire-ID accessors returned mutable internal storage")
	}

	m := fiveTagMapping()
	m.New = append(m.New, Tag{ID: 400, Name: "NewOnly"})
	reportPlan, err := Compile(m)
	if err != nil {
		t.Fatal(err)
	}
	report := reportPlan.Report()
	for _, want := range []string{"old_schema=1011121314151617", "width=2", "NoShippingCharge", "downgrade=new-only"} {
		if !strings.Contains(report, want) {
			t.Fatalf("report missing %q:\n%s", want, report)
		}
	}
}

func cloneMapping(m Mapping) Mapping {
	out := m
	out.Old = append([]Tag(nil), m.Old...)
	out.New = append([]Tag(nil), m.New...)
	out.OldToNew = make(map[uint16]uint16, len(m.OldToNew))
	for oldID, newID := range m.OldToNew {
		out.OldToNew[oldID] = newID
	}
	return out
}

func TestEvidenceSummary(t *testing.T) {
	fivePlan := fiveTagPlan(t)
	plan32, err := Compile(groupedMapping(32, 8))
	if err != nil {
		t.Fatal(err)
	}
	plan256, err := Compile(groupedMapping(256, 128))
	if err != nil {
		t.Fatal(err)
	}
	fixtures := []struct {
		name string
		plan *Plan
	}{
		{name: "five-tag issue fixture (3/1/1 groups)", plan: fivePlan},
		{name: "32 old tags / four groups", plan: plan32},
		{name: "256 old tags / two groups", plan: plan256},
	}
	for _, fixture := range fixtures {
		sequence := fixture.plan.OldWireIDs()
		one, err := fixture.plan.Layout(sequence)
		if err != nil {
			t.Fatalf("%s: %v", fixture.name, err)
		}
		repeats, err := fixture.plan.BreakEvenRepeated(sequence, 10000)
		if err != nil {
			t.Fatalf("%s: %v", fixture.name, err)
		}
		if repeats == 0 {
			t.Fatalf("%s: no break-even below 10,000 repeats", fixture.name)
		}
		repeated := make([]uint16, 0, len(sequence)*repeats)
		for range repeats {
			repeated = append(repeated, sequence...)
		}
		tied, err := fixture.plan.Layout(repeated)
		if err != nil {
			t.Fatalf("%s: %v", fixture.name, err)
		}
		if !tied.SidecarSaves {
			t.Fatalf("%s: break-even layout does not save: %#v", fixture.name, tied)
		}
		t.Logf("%s: one cycle sidecar=%d raw=%d; tie at %d cycles: sidecar=%d raw=%d",
			fixture.name, one.SidecarBytes, one.RawIDBytes, repeats, tied.SidecarBytes, tied.RawIDBytes)
	}
}

func groupedMapping(oldCount, groupSize int) Mapping {
	newCount := (oldCount + groupSize - 1) / groupSize
	m := Mapping{
		OldSchema: SchemaID{3, 3, 3, 3, 3, 3, 3, byte(oldCount)},
		NewSchema: SchemaID{4, 4, 4, 4, 4, 4, 4, byte(newCount)},
		OldToNew:  make(map[uint16]uint16, oldCount),
	}
	for i := 0; i < oldCount; i++ {
		oldID := uint16(i * 3)
		newID := uint16(50000 + (i/groupSize)*100)
		m.Old = append(m.Old, Tag{ID: oldID, Name: "old" + string(rune(65+i%26)) + string(rune(65+i/26))})
		m.OldToNew[oldID] = newID
	}
	for i := 0; i < newCount; i++ {
		m.New = append(m.New, Tag{ID: uint16(50000 + i*100), Name: "new" + string(rune(65+i))})
	}
	return m
}
