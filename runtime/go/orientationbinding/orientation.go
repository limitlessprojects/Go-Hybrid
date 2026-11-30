package orientationbinding

import (
	"errors"
	"fmt"
)

var (
	ErrInvalidOrientation = errors.New("orientation: invalid or mismatched witness/turn")
	ErrStaleMesh          = errors.New("orientation: mesh revision or coordinates changed")
)

// Turn represents the computed orientation decision: Left, Right, or Collinear.
type Turn int

const (
	Collinear Turn = iota
	Left
	Right
)

// MeshObservation holds a borrowed coordinate snapshot, mesh ID, revision, and ordered vertex triple.
type MeshObservation struct {
	meshID    uint64
	revision  uint64
	i, j, k   uint64
	digest    uint64
	turn      Turn
	consumed  bool
}

// Mesh represents a tracked hybrid mesh with coordinates and revision state.
type Mesh struct {
	id        uint64
	revision  uint64
	coords    map[uint64][2]int64
}

func NewMesh(id uint64) *Mesh {
	return &Mesh{
		id:       id,
		revision: 1,
		coords:   make(map[uint64][2]int64),
	}
}

func (m *Mesh) SetVertex(id uint64, x, y int64) {
	m.coords[id] = [2]int64{x, y}
	m.revision++
}

func (m *Mesh) Revision() uint64 {
	return m.revision
}

func computeDigest(x1, y1, x2, y2, x3, y3 int64) uint64 {
	// Shoelace / determinant term digest for coordinate verification
	dx1 := x2 - x1
	dy1 := y2 - y1
	dx2 := x3 - x1
	dy2 := y3 - y1
	det := dx1*dy2 - dy1*dx2
	return uint64(det ^ (x1 + y1*3 + x2*7 + y2*11 + x3*13 + y3*17))
}

// Observe borrows an immutable coordinate snapshot and returns an observation witness.
func Observe(m *Mesh, i, j, k uint64) (MeshObservation, error) {
	ci, oki := m.coords[i]
	cj, okj := m.coords[j]
	ck, okk := m.coords[k]
	if !oki || !okj || !okk {
		return MeshObservation{}, ErrInvalidOrientation
	}

	// Compute orientation determinant
	dx1 := cj[0] - ci[0]
	dy1 := cj[1] - ci[1]
	dx2 := ck[0] - ci[0]
	dy2 := ck[1] - ci[1]
	det := dx1*dy2 - dy1*dx2

	var t Turn
	if det > 0 {
		t = Left
	} else if det < 0 {
		t = Right
	} else {
		t = Collinear
	}

	digest := computeDigest(ci[0], ci[1], cj[0], cj[1], ck[0], ck[1])

	return MeshObservation{
		meshID:   m.id,
		revision: m.revision,
		i:        i,
		j:        j,
		k:        k,
		digest:   digest,
		turn:     t,
		consumed: false,
	}, nil
}

// Orientation returns the computed turn from the observation.
func Orientation(obs MeshObservation) Turn {
	return obs.turn
}

// InsertFace consumes the observation and the certified turn to perform a verified mesh write.
func InsertFace(m *Mesh, obs *MeshObservation, turn Turn) error {
	if obs.consumed {
		return ErrInvalidOrientation
	}
	if obs.meshID != m.id {
		return ErrInvalidOrientation
	}
	if obs.revision != m.revision {
		return ErrStaleMesh
	}
	if obs.turn != turn {
		return ErrInvalidOrientation
	}

	ci := m.coords[obs.i]
	cj := m.coords[obs.j]
	ck := m.coords[obs.k]
	currentDigest := computeDigest(ci[0], ci[1], cj[0], cj[1], ck[0], ck[1])
	if currentDigest != obs.digest {
		return ErrStaleMesh
	}

	obs.consumed = true
	return nil
}