func ComposePlans(a, b *TransferPlan) (*TransferPlan, error) {
	if a.destMesh != b.sourceMesh {
		return nil, ErrMeshIdentity
	}
	if len(a.destMesh.cells) != len(b.sourceMesh.cells) {
		return nil, ErrMeshMismatch
	}
	// Composition logic here
}