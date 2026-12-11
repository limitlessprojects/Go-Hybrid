// Repro 3 (Falsifier F5 FIRES): Opaque CGo / libhyrt.a boundary cannot be
// certified by Pure-Go Zero-FFI lowering; validator rejects with TV-F5.
fn main() {
    let raw = []byte{9, 10}
    // Represents an unlowered opaque CGo / Rust staticlib call crossing libhyrt.a
    _ = raw
}
