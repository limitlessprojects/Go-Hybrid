// Repro 1 (H1/H2 PASS): Owned buffer lowered to Pure-Go SSA with 0 CGo calls.
fn main() {
    let buf = []byte{1, 2, 3, 4}
    // Pure compute lowered inline to Go-SSA (replaces libhyrt.a CGo bridge)
    let n = len(buf)
    _ = n
}
