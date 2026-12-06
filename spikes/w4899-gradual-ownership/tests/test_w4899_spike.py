#!/usr/bin/env python3
"""Tests for the W-4899 gradual-ownership spike.

Pins the pre-registered expectations from RESULTS.md: corpus 18
CLEAN, corpus 02 flagged at its managed line, fx1/fx2 blamed
exactly, fx3 DECLINED, Gate 1 zero-cost leg on fx0, and the Gate 3
matrix counts with its three defeat demonstrations.
"""

import sys
import unittest
from pathlib import Path

SPIKE_DIR = Path(__file__).resolve().parents[1]
REPO = SPIKE_DIR.parents[1]
sys.path.insert(0, str(SPIKE_DIR))

import interop_matrix as im
import witness_model as wm

CORPUS_02 = REPO / "tests/checker-corpus/02-shared-map-managed.hy"
CORPUS_18 = REPO / "tests/checker-corpus/18-pool-shared-struct-managed.hy"
FX0 = SPIKE_DIR / "fixtures/fx0-pure.hy"
FX1 = SPIKE_DIR / "fixtures/fx1-wrong-mutex.hy"
FX2 = SPIKE_DIR / "fixtures/fx2-escaped-after-exit.hy"
FX3 = SPIKE_DIR / "fixtures/fx3-actor-two-tokens.hy"


def only_analysis(path):
    _, analyses = wm.analyze(path)
    assert len(analyses) == 1, f"{path}: expected exactly 1 managed block"
    return analyses[0]


class TestManagedParsing(unittest.TestCase):
    def test_corpus02_decl(self):
        prog, _ = wm.analyze(CORPUS_02)
        blk = prog.blocks[0]
        self.assertEqual(blk["line"], 70)
        self.assertEqual(blk["category"], "mutex")
        self.assertEqual(blk["ticket"], "CORPUS-02")

    def test_corpus18_decl(self):
        prog, _ = wm.analyze(CORPUS_18)
        blk = prog.blocks[0]
        self.assertEqual(blk["line"], 80)
        self.assertEqual(blk["category"], "mutex")
        self.assertEqual(blk["ticket"], "CORPUS-18")

    def test_corpus02_has_no_lock_anywhere(self):
        # The honesty fact behind the corpus-02 expectation: the
        # program declares a mutex category but contains no lock op.
        src = CORPUS_02.read_text()
        self.assertNotIn(".lock()", src)
        self.assertNotIn(".unlock()", src)


class TestCorpusAnchors(unittest.TestCase):
    def test_corpus18_clean(self):
        a = only_analysis(CORPUS_18)
        self.assertEqual(a.verdict, "CLEAN")
        self.assertEqual(a.violations, [])
        self.assertGreater(a.guarded_mutations, 0)
        self.assertGreater(a.witness_ops, 0)

    def test_corpus02_all_mutations_unguarded(self):
        a = only_analysis(CORPUS_02)
        self.assertEqual(a.verdict, "VIOLATIONS")
        self.assertGreater(len(a.violations), 0)
        for v in a.violations:
            self.assertEqual(v["rule"], "R1-unguarded")
            self.assertEqual(v["binding"], "counts")
            self.assertIsNone(v["guard"])
            self.assertTrue(v["blame"].endswith(
                "02-shared-map-managed.hy:70"), v["blame"])
        self.assertEqual(a.guarded_mutations, 0)

    def test_corpus02_spawn_replication(self):
        # The spawn sits in `for i in 0..n_shards` with n_shards = 4,
        # and tally's mutation sits in a loop unrolled twice:
        # 4 tasks x 2 mutations = 8 violations.
        a = only_analysis(CORPUS_02)
        self.assertEqual(len(a.tasks), 4)
        self.assertEqual(len(a.violations), 8)


class TestAdversarialFixtures(unittest.TestCase):
    def test_fx1_wrong_mutex(self):
        a = only_analysis(FX1)
        self.assertEqual(a.verdict, "VIOLATIONS")
        self.assertEqual(len(a.violations), 1)
        v = a.violations[0]
        self.assertEqual(v["rule"], "R1-unguarded")
        self.assertEqual(v["binding"], "a")
        self.assertEqual(v["guard"], "a.mu")
        self.assertEqual(v["held"], ["l.mu"])  # the WRONG mutex
        self.assertTrue(v["blame"].endswith("fx1-wrong-mutex.hy:27"))

    def test_fx2_escaped_after_exit(self):
        a = only_analysis(FX2)
        self.assertEqual(a.verdict, "VIOLATIONS")
        self.assertEqual(len(a.violations), 1)
        v = a.violations[0]
        self.assertEqual(v["rule"], "R2-post-exit")
        self.assertEqual(v["binding"], "stats")
        self.assertTrue(v["via_alias"])
        self.assertTrue(v["blame"].endswith(
            "fx2-escaped-after-exit.hy:25"))
        # the worker's in-block guarded mutation stays clean
        self.assertEqual(a.guarded_mutations, 1)

    def test_fx3_actor_declined(self):
        a = only_analysis(FX3)
        self.assertEqual(a.verdict, "DECLINED")
        self.assertEqual(a.violations, [])


class TestScheduleInvariance(unittest.TestCase):
    def test_violation_sets_equal_across_schedules(self):
        for path in (CORPUS_02, CORPUS_18, FX1, FX2):
            a = only_analysis(path)
            self.assertTrue(a.schedule_sets_equal, str(path))


class TestGate1ZeroCost(unittest.TestCase):
    def test_pure_program_identical_lowering(self):
        on = wm.lower(FX0, witnesses=True)
        off = wm.lower(FX0, witnesses=False)
        self.assertEqual(on, off)
        self.assertFalse(any(s.startswith("witness:") for s in on))
        self.assertGreater(len(on), 0)

    def test_managed_program_does_emit_witness_ops(self):
        # Sanity in the other direction: instrumentation exists and
        # is nonzero exactly where a frontier exists.
        on = wm.lower(CORPUS_18, witnesses=True)
        off = wm.lower(CORPUS_18, witnesses=False)
        self.assertNotEqual(on, off)
        self.assertTrue(any(s.startswith("witness:") for s in on))


class TestInteropMatrix(unittest.TestCase):
    def test_matrix_counts(self):
        counts = {"SEALED": 0, "EXIT_ONLY": 0, "UNSEALABLE": 0}
        for c in im.CASES:
            counts[im.classify(c)] += 1
        self.assertEqual(counts,
                         {"SEALED": 3, "EXIT_ONLY": 3, "UNSEALABLE": 6})

    def test_falsification_threshold_fires(self):
        sealed = sum(1 for c in im.CASES if im.classify(c) == "SEALED")
        share = (len(im.CASES) - sealed) / len(im.CASES)
        self.assertEqual(share, 0.75)
        self.assertGreater(share, im.FALSIFICATION_THRESHOLD)

    def test_demo_value_sealed(self):
        self.assertTrue(im.demo_value_sealed())

    def test_demo_map_exit_only(self):
        in_window, post_exit_silent = im.demo_map_exit_only()
        self.assertTrue(in_window)
        self.assertTrue(post_exit_silent)

    def test_demo_any_pointer_shallow_miss(self):
        self.assertTrue(im.demo_any_pointer_shallow_miss())


if __name__ == "__main__":
    unittest.main()
