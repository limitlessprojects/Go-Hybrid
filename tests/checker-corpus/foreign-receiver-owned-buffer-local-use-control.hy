// ============================================================================
// foreign-receiver-owned-buffer-local-use-control — Checker corpus
// (issue #4948, ACCEPT control).
//
// PURPOSE: a receiver-owned result is only non-owned for MOVE purposes.
//   Using `w.available_buffer()` inside the one task that owns `w` —
//   writing into the slice, handing it back to the same writer, flushing —
//   is the API's intended use and must stay accepted. Pins that the
//   #4948 non-owned origin fires at move sites, not at the define.
//
// RULE CITATION: O5.1/O5.4 restrict `move`, not same-task use.
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: ACCEPT
// ============================================================================

import "bufio"
import "os"

fn main() {
    w := bufio.new_writer(os.stdout)
    ab := w.available_buffer()
    ab[0] = 'x'
    w.write(ab)
    w.flush()
}
