package w5002

const N = 4096

func b4k(n string) Buf { return Buf{Name: n, Size: N, Align: 8} }

func LinearPipeline() Pipeline {
	return Pipeline{
		Bufs: []Buf{b4k("b1"), b4k("b2"), b4k("b3")},
		Steps: []Step{
			{Name: "stage1", Writes: []string{"b1"}},
			{Name: "stage2", Reads: []string{"b1"}, Writes: []string{"b2"}},
			{Name: "stage3", Reads: []string{"b2"}, Writes: []string{"b3"}},
			{Name: "reduce", Reads: []string{"b3"}},
		},
	}
}

func FanOutJoinPipeline() Pipeline {
	return Pipeline{
		Bufs: []Buf{b4k("L"), b4k("R"), b4k("T")},
		Steps: []Step{
			{Name: "fillL", Writes: []string{"L"}},
			{Name: "fillR", Writes: []string{"R"}},
			{Name: "dot", Reads: []string{"L", "R"}},
			{Name: "fillT", Writes: []string{"T"}},
			{Name: "sumT", Reads: []string{"T"}},
		},
	}
}

func LoopPipeline() Pipeline {
	return Pipeline{
		Loop: true,
		Bufs: []Buf{b4k("a"), b4k("b")},
		Steps: []Step{
			{Name: "fillA", Writes: []string{"a"}},
			{Name: "mapB", Reads: []string{"a"}, Writes: []string{"b"}},
			{Name: "accum", Reads: []string{"b"}},
		},
	}
}

func CarriedLoopPipeline() Pipeline {
	return Pipeline{
		Loop: true,
		Bufs: []Buf{{Name: "state", Size: 1024, Align: 8}, b4k("a"), b4k("b")},
		Steps: []Step{
			{Name: "mix", Reads: []string{"state"}, Writes: []string{"a"}},
			{Name: "mapB", Reads: []string{"a"}, Writes: []string{"b"}},
			{Name: "fold", Reads: []string{"b"}, Writes: []string{"state"}},
		},
	}
}

// EscapingPipeline returns a subslice of its scratch to the caller.
func EscapingPipeline() Pipeline {
	return Pipeline{
		Bufs: []Buf{b4k("a"), b4k("b")},
		Steps: []Step{
			{Name: "fillA", Writes: []string{"a"}},
			{Name: "mapB", Reads: []string{"a"}, Writes: []string{"b"}},
			{Name: "ret", Returns: []string{"b"}},
		},
	}
}

func win(s []byte, o int) []byte { return s[o : o+N : o+N] }

// ---- fan-out/join (the fixture from the #5002 comment) ----

func FanOutJoin(s []byte, oL, oR, oT int, seed byte) uint64 {
	L, R, T := win(s, oL), win(s, oR), win(s, oT)
	for i := 0; i < N; i++ {
		L[i] = byte(i) ^ seed
		R[i] = byte(i>>4) + seed
	}
	var J uint64
	for i := 0; i < N; i++ {
		J += uint64(L[i]) * uint64(R[i])
	}
	for i := 0; i < N; i++ {
		T[i] = byte(J >> uint(i%8))
	}
	for i := 0; i < N; i++ {
		J += uint64(T[i])
	}
	return J
}

func FanOutJoinRef(seed byte) uint64 {
	var L, R, T [N]byte
	for i := 0; i < N; i++ {
		L[i] = byte(i) ^ seed
		R[i] = byte(i>>4) + seed
	}
	var J uint64
	for i := 0; i < N; i++ {
		J += uint64(L[i]) * uint64(R[i])
	}
	for i := 0; i < N; i++ {
		T[i] = byte(J >> uint(i%8))
	}
	for i := 0; i < N; i++ {
		J += uint64(T[i])
	}
	return J
}

// ---- linear pipeline with slot reuse ----

func Linear(s []byte, o1, o2, o3 int, seed byte) uint64 {
	b1, b2, b3 := win(s, o1), win(s, o2), win(s, o3)
	for i := 0; i < N; i++ {
		b1[i] = byte(i) ^ seed
	}
	for i := 0; i < N; i++ {
		b2[i] = b1[i]*3 + byte(i>>3)
	}
	for i := 0; i < N; i++ {
		b3[i] = b2[i] + byte(i>>2)
	}
	var acc uint64
	for i := 0; i < N; i++ {
		acc += uint64(b3[i]) * uint64(i&7+1)
	}
	return acc
}

func LinearRef(seed byte) uint64 {
	var b1, b2, b3 [N]byte
	for i := 0; i < N; i++ {
		b1[i] = byte(i) ^ seed
	}
	for i := 0; i < N; i++ {
		b2[i] = b1[i]*3 + byte(i>>3)
	}
	for i := 0; i < N; i++ {
		b3[i] = b2[i] + byte(i>>2)
	}
	var acc uint64
	for i := 0; i < N; i++ {
		acc += uint64(b3[i]) * uint64(i&7+1)
	}
	return acc
}

// ---- bounded loop reusing the same slots each iteration ----

const iters = 4

func Loop(s []byte, oA, oB int, seed byte) uint64 {
	a, b := win(s, oA), win(s, oB)
	var acc uint64
	for it := 0; it < iters; it++ {
		for i := 0; i < N; i++ {
			a[i] = byte(i*(it+1)) ^ seed
		}
		for i := 0; i < N; i++ {
			b[i] = a[i] + byte(it)
		}
		for i := 0; i < N; i++ {
			acc += uint64(b[i])
		}
	}
	return acc
}

func LoopRef(seed byte) uint64 {
	var acc uint64
	for it := 0; it < iters; it++ {
		var a, b [N]byte
		for i := 0; i < N; i++ {
			a[i] = byte(i*(it+1)) ^ seed
		}
		for i := 0; i < N; i++ {
			b[i] = a[i] + byte(it)
		}
		for i := 0; i < N; i++ {
			acc += uint64(b[i])
		}
	}
	return acc
}

// ---- loop with a carried buffer ----

const S = 1024

func CarriedLoop(s []byte, oS, oA, oB int, seed byte) uint64 {
	st, a, b := s[oS:oS+S:oS+S], win(s, oA), win(s, oB)
	for i := 0; i < S; i++ {
		st[i] = seed + byte(i)
	}
	for it := 0; it < 3; it++ {
		for i := 0; i < N; i++ {
			a[i] = st[i&(S-1)] ^ byte(i)
		}
		for i := 0; i < N; i++ {
			b[i] = a[i] + byte(it)
		}
		for j := 0; j < S; j++ {
			st[j] = b[j] ^ b[j+S]
		}
	}
	var acc uint64
	for j := 0; j < S; j++ {
		acc += uint64(st[j]) * uint64(j+1)
	}
	return acc
}

func CarriedLoopRef(seed byte) uint64 {
	var st [S]byte
	for i := 0; i < S; i++ {
		st[i] = seed + byte(i)
	}
	for it := 0; it < 3; it++ {
		var a, b [N]byte
		for i := 0; i < N; i++ {
			a[i] = st[i&(S-1)] ^ byte(i)
		}
		for i := 0; i < N; i++ {
			b[i] = a[i] + byte(it)
		}
		for j := 0; j < S; j++ {
			st[j] = b[j] ^ b[j+S]
		}
	}
	var acc uint64
	for j := 0; j < S; j++ {
		acc += uint64(st[j]) * uint64(j+1)
	}
	return acc
}
