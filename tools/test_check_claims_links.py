import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).resolve().parent / "check_claims_links.py"

CLAIMS = """# GUARANTEES

## The claims table

| # | Surface | What the checker does | The claim | Evidence |
|---|---------|----------------------|-----------|----------|
| 1 | spawn | every argument classified | **Guaranteed** | [spec](SPEC-LANGUAGE.md); corpus [01](tests/checker-corpus/01-bad.hy) (reject) / [15](tests/checker-corpus/15-good.hy) (accept); corpus `34-select-send-unproven-name`; corpus 16 |
| 2 | send | same classification | **Guaranteed** | [external](https://example.com/spec), [anchor](#row-2); corpus [16](tests/checker-corpus/16-move.hy) |
"""


class CheckClaimsLinksTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        (self.root / "GUARANTEES.md").write_text(CLAIMS, encoding="utf-8")
        (self.root / "SPEC-LANGUAGE.md").write_text("# spec\n", encoding="utf-8")
        corpus = self.root / "tests" / "checker-corpus"
        corpus.mkdir(parents=True)
        (corpus / "01-bad.hy").write_text("// EXPECTED-VERDICT: REJECT A1c\nfn main() {}\n", encoding="utf-8")
        (corpus / "15-good.hy").write_text("// EXPECTED-VERDICT: ACCEPT\nfn main() {}\n", encoding="utf-8")
        (corpus / "16-move.hy").write_text("// EXPECTED-VERDICT: ACCEPT\n", encoding="utf-8")
        (corpus / "34-select-send-unproven-name.hy").write_text("// EXPECTED-VERDICT: REJECT E3005\n", encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def run_tool(self, *extra):
        return subprocess.run(
            [sys.executable, str(TOOL), "--root", str(self.root), "--json", *extra],
            capture_output=True, text=True,
        )

    def test_valid_table_passes(self):
        result = self.run_tool()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        report = json.loads(result.stdout)
        self.assertTrue(report["ok"])
        self.assertEqual(report["rows"], 2)
        # SPEC-LANGUAGE.md + three corpus files; http and anchor links are skipped.
        self.assertEqual(report["links"], 4)
        self.assertEqual(report["refs"], 2)
        self.assertEqual(report["issues"], [])

    def test_missing_file_is_reported(self):
        (self.root / "tests" / "checker-corpus" / "15-good.hy").unlink()
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        self.assertEqual([i["kind"] for i in report["issues"]], ["missing"])
        self.assertIn("15-good.hy", report["issues"][0]["target"])

    def test_angle_delimited_path_with_spaces_is_checked(self):
        for target, fragment, title in (("evidence notes.md", "", ""),
                                        ("evidence (notes).md", "", ' "Evidence title"'),
                                        ("evidence.md", "#details", "")):
            with self.subTest(target=target, fragment=fragment, title=title):
                (self.root / target).write_text("# evidence\n", encoding="utf-8")
                claims = CLAIMS.replace("[spec](SPEC-LANGUAGE.md)", f"[spec](<{target}{fragment}>{title})")
                (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
                result = self.run_tool()
                report = json.loads(result.stdout)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(report["links"], 4)

                (self.root / target).unlink()
                result = self.run_tool()
                report = json.loads(result.stdout)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn({"row": 1, "kind": "missing", "target": target}, report["issues"])

    def test_angle_delimited_external_and_fragment_links_are_skipped(self):
        claims = CLAIMS.replace("(https://example.com/spec)", "(<https://example.com/spec>)")
        claims = claims.replace("(#row-2)", "(<#row-2>)")
        claims = claims.replace("; corpus [16]", "; [mail](<mailto:person@example.com>); [empty](<>); corpus [16]")
        (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
        result = self.run_tool()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(json.loads(result.stdout)["links"], 4)

    def test_angle_delimited_corpus_link_still_checks_verdict(self):
        target = "tests/checker-corpus/01-bad.hy"
        claims = CLAIMS.replace(f"]({target})", f'](<{target}> "Reject evidence")')
        (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
        result = self.run_tool()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(json.loads(result.stdout)["links"], 4)

        (self.root / target).write_text("// EXPECTED-VERDICT: ACCEPT\n", encoding="utf-8")
        result = self.run_tool()
        report = json.loads(result.stdout)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        mismatch = [issue for issue in report["issues"] if issue["kind"] == "verdict-mismatch"]
        self.assertEqual(len(mismatch), 1)
        self.assertEqual(mismatch[0]["target"], target)

    def test_verdict_mismatch_is_reported(self):
        (self.root / "tests" / "checker-corpus" / "15-good.hy").write_text(
            "// EXPECTED-VERDICT: REJECT A1c\n", encoding="utf-8")
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        mismatch = [i for i in report["issues"] if i["kind"] == "verdict-mismatch"]
        self.assertEqual(len(mismatch), 1)
        self.assertEqual(mismatch[0]["row"], 1)
        self.assertEqual(mismatch[0]["expected"], "ACCEPT")
        self.assertEqual(mismatch[0]["found"], "REJECT")

    def test_missing_verdict_header_is_reported(self):
        (self.root / "tests" / "checker-corpus" / "01-bad.hy").write_text("fn main() {}\n", encoding="utf-8")
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        self.assertEqual([i["kind"] for i in report["issues"]], ["no-verdict-header"])

    def test_missing_inline_corpus_is_reported(self):
        (self.root / "tests" / "checker-corpus" / "34-select-send-unproven-name.hy").unlink()
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        kinds = [i["kind"] for i in report["issues"]]
        self.assertIn("missing-inline-corpus", kinds)

    def test_missing_corpus_number_is_reported(self):
        (self.root / "tests" / "checker-corpus" / "16-move.hy").unlink()
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        kinds = [i["kind"] for i in report["issues"]]
        self.assertIn("missing-corpus-number", kinds)

    def test_missing_claims_file_is_reported(self):
        (self.root / "GUARANTEES.md").unlink()
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        self.assertEqual(report["issues"][0]["kind"], "missing-claims-file")

    def test_empty_or_unrecognized_table_fails_closed(self):
        for text in ("", "# GUARANTEES\n", CLAIMS.replace(
                "## The claims table", "## The evidence table"),
                "## The claims table\n\n| # | Surface | Evidence |\n"):
            with self.subTest(text=text):
                (self.root / "GUARANTEES.md").write_text(text, encoding="utf-8")
                result = self.run_tool()
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                report = json.loads(result.stdout)
                self.assertFalse(report["ok"])
                self.assertEqual(report["rows"], 0)
                self.assertIn("no-claims-rows", [i["kind"] for i in report["issues"]])


    def test_path_traversal_and_symlink_escape_rejected(self):
        with tempfile.TemporaryDirectory() as outside_tmp:
            outside = Path(outside_tmp) / "secret.md"
            outside.write_text("# secret\n", encoding="utf-8")
            # 1. Relative traversal escaping root
            rel = "../" + Path(outside_tmp).name + "/secret.md"
            claims = CLAIMS.replace("[spec](SPEC-LANGUAGE.md)", f"[spec]({rel})")
            (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
            result = self.run_tool()
            self.assertEqual(result.returncode, 1)
            report = json.loads(result.stdout)
            self.assertIn("outside-root", [i["kind"] for i in report["issues"]])

            # 2. Absolute path outside root
            claims = CLAIMS.replace("[spec](SPEC-LANGUAGE.md)", f"[spec]({outside})")
            (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
            result = self.run_tool()
            self.assertEqual(result.returncode, 1)
            report = json.loads(result.stdout)
            self.assertIn("outside-root", [i["kind"] for i in report["issues"]])

            # 3. Symlink inside root pointing outside root
            link = self.root / "escape.md"
            link.symlink_to(outside)
            claims = CLAIMS.replace("[spec](SPEC-LANGUAGE.md)", "[spec](escape.md)")
            (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
            result = self.run_tool()
            self.assertEqual(result.returncode, 1)
            report = json.loads(result.stdout)
            self.assertIn("outside-root", [i["kind"] for i in report["issues"]])

    def test_query_string_stripped_before_resolution(self):
        claims = CLAIMS.replace("[spec](SPEC-LANGUAGE.md)", "[spec](SPEC-LANGUAGE.md?plain=1#L1)")
        (self.root / "GUARANTEES.md").write_text(claims, encoding="utf-8")
        result = self.run_tool()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        report = json.loads(result.stdout)
        self.assertTrue(report["ok"])

    def test_missing_corpus_dir_fails_closed_for_corpus_number(self):
        import shutil
        shutil.rmtree(self.root / "tests" / "checker-corpus")
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        kinds = [i["kind"] for i in report["issues"]]
        self.assertIn("missing-corpus-number", kinds)

    def test_inline_corpus_symlink_escape_rejected(self):
        with tempfile.TemporaryDirectory() as outside_tmp:
            outside = Path(outside_tmp) / "34-escape.hy"
            outside.write_text("// EXPECTED-VERDICT: REJECT\n", encoding="utf-8")
            target = self.root / "tests" / "checker-corpus" / "34-select-send-unproven-name.hy"
            target.unlink()
            target.symlink_to(outside)
            result = self.run_tool()
            self.assertEqual(result.returncode, 1)
            report = json.loads(result.stdout)
            self.assertIn("outside-root", [i["kind"] for i in report["issues"]])

    def test_non_utf8_corpus_file_fails_closed(self):
        (self.root / "tests" / "checker-corpus" / "01-bad.hy").write_bytes(b"\xff\xfe// EXPECTED-VERDICT: REJECT\n")
        result = self.run_tool()
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        self.assertIn("unreadable", [i["kind"] for i in report["issues"]])

if __name__ == "__main__":
    unittest.main()
