// Repro 2 (H3 PASS): Untrusted hy-emit dropping move witness is caught by TV-E002.
fn consume(x []byte) {
    _ = len(x)
}

fn main() {
    let x = []byte{7, 8}
    consume(move x)
}
