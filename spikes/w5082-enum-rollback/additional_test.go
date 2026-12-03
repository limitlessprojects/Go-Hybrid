package enumrollback

import (
	"bytes"
	"reflect"
	"testing"
)

func TestGoldenRankStream(t *testing.T) {
	b := fixture(t, false, "v2")
	// Ranks 2,0,1,2,1 encode as 10 00 01 10 01, then six zero bits.
	old := []WireID{30, 10, 20, 40, 50, 30, 20}
	tags, frame, err := b.Upgrade(old)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(frame[32:], []byte{0x86, 0x40}) {
		t.Fatalf("payload %x", frame[32:])
	}
	if !reflect.DeepEqual(tags, []WireID{100, 100, 100, 200, 300, 100, 100}) {
		t.Fatal(tags)
	}
}

func TestReportDoesNotExposeState(t *testing.T) {
	b := fixture(t, false, "v2")
	report := b.Report()
	report[0].Old[0] = 999
	tags, frame, err := b.Upgrade([]WireID{10})
	if err != nil {
		t.Fatal(err)
	}
	old, err := b.Downgrade(tags, frame)
	if err != nil || !reflect.DeepEqual(old, []WireID{10}) {
		t.Fatal(old, err)
	}
}

func TestSameVersionsRejected(t *testing.T) {
	for _, pair := range [][2]string{{"", "b"}, {"a", ""}, {"a", "a"}} {
		if _, err := Compile(pair[0], pair[1], []WireID{1}, []WireID{2}, []Mapping{{1, 2}}); err == nil {
			t.Fatal("accepted", pair)
		}
	}
}

func TestEmptyBatch(t *testing.T) {
	b := fixture(t, false, "v2")
	tags, frame, err := b.Upgrade(nil)
	if err != nil || len(tags) != 0 || len(frame) != 32 {
		t.Fatal(tags, len(frame), err)
	}
	old, err := b.Downgrade(tags, frame)
	if err != nil || len(old) != 0 {
		t.Fatal(old, err)
	}
}
