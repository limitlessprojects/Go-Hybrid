func validateConservation(weights [][]Fraction, source, dest *Mesh) bool {
	// Exact arithmetic validation
	total := Fraction(0, 1)
	for i, row := range weights {
		for j, weight := range row {
			cellWidth := Fraction(dest.cells[i][1]-dest.cells[i][0], 1)
			total += weight.Mul(Fraction(source.cells[j][1]-source.cells[j][0], 1)).Div(cellWidth)
		}
	}
	return total.Numerator == 1 && total.Denominator == 1
}
func validateConservation(weights [][]Fraction, source, dest *Mesh) bool {
	// Exact arithmetic validation
	total := Fraction(0, 1)
	for i, row := range weights {
		for j, weight := range row {
			cellWidth := Fraction(dest.cells[i][1]-dest.cells[i][0], 1)
			total += weight.Mul(Fraction(source.cells[j][1]-source.cells[j][0], 1)).Div(cellWidth)
		}
	}
	return total.Numerator == 1 && total.Denominator == 1
}
