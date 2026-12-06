// fx0 - pure Tier-0 shape for issue #4899, Gate 1: tasks and a
// channel, ownership moved at the spawn, NO managed block anywhere.
// A witness emitter must produce an identical op stream for this
// program with witnesses on or off (zero witness ops).

fn tally(shard []string, done chan<- bool) {
    n := 0
    for _ in shard {
        n++
    }
    done <- true
}

fn main() {
    done := make(chan bool, 2)
    task tally(move []string{"a", "b"}, done)
    task tally(move []string{"c"}, done)
    <-done
    <-done
}
