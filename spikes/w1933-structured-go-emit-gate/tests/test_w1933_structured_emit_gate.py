"""Unit tests for W-1933 (#1933): Structured Go AST Emission + Self-Validation Gate."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from structured_emit_gate import GoStmtNode, emit_and_validate_go_ast  # noqa: E402


class TestW1933StructuredEmitGate(unittest.TestCase):
    def test_01_structured_select_case_block_prevents_issue_1769_redecl_error(self):
        stmts = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(GoStmtNode("short_decl", lhs="v", rhs="v + 1", hy_file="sel1.hy", hy_line=11),),
                hy_file="sel1.hy", hy_line=10, wrap_case_block=True,
            )
        ]
        res = emit_and_validate_go_ast("main", "main", stmts)
        self.assertTrue(res.valid)
        self.assertIn("case v := <-ch: {", res.emitted_go)
        self.assertIn("//line sel1.hy:11", res.emitted_go)

    def test_02_unwrapped_string_template_select_caught_by_prewrite_gate(self):
        stmts = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(GoStmtNode("short_decl", lhs="v", rhs="v + 1", hy_file="sel1.hy", hy_line=11),),
                hy_file="sel1.hy", hy_line=10, wrap_case_block=False,
            )
        ]
        res = emit_and_validate_go_ast("main", "main", stmts)
        self.assertFalse(res.valid)
        self.assertEqual(res.code, "W1933_ERR_SELECT_ARM_REDECL_1769")
        self.assertEqual(res.origin_hy_span, "sel1.hy:11")

    def test_03_duplicate_short_decl_in_same_scope_caught_with_hy_line(self):
        stmts = [
            GoStmtNode("short_decl", lhs="x", rhs="1", hy_file="app.hy", hy_line=4),
            GoStmtNode("short_decl", lhs="x", rhs="2", hy_file="app.hy", hy_line=5),
        ]
        res = emit_and_validate_go_ast("main", "main", stmts)
        self.assertFalse(res.valid)
        self.assertEqual(res.code, "W1933_ERR_NO_NEW_VARS_SHORT_DECL")
        self.assertEqual(res.origin_hy_span, "app.hy:5")

    def test_04_invalid_token_sequence_rejected_before_disk_write(self):
        res = emit_and_validate_go_ast("main", "main", [GoStmtNode("raw_invalid_tokens", hy_file="bad.hy", hy_line=9)])
        self.assertFalse(res.valid)
        self.assertEqual(res.code, "W1933_ERR_INVALID_AST_TOKEN_SEQ")

    def test_05_unknown_stmt_kind_rejected_fail_closed(self):
        res = emit_and_validate_go_ast("main", "main", [GoStmtNode("bogus_stmt", hy_file="bad.hy", hy_line=12)])
        self.assertFalse(res.valid)
        self.assertEqual(res.code, "W1933_ERR_UNKNOWN_STMT_KIND")
        self.assertEqual(res.origin_hy_span, "bad.hy:12")

    def test_06_nested_raw_invalid_tokens_in_select_case_rejected(self):
        stmts = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(GoStmtNode("raw_invalid_tokens", hy_file="sel.hy", hy_line=15),),
                hy_file="sel.hy", hy_line=14, wrap_case_block=True,
            )
        ]
        res = emit_and_validate_go_ast("main", "main", stmts)
        self.assertFalse(res.valid)
        self.assertEqual(res.code, "W1933_ERR_INVALID_AST_TOKEN_SEQ")
        self.assertEqual(res.origin_hy_span, "sel.hy:15")

    def test_07_unwrapped_select_emits_and_tracks_non_conflicting_short_decls(self):
        ok_stmts = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(GoStmtNode("short_decl", lhs="y", rhs="v + 1", hy_file="sel.hy", hy_line=21),),
                hy_file="sel.hy", hy_line=20, wrap_case_block=False,
            )
        ]
        ok_res = emit_and_validate_go_ast("main", "main", ok_stmts)
        self.assertTrue(ok_res.valid)
        self.assertIn("y := v + 1", ok_res.emitted_go)

        dup_stmts = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(
                    GoStmtNode("short_decl", lhs="y", rhs="1", hy_file="sel.hy", hy_line=21),
                    GoStmtNode("short_decl", lhs="y", rhs="2", hy_file="sel.hy", hy_line=22),
                ),
                hy_file="sel.hy", hy_line=20, wrap_case_block=False,
            )
        ]
        dup_res = emit_and_validate_go_ast("main", "main", dup_stmts)
        self.assertFalse(dup_res.valid)
        self.assertEqual(dup_res.code, "W1933_ERR_NO_NEW_VARS_SHORT_DECL")
        self.assertEqual(dup_res.origin_hy_span, "sel.hy:22")

    def test_08_nested_expr_call_in_select_case_emitted(self):
        stmts = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(GoStmtNode("expr_call", rhs="use(v)", hy_file="sel.hy", hy_line=31),),
                hy_file="sel.hy", hy_line=30, wrap_case_block=True,
            )
        ]
        res = emit_and_validate_go_ast("main", "main", stmts)
        self.assertTrue(res.valid)
        self.assertIn("use(v)", res.emitted_go)
        self.assertEqual(res.origin_hy_span, "sel.hy:30")

    def test_09_header_and_newline_injection_rejected(self):
        r_pkg = emit_and_validate_go_ast("main\nfunc evil(){}", "main", [])
        self.assertFalse(r_pkg.valid)
        self.assertEqual(r_pkg.code, "W1933_ERR_INVALID_HEADER_IDENT")

        r_blank = emit_and_validate_go_ast("main", "main", [GoStmtNode("short_decl", lhs="_", rhs="1", hy_file="a.hy", hy_line=2)])
        self.assertFalse(r_blank.valid)
        self.assertEqual(r_blank.code, "W1933_ERR_INVALID_AST_TOKEN_SEQ")

        r_span = emit_and_validate_go_ast("main", "main", [GoStmtNode("expr_call", rhs="f()", hy_file="a.hy\nevil()", hy_line=2)])
        self.assertFalse(r_span.valid)
        self.assertEqual(r_span.code, "W1933_ERR_INVALID_SPAN")


if __name__ == "__main__":
    unittest.main()
