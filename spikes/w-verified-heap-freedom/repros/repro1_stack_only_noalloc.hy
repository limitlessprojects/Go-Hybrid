// Repro 1 (H1/H2 PASS): Certified `@noalloc` fixed-size stack frame with
// non-escaping helper call -> Go `go build -gcflags="-m"` reports 0 heap escapes.
struct vec2 {
    x int
    y int
}

fn dot(a *vec2, b *vec2) int {
    return a.x*b.x + a.y*b.y
}

fn main() {
    let a = vec2{x: 3, y: 4}
    let b = vec2{x: 5, y: 6}
    let _ = dot(&a, &b)
}
