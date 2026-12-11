#!/usr/bin/env python3
"""#5104 spike tests: certificate <-> rational-oracle agreement and the M2 bridge.

Run: python3 -m unittest discover -s spikes/w5104-exact-unit-abi/tests -p 'test_*.py' -v
"""
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import unit_contract as v


class TestW5104ExactUnitContract(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.res = v.check_all(live_go=True)

    def test_h1_h1b_h2_h3_all_verified(self):
        self.assertTrue(self.res["verified"], msg=str(self.res)[:3000])

    def test_sweep_is_the_preregistered_63000(self):
        self.assertEqual(self.res["contracts"], 63000)

    def test_no_disagreements(self):
        self.assertEqual(self.res["disagreements"], [])

    def test_empty_domains_are_refused(self):
        # H1b: the proposal's prototype accepts these vacuously; the spike
        # refuses them because a real binding can never reach the call.
        # MaxInt64 paired with step 2 admits nothing (the only candidate x =
        # MaxInt64 is odd), so the binding is unreachable and refused.
        self.assertEqual(
            v.certify(v.Contract("time", "time", 2**63 - 1, 2**63 - 1, 0, 2, 1, 0, 1,
                                 -2**63, 2**63 - 1))[1],
            "empty admitted domain",
        )

    def test_witness_is_admitted_and_failing(self):
        c = v.Contract("time", "time", 0, 60000, 0, 1, 1, 0, 1000, 0, 60)
        ok, reason, w = v.certify(c)
        self.assertFalse(ok)
        self.assertEqual(reason, "nonintegral conversion")
        self.assertIsNotNone(w)
        self.assertGreaterEqual(w, c.lo)
        self.assertLessEqual(w, c.hi)
        self.assertEqual((w - c.r) % c.s, 0)

    def test_scenarios(self):
        self.assertTrue(all(ok for _, ok in self.res["scenarios"]))

    def test_min_int64_negation_refused(self):
        c = v.Contract("time", "time", -2**63, -2**63, 0, 1, -1, 0, 1, -2**63, 2**63 - 1)
        ok, reason, _ = v.certify(c)
        self.assertFalse(ok)
        self.assertEqual(reason, "destination range exceeded")

    def test_live_go_agrees(self):
        self.assertIsNotNone(self.res["live_go"])
        self.assertTrue(self.res["live_go"]["ok"], msg=self.res["live_go"]["stdout"][-2000:])


if __name__ == "__main__":
    unittest.main()
