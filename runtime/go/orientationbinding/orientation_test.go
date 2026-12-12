package orientationbinding

import (
	"testing"
)

func TestOrientationObservationAndCommit(t *testing.T) {
	mesh := NewMesh(1)
	mesh.SetVertex(1, 0, 0)
	mesh.SetVertex(2, 100, 0)
	mesh.SetVertex(3, 50, 100)

	obs, err := Observe(mesh, 1, 2, 3)
	if err != nil {
		t.Fatalf("unexpected observe error: %v", err)
	}

	turn := Orientation(obs)
	if turn != Left {
		t.Errorf("expected Left turn, got %v", turn)
	}

	if err := InsertFace(mesh, &obs, turn); err != nil {
		t.Errorf("unexpected insert face error: %v", err)
	}

	// Negative control 1: reusing consumed observation should fail
	if err := InsertFace(mesh, &obs, turn); err == nil {
		t.Errorf("expected error reusing consumed observation")
	}
}

func TestNegativeControls(t *testing.T) {
	mesh1 := NewMesh(1)
	mesh1.SetVertex(1, 0, 0)
	mesh1.SetVertex(2, 100, 0)
	mesh1.SetVertex(3, 50, 100)

	mesh2 := NewMesh(2)
	mesh2.SetVertex(1, 0, 0)
	mesh2.SetVertex(2, 100, 0)
	mesh2.SetVertex(3, 50, 100)

	obs, err := Observe(mesh1, 1, 2, 3)
	if err != nil {
		t.Fatalf("observe failed: %v", err)
	}

	// 1. Wrong order
	wrongOrderObs, _ := Observe(mesh1, 1, 3, 2)
	if err := InsertFace(mesh1, &wrongOrderObs, Left); err == nil {
		t.Error("expected failure for wrong vertex order")
	}

	// 2. Coordinate edit with revision bump
	mesh1.SetVertex(3, 51, 100)
	if err := InsertFace(mesh1, &obs, Left); err == nil {
		t.Error("expected failure after coordinate change")
	}

	// Reset mesh1 for other mesh check
	mesh1 = NewMesh(1)
	mesh1.SetVertex(1, 0, 0)
	mesh1.SetVertex(2, 100, 0)
	mesh1.SetVertex(3, 50, 100)
	obs2, _ := Observe(mesh1, 1, 2, 3)

	// 3. Other mesh at same revision
	if err := InsertFace(mesh2, &obs2, Left); err == nil {
		t.Error("expected failure when applied to different mesh ID")
	}
}