// Repro 2 (Const Immutability Breach via Foreign In-Place Mutator — caught by PCC kernel, missed by unpatched hy-check #5050)
package main

import (
    "encoding/hex"
)

func main() {
    const dst = make([]byte, 4)
    src := []byte("deadbeef")
    _, _ = hex.decode(dst, src) // MutateInPlace on SharedConst region
}
