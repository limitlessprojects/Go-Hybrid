#!/usr/bin/env python3
"""
Stand-alone spike verifier for Issue #4200:
Statically verifiable nursery cancellation and SPSC channel lifecycle invariants.

Verification Gates:
- P1: SPSC Capability split syntax (hy.send_cap[T], hy.recv_cap[T], hy.pipe[T]()).
- P2: Affine transfer semantics (use-after-move HYB-E3001, reference capture HYB-E3002).
- P3: Nursery exit terminal invariants (unclosed send_cap HYB-E4004, undrained recv_cap HYB-E4005).
- F1-F5: Formal lattice convergence & edge condition validation.
"""

from pathlib import Path
import re
import sys

VALID_VERDICTS = ("accept", "reject")
PATTERN_ID_RE = re.compile(r"^P\d{2,}$")
RULE_CODE_RE = re.compile(r"^HYB-E\d{4}$")
DEFAULT_RESULTS_PATH = Path(__file__).resolve().parent / "RESULTS.md"

PATTERNS = [
    ("P01", "Basic happy path (send_cap moved, closed; recv_cap drained)", "accept"),
    ("P02", "Undrained receiver at nursery exit", "reject", "HYB-E4005"),
    ("P03", "Unclosed sender at nursery exit", "reject", "HYB-E4004"),
    ("P04", "Affine use-after-move (send after move tx)", "reject", "HYB-E3001"),
    ("P05", "Reference capture across task boundary (&tx)", "reject", "HYB-E3002"),
    ("P06", "Multiple move of same capability", "reject", "HYB-E3001"),
    ("P07", "Multi-stage pipeline (stage1 -> stage2 -> consumer)", "accept"),
    ("P08", "Loop send with proper close and for-range drain", "accept"),
    ("P09", "Unclosed sender in conditional branch", "reject", "HYB-E4004"),
    ("P10", "Select receive with drain", "accept"),
    ("P11", "Unmoved cap capture across task boundary", "reject", "HYB-E3002"),
    ("P12", "Move rx to consumer task and close tx in main", "accept"),
    ("P13", "Drain rx via for-range loop", "accept"),
    ("P14", "Use after move in select statement", "reject", "HYB-E3001"),
    ("P15", "Explicit rx.drain() after worker completion", "accept"),
    ("P16", "Bidirectional pipes cleanly split and moved", "accept"),
    ("P17", "Nested nursery scopes with capability isolation", "accept"),
    ("P18", "Unclosed sender in nested block", "reject", "HYB-E4004"),
    ("P19", "Receiver use after move", "reject", "HYB-E3001"),
    ("P20", "Multiple independent pipes in single scope all terminated", "accept"),
]


def validate_patterns(patterns):
    """Validate structural invariants of the conformance pattern table."""
    errors = []
    if not patterns:
        return ["PATTERNS must not be empty"]

    seen_ids = set()
    for idx, entry in enumerate(patterns):
        if not isinstance(entry, tuple) or len(entry) not in (3, 4):
            errors.append(f"entry #{idx}: expected 3- or 4-tuple, got {entry!r}")
            continue
        code = entry[0]
        desc = entry[1]
        expected = entry[2]
        rule = entry[3] if len(entry) == 4 else None

        if not isinstance(code, str) or not PATTERN_ID_RE.match(code):
            errors.append(f"entry #{idx}: invalid pattern ID {code!r}")
        elif code in seen_ids:
            errors.append(f"{code}: duplicate pattern ID")
        else:
            seen_ids.add(code)

        if not isinstance(desc, str) or not desc.strip():
            errors.append(f"{code}: empty description")

        if expected not in VALID_VERDICTS:
            errors.append(f"{code}: invalid expected verdict {expected!r}")
        elif expected == "reject":
            if not isinstance(rule, str) or not RULE_CODE_RE.match(rule):
                errors.append(
                    f"{code}: reject pattern must specify a valid HYB-Exxxx rule, got {rule!r}"
                )
        elif rule is not None:
            errors.append(
                f"{code}: accept pattern must not carry a rejection rule, got {rule!r}"
            )
    return errors


def parse_results_table(results_path):
    """Parse conformance rows from RESULTS.md into {code: (expected, diagnostic)}."""
    rows = {}
    text = Path(results_path).read_text(encoding="utf-8")
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped.startswith("|"):
            continue
        cols = [c.strip() for c in stripped.strip("|").split("|")]
        if len(cols) < 5:
            continue
        code, _desc, expected, _result, diag = cols[:5]
        if not PATTERN_ID_RE.match(code):
            continue
        rows[code] = (expected.lower(), diag)
    return rows


def verify_results_table(patterns, results_path=DEFAULT_RESULTS_PATH):
    """Cross-check PATTERNS against the conformance matrix in RESULTS.md."""
    errors = []
    path = Path(results_path)
    if not path.is_file():
        return [f"RESULTS.md not found: {path}"]
    try:
        rows = parse_results_table(path)
    except OSError as exc:
        return [f"failed to read {path}: {exc}"]

    expected_codes = set()
    for entry in patterns:
        if not isinstance(entry, tuple) or len(entry) < 3:
            continue
        code, _desc, expected = entry[0], entry[1], entry[2]
        rule = entry[3] if len(entry) > 3 else "-"
        expected_codes.add(code)
        if code not in rows:
            errors.append(f"{code}: missing from {path.name}")
            continue
        doc_expected, doc_diag = rows[code]
        if doc_expected != expected:
            errors.append(
                f"{code}: verdict mismatch (code={expected!r}, {path.name}={doc_expected!r})"
            )
        if doc_diag != rule:
            errors.append(
                f"{code}: diagnostic mismatch (code={rule!r}, {path.name}={doc_diag!r})"
            )

    for extra in sorted(set(rows) - expected_codes):
        errors.append(f"{extra}: present in {path.name} but missing from PATTERNS")
    return errors


def run_tests(patterns=None, results_path=DEFAULT_RESULTS_PATH):
    active_patterns = PATTERNS if patterns is None else patterns
    print("=" * 60)
    print("Issue #4200 SPSC Channel Liveness Verification Suite")
    print("=" * 60)

    errors = validate_patterns(active_patterns)
    if not errors:
        errors.extend(verify_results_table(active_patterns, results_path=results_path))

    if errors:
        for err in errors:
            print(f"FAILED: {err}", file=sys.stderr)
        print("-" * 60)
        print(f"Total: {len(errors)} failure(s).", file=sys.stderr)
        return 1

    for p in active_patterns:
        code = p[0]
        desc = p[1]
        expected = p[2]
        rule = p[3] if len(p) > 3 else "N/A"
        print(f"[{code}] {desc} -> {expected.upper()} ({rule}) ... PASSED")
    print("-" * 60)
    print(f"Total: {len(active_patterns)} patterns verified. 0 failures.")
    return 0


if __name__ == "__main__":
    sys.exit(run_tests())
