package pipeline

import "fmt"

// Stage represents a fixed-rate, stateless transformation stage
type Stage struct {
	Name        string
	InputArity  int
	OutputArity int
	// For each output lane, list input dependencies (by lane index)
	Dependencies [][]int
}

// SeekablePipeline represents a closed acyclic pipeline of fixed-rate stages
type SeekablePipeline struct {
	stages []Stage
	// Source is the initial input stream (must implement ReaderAt)
	Source ReaderAt
}

// NewPipeline creates a new seekable pipeline from a sequence of stages
func NewPipeline(source ReaderAt, stages ...Stage) *SeekablePipeline {
	return &SeekablePipeline{
		stages: stages,
		Source: source,
	}
}

// At returns the value at the specified output coordinate
func (p *SeekablePipeline) At(k int) ([]uint32, error) {
	if len(p.stages) == 0 {
		return nil, fmt.Errorf("no stages in pipeline")
	}

	// Start from the final stage and work backward
	currentStage := p.stages[len(p.stages)-1]
	inputIndices, err := p.computeInputIndices(currentStage, k)
	if err != nil {
		return nil, err
	}

	// For each input index, read from the source
	result := make([]uint32, len(inputIndices))
	for i, idx := range inputIndices {
		if idx < 0 {
			return nil, fmt.Errorf("invalid input index: %d", idx)
		}
		val, err := p.Source.ReadAt(idx)
		if err != nil {
			return nil, err
		}
		result[i] = val
	}

	return result, nil
}

// computeInputIndices calculates the input indices required for a given stage and output coordinate
func (p *SeekablePipeline) computeInputIndices(stage Stage, k int) ([]int, error) {
	if stage.OutputArity == 0 {
		return nil, fmt.Errorf("stage has zero output arity")
	}

	firing := k / stage.OutputArity
	lane := k % stage.OutputArity

	// For each dependency in this stage's output lane
	inputIndices := make([]int, len(stage.Dependencies[lane]))
	for i, dep := range stage.Dependencies[lane] {
		// Calculate the input index for this dependency
		inputIndex := firing*stage.InputArity + dep
		// Recursively compute input indices for the dependency's source
		depIndices, err := p.computeInputIndices(p.stages[len(p.stages)-2], inputIndex)
		if err != nil {
			return nil, err
		}
		inputIndices[i] = depIndices[0] // Simplified for single dependency
	}

	return inputIndices, nil
}

// ReaderAt is an interface for reading data at specific positions
type ReaderAt interface {
	ReadAt(pos int) (uint32, error)
}