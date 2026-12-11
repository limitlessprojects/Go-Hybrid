// ============================================================================
// foreign-scanner-without-buffer-move-control — Checker corpus (issue
// #4948, ACCEPT control).
//
// PURPOSE: the issue's own control. Same shape as
//   foreign-retained-buffer-move-at-spawn but WITHOUT the
//   `sc.buffer(buf, 64)` call: the scanner uses its own internal buffer,
//   so `buf` has no foreign alias and `move buf` is a genuine exclusive
//   transfer while the sender keeps scanning. Race-free (0/10 under
//   -race on the reporting commit) and must stay accepted — the fix keys
//   on the `buffer(...)` retention, not on the mere presence of a
//   scanner in the same function.
//
// RULE CITATION: A1b is satisfied — the move is exclusive because no
//   live alias of `buf` exists (SPEC O5.1/O5.2).
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: ACCEPT
// ============================================================================

import "bufio"
import "strings"

fn worker(b []byte, done chan<- bool) {
    b[0] = 'w'
    done <- true
}

fn main() {
    buf := make([]byte, 64)
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    done := make(chan bool, 1)
    task worker(move buf, done)
    for sc.scan() {
        fmt.println(sc.text())
    }
    <-done
}
