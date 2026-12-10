"""Unit tests for W-1935 (#1935): Place-Graph Lowering in Three Provable Stages."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from place_graph_stages import PlaceExpr, PlaceProj, stage1_erase_wrappers, verify_place_stages  # noqa: E402


class TestW1935ThreeStagePlaceGraph(unittest.TestCase):
    def test_01_stage1_paren_erasure_normalizes_wrappers(self):
        raw = PlaceExpr("m", (PlaceProj("Paren"), PlaceProj("Field", "x"), PlaceProj("Paren")), "read")
        clean = stage1_erase_wrappers(raw)
        self.assertEqual(clean.projections, (PlaceProj("Field", "x"),))

    def test_02_stage2_catches_issue_1775_map_slot_subprojection_addr_of(self):
        exprs = [
            PlaceExpr("m", (PlaceProj("Paren"), PlaceProj("MapIndex", "k"), PlaceProj("SliceIndex", "0")), "addr_of")
        ]
        self.assertEqual(verify_place_stages(exprs), (False, "W1935_ERR_1775_UNADDRESSABLE_MAP_PROJECTION"))

    def test_03_stage2_catches_issue_1822_method_receiver_after_move(self):
        exprs = [
            PlaceExpr("buf", (), "move"),
            PlaceExpr("buf", (PlaceProj("Paren"),), "method_mut_recv"),
        ]
        self.assertEqual(verify_place_stages(exprs), (False, "W1935_ERR_1822_USE_OR_BORROW_AFTER_MOVE"))

    def test_04_stage3_disjoint_field_closure_capture_accepted_while_stage2_rejects(self):
        exprs = [
            PlaceExpr("ctx", (PlaceProj("Field", "left"),), "move"),
            PlaceExpr("ctx", (PlaceProj("Field", "right"),), "closure_capture"),
        ]
        self.assertEqual(
            verify_place_stages(exprs, enable_stage3_field_captures=False),
            (False, "W1935_ERR_STAGE2_CONSERVATIVE_WHOLE_ROOT_CAPTURE"),
        )
        self.assertEqual(verify_place_stages(exprs, enable_stage3_field_captures=True), (True, "OK"))

    def test_05_use_after_move_catches_child_and_parent_projection_overlap(self):
        # Child of moved field: move a.b, then read a.b.c
        child_after_move = [
            PlaceExpr("a", (PlaceProj("Field", "b"),), "move"),
            PlaceExpr("a", (PlaceProj("Field", "b"), PlaceProj("Field", "c")), "read"),
        ]
        self.assertEqual(verify_place_stages(child_after_move), (False, "W1935_ERR_1822_USE_OR_BORROW_AFTER_MOVE"))

        # Whole root after partial field move: move a.b, then read a
        root_after_partial = [
            PlaceExpr("a", (PlaceProj("Field", "b"),), "move"),
            PlaceExpr("a", (), "read"),
        ]
        self.assertEqual(verify_place_stages(root_after_partial), (False, "W1935_ERR_1822_USE_OR_BORROW_AFTER_MOVE"))

    def test_06_move_conflicts_with_nested_or_parent_closure_capture(self):
        # Capture a.b.c, then move parent a.b
        parent_move = [
            PlaceExpr("a", (PlaceProj("Field", "b"), PlaceProj("Field", "c")), "closure_capture"),
            PlaceExpr("a", (PlaceProj("Field", "b"),), "move"),
        ]
        self.assertEqual(verify_place_stages(parent_move), (False, "W1935_ERR_MOVE_CONFLICTS_WITH_CLOSURE_CAPTURE"))

        # Capture a.b, then move child a.b.c
        child_move = [
            PlaceExpr("a", (PlaceProj("Field", "b"),), "closure_capture"),
            PlaceExpr("a", (PlaceProj("Field", "b"), PlaceProj("Field", "c")), "move"),
        ]
        self.assertEqual(verify_place_stages(child_move), (False, "W1935_ERR_MOVE_CONFLICTS_WITH_CLOSURE_CAPTURE"))

    def test_07_closure_capture_rejects_overlapping_moved_prefix_or_suffix(self):
        # Move a.b, then capture child a.b.c
        cap_child = [
            PlaceExpr("a", (PlaceProj("Field", "b"),), "move"),
            PlaceExpr("a", (PlaceProj("Field", "b"), PlaceProj("Field", "c")), "closure_capture"),
        ]
        self.assertEqual(verify_place_stages(cap_child), (False, "W1935_ERR_CLOSURE_CAPTURES_MOVED_PLACE"))

        # Move a.b.c, then capture parent a.b
        cap_parent = [
            PlaceExpr("a", (PlaceProj("Field", "b"), PlaceProj("Field", "c")), "move"),
            PlaceExpr("a", (PlaceProj("Field", "b"),), "closure_capture"),
        ]
        self.assertEqual(verify_place_stages(cap_parent), (False, "W1935_ERR_CLOSURE_CAPTURES_MOVED_PLACE"))

    def test_08_unknown_op_and_proj_kind_rejected_fail_closed(self):
        self.assertEqual(verify_place_stages([PlaceExpr("a", (), "bogus_op")]), (False, "W1935_ERR_UNKNOWN_OP"))
        self.assertEqual(
            verify_place_stages([PlaceExpr("a", (PlaceProj("Deref", ""),), "read")]),
            (False, "W1935_ERR_UNKNOWN_PROJ_KIND"),
        )
        self.assertEqual(verify_place_stages([PlaceExpr("", (), "read")]), (False, "W1935_ERR_EMPTY_ROOT"))


if __name__ == "__main__":
    unittest.main()
