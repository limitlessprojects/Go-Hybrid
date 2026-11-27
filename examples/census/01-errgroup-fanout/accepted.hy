import "errors"
import "fmt"
import "sort"
import "strings"
import "time"

// fetch_result carries each task's outcome back over a Tier-0 channel
// using pure value fields so no mutable state or foreign opaque error
// crosses the task boundary.
struct fetch_result {
    idx     int
    val     string
    err_msg string
}

fn fetch_item(idx int, url string) (string, error) {
    time.sleep(time.milliseconds(2 + (idx % 3)))
    if !strings.has_prefix(url, "https://") {
        return "", errors.new("invalid url: " + url)
    }
    return fmt.sprintf("%s -> ok", url), nil
}

fn fetch_worker(idx int, url string, out chan<- fetch_result) {
    val, err := fetch_item(idx, url)
    err_msg := ""
    if err != nil {
        err_msg = fmt.sprint(err)
    }
    r := fetch_result{idx: idx, val: val, err_msg: err_msg}
    out <- move r
}

// run_parallel fans out parallel fetches across items, returning sorted
// results on full success or the first error encountered.
fn run_parallel(items []string) ([]string, error) {
    ch := make(chan fetch_result, len(items))
    for i, url in items {
        task fetch_worker(i, url, ch)
    }
    results := make([]string, len(items))
    var first_err error
    for _ in 0..len(items) {
        r := <-ch
        if r.err_msg != "" && first_err == nil {
            first_err = errors.new(r.err_msg)
        }
        results[r.idx] = r.val
    }
    if first_err != nil {
        return []string{}, first_err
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
