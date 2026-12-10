import unittest
import sys
import pathlib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import merge_capsules_verifier as v


class TestMergeCapsulesVerifier(unittest.TestCase):
    def test_p1_and_p2_gates(self):
        p1_ok, p2_ok = v.verify_p1_and_p2_pure_python()
        self.assertTrue(p1_ok)
        self.assertTrue(p2_ok)

    def test_falsifiers_fire_as_predicted(self):
        p4a, p4b, p4c = v.verify_falsifiers_p4a_p4b_p4c()
        self.assertTrue(p4a)
        self.assertTrue(p4b)
        self.assertTrue(p4c)

    def test_check_all_with_live_go(self):
        res = v.check_all(live_go=True)
        self.assertTrue(res["verified"], msg=str(res))




class TestW2385EdgeCases(unittest.TestCase):
    def _load_mod(self):
        import importlib.util, pathlib
        spec = importlib.util.spec_from_file_location(
            "merge_capsules_verifier_edge",
            pathlib.Path(__file__).resolve().parents[1] / "merge_capsules_verifier.py",
        )
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        return m

    def test_combine_hist_rejects_mismatched_bucket_lengths(self):
        m = self._load_mod()
        with self.assertRaises(ValueError):
            m.combine_hist({"buckets": [1, 2], "tags": {}}, {"buckets": [1, 2, 3], "tags": {}})

    def test_live_go_checks_fail_closed_on_missing_diagnostic(self):
        from unittest import mock

        m = self._load_mod()
        fake_test_ok = mock.Mock(returncode=0, stdout="", stderr="")
        fake_neg_empty_err = mock.Mock(returncode=1, stdout="", stderr="")
        with mock.patch.object(m.shutil, "which", return_value="/usr/bin/go"),              mock.patch.object(m.subprocess, "run", side_effect=[fake_test_ok, fake_neg_empty_err]):
            ok, msg = m.run_live_go_checks()
        self.assertFalse(ok)
        self.assertIn("without compiler diagnostic", msg)

    def test_live_go_checks_fail_closed_on_missing_fixture(self):
        import pathlib, tempfile
        from unittest import mock

        m = self._load_mod()
        with tempfile.TemporaryDirectory() as td:
            fake_test_ok = mock.Mock(returncode=0, stdout="", stderr="")
            with mock.patch.object(m, "WORK_DIR", pathlib.Path(td)),                  mock.patch.object(m.shutil, "which", return_value="/usr/bin/go"),                  mock.patch.object(m.subprocess, "run", return_value=fake_test_ok):
                ok, msg = m.run_live_go_checks()
        self.assertFalse(ok)
        self.assertIn("missing", msg)


if __name__ == "__main__":
    unittest.main()
