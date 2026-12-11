const num_producers = 4
const items_per_producer = 5

fn run_producer(id int, count int, out chan<- int) {
    defer close(out)
    for i in 0..count {
        delay := (id + i) % 3 + 1
        time.sleep(time.milliseconds(delay))
        out <- id*100 + i
    }
}

fn produce(id int, count int) <-chan int {
    out := make(chan int, 2)
    task run_producer(id, count, out)
    return out
}

fn forward(ch <-chan int, out chan<- int, done chan<- bool) {
    for v in ch {
        out <- v
    }
    done <- true
}

fn close_when_done(done <-chan bool, count int, out chan<- int) {
    for _ in 0..count {
        <-done
    }
    close(out)
}

fn fan_in(inputs []<-chan int) <-chan int {
    out := make(chan int, len(inputs)*2)
    done := make(chan bool, len(inputs))
    for _, ch in inputs {
        task forward(ch, out, done)
    }
    task close_when_done(done, len(inputs), out)
    return out
}

fn collect_fan_in(n_producers int, per_producer int) []int {
    inputs := make([]<-chan int, n_producers)
    for i in 0..n_producers {
        inputs[i] = produce(i, per_producer)
    }

    merged := fan_in(inputs)
    var results []int
    for v in merged {
        results = append(results, v)
    }
    sort.ints(results)
    return results
}

fn main() {
    results := collect_fan_in(num_producers, items_per_producer)
    fmt.println("collected", len(results), results)
}
