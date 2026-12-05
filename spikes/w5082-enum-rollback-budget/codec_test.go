package rollbackbudget

import (
	"encoding/binary"
	"errors"
	"reflect"
	"testing"
)

func TestFiveTagFixtureAndMutationRejection(t *testing.T) {
	plan := fiveTagPlan(t)
	oldIDs := []uint16{30, 10, 20, 40, 50}
	newIDs := []uint16{100, 100, 100, 200, 300}
	sidecar, err := plan.Encode(oldIDs)
	if err != nil {
		t.Fatal(err)
	}
	decoded, err := plan.Decode(newIDs, sidecar)
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(decoded, oldIDs) {
		t.Fatalf("decoded %v, want %v", decoded, oldIDs)
	}

	for _, newID := range []uint16{100, 200, 300} {
		width, err := plan.RollbackWidth(newID)
		if err != nil {
			t.Fatal(err)
		}
		t.Logf("new tag %d rollback width = %d bits", newID, width)
	}
	layout, err := plan.Layout(oldIDs)
	if err != nil {
		t.Fatal(err)
	}
	if layout.SidecarBytes != len(sidecar) {
		t.Fatalf("layout says %d bytes, encoder wrote %d", layout.SidecarBytes, len(sidecar))
	}

	tests := []struct {
		name   string
		mutate func([]byte) []byte
		want   error
	}{
		{name: "bad magic", mutate: func(b []byte) []byte { b[0] ^= 1; return b }, want: ErrMalformedSidecar},
		{name: "bad version", mutate: func(b []byte) []byte { b[4]++; return b }, want: ErrMalformedSidecar},
		{name: "flags", mutate: func(b []byte) []byte { b[5] = 1; return b }, want: ErrMalformedSidecar},
		{name: "reserved head", mutate: func(b []byte) []byte { b[6] = 1; return b }, want: ErrMalformedSidecar},
		{name: "reserved tail", mutate: func(b []byte) []byte { b[47] = 1; return b }, want: ErrMalformedSidecar},
		{name: "old count", mutate: func(b []byte) []byte { binary.LittleEndian.PutUint16(b[32:34], 9); return b }, want: ErrMalformedSidecar},
		{name: "new count", mutate: func(b []byte) []byte { binary.LittleEndian.PutUint16(b[34:36], 9); return b }, want: ErrMalformedSidecar},
		{name: "mapping digest", mutate: func(b []byte) []byte { b[24] ^= 1; return b }, want: ErrMappingDigest},
		{name: "record count", mutate: func(b []byte) []byte { binary.LittleEndian.PutUint32(b[36:40], 4); return b }, want: ErrRecordCount},
		{name: "payload length", mutate: func(b []byte) []byte { binary.LittleEndian.PutUint32(b[40:44], 0); return b }, want: ErrPayloadLength},
		{name: "truncated header", mutate: func(b []byte) []byte { return b[:47] }, want: ErrMalformedSidecar},
		{name: "trailing byte", mutate: func(b []byte) []byte { return append(b, 0) }, want: ErrPayloadLength},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			mutated := append([]byte(nil), sidecar...)
			mutated = test.mutate(mutated)
			if _, err := plan.Decode(newIDs, mutated); !errors.Is(err, test.want) {
				t.Fatalf("error = %v, want %v", err, test.want)
			}
		})
	}

	t.Run("wrong record count", func(t *testing.T) {
		if _, err := plan.Decode(newIDs[:4], sidecar); !errors.Is(err, ErrRecordCount) {
			t.Fatalf("error = %v, want ErrRecordCount", err)
		}
	})
	t.Run("out of range rank", func(t *testing.T) {
		one, err := plan.Encode([]uint16{10})
		if err != nil {
			t.Fatal(err)
		}
		one[SidecarHeaderBytes] |= 0xc0 // width 2, rank 3 in the three-member group
		if _, err := plan.Decode([]uint16{100}, one); !errors.Is(err, ErrRankOutOfRange) {
			t.Fatalf("error = %v, want ErrRankOutOfRange", err)
		}
	})
	t.Run("nonzero padding", func(t *testing.T) {
		mutated := append([]byte(nil), sidecar...)
		mutated[len(mutated)-1] |= 0x01
		if _, err := plan.Decode(newIDs, mutated); !errors.Is(err, ErrPadding) {
			t.Fatalf("error = %v, want ErrPadding", err)
		}
	})
}

func TestSchemaPairAndMappingIdentity(t *testing.T) {
	plan := fiveTagPlan(t)
	sidecar, err := plan.Encode([]uint16{10, 20, 30, 40, 50})
	if err != nil {
		t.Fatal(err)
	}
	newIDs := []uint16{100, 100, 100, 200, 300}

	differentPair := cloneMapping(fiveTagMapping())
	differentPair.OldSchema[0] ^= 1
	pairPlan, err := Compile(differentPair)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := pairPlan.Decode(newIDs, sidecar); !errors.Is(err, ErrSchemaPair) {
		t.Fatalf("error = %v, want ErrSchemaPair", err)
	}

	differentMap := cloneMapping(fiveTagMapping())
	differentMap.OldToNew[20] = 200
	differentMap.OldToNew[40] = 100
	mapPlan, err := Compile(differentMap)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := mapPlan.Decode(newIDs, sidecar); !errors.Is(err, ErrMappingDigest) {
		t.Fatalf("error = %v, want ErrMappingDigest", err)
	}
}

func TestNewOnlyTagFailsDowngrade(t *testing.T) {
	m := fiveTagMapping()
	m.New = append(m.New, Tag{ID: 400, Name: "new_only"})
	plan, err := Compile(m)
	if err != nil {
		t.Fatal(err)
	}
	sidecar, err := plan.Encode([]uint16{10, 20, 30, 40, 50})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := plan.Decode([]uint16{100, 100, 100, 200, 400}, sidecar); !errors.Is(err, ErrNewOnlyTag) {
		t.Fatalf("error = %v, want ErrNewOnlyTag", err)
	}
	width, err := plan.RollbackWidth(400)
	if err != nil || width != 0 {
		t.Fatalf("new-only width=%d err=%v", width, err)
	}
	if _, err := plan.Decode([]uint16{999}, sidecar); !errors.Is(err, ErrRecordCount) {
		t.Fatalf("record-count check should run before unknown tag: %v", err)
	}
}

func TestThirtyTwoTagBitBudget(t *testing.T) {
	m := groupedMapping(32, 8)
	plan, err := Compile(m)
	if err != nil {
		t.Fatal(err)
	}
	for _, newID := range plan.NewWireIDs() {
		width, err := plan.RollbackWidth(newID)
		if err != nil {
			t.Fatal(err)
		}
		if width != 3 {
			t.Fatalf("new %d width=%d, want 3", newID, width)
		}
	}
	oldIDs := plan.OldWireIDs()
	sidecar, err := plan.Encode(oldIDs)
	if err != nil {
		t.Fatal(err)
	}
	decoded, err := plan.Decode(groupedNewIDs(plan, oldIDs), sidecar)
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(decoded, oldIDs) {
		t.Fatal("32-tag sidecar did not round trip")
	}
}

func groupedNewIDs(plan *Plan, oldIDs []uint16) []uint16 {
	out := make([]uint16, len(oldIDs))
	for i, oldID := range oldIDs {
		rollback, _ := plan.Upgrade(oldID)
		out[i] = rollback.NewID
	}
	return out
}

func FuzzDecodeNeverPanics(f *testing.F) {
	plan := fiveTagPlan(f)
	valid, err := plan.Encode([]uint16{10, 20, 30, 40, 50})
	if err != nil {
		f.Fatal(err)
	}
	f.Add(valid, uint8(5))
	f.Add([]byte{}, uint8(0))
	f.Fuzz(func(t *testing.T, sidecar []byte, selector uint8) {
		if len(sidecar) > 1<<20 {
			t.Skip()
		}
		count := int(selector % 9)
		choices := []uint16{100, 100, 100, 200, 300, 400, 999}
		newIDs := make([]uint16, count)
		for i := range newIDs {
			newIDs[i] = choices[(int(selector)+i)%len(choices)]
		}
		_, _ = plan.Decode(newIDs, sidecar)
	})
}

type testHelper interface {
	Helper()
	Fatal(...any)
}

func fiveTagPlan(t testHelper) *Plan {
	t.Helper()
	plan, err := Compile(fiveTagMapping())
	if err != nil {
		t.Fatal(err)
	}
	return plan
}

func fiveTagMapping() Mapping {
	return Mapping{
		OldSchema: SchemaID{0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17},
		NewSchema: SchemaID{0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27},
		Old: []Tag{
			{ID: 20, Name: "InStorePickup"},
			{ID: 10, Name: "DigitalDelivery"},
			{ID: 30, Name: "FeeWaived"},
			{ID: 40, Name: "Standard"},
			{ID: 50, Name: "Express"},
		},
		New: []Tag{
			{ID: 300, Name: "Express"},
			{ID: 100, Name: "NoShippingCharge"},
			{ID: 200, Name: "Standard"},
		},
		OldToNew: map[uint16]uint16{10: 100, 20: 100, 30: 100, 40: 200, 50: 300},
	}
}
