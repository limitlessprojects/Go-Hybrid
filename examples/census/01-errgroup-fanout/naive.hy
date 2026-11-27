import "errors"
import "fmt"
import "sort"
import "strings"
import "sync"
import "time"

// err_group mirrors golang.org/x/sync/errgroup's Parallel pattern:
// tracks a wait_group of tasks and records the first non-nil error.
struct err_group {
    wg  sync.wait_group
    mu  sync.mutex
    err error
}

fn (g *err_group) set_error(e error) {
    g.mu.lock()
    if g.err == nil {
        g.err = e
    }
    g.mu.unlock()
}

fn (g *err_group) wait() error {
    g.wg.wait()
    return g.err
}

fn fetch_item(idx int, url string) (string, error) {
    time.sleep(time.milliseconds(2 + (idx % 3)))
    if !strings.has_prefix(url, "https://") {
        return "", errors.new("invalid url: " + url)
    }
    return fmt.sprintf("%s -> ok", url), nil
}

fn fetch_worker(idx int, url string, g *err_group, results []string) {
    defer g.wg.done()
    val, err := fetch_item(idx, url)
    if err != nil {
        g.set_error(err)
        return
    }
    results[idx] = val
}

// run_parallel fans out parallel fetches across items, returning sorted
// results on full success or the first error encountered.
fn run_parallel(items []string) ([]string, error) {
    g := err_group{}
    results := make([]string, len(items))
    for i, url in items {
        g.wg.add(1)
        task fetch_worker(i, url, &g, results)
    }
    err := g.wait()
    if err != nil {
        return nil, err
    }
    sort.strings(results)
    return results, nil
}

fn main() {
    ok_items := []string{
        "https://example.com/charlie",
        "https://example.com/alpha",
        "https://example.com/bravo",
    }
    res, err := run_parallel(ok_items)
    if err != nil {
        fmt.println("unexpected error:", err)
    } else {
        fmt.println("success count:", len(res))
        for _, line in res {
            fmt.println(line)
        }
    }

    bad_items := []string{
        "https://example.com/one",
        "http://insecure.example/two",
        "https://example.com/three",
    }
    _, bad_err := run_parallel(bad_items)
    if bad_err != nil {
        fmt.println("expected error:", bad_err)
    }
}
