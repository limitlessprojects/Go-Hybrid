import "fmt"
import "sort"
import "sync"
import "sync/atomic"
import "time"

const num_tasks = 12
const max_conc = 3

fn record_peak(peak *atomic.int64, cur int64) {
    for {
        prev := peak.load()
        if cur <= prev {
            return
        }
        if peak.compare_and_swap(prev, cur) {
            return
        }
    }
}

fn run_task(id int, sem chan bool, wg *sync.wait_group, active *atomic.int64, peak *atomic.int64, results []int) {
    defer wg.done()
    sem <- true

    cur := active.add(1)
    record_peak(peak, cur)

    delay := (id%3 + 1) * 5
    time.sleep(time.milliseconds(delay))
    results[id] = id*10 + (id % 4) + 1

    active.add(-1)
    <-sem
}

fn run_bounded(total_tasks int, limit int) (int64, []int) {
    sem := make(chan bool, limit)
    var wg sync.wait_group
    var active atomic.int64
    var peak atomic.int64
    results := make([]int, total_tasks)

    for id in 0..total_tasks {
        wg.add(1)
        task run_task(id, sem, &wg, &active, &peak, results)
    }
    wg.wait()

    sort.ints(results)
    return peak.load(), results
}

fn main() {
    peak, results := run_bounded(num_tasks, max_conc)
    within_limit := peak >= 1 && peak <= max_conc
    fmt.printf("tasks=%d max_conc=%d within_limit=%v\n", len(results), max_conc, within_limit)
    fmt.println("results:", results)
}
