#!/usr/bin/env python3
"""unittest wrapper for the #4858 sendability-types spike."""
import os
import sys
import unittest

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..")))
from sendability_types import (SAFE_BY_TYPE, MUTABLE_REF, check_sendable,
                               check_unsafe_sendable)

BUILD = "hyb-main-762d806"


class TestSendabilityTypes(unittest.TestCase):

    def test_p1_sendable_int_accepted(self):
        self.assertTrue(check_sendable("int", fresh=True, aliased=False).ok)

    def test_p2_aliased_mutable_rejected(self):
        v = check_sendable("map[string]int", fresh=True, aliased=True)
        self.assertFalse(v.ok)
        self.assertEqual(v.code, "SEND-ALIASED")

    def test_p3_not_fresh_rejected(self):
        v = check_sendable("map[string]int", fresh=False, aliased=False)
        self.assertFalse(v.ok)
        self.assertEqual(v.code, "SEND-NOT-FRESH")

    def test_p3_permit_accepted_with_reason(self):
        v = check_unsafe_sendable("map[string]int", fresh=False, aliased=False,
                                   permit_reason="guarded by the pool mutex")
        self.assertTrue(v.ok)

    def test_f1_dropping_the_aliased_check_flips_the_verdict(self):
        # the annotation must constrain something
        self.assertTrue(check_sendable("map[string]int", fresh=True,
                                        aliased=True).ok is False)

    def test_f2_permit_needs_a_reason(self):
        v = check_unsafe_sendable("map[string]int", fresh=True, aliased=False,
                                   permit_reason="")
        self.assertFalse(v.ok)
        self.assertEqual(v.code, "PERMIT-NO-REASON")

    def test_f2_permit_rejects_unknown_type(self):
        v = check_unsafe_sendable("some_unknown_type", fresh=True, aliased=False,
                                   permit_reason="trust me")
        self.assertFalse(v.ok)
        self.assertEqual(v.code, "PERMIT-UNKNOWN-TYPE")

    def test_unknown_type_is_unproven(self):
        v = check_sendable("weird_type", fresh=True, aliased=False)
        self.assertFalse(v.ok)
        self.assertEqual(v.code, "SEND-UNPROVEN")


if __name__ == "__main__":
    unittest.main()
