package rollbackbudget

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"math"
	"math/bits"
)

const (
	SidecarVersion     = 1
	SidecarHeaderBytes = 48
)

var (
	ErrMalformedSidecar = errors.New("malformed rollback sidecar")
	ErrSchemaPair       = errors.New("rollback sidecar schema pair mismatch")
	ErrMappingDigest    = errors.New("rollback sidecar mapping digest mismatch")
	ErrRecordCount      = errors.New("rollback sidecar record count mismatch")
	ErrPayloadLength    = errors.New("rollback sidecar payload length mismatch")
	ErrPadding          = errors.New("rollback sidecar has nonzero padding")
)

var sidecarMagic = [4]byte{'R', 'B', 'L', '1'}

// Layout is the exact accounting used by the spike. The sidecar total includes
// its fixed metadata header and final-byte padding. Raw old IDs are bit-packed
// at the minimal width required by the largest old wire ID; this is deliberately
// the most favorable version of the direct-ID alternative.
type Layout struct {
	RecordCount  int
	HeaderBytes  int
	PayloadBytes int
	PayloadBits  int
	SidecarBytes int
	RawIDWidth   int
	RawIDBits    int
	RawIDBytes   int
	SidecarSaves bool
}

// Layout describes the encoded sidecar and a bit-packed direct-old-ID control.
func (p *Plan) Layout(oldIDs []uint16) (Layout, error) {
	if len(oldIDs) > math.MaxUint32 {
		return Layout{}, fmt.Errorf("%w: too many records", ErrInvalidMapping)
	}
	payloadBits := 0
	for _, oldID := range oldIDs {
		rollback, err := p.Upgrade(oldID)
		if err != nil {
			return Layout{}, err
		}
		payloadBits += int(rollback.Width)
	}
	return p.layoutForPayload(len(oldIDs), payloadBits), nil
}

func (p *Plan) layoutForPayload(recordCount, payloadBits int) Layout {
	payloadBytes := (payloadBits + 7) / 8
	rawWidth := 0
	for _, oldID := range p.OldIDs {
		rawWidth = max(rawWidth, bits.Len16(oldID))
	}
	rawBits := recordCount * rawWidth
	return Layout{
		RecordCount:  recordCount,
		HeaderBytes:  SidecarHeaderBytes,
		PayloadBytes: payloadBytes,
		PayloadBits:  payloadBits,
		SidecarBytes: SidecarHeaderBytes + payloadBytes,
		RawIDWidth:   rawWidth,
		RawIDBits:    rawBits,
		RawIDBytes:   (rawBits + 7) / 8,
		SidecarSaves: SidecarHeaderBytes+payloadBytes <= (rawBits+7)/8,
	}
}

// BreakEvenRepeated returns the first positive number of complete old-ID
// sequences whose sidecar is no larger than bit-packed old IDs. Zero means it
// was not found below limit.
func (p *Plan) BreakEvenRepeated(sequence []uint16, limit int) (int, error) {
	if len(sequence) == 0 || limit <= 0 {
		return 0, fmt.Errorf("%w: break-even needs a non-empty sequence and positive limit", ErrInvalidMapping)
	}
	one, err := p.Layout(sequence)
	if err != nil {
		return 0, err
	}
	for repeats := 1; repeats <= limit; repeats++ {
		layout := p.layoutForPayload(one.RecordCount*repeats, one.PayloadBits*repeats)
		if layout.SidecarSaves {
			return repeats, nil
		}
	}
	return 0, nil
}

// Encode writes one sidecar for the values produced by upgrading oldIDs.
func (p *Plan) Encode(oldIDs []uint16) ([]byte, error) {
	decisions := make([]rankDecision, len(oldIDs))
	for i, oldID := range oldIDs {
		rollback, err := p.Upgrade(oldID)
		if err != nil {
			return nil, err
		}
		decisions[i] = rankDecision{newID: rollback.NewID, rank: rollback.Rank, width: rollback.Width}
	}
	return p.encodeDecisions(decisions)
}

type rankDecision struct {
	newID uint16
	rank  uint16
	width uint8
}

func (p *Plan) encodeDecisions(decisions []rankDecision) ([]byte, error) {
	if len(decisions) > math.MaxUint32 {
		return nil, fmt.Errorf("%w: too many records", ErrInvalidMapping)
	}
	payloadBits := 0
	for _, decision := range decisions {
		payloadBits += int(decision.width)
	}
	if uint64(payloadBits) > uint64(math.MaxUint32)*8 {
		return nil, fmt.Errorf("%w: sidecar payload exceeds uint32 bytes", ErrInvalidMapping)
	}
	payloadBytes := (payloadBits + 7) / 8
	total := SidecarHeaderBytes + payloadBytes
	out := make([]byte, total)
	copy(out[:4], sidecarMagic[:])
	out[4] = SidecarVersion
	copy(out[8:16], p.OldSchema[:])
	copy(out[16:24], p.NewSchema[:])
	copy(out[24:32], p.MapDigest[:])
	binary.LittleEndian.PutUint16(out[32:34], uint16(len(p.OldIDs)))
	binary.LittleEndian.PutUint16(out[34:36], uint16(len(p.NewIDs)))
	binary.LittleEndian.PutUint32(out[36:40], uint32(len(decisions)))
	binary.LittleEndian.PutUint32(out[40:44], uint32(payloadBytes))

	writer := bitWriter{buf: out[SidecarHeaderBytes:]}
	for _, decision := range decisions {
		if decision.width > 16 {
			return nil, fmt.Errorf("%w: rank width %d exceeds 16", ErrInvalidMapping, decision.width)
		}
		if decision.width < 16 && uint32(decision.rank) >= uint32(1)<<decision.width {
			return nil, fmt.Errorf("%w: new %d rank %d width %d", ErrRankOutOfRange, decision.newID, decision.rank, decision.width)
		}
		writer.write(decision.rank, decision.width)
	}
	return out, nil
}

// Decode consumes ranks for newIDs in the same record order. The primary
// upgraded records supply newIDs; only rollback ranks live in the sidecar.
func (p *Plan) Decode(newIDs []uint16, sidecar []byte) ([]uint16, error) {
	if len(sidecar) < SidecarHeaderBytes {
		return nil, fmt.Errorf("%w: got %d bytes, need header of %d", ErrMalformedSidecar, len(sidecar), SidecarHeaderBytes)
	}
	if !bytes.Equal(sidecar[:4], sidecarMagic[:]) {
		return nil, fmt.Errorf("%w: bad magic", ErrMalformedSidecar)
	}
	if sidecar[4] != SidecarVersion {
		return nil, fmt.Errorf("%w: unsupported version %d", ErrMalformedSidecar, sidecar[4])
	}
	if sidecar[5] != 0 || sidecar[6] != 0 || sidecar[7] != 0 || !allZero(sidecar[44:48]) {
		return nil, fmt.Errorf("%w: reserved header fields are nonzero", ErrMalformedSidecar)
	}
	if !bytes.Equal(sidecar[8:16], p.OldSchema[:]) || !bytes.Equal(sidecar[16:24], p.NewSchema[:]) {
		return nil, ErrSchemaPair
	}
	if !bytes.Equal(sidecar[24:32], p.MapDigest[:]) {
		return nil, ErrMappingDigest
	}
	if binary.LittleEndian.Uint16(sidecar[32:34]) != uint16(len(p.OldIDs)) || binary.LittleEndian.Uint16(sidecar[34:36]) != uint16(len(p.NewIDs)) {
		return nil, fmt.Errorf("%w: schema counts differ from plan", ErrMalformedSidecar)
	}
	if binary.LittleEndian.Uint32(sidecar[36:40]) != uint32(len(newIDs)) {
		return nil, fmt.Errorf("%w: header has %d, caller supplied %d", ErrRecordCount, binary.LittleEndian.Uint32(sidecar[36:40]), len(newIDs))
	}
	payloadLen := int(binary.LittleEndian.Uint32(sidecar[40:44]))
	if payloadLen != len(sidecar)-SidecarHeaderBytes {
		return nil, fmt.Errorf("%w: header has %d, actual %d", ErrPayloadLength, payloadLen, len(sidecar)-SidecarHeaderBytes)
	}

	payloadBits := 0
	widths := make([]uint8, len(newIDs))
	for i, newID := range newIDs {
		width, err := p.RollbackWidth(newID)
		if err != nil {
			return nil, err
		}
		widths[i] = width
		payloadBits += int(width)
	}
	expectedPayload := (payloadBits + 7) / 8
	if payloadLen != expectedPayload {
		return nil, fmt.Errorf("%w: expected %d for supplied tags, header has %d", ErrPayloadLength, expectedPayload, payloadLen)
	}
	if payloadBits%8 != 0 && len(sidecar) > SidecarHeaderBytes {
		usedMask := byte(0xff << (8 - (payloadBits % 8)))
		if sidecar[len(sidecar)-1]&^usedMask != 0 {
			return nil, ErrPadding
		}
	}

	reader := bitReader{buf: sidecar[SidecarHeaderBytes:]}
	oldIDs := make([]uint16, len(newIDs))
	for i, newID := range newIDs {
		rank := reader.read(widths[i])
		oldID, err := p.Downgrade(newID, rank)
		if err != nil {
			return nil, err
		}
		oldIDs[i] = oldID
	}
	return oldIDs, nil
}

func allZero(data []byte) bool {
	for _, b := range data {
		if b != 0 {
			return false
		}
	}
	return true
}

type bitWriter struct {
	buf      []byte
	bitIndex int
}

func (w *bitWriter) write(value uint16, width uint8) {
	for bit := int(width) - 1; bit >= 0; bit-- {
		if value&(1<<bit) != 0 {
			w.buf[w.bitIndex/8] |= 1 << (7 - (w.bitIndex % 8))
		}
		w.bitIndex++
	}
}

type bitReader struct {
	buf      []byte
	bitIndex int
}

func (r *bitReader) read(width uint8) uint16 {
	var value uint16
	for i := uint8(0); i < width; i++ {
		value <<= 1
		if r.buf[r.bitIndex/8]&(1<<(7-(r.bitIndex%8))) != 0 {
			value |= 1
		}
		r.bitIndex++
	}
	return value
}
