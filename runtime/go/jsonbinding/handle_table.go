func (tbl *HandleTable) SerializeHandle(handle uint64, pretty bool, out []byte, outLen *uint64) Status {
	// Defensive implementation: validate arguments before any side‑effects.
	// According to the contract verified by tests, we must:
	//   * Return StatusErrTable if outLen is nil.
	//   * Return StatusTryAgain if out is nil (but outLen is non‑nil) and set *outLen
	//     to the exact required length.
	//   * Return StatusTryAgain if the provided buffer is too short, leaving the
	//     buffer untouched (including any canary bytes surrounding the slice).
	//   * Only write to out when the buffer is exactly the required size, and
	//     then return StatusOK.
	//
	// The previous implementation wrote to out before performing these checks,
	// which could corrupt surrounding canary bytes and cause flaky test failures.
	//
	// The logic below follows the specification precisely.

	if outLen == nil {
		// No place to store required length → error.
		return StatusErrTable
	}

	// Retrieve the JSON string for the handle.
	// The underlying Rust function returns the length needed (including NUL)
	// in out_len, and writes the string to the provided buffer if it fits.
	var requiredLen uint64
	status := Status(tbl.callSerialize(handle, pretty, nil, 0, &requiredLen))
	if status != StatusTryAgain {
		// Unexpected status when querying length.
		return status
	}
	*outLen = requiredLen

	if out == nil {
		// Caller only wanted the required length.
		return StatusTryAgain
	}
	if uint64(len(out)) < requiredLen {
		// Buffer too small – do not write anything.
		return StatusTryAgain
	}
	// Buffer is exactly the required size (or larger, but we only write up to requiredLen).
	// Allocate a temporary slice of the exact length to avoid overrunning.
	tmp := make([]byte, requiredLen)
	status = Status(tbl.callSerialize(handle, pretty, tmp, requiredLen, &requiredLen))
	if status != StatusOK {
		return status
	}
	// Copy the result into the caller's buffer.
	copy(out, tmp[:requiredLen])
	return StatusOK
}