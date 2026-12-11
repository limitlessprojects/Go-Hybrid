// ============================================================================
// foreign-retained-buffer-move-then-scanner-write — Checker corpus
// (issue #4948, variant C).
//
// PURPOSE: same retained alias as the spawn fixture, but the sender-side
//   conflicting write is plain Hybrid code: after `move buf`, the sender
//   scans once and writes through the slice `sc.bytes()` hands back. The
//   first frozen use is already `sc.scan()` — the scanner itself is a
//   frozen alias of the moved value, so the program is rejected before the
//   write through the returned slice is even reached.
//
// RULE CITATION: A1b (VERDICTS.md rule key; SPEC O5.1/O5.2).
//
// ---- Tier-0 rule set applied ----
//   Layer 1 (Go-side GC): `buf` ([]byte), `sc` (bufio.scanner retaining
//     `buf`), `line` (the scanner's current token slice), `done` (channel).
//   Layer 2 (Rust-side owned): none.
// ---- Check sites ----
//   [S1] `task worker(move buf, done)` — LEGAL owned move; freeze covers
//        `sc`.
//   [S2] `sc.scan()` — VIOLATION (A1b): use of the frozen alias.
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: REJECT A1b
// EXPECTED-DIAGNOSTIC: HYB-E3003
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
    sc.buffer(buf, 64)
    done := make(chan bool, 1)
    task worker(move buf, done)
    if sc.scan() {
        line := sc.bytes()
        line[0] = 'm'
        fmt.println(string(line))
    }
    <-done
}
