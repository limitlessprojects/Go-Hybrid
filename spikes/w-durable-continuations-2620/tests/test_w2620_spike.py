import copy
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import durable_continuations_verifier as v


class TestW2620DurableContinuationsSpike(unittest.TestCase):
    def test_admission_and_recovery_gates(self):
        p1_ok, p2_ok, negs_ok, metrics = v.verify_pure_python_gates()
        self.assertTrue(p1_ok)
        self.assertTrue(p2_ok)
        self.assertTrue(negs_ok)
        self.assertGreater(metrics["saved_steps_75pct"], 0)
        self.assertLess(metrics["snapshot_bytes"], 1024)

    def test_unbounded_channel_and_dynamic_spawn_rejected(self):
        src = """
        fn bad() {
            ch := make(chan int)
            for i in 0..4 {
                task worker(i, ch)
            }
        }
        """
        codes = {d["code"] for d in v.check_durable_region_admission(src)}
        self.assertIn("HYB-E3620-UNBOUNDED-CHAN", codes)
        self.assertIn("HYB-E3620-DYNAMIC-SPAWN", codes)

    def test_check_all_with_live_go(self):
        res = v.check_all(live_go=True)
        self.assertTrue(res["verified"], msg=str(res))

    def test_static_task_after_closed_loop_is_not_flagged_dynamic_spawn(self):
        src = """
        fn ok() {
            ch := make(chan int, 4)
            sum := 0
            for i in 0..4 {
                sum += i
            }
            task reducer(ch)
        }
        """
        self.assertEqual(v.check_durable_region_admission(src), [])

    def test_zero_cap_channel_and_bare_managed_rejected(self):
        src = """
        fn bad2() {
            ch := make(chan int, 0)
            managed {
                x := 1
            }
        }
        """
        codes = {d["code"] for d in v.check_durable_region_admission(src)}
        self.assertIn("HYB-E3620-UNBOUNDED-CHAN", codes)
        self.assertIn("HYB-E3620-MANAGED", codes)

    def test_validate_snapshot_handles_malformed_and_negative_fields_without_crashing(self):
        self.assertEqual(v.validate_snapshot("not-a-dict"), (False, "ERR_INVALID_CONTINUATION"))

        missing_queues = {"build_id": v.BUILD_ID, "schema_version": v.SCHEMA_VERSION, "tasks": []}
        missing_queues["digest"] = v.compute_digest(missing_queues)
        self.assertEqual(v.validate_snapshot(missing_queues), (False, "ERR_INVALID_CONTINUATION"))

        neg_cap = copy.deepcopy(v.new_ptr_region(4, 2))
        neg_cap["queues"]["raw_q"]["cap"] = 0
        neg_cap["digest"] = v.compute_digest(neg_cap)
        self.assertEqual(v.validate_snapshot(neg_cap), (False, "ERR_INVALID_CONTINUATION"))

        neg_counts = copy.deepcopy(v.new_ptr_region(4, 2))
        neg_counts["tasks"][0]["locals"]["emitted"] = -1
        neg_counts["tasks"][1]["locals"]["consumed"] = -1
        neg_counts["digest"] = v.compute_digest(neg_counts)
        self.assertEqual(v.validate_snapshot(neg_counts), (False, "ERR_INVALID_CONTINUATION"))


if __name__ == "__main__":
    unittest.main()
