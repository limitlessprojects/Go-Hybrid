// ============================================================================
// foreign-retained-buffer-move-at-spawn — Checker corpus (issue #4948).
//
// PURPOSE: `sc.buffer(buf, 64)` installs `buf` as the bufio.Scanner's read
//   buffer: the scanner RETAINS a lasting, writable alias of `buf`'s backing
//   array, and every later `sc.scan()` writes into it. The checker recorded
//   nothing for the call (`buffer` fell through to CallMode::Unknown, treated
//   as alias-neutral), so `task worker(move buf, done)` was granted as an
//   exclusive transfer while the sender kept writing `buf` through `sc` —
//   a data race, 10/10 under `go run -race`, with 0 diagnostics.
//
// RULE CITATION: A1b, "freeze-after-send" (VERDICTS.md rule key; SPEC
//   O5.1/O5.2): after an owned move, the sender — and EVERY live alias —
//   must not use the value again. `sc` is a live alias of `buf` from the
//   `buffer(...)` call on; moving `buf` freezes it too.
//
// ---- Tier-0 rule set applied ----
//   Layer 1 (Go-side GC): `buf` ([]byte — main-local until the MOVE), `sc`
//     (bufio.scanner holding `buf` as its read buffer), `done` (channel).
//   Layer 2 (Rust-side owned): none.
// ---- Check sites ----
//   [S1] `task worker(move buf, done)` — LEGAL owned move; the A1b freeze
//        begins here and covers `sc` (the retained alias).
//   [S2] `sc.scan()` in the loop head — VIOLATION (A1b): use of the frozen
//        alias; Scan writes into the moved backing array.
// ---- Expected verdict (hand-derived from VERDICTS.md rule key + SPEC O5
//      BEFORE running the checker) ----
// EXPECTED-VERDICT: REJECT A1b
// EXPECTED-DIAGNOSTIC: HYB-E3003
//   REJECT — A1b. Legal routes: do not move a buffer a foreign object has
//   retained, copy the bytes into a fresh slice before moving, or finish
//   scanning before the spawn.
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
    for sc.scan() {
        fmt.println(sc.text())
    }
    <-done
}
