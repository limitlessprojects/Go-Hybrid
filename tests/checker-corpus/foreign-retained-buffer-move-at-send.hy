// ============================================================================
// foreign-retained-buffer-move-at-send — Checker corpus (issue #4948).
//
// PURPOSE: the SEND-side twin of foreign-retained-buffer-move-at-spawn.
//   `sc.buffer(buf, 64)` makes the scanner a live alias of `buf`; the move
//   travels over a channel (`ch <- move buf`) instead of a spawn, and the
//   sender keeps writing the same backing array through `sc.scan()`.
//
// RULE CITATION: A1b (VERDICTS.md rule key; SPEC O5.1/O5.2) — the freeze
//   after an owned move covers every live alias, at send sites exactly as
//   at spawn sites.
//
// ---- Tier-0 rule set applied ----
//   Layer 1 (Go-side GC): `buf` ([]byte), `sc` (bufio.scanner retaining
//     `buf`), `ch` (chan []byte), `done` (channel).
//   Layer 2 (Rust-side owned): none.
// ---- Check sites ----
//   [S1] `ch <- move buf` — LEGAL owned move; the A1b freeze begins here
//        and covers `sc`.
//   [S2] `sc.scan()` in the loop head — VIOLATION (A1b): use of the frozen
//        alias.
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: REJECT A1b
// EXPECTED-DIAGNOSTIC: HYB-E3003
// ============================================================================

import "bufio"
import "strings"

fn worker(ch chan []byte, done chan<- bool) {
    b := <-ch
    b[0] = 'w'
    done <- true
}

fn main() {
    buf := make([]byte, 64)
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    sc.buffer(buf, 64)
    ch := make(chan []byte, 1)
    done := make(chan bool, 1)
    task worker(ch, done)
    ch <- move buf
    for sc.scan() {
        fmt.println(sc.text())
    }
    <-done
}
