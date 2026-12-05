// ============================================================================
// foreign-retained-buffer-never-moved-control — Checker corpus (issue
// #4948, ACCEPT control).
//
// PURPOSE: the retained-alias edge alone must not reject anything. This
//   program installs `buf` as the scanner's read buffer and then uses
//   BOTH bindings in the same task — scanning, then writing `buf`
//   directly. No move, no boundary: single-task aliasing is ordinary Go
//   and stays accepted. Pins that the #4948 fix fires only when a move
//   (or another boundary) meets the retained alias.
//
// RULE CITATION: A1b fires only after an owned move (SPEC O5.2); A4 —
//   same-task reads/writes through aliases are copies/accesses the
//   checker does not police.
// ---- Expected verdict (hand-derived BEFORE running the checker) ----
// EXPECTED-VERDICT: ACCEPT
// ============================================================================

import "bufio"
import "strings"

fn main() {
    buf := make([]byte, 64)
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    sc.buffer(buf, 64)
    for sc.scan() {
        fmt.println(sc.text())
    }
    buf[0] = 'z'
    fmt.println(buf[0])
}
