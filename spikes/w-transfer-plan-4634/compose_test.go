func TestComposeInvalidMesh(t *testing.T) {
	planAB := NewTransferPlan(meshA, meshB)
	planBC := NewTransferPlan(meshB, meshC)
	result, err := ComposePlans(planAB, planBC)
	require.Error(t, err)
	require.Equal(t, ErrMeshIdentity, err)
	require.Nil(t, result)
}