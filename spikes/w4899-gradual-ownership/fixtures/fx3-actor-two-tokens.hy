// fx3 - adversarial fixture for issue #4899, Gate 2: actor-category
// state touched by two distinct task tokens. This spike wires ONLY
// the mutex category, so the expected verdict for this fixture is
// DECLINED (not measured) - never passed, never failed.

struct actor_state {
    count int
}

fn bump(state *actor_state, done chan<- bool) {
    state.count++
    done <- true
}

fn main() {
    managed("counter owned by one actor task", "actor", "FX3") {
        state := actor_state{}
        done := make(chan bool, 2)
        task bump(&state, done)
        task bump(&state, done)
        <-done
        <-done
    }
}
