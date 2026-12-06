type TransferPlan struct {
	sourceMesh  *Mesh
	destMesh    *Mesh
	weights     [][]Fraction
	conserved   bool
}
func NewTransferPlan(source, dest *Mesh) *TransferPlan {
	weights := rowPlan(source, dest)
	conserved := validateConservation(weights, source, dest)
	return &TransferPlan{
		sourceMesh:  source,
		destMesh:    dest,
		weights:     weights,
		conserved:   conserved,
	}
}

func (p *TransferPlan) Apply(field []float64) ([]float64, error) {
	if len(field) != p.sourceMesh.cellCount {
		return nil, ErrInvalidFieldSize
	}
	if !p.conserved {
		return nil, ErrConservationViolation
	}
	result := make([]float64, p.destMesh.cellCount)
	for i, row := range p.weights {
		for j, weight := range row {
			result[i] += field[j] * float64(weight.Numerator) / float64(weight.Denominator)
		}
	}
	return result, nil
}
