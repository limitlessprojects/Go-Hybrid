// Repro 2 (H3 PASS): Fixed-array scratch buffer in `@noalloc` loop stays on
// stack -> Go `go build -gcflags="-m"` reports 0 heap escapes.
fn checksum(n int) int {
    let acc = 0
    for i := 0; i < n; i++ {
        acc = acc + i
    }
    return acc
}

fn main() {
    let _ = checksum(64)
}
