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

    def test_05_nested_invalid_tokens_in_select_arm_rejected(self):
        for wrap in (True, False):
            stmts = [
                GoStmtNode(
                    "select_recv_case", lhs="v", rhs="ch",
                    body=(GoStmtNode("raw_invalid_tokens", hy_file="sel.hy", hy_line=12),),
                    hy_file="sel.hy", hy_line=10, wrap_case_block=wrap,
                )
            ]
            res = emit_and_validate_go_ast("main", "main", stmts)
            self.assertFalse(res.valid)
            self.assertEqual(res.code, "W1933_ERR_INVALID_AST_TOKEN_SEQ")
            self.assertEqual(res.origin_hy_span, "sel.hy:12")

    def test_06_select_arm_emits_expr_call_and_catches_unwrapped_body_redecl(self):
        stmts_ok = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(
                    GoStmtNode("short_decl", lhs="y", rhs="v + 1", hy_file="sel.hy", hy_line=11),
                    GoStmtNode("expr_call", rhs="use(y)", hy_file="sel.hy", hy_line=12),
                ),
                hy_file="sel.hy", hy_line=10, wrap_case_block=False,
            )
        ]
        res_ok = emit_and_validate_go_ast("main", "main", stmts_ok)
        self.assertTrue(res_ok.valid)
        self.assertIn("y := v + 1", res_ok.emitted_go)
        self.assertIn("use(y)", res_ok.emitted_go)

        stmts_dup = [
            GoStmtNode(
                "select_recv_case", lhs="v", rhs="ch",
                body=(
                    GoStmtNode("short_decl", lhs="y", rhs="1", hy_file="sel.hy", hy_line=11),
                    GoStmtNode("short_decl", lhs="y", rhs="2", hy_file="sel.hy", hy_line=12),
                ),
                hy_file="sel.hy", hy_line=10, wrap_case_block=False,
            )
        ]
        res_dup = emit_and_validate_go_ast("main", "main", stmts_dup)
        self.assertFalse(res_dup.valid)
        self.assertEqual(res_dup.code, "W1933_ERR_NO_NEW_VARS_SHORT_DECL")
        self.assertEqual(res_dup.origin_hy_span, "sel.hy:12")

    def test_07_unknown_stmt_kind_and_invalid_idents_and_span_injection_rejected(self):
        res_unk = emit_and_validate_go_ast("main", "main", [GoStmtNode("bogus_stmt", hy_file="a.hy", hy_line=3)])
        self.assertFalse(res_unk.valid)
        self.assertEqual(res_unk.code, "W1933_ERR_UNKNOWN_STMT_KIND")

        res_blank = emit_and_validate_go_ast("main", "main", [GoStmtNode("short_decl", lhs="_", rhs="1")])
        self.assertFalse(res_blank.valid)
        self.assertEqual(res_blank.code, "W1933_ERR_INVALID_IDENT")

        res_kw = emit_and_validate_go_ast("func", "main", [])
        self.assertFalse(res_kw.valid)
        self.assertEqual(res_kw.code, "W1933_ERR_INVALID_IDENT")

        res_inj = emit_and_validate_go_ast(
            "main", "main", [GoStmtNode("expr_call", rhs="ok()", hy_file="a.hy\npanic(1)", hy_line=1)]
        )
        self.assertFalse(res_inj.valid)
        self.assertEqual(res_inj.code, "W1933_ERR_INVALID_SPAN")


if __name__ == "__main__":
    unittest.main()
