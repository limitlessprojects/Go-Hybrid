import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from validator import (
    CheckedEffectIR,
    IREffectOp,
    LoweringCertificate,
    _extract_target_body,
    build_certificate,
    evaluate_w013_corpus,
    validate_translation,
)


class TestW013TranslationValidator(unittest.TestCase):
    def setUp(self):
        self.summaries = {"audit.Log": "io_effect", "ledger.Commit": "state_effect", "math.Abs": "pure"}
        self.ir = CheckedEffectIR(
            fn_name="settle_account",
            ops=(
                IREffectOp("EFFECT_CALL", "audit.Log", '"begin"'),
                IREffectOp("STORE_BACK", "accounts[id]", "__hy_loan_0"),
                IREffectOp("MOVE_SEND", "out_ch", "receipt"),
                IREffectOp("MATCH_RELEASE", "__hy_match_tmp", ""),
                IREffectOp("EFFECT_CALL", "ledger.Commit", "id"),
                IREffectOp("EXIT", "return:ok", ""),
            ),
            allow_managed=False,
            expected_exit="return:ok",
        )
        self.valid_go = (
            "func settle_account(id string) string {\n"
            "    __hy_loan_0 := accounts[id]\n"
            '    audit.Log("begin")\n'
            "    accounts[id] = __hy_loan_0\n"
            "    out_ch <- receipt\n"
            "    __hy_release(__hy_match_tmp)\n"
            "    ledger.Commit(id)\n"
            "    return ok\n"
            "}"
        )

    def test_valid_lowering_certified(self):
        cert = build_certificate(self.ir, self.valid_go, self.summaries)
        verdict = validate_translation(self.ir, self.valid_go, cert, self.summaries)
        self.assertTrue(verdict.certified)
        self.assertEqual(verdict.code, "CERTIFIED")

    def test_tampered_certificate_rejected(self):
        cert = build_certificate(self.ir, self.valid_go, self.summaries)
        verdict = validate_translation(self.ir, self.valid_go.replace("return ok", "return tampered"), cert, self.summaries)
        self.assertFalse(verdict.certified)
        self.assertEqual(verdict.code, "TV-E001_DIGEST_MISMATCH")

    def test_all_six_falsifier_mutations_rejected(self):
        report = evaluate_w013_corpus()
        self.assertTrue(report["positive_certified"])
        self.assertTrue(report["all_mutations_rejected"])
        mv = report["mutation_verdicts"]
        self.assertEqual(mv["M1_drop_store_back"], "TV-E003_MISSING_STORE_BACK")
        self.assertEqual(mv["M2_reorder_store_back_across_call"], "TV-E004_EFFECT_ORDER_VIOLATION")
        self.assertEqual(mv["M3_duplicate_effect"], "TV-E005_DUPLICATE_EFFECT")
        self.assertEqual(mv["M4_redirect_exit"], "TV-E006_EXIT_REDIRECT")
        self.assertEqual(mv["M5_unauthorized_managed"], "TV-E007_UNAUTHORIZED_MANAGED")
        self.assertEqual(mv["M6_unmodeled_panic"], "TV-E002_UNSUPPORTED_CONSTRUCT")
        self.assertEqual(mv["M7_early_return_dead_effect"], "TV-E003_MISSING_STORE_BACK")
        self.assertEqual(mv["M8_wrong_target_function"], "TV-E002_UNSUPPORTED_CONSTRUCT")
        self.assertLess(report["tcb_ratio"], 0.30)

    def test_early_return_and_wrong_target_counterexamples(self):
        summaries = {"A": "io_effect"}
        ir = CheckedEffectIR("f", (IREffectOp("EFFECT_CALL", "A"), IREffectOp("EXIT", "return:void")), expected_exit="return:void")
        cases = {
            "positive": ("package fixture\nfunc A() {}\nfunc f(b bool) {\n A()\n return\n}\n", True, "CERTIFIED"),
            "early_return": ("package fixture\nfunc A() {}\nfunc f(b bool) {\n return\n A()\n return\n}\n", False, "TV-E004_EFFECT_ORDER_VIOLATION"),
            "wrong_target": ("package fixture\nfunc A() {}\nfunc g(b bool) {\n A()\n return\n}\n", False, "TV-E002_UNSUPPORTED_CONSTRUCT"),
        }
        for name, (source, want_certified, want_code) in cases.items():
            with self.subTest(name=name):
                verdict = validate_translation(ir, source, build_certificate(ir, source, summaries), summaries)
                self.assertEqual(verdict.certified, want_certified)
                self.assertEqual(verdict.code, want_code)


class TestW013SoundnessBypasses(unittest.TestCase):
    """Regression tests for the four soundness bypasses fixed for issue #5323."""

    def setUp(self):
        self.summaries = {"audit.Log": "io_effect", "ledger.Commit": "state_effect", "math.Abs": "pure"}
        self.ir = CheckedEffectIR(
            fn_name="settle_account",
            ops=(IREffectOp("EFFECT_CALL", "audit.Log", '"begin"'), IREffectOp("EXIT", "return:ok", "")),
        )

    def code_of(self, go_source, ir=None):
        ir = ir or self.ir
        return validate_translation(ir, go_source, build_certificate(ir, go_source, self.summaries), self.summaries).code

    # Defect 1: semicolon-chained statements and nested effect calls.

    def test_semicolon_chain_with_hidden_panic_is_rejected(self):
        code = self.code_of(
            'func settle_account(id string) string {\n  audit.Log("begin")\n  math.Abs(1); panic("pwned")\n  return ok\n}')
        self.assertEqual(code, "TV-E002_UNSUPPORTED_CONSTRUCT")

    def test_nested_effect_call_in_pure_wrapper_is_rejected(self):
        code = self.code_of(
            'func settle_account(id string) string {\n  audit.Log("begin")\n  math.Abs(ledger.Commit(id))\n  return ok\n}')
        self.assertEqual(code, "TV-E002_UNSUPPORTED_CONSTRUCT")

    def test_nested_call_in_channel_send_is_rejected(self):
        ir = CheckedEffectIR(
            fn_name="settle_account",
            ops=(IREffectOp("EFFECT_CALL", "audit.Log", '"begin"'),
                 IREffectOp("MOVE_SEND", "out_ch", "ledger.Commit(id)"),
                 IREffectOp("EXIT", "return:ok", "")))
        code = self.code_of(
            'func settle_account(id string) string {\n  audit.Log("begin")\n  out_ch <- ledger.Commit(id)\n  return ok\n}',
            ir=ir)
        self.assertEqual(code, "TV-E002_UNSUPPORTED_CONSTRUCT")

    def test_nested_call_in_return_expression_is_rejected(self):
        ir = CheckedEffectIR(
            fn_name="settle_account",
            ops=(IREffectOp("EFFECT_CALL", "audit.Log", '"begin"'),
                 IREffectOp("EXIT", "return:ledger.Commit(id)", "")))
        code = self.code_of(
            'func settle_account(id string) string {\n  audit.Log("begin")\n  return ledger.Commit(id)\n}',
            ir=ir)
        self.assertEqual(code, "TV-E002_UNSUPPORTED_CONSTRUCT")

    # Defect 2: raw brace counting inside string literals / single-line bodies.

    def test_brace_inside_string_literal_does_not_truncate_body(self):
        ir = CheckedEffectIR(
            fn_name="settle_account",
            ops=(IREffectOp("EFFECT_CALL", "audit.Log", '"begin}"'), IREffectOp("EXIT", "return:ok", "")))
        self.assertEqual(
            self.code_of('func settle_account(id string) string {\n  audit.Log("begin}")\n  return ok\n}', ir=ir),
            "CERTIFIED")

    def test_single_line_function_body_is_extracted(self):
        body, err = _extract_target_body(
            'func settle_account(id string) string { panic("dropped") }', "settle_account")
        self.assertIsNone(err)
        self.assertEqual(body, ['panic("dropped")'])

    def test_trailing_tokens_after_closing_brace_rejected(self):
        _, err = _extract_target_body(
            'func settle_account(id string) string { panic("x") } ; tail', "settle_account")
        self.assertIsNotNone(err)

    # Defect 3: unauthorized hy:managed boundary variants.

    def test_managed_marker_without_space_is_caught(self):
        code = self.code_of(
            'func settle_account(id string) string {\n  //hy:managed("sneak")\n  audit.Log("begin")\n  return ok\n}')
        self.assertEqual(code, "TV-E007_UNAUTHORIZED_MANAGED")

    def test_inline_managed_comment_is_caught(self):
        code = self.code_of(
            'func settle_account(id string) string {\n  audit.Log("begin") // hy:managed\n  return ok\n}')
        self.assertEqual(code, "TV-E007_UNAUTHORIZED_MANAGED")

    def test_post_return_managed_marker_is_caught(self):
        code = self.code_of(
            'func settle_account(id string) string {\n  return ok\n  // hy:managed("after")\n}')
        self.assertEqual(code, "TV-E007_UNAUTHORIZED_MANAGED")

    def test_authorized_managed_marker_still_certifies(self):
        ir = CheckedEffectIR(
            fn_name="settle_account",
            ops=(IREffectOp("EFFECT_CALL", "audit.Log", '"begin"'),
                 IREffectOp("EXIT", "return:ok", "")),
            allow_managed=True)
        self.assertEqual(
            self.code_of(
                'func settle_account(id string) string {\n  // hy:managed("ok", "reviewed")\n  audit.Log("begin")\n  return ok\n}',
                ir=ir),
            "CERTIFIED")

    # Defect 4: certificate fn_name tampering.

    def test_tampered_certificate_fn_name_is_rejected(self):
        go_source = 'func settle_account(id string) string {\n  audit.Log("begin")\n  return ok\n}'
        cert = build_certificate(self.ir, go_source, self.summaries)
        tampered = LoweringCertificate(
            "evil_other_fn", cert.ir_digest, cert.go_bytes_digest,
            cert.effect_summary_digest, cert.validator_version)
        verdict = validate_translation(self.ir, go_source, tampered, self.summaries)
        self.assertFalse(verdict.certified)
        self.assertEqual(verdict.code, "TV-E001_DIGEST_MISMATCH")


if __name__ == "__main__":
    unittest.main()
