package w5002scratchlease

import (
	"fmt"
	"sort"
)

// Requirement is one compiler-reported scratch lease.
type Requirement struct {
	Name       string
	Size       int64
	Align      int64
	Start, End int64
}

// Placement is a proposed location for a Requirement.
type Placement struct {
	Name       string
	Offset     int64
	Size       int64
	Align      int64
	Start, End int64
}

// CallEffect summarizes allocation behavior for one admitted call site.
type CallEffect struct {
	Site       string
	Known      bool
	HeapAllocs int64
}

// Program is the bounded schedule presented to the certificate checker.
type Program struct {
	ScratchSize  int64
	ScratchAlign int64
	Requirements []Requirement
	Calls        []CallEffect
	Escaped      []string
}

// Certificate supplies byte offsets for every requirement.
type Certificate struct {
	Placements []Placement
}

// Diagnostic identifies one failed certificate obligation.
type Diagnostic struct {
	Code    string
	Message string
}

// Plan is returned only for a certificate with no diagnostics.
type Plan struct {
	ScratchSize int64
	Placements  map[string]Placement
}

const (
	CodeInvalidProgram    = "W5002_INVALID_PROGRAM"
	CodeDuplicateLease    = "W5002_DUPLICATE_LEASE"
	CodeMissingPlacement  = "W5002_MISSING_PLACEMENT"
	CodeDuplicateOffset   = "W5002_DUPLICATE_PLACEMENT"
	CodeUnknownPlacement  = "W5002_UNKNOWN_PLACEMENT"
	CodeShapeMismatch     = "W5002_SHAPE_MISMATCH"
	CodeBadPlacement      = "W5002_BAD_PLACEMENT"
	CodeMisaligned        = "W5002_MISALIGNED"
	CodeOutOfBounds       = "W5002_OUT_OF_BOUNDS"
	CodeLiveOverlap       = "W5002_LIVE_OVERLAP"
	CodeEscapedLease      = "W5002_ESCAPED_LEASE"
	CodeUnknownEffect     = "W5002_UNKNOWN_EFFECT"
	CodeNonzeroAllocation = "W5002_NONZERO_ALLOCATION"
)

// Certify checks the program and certificate, returning a usable plan only when
// every obligation holds.
func Certify(program Program, certificate Certificate) (Plan, []Diagnostic) {
	var diagnostics []Diagnostic
	add := func(code, format string, args ...any) {
		diagnostics = append(diagnostics, Diagnostic{Code: code, Message: fmt.Sprintf(format, args...)})
	}

	if program.ScratchSize <= 0 {
		add(CodeInvalidProgram, "scratch size must be positive")
	}
	if !isPowerOfTwo(program.ScratchAlign) || program.ScratchAlign <= 0 {
		add(CodeInvalidProgram, "scratch alignment must be a positive power of two")
	}

	requirements := make(map[string]Requirement, len(program.Requirements))
	for _, requirement := range program.Requirements {
		if requirement.Name == "" || requirement.Size < 0 || requirement.End < requirement.Start {
			add(CodeInvalidProgram, "invalid requirement %q", requirement.Name)
			continue
		}
		if !isPowerOfTwo(requirement.Align) || requirement.Align <= 0 {
			add(CodeInvalidProgram, "requirement %q has invalid alignment %d", requirement.Name, requirement.Align)
		}
		if _, exists := requirements[requirement.Name]; exists {
			add(CodeDuplicateLease, "lease %q is declared more than once", requirement.Name)
			continue
		}
		requirements[requirement.Name] = requirement
	}

	placements := make(map[string]Placement, len(certificate.Placements))
	for _, placement := range certificate.Placements {
		if placement.Name == "" {
			add(CodeBadPlacement, "placement has an empty name")
			continue
		}
		if _, exists := placements[placement.Name]; exists {
			add(CodeDuplicateOffset, "placement %q is supplied more than once", placement.Name)
			continue
		}
		placements[placement.Name] = placement
	}

	for name, requirement := range requirements {
		placement, ok := placements[name]
		if !ok {
			add(CodeMissingPlacement, "lease %q has no placement", name)
			continue
		}
		if placement.Size != requirement.Size || placement.Align != requirement.Align ||
			placement.Start != requirement.Start || placement.End != requirement.End {
			add(CodeShapeMismatch, "placement %q does not match its requirement", name)
		}
		if placement.Offset < 0 || placement.Size < 0 || placement.End < placement.Start {
			add(CodeBadPlacement, "placement %q has a negative field or reversed lifetime", name)
			continue
		}
		if !isPowerOfTwo(placement.Align) || placement.Align <= 0 || placement.Offset%placement.Align != 0 {
			add(CodeMisaligned, "placement %q offset %d is not aligned to %d", name, placement.Offset, placement.Align)
		}
		if placement.Size > program.ScratchSize || placement.Offset > program.ScratchSize-placement.Size {
			add(CodeOutOfBounds, "placement %q [%d,%d) exceeds scratch size %d", name, placement.Offset, placement.Offset+placement.Size, program.ScratchSize)
		}
	}

	names := make([]string, 0, len(placements))
	for name := range placements {
		names = append(names, name)
	}
	sort.Strings(names)
	for _, name := range names {
		if _, ok := requirements[name]; !ok {
			add(CodeUnknownPlacement, "placement %q has no requirement", name)
		}
	}

	ordered := append([]Requirement(nil), program.Requirements...)
	sort.Slice(ordered, func(left, right int) bool { return ordered[left].Name < ordered[right].Name })
	for left := 0; left < len(ordered); left++ {
		a, okA := placements[ordered[left].Name]
		if !okA {
			continue
		}
		for right := left + 1; right < len(ordered); right++ {
			b, okB := placements[ordered[right].Name]
			if !okB || !spansConflict(a, b) {
				continue
			}
			add(CodeLiveOverlap, "live leases %q and %q overlap in scratch and schedule time", a.Name, b.Name)
		}
	}

	escaped := append([]string(nil), program.Escaped...)
	sort.Strings(escaped)
	for _, name := range escaped {
		add(CodeEscapedLease, "lease %q escapes the admitted schedule", name)
	}

	for _, effect := range program.Calls {
		if !effect.Known {
			add(CodeUnknownEffect, "call site %q has no allocation summary", effect.Site)
			continue
		}
		if effect.HeapAllocs != 0 {
			add(CodeNonzeroAllocation, "call site %q may allocate %d heap objects", effect.Site, effect.HeapAllocs)
		}
	}

	sort.Slice(diagnostics, func(left, right int) bool {
		if diagnostics[left].Code == diagnostics[right].Code {
			return diagnostics[left].Message < diagnostics[right].Message
		}
		return diagnostics[left].Code < diagnostics[right].Code
	})
	if len(diagnostics) != 0 {
		return Plan{}, diagnostics
	}
	return Plan{ScratchSize: program.ScratchSize, Placements: placements}, nil
}

func spansConflict(a, b Placement) bool {
	live := a.Start < a.End && b.Start < b.End && a.Start < b.End && b.Start < a.End
	if !live || a.Size == 0 || b.Size == 0 {
		return false
	}
	return a.Offset < b.Offset+b.Size && b.Offset < a.Offset+a.Size
}

func isPowerOfTwo(value int64) bool {
	return value > 0 && value&(value-1) == 0
}
