#!/usr/bin/env python3
"""unittest wrapper for the #4880 evidence-witness spike."""
import os
import sys
import unittest

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..")))
from evidence_witness import (Witness, content_hash, marker_only_check,
                              row_status, verify, HY_DIR, ORIG_HY,
                              MUTATED_HY, FLIPPED_HY, read_hy)

BUILD = "hyb-main-762d806"

PROGRAM = """// EXPECTED-VERDICT: ACCEPT

fn main() {
    m := map[string]int{"a": 1}
    fmt.println("len: {len(m)}")
}
"""

EDITED = """// EXPECTED-VERDICT: ACCEPT

fn main() {
    m := map[string]int{"a": 1}
    m["b"] = 2
    fmt.println("len: {len(m)}")
}
"""

MARKER = "// EXPECTED-VERDICT: ACCEPT"


class TestEvidenceWitness(unittest.TestCase):

    def test_p1_unchanged_is_valid(self):
        w = Witness(content_hash(PROGRAM), BUILD, "ACCEPT")
        self.assertEqual(verify(w, PROGRAM, BUILD)[0], "VALID")

    def test_p2_edited_is_stale(self):
        w = Witness(content_hash(PROGRAM), BUILD, "ACCEPT")
        self.assertEqual(verify(w, EDITED, BUILD)[0], "STALE")

    def test_p3_foreign_build_is_stale_build(self):
        w = Witness(content_hash(PROGRAM), "hyb-main-af9d985", "ACCEPT")
        self.assertEqual(verify(w, PROGRAM, BUILD)[0], "STALE-BUILD")

    def test_p4_row_reports_stale_evidence(self):
        w = Witness(content_hash(PROGRAM), BUILD, "ACCEPT")
        self.assertEqual(row_status(w, EDITED, BUILD), "STALE-EVIDENCE")
        self.assertEqual(row_status(w, PROGRAM, BUILD), "SATISFIED")

    def test_f1_marker_only_scheme_misses_the_edit(self):
        # Today's scheme reads only the comment, so it still says "fine".
        self.assertTrue(marker_only_check(EDITED, MARKER))

    def test_content_hash_ignores_the_marker(self):
        # A marker that changed must not change the code hash.
        a = content_hash(PROGRAM)
        b = content_hash(PROGRAM.replace("ACCEPT", "REJECT"))
        self.assertEqual(a, b)

    def test_content_hash_tracks_the_body(self):
        self.assertNotEqual(content_hash(PROGRAM), content_hash(EDITED))



class TestShippedPrograms(unittest.TestCase):
    """The three .hy states named in the RESULTS.md must exist and must be
    the states the A1/A2 gates act on."""

    def test_the_named_hy_files_exist(self):
        for name in (ORIG_HY, MUTATED_HY, FLIPPED_HY):
            self.assertTrue(os.path.isfile(os.path.join(HY_DIR, name)), name)

    def test_mutation_changes_code_but_not_the_marker(self):
        o, m = read_hy(ORIG_HY), read_hy(MUTATED_HY)
        om = [l for l in o.splitlines() if "EXPECTED-VERDICT" in l]
        mm = [l for l in m.splitlines() if "EXPECTED-VERDICT" in l]
        self.assertEqual(om, mm)
        self.assertNotEqual(content_hash(o), content_hash(m))

    def test_flipped_control_differs_only_in_the_verdict_class(self):
        # The verdict class lives in a COMMENT, and content_hash() ignores
        # comments on purpose: a marker must not be able to certify itself.
        # So the class-flipped control has the SAME content hash as the
        # mutated program -- which is exactly why the proposed witness binds
        # (content hash, checker build id) and why today's marker-only
        # scheme cannot see the class change either.
        m, f = read_hy(MUTATED_HY), read_hy(FLIPPED_HY)
        self.assertEqual(content_hash(m), content_hash(f))
        self.assertIn("EXPECTED-VERDICT: ACCEPT", f)
        self.assertIn("EXPECTED-VERDICT: REJECT", m)



if __name__ == "__main__":
    unittest.main()
