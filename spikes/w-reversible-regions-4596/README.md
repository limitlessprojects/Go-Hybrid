# Reversible Checked Regions Spike (Issue #4596)

This directory contains the spike implementation and verification suite for PR #4909, addressing [Issue #4596](https://github.com/limitlessprojects/Go-Hybrid/issues/4596): **[wildcard] Reversible checked regions: synthesize inverse code instead of rollback snapshots**.

## Overview

A reversible region admits only state transformations that are proven bijective. Instead of preserving checkpoints, write-ahead logs, or heavy heap snapshots for speculative local rollback, the Hybrid compiler acts as an inverse-program synthesizer, emitting both a forward Go function and a mechanically derived inverse function.

### Admitted Primitive Algebra
- **Modular arithmetic**: `x = (x + c) mod 2^N` and `x = (x - c) mod 2^N` (with inverse subtraction/addition)
- **Bitwise XOR**: `x = x ^ c` (self-inverse)
- **Bitwise rotations**: `rotl64(x, k)` and `rotr64(x, k)`
- **Swaps**: `swap(x, y)` (self-inverse)
- **Invertible permutations** and checked arithmetic with explicit inverse contracts

### Guardrails & Isolation
- Rejects foreign calls, I/O, channel sends, spawning, observable time/randomness, lossy assignments, unbounded hidden state, and mutable aliases escaping the region.
- All non-invertible operations (such as truncation, masking `&=`, or zeroing `x = 0`) are rejected at compile time with named diagnostics.