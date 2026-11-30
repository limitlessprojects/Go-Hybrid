// ============================================================================
// foreign-receiver-owned-buffer-move-at-spawn — Checker corpus (issue
// #4948, variant B).
//
// PURPOSE: `w.available_buffer()` returns a slice of the bufio.Writer's
//   OWN internal buffer — storage the writer keeps and writes on the next
//   `write`/`flush`. Binding it (`var ab []byte = w.available_buffer()`)
//   therefore creates a non-owned view, not an owned slice. Before the
//   fix, `task worker(move ab, done)` was accepted as an exclusive
//   transfer and the worker's append raced the sender's next write
//   (10/10 under -race).
//
// RULE CITATION: A1b in its O5.1/O5.4 form (VERDICTS.md rule key; SPEC
//   O5.1, O5.4): `move` requires an exclusively owned local binding; a
//   view of storage owned outside the binding cannot be moved.
//
// ---- Tier-0 rule set applied ----
//   Layer 1 (Go-side GC): `w` (bufio.writer), `ab` ([]byte view of `w`'s
//     internal buffer), `done` (channel).
//   Layer 2 (Rust-side owned): none.
// ---- Check sites ----
//   [S1] `task worker(move ab, done)` — VIOLATION: `ab` is not owned; its
//        storage belongs to `w`, which stays in the sender.
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: REJECT A1b
// EXPECTED-DIAGNOSTIC: HYB-E3004
//   REJECT — O5.1/O5.4. Legal routes: copy the buffer into a fresh slice
//   before moving, or keep the bytes in this task and write them here.
// ============================================================================

import "bufio"
import "os"

fn worker(b []byte, done chan<- bool) {
    nb := append(b, 'x')
    _ = nb
    done <- true
}

fn main() {
    w := bufio.new_writer(os.stdout)
    var ab []byte = w.available_buffer()
    done := make(chan bool, 1)
    task worker(move ab, done)
    w.write_string("main")
    <-done
}
