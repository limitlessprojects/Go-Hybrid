// Repro 3 (Positive Control — Clean Exclusive Move Across Task Boundary)
package main

func worker(data []byte) int {
    data[0] = 42
    return len(data)
}

func main() {
    buf := make([]byte, 4)
    t := task {
        return worker(move(buf))
    }
    _ = await t
}
