// A2 -- CONTROL: the spawn shape the corpus ALREADY accepts (corpus 16,
// `fn consumer(batches <-chan batch, acks chan<- int)` + `task consumer`).
// The callee's type resolves, so the checker accepts.
//
// EXPECTED-VERDICT: ACCEPT

fn consumer(batches <-chan int, acks chan<- int) {
    for b in batches {
        acks <- b
    }
}

fn main() {
    batches := make(chan int, 4)
    acks := make(chan int, 4)

    task consumer(batches, acks)

    batches <- 7
    close(batches)
    for _ in 0..1 { <-acks }
}
