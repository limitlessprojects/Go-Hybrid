import sys
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from stream_kernel_verifier import step, run, verify_all_cases


class StreamKernelVerifierTests(unittest.TestCase):
    def test_minimal_replication(self):
        cases, carry_misses, reset_misses, witness = verify_all_cases()
        self.assertEqual(cases, 43690)
        self.assertEqual(carry_misses, 0)
        self.assertEqual(reset_misses, 41084)

    def test_empty_callback(self):
        for q in range(3):
            next_q, emitted = step(q, [])
            self.assertEqual(next_q, q)
            self.assertEqual(emitted, [])

    def test_partitioning_behavior(self):
        _, batch_out = run((0, 1), 0, False)
        self.assertEqual(batch_out, [0])
        _, r_out = run((0, 1), 1, True)
        self.assertNotEqual(r_out, batch_out)


if __name__ == "__main__":
    unittest.main()