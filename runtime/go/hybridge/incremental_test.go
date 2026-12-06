package hybridge

import (
	"testing"
)

func TestTier0VerdictCache_IncrementalReuseAndInvalidation(t *testing.T) {
	cache := NewTier0VerdictCache()

	checkerVersion := "v1.0.0"
	buildConfig := "debug"
	funcName := "CalculateTax"
	normIR := "func CalculateTax(amount int) int { return amount * 2 }"

	facts := []SemanticFact{
		{
			QueryID:          "q1",
			BindingResolved:  true,
			BindingName:      "GetRate",
			CalleeProvenance: "int_pure_return",
			SourceDigest:     "abc123hash",
		},
	}

	mockQueryEval := func(f SemanticFact) (bool, string) {
		if f.QueryID == "q1" {
			return f.BindingResolved, f.CalleeProvenance
		}
		return false, ""
	}

	fullCheckCount := 0
	mockFullCheck := func() (bool, []string) {
		fullCheckCount++
		return true, nil
	}

	// 1. First check -> Cache Miss -> Full Check executed
	accepted, diags, reused := cache.CheckOrReuse(
		funcName, normIR, checkerVersion, buildConfig, facts, mockQueryEval, mockFullCheck,
	)
	if !accepted || reused || fullCheckCount != 1 {
		t.Fatalf("expected cache miss on first check, got reused=%v, fullChecks=%d", reused, fullCheckCount)
	}

	// 2. Second check with same facts -> Cache Hit -> Reused verdict without full check
	accepted, diags, reused = cache.CheckOrReuse(
		funcName, normIR, checkerVersion, buildConfig, facts, mockQueryEval, mockFullCheck,
	)
	if !accepted || !reused || fullCheckCount != 1 {
		t.Fatalf("expected cache hit on second check, got reused=%v, fullChecks=%d", reused, fullCheckCount)
	}

	// 3. Edit changing callee provenance -> Cache Invalidation -> Re-evaluates full check
	modifiedFacts := []SemanticFact{
		{
			QueryID:          "q1",
			BindingResolved:  true,
			BindingName:      "GetRate",
			CalleeProvenance: "float_tainted_return", // Changed provenance!
			SourceDigest:     "def456hash",
		},
	}
	accepted, diags, reused = cache.CheckOrReuse(
		funcName, normIR, checkerVersion, buildConfig, modifiedFacts, mockQueryEval, mockFullCheck,
	)
	if reused || fullCheckCount != 2 {
		t.Fatalf("expected cache invalidation when callee provenance changes, got reused=%v, fullChecks=%d", reused, fullCheckCount)
	}

	stats := cache.Stats()
	if stats["cache_hits"].(int) != 1 || stats["cache_misses"].(int) != 2 {
		t.Fatalf("unexpected cache stats: %+v", stats)
	}
}