// ============================================================================
// foreign-scanner-bytes-move-at-spawn — Checker corpus (issue #4948).
//
// PURPOSE: `sc.bytes()` returns a slice of the scanner's internal token
//   buffer — receiver-owned storage, the mirror image of
//   `w.available_buffer()`. Moving it hands the receiving task a slice the
//   scanner overwrites on the next `scan()`. The binding is a non-owned
//   view, so the move itself is the violation.
//
// RULE CITATION: A1b in its O5.1/O5.4 form (VERDICTS.md rule key; SPEC
//   O5.1, O5.4).
//
// ---- Tier-0 rule set applied ----
//   Layer 1 (Go-side GC): `sc` (bufio.scanner), `line` ([]byte view of
//     the scanner's token buffer), `done` (channel).
//   Layer 2 (Rust-side owned): none.
// ---- Check sites ----
//   [S1] `task worker(move line, done)` — VIOLATION: `line` is not owned.
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: REJECT A1b
// EXPECTED-DIAGNOSTIC: HYB-E3004
// ============================================================================

import "bufio"
import "strings"

fn worker(b []byte, done chan<- bool) {
    b[0] = 'w'
    done <- true
}

fn main() {
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    done := make(chan bool, 1)
    if sc.scan() {
        line := sc.bytes()
        task worker(move line, done)
        sc.scan()
    }
    <-done
}
