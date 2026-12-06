// Repro 3 (Predicted Falsifier F4 FIRES): Interface boxing (`any`) and closure
// capture escape force Go `go build -gcflags="-m"` to emit `escapes to heap` /
// `moved to heap`. Both our static `@noalloc` checker and Go escape analysis reject.
import "fmt"

struct vec2 {
    x int
    y int
}

fn main() {
    let v = vec2{x: 7, y: 8}
    fmt.println(v)
}
