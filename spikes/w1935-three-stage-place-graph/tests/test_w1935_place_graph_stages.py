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


    def test_05_nested_prefix_overlap_and_invalid_inputs_fail_closed(self):
        # Moving a.x must reject subsequent read of descendant a.x.y
        self.assertEqual(
            verify_place_stages([
                PlaceExpr("a", (PlaceProj("Field", "x"),), "move"),
                PlaceExpr("a", (PlaceProj("Field", "x"), PlaceProj("Field", "y")), "read"),
            ]),
            (False, "W1935_ERR_1822_USE_OR_BORROW_AFTER_MOVE"),
        )
        # Moving a.x.y must reject subsequent read of partially-moved parent a.x
        self.assertEqual(
            verify_place_stages([
                PlaceExpr("a", (PlaceProj("Field", "x"), PlaceProj("Field", "y")), "move"),
                PlaceExpr("a", (PlaceProj("Field", "x"),), "read"),
            ]),
            (False, "W1935_ERR_1822_USE_OR_BORROW_AFTER_MOVE"),
        )
        # Capturing a.x must conflict with moving descendant a.x.y
        self.assertEqual(
            verify_place_stages([
                PlaceExpr("a", (PlaceProj("Field", "x"),), "closure_capture"),
                PlaceExpr("a", (PlaceProj("Field", "x"), PlaceProj("Field", "y")), "move"),
            ]),
            (False, "W1935_ERR_MOVE_CONFLICTS_WITH_CLOSURE_CAPTURE"),
        )
        # Invalid op, proj kind, and empty root fail closed
        self.assertEqual(verify_place_stages([PlaceExpr("", (), "read")]), (False, "W1935_ERR_EMPTY_ROOT"))
        self.assertEqual(verify_place_stages([PlaceExpr("a", (), "bogus")]), (False, "W1935_ERR_INVALID_OP"))
        self.assertEqual(
            verify_place_stages([PlaceExpr("a", (PlaceProj("Unknown"),), "read")]),
            (False, "W1935_ERR_INVALID_PROJ_KIND"),
        )

if __name__ == "__main__":
    unittest.main()
