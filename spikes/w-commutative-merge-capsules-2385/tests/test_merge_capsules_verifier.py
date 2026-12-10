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



    def test_combine_hist_rejects_mismatched_bucket_lengths(self):
        a = {"buckets": [1, 2, 3, 4], "tags": {"x": 1}}
        b = {"buckets": [10, 20], "tags": {"x": 2}}
        with self.assertRaises(ValueError):
            v.combine_hist(a, b)

    def test_combine_hist_preserves_monoid_identity_and_commutativity(self):
        zero = {"buckets": [0, 0, 0, 0], "tags": {}}
        x = {"buckets": [1, 2, 3, 4], "tags": {"a": 5}}
        y = {"buckets": [4, 3, 2, 1], "tags": {"a": 2, "b": 7}}
        self.assertEqual(v.combine_hist(zero, x), x)
        self.assertEqual(v.combine_hist(x, zero), x)
        self.assertEqual(v.combine_hist(x, y), v.combine_hist(y, x))


if __name__ == "__main__":
    unittest.main()
