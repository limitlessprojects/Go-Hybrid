import "fmt"
import "sort"
import "sync/atomic"
import "time"

const num_tasks = 12
const max_conc = 3

struct task_result {
    id  int
    val int
}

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

fn run_task(id int, sem chan bool, active *atomic.int64, peak *atomic.int64, results_ch chan<- task_result) {
    sem <- true

    cur := active.add(1)
    record_peak(peak, cur)

    delay := (id%3 + 1) * 5
    time.sleep(time.milliseconds(delay))
    val := id*10 + (id % 4) + 1

    active.add(-1)
    <-sem

    r := task_result{id: id, val: val}
    results_ch <- move r
}

fn run_bounded(total_tasks int, limit int) (int64, []int) {
    sem := make(chan bool, limit)
    var active atomic.int64
    var peak atomic.int64
    results_ch := make(chan task_result, total_tasks)

    for id in 0..total_tasks {
        task run_task(id, sem, &active, &peak, results_ch)
    }

    results := make([]int, total_tasks)
    for _ in 0..total_tasks {
        r := <-results_ch
        results[r.id] = r.val
    }

    sort.ints(results)
    return peak.load(), results
}

fn main() {
    peak, results := run_bounded(num_tasks, max_conc)
    within_limit := peak >= 1 && peak <= max_conc
    fmt.printf("tasks=%d max_conc=%d within_limit=%v\n", len(results), max_conc, within_limit)
    fmt.println("results:", results)
}
