#!/usr/bin/env python3
"""Unit tests for the Proposal #2475 Kahn Determinism Classifier & Schedule Fuzzer."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

SPIKE_DIR = Path(__file__).resolve().parent.parent
if str(SPIKE_DIR) not in sys.path:
    sys.path.insert(0, str(SPIKE_DIR))

import kahn_classifier  # noqa: E402


class TestKahnClassifier(unittest.TestCase):
    def test_example04_without_timeout_is_admitted(self) -> None:
        src = (SPIKE_DIR / "hy" / "01-pipeline-kahn-admitted.hy").read_text(encoding="utf-8")
        res = kahn_classifier.classify_hy_source("01-pipeline-kahn-admitted.hy", src)
        self.assertTrue(res.kahn_deterministic)
        self.assertEqual(res.diagnostics, [])

    def test_example04_with_select_timeout_is_rejected_e3503_e3504(self) -> None:
        src = (SPIKE_DIR / "hy" / "02-pipeline-select-timeout-rejected.hy").read_text(encoding="utf-8")
        res = kahn_classifier.classify_hy_source("02-pipeline-select-timeout-rejected.hy", src)
        self.assertFalse(res.kahn_deterministic)
        codes = {d.code for d in res.diagnostics}
        self.assertIn("HYB-E3503", codes)
        self.assertIn("HYB-E3504", codes)

    def test_example03_worker_pool_is_rejected_and_marked_commutative_recoverable(self) -> None:
        src = (SPIKE_DIR / "hy" / "03-worker-pool-commutative-sink.hy").read_text(encoding="utf-8")
        res = kahn_classifier.classify_hy_source("03-worker-pool-commutative-sink.hy", src)
        self.assertFalse(res.kahn_deterministic)
        self.assertTrue(res.commutative_sink_recoverable)
        codes = {d.code for d in res.diagnostics}
        self.assertIn("HYB-E3501", codes)
        self.assertIn("HYB-E3502", codes)

    def test_cli_check_and_live_go_fuzzer(self) -> None:
        rc = kahn_classifier.main(["--check", "--live-go"])
        self.assertEqual(rc, 0)



    def test_managed_block_without_parens_rejected_e3505(self) -> None:
        src = "fn main() { managed { x := 1 } }"
        res = kahn_classifier.classify_hy_source("managed_block.hy", src)
        self.assertFalse(res.kahn_deterministic)
        self.assertIn("HYB-E3505", {d.code for d in res.diagnostics})

    def test_block_comment_escaped_quote_and_multiline_raw_string_handling(self) -> None:
        # Block comment between select and { must not bypass HYB-E3503
        res_sel = kahn_classifier.classify_hy_source("sel_comment.hy", "fn main() { select /* hi */ { case <-ch: {} } }")
        self.assertFalse(res_sel.kahn_deterministic)
        self.assertIn("HYB-E3503", {d.code for d in res_sel.diagnostics})

        # Escaped quote inside string literal must not leak `select {` as real code
        res_str = kahn_classifier.classify_hy_source("escaped_str.hy", r'fn main() { s := "a \" select { }"; fmt.println(s) }')
        self.assertTrue(res_str.kahn_deterministic)

        # Multi-line raw string containing `select {` must not trigger false positive
        res_raw = kahn_classifier.classify_hy_source("raw_str.hy", "fn main() { s := `line1\nselect {\n}`; fmt.println(s) }")
        self.assertTrue(res_raw.kahn_deterministic)

    def test_bidirectional_chan_multi_consumer_and_multi_producer_rejected(self) -> None:
        src_mc = "fn w(ch chan int) { v := <-ch }\nfn main() { ch := make(chan int, 1)\n task w(ch)\n task w(ch) }"
        res_mc = kahn_classifier.classify_hy_source("bidir_mc.hy", src_mc)
        self.assertFalse(res_mc.kahn_deterministic)
        self.assertIn("HYB-E3502", {d.code for d in res_mc.diagnostics})

        src_mp = "fn p(ch chan int) { ch <- 1 }\nfn main() { ch := make(chan int, 1)\n task p(ch)\n task p(ch) }"
        res_mp = kahn_classifier.classify_hy_source("bidir_mp.hy", src_mp)
        self.assertFalse(res_mp.kahn_deterministic)
        self.assertIn("HYB-E3501", {d.code for d in res_mp.diagnostics})


if __name__ == "__main__":
    unittest.main()
