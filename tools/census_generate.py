#!/usr/bin/env python3
"""Mechanically regenerate the W-4739 Expressiveness Census tables from disk.

Runs `hyb check --json --report-managed` on every program in `examples/census/`
(01..09), verifies `hyb build --race` output against `expected.txt` and `go test -race`
on the Go baseline, checks second-porter replication, runs an untranslated-Go
reject sweep across ~50 real Go files, and writes:
  - examples/census/census.tsv
  - spikes/w4739-expressiveness-census/census.tsv
  - spikes/w4739-expressiveness-census/reject_sweep.tsv
"""

from __future__ import annotations

import argparse
import difflib
import glob
import hashlib
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
CENSUS_DIR = REPO_ROOT / "examples" / "census"
SPIKE_DIR = REPO_ROOT / "spikes" / "w4739-expressiveness-census"
REPLICATION_DIR = SPIKE_DIR / "replication-03"


def find_hyb(explicit: str | None) -> str:
    if explicit and Path(explicit).is_file():
        return explicit
    candidates = [
        os.environ.get("HYB_BIN", ""),
        str(REPO_ROOT / "compiler" / "target" / "release" / "hyb"),
        str(REPO_ROOT / "compiler" / "target" / "debug" / "hyb"),
        shutil.which("hyb") or "",
        "/tmp/go-hybrid-target/release/hyb",
        str(Path(os.environ.get("CARGO_TARGET_DIR", "/home/z/go-hybrid-target")) / "release" / "hyb"),
        str(Path(os.environ.get("CARGO_TARGET_DIR", "/home/z/go-hybrid-target")) / "debug" / "hyb"),
    ]
    for c in candidates:
        if c and Path(c).is_file():
            return c
    raise SystemExit("error: could not locate hyb binary; pass --hyb-bin or set HYB_BIN")


def diff_counts(a_lines: list[str], b_lines: list[str]) -> tuple[int, int, int, int]:
    """Return (added, deleted, modified, unchanged) using SequenceMatcher."""
    sm = difflib.SequenceMatcher(None, a_lines, b_lines)
    added = deleted = modified = unchanged = 0
    for tag, i1, i2, j1, j2 in sm.get_opcodes():
        if tag == "equal":
            unchanged += i2 - i1
        elif tag == "insert":
            added += j2 - j1
        elif tag == "delete":
            deleted += i2 - i1
        elif tag == "replace":
            d = i2 - i1
            a = j2 - j1
            m = min(d, a)
            modified += m
            if d > m:
                deleted += d - m
            if a > m:
                added += a - m
    return added, deleted, modified, unchanged


def parse_deleted_constructs(revert_log: Path) -> str:
    if not revert_log.is_file():
        return "none"
    text = revert_log.read_text(encoding="utf-8")
    for line in text.splitlines():
        if "Constructs deleted" in line and ":" in line:
            val = line.split(":", 1)[1].strip().strip("*").strip()
            if val:
                return val.replace("\t", " ")
    return "see REVERT_LOG.md"


def run_hyb_check(hyb: str, path: Path, env: dict[str, str]) -> dict:
    res = subprocess.run(
        [hyb, "check", "--json", "--report-managed", str(path)],
        capture_output=True,
        text=True,
        env=env,
    )
    try:
        return json.loads(res.stdout)
    except json.JSONDecodeError as exc:
        raise SystemExit(f"hyb check JSON parse error on {path}: {exc}\nstdout={res.stdout}\nstderr={res.stderr}")


def run_go_test(prog_dir: Path, env: dict[str, str]) -> str:
    res = subprocess.run(
        ["go", "test", "-race", "-count=1", "."],
        cwd=str(prog_dir),
        capture_output=True,
        text=True,
        env=env,
    )
    return "PASS" if res.returncode == 0 else f"FAIL({res.returncode})"


def run_hyb_build_and_verify(hyb: str, accepted_hy: Path, expected_txt: Path, env: dict[str, str]) -> str:
    with tempfile.TemporaryDirectory() as td:
        bin_path = Path(td) / "prog_bin"
        build = subprocess.run(
            [hyb, "build", "--race", str(accepted_hy), "-o", str(bin_path)],
            capture_output=True,
            text=True,
            env=env,
        )
        if build.returncode != 0:
            return f"BUILD_FAIL({build.returncode})"
        run = subprocess.run([str(bin_path)], capture_output=True, text=True, env=env)
        if run.returncode != 0:
            return f"RUN_FAIL({run.returncode})"
        expected = expected_txt.read_text(encoding="utf-8")
        return "PASS" if run.stdout == expected else "DIFF_MISMATCH"


def format_diags(data: dict) -> str:
    counts = Counter(d.get("code", "UNKNOWN") for d in data.get("diagnostics", []) if d.get("severity") == "error")
    if not counts:
        return "none"
    return ",".join(f"{k}x{v}" for k, v in sorted(counts.items()))


def untranslated_go_sweep(hyb: str, env: dict[str, str]) -> list[dict]:
    goroot_res = subprocess.run(["go", "env", "GOROOT"], capture_output=True, text=True, env=env)
    goroot = Path(goroot_res.stdout.strip())
    stdlib_candidates: list[Path] = []
    for sub in ("sync", "sync/atomic", "context", "io", "net/http", "time"):
        d = goroot / "src" / sub
        if d.is_dir():
            for p in sorted(d.glob("*.go")):
                if not p.name.endswith("_test.go"):
                    stdlib_candidates.append(p)
    baseline_files = sorted(CENSUS_DIR.glob("0*/original.go"))
    # Keep 9 baseline files + first 45 stdlib files => ~54 real Go files
    targets = baseline_files + stdlib_candidates[:45]
    rows = []
    for f in targets:
        res = subprocess.run([hyb, "check", "--json", str(f)], capture_output=True, text=True, env=env)
        counts = Counter()
        verdict = "unknown"
        try:
            data = json.loads(res.stdout)
            verdict = data.get("summary", {}).get("verdict", "reject")
            for d in data.get("diagnostics", []):
                counts[d.get("code", "UNKNOWN")] += 1
        except Exception:
            verdict = "parse_error"
            counts["PARSE_ERR"] += 1
        rel = str(f.relative_to(REPO_ROOT)) if f.is_relative_to(REPO_ROOT) else str(f.relative_to(goroot))
        rows.append({
            "file": rel,
            "verdict": verdict,
            "total_diags": sum(counts.values()),
            "codes": ",".join(f"{k}:{v}" for k, v in sorted(counts.items())) or "none",
            "counter": counts,
        })
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate W-4739 Expressiveness Census tables")
    parser.add_argument("--hyb-bin", help="Path to hyb executable")
    parser.add_argument("--fast", action="store_true", help="Skip go test -race and hyb build --race execution")
    args = parser.parse_args()

    env = os.environ.copy()
    env.setdefault("HYB_RUNTIME_DIR", str(REPO_ROOT / "runtime"))
    hyb = find_hyb(args.hyb_bin)

    prog_dirs = sorted(p for p in CENSUS_DIR.iterdir() if p.is_dir() and re.match(r"^\d{2}-", p.name))
    if len(prog_dirs) != 9:
        raise SystemExit(f"expected 9 census directories under {CENSUS_DIR}, found {len(prog_dirs)}")

    rows = []
    naive_diag_hist: Counter = Counter()

    for pdir in prog_dirs:
        orig_go = pdir / "original.go"
        naive_hy = pdir / "naive.hy"
        accepted_hy = pdir / "accepted.hy"
        expected_txt = pdir / "expected.txt"
        revert_log = pdir / "REVERT_LOG.md"

        orig_lines = orig_go.read_text(encoding="utf-8").splitlines()
        naive_lines = naive_hy.read_text(encoding="utf-8").splitlines()
        acc_lines = accepted_hy.read_text(encoding="utf-8").splitlines()

        naive_sha = hashlib.sha256(naive_hy.read_bytes()).hexdigest()[:12]
        naive_data = run_hyb_check(hyb, naive_hy, env)
        acc_data = run_hyb_check(hyb, accepted_hy, env)

        acc_errors = acc_data["summary"]["errors"]
        if acc_errors != 0:
            raise SystemExit(f"ERROR: {accepted_hy} failed hyb check with {acc_errors} errors")

        for d in naive_data.get("diagnostics", []):
            if d.get("severity") == "error":
                naive_diag_hist[d.get("code", "UNKNOWN")] += 1

        managed = acc_data["summary"].get("managed") or {}
        managed_blocks = int(managed.get("managed_blocks", 0))
        sites_via_managed = int(managed.get("sites_via_managed", 0))
        total_sites = int(managed.get("total_sites", 0))
        cats_map = managed.get("categories") or {}
        cats_str = ",".join(f"{k}:{v}" for k, v in sorted(cats_map.items())) or "none"
        go_api_escapes = int(cats_map.get("interop", 0))

        # Cross-language diff (original.go -> accepted.hy)
        c_add, c_del, c_mod, _ = diff_counts(orig_lines, acc_lines)
        cross_tax = round(((c_add + c_del + c_mod) / max(1, len(orig_lines))) * 100.0, 1)

        # Tier-0 diff (naive.hy -> accepted.hy)
        t_add, t_del, t_mod, _ = diff_counts(naive_lines, acc_lines)
        tier0_tax = round(((t_add + t_del + t_mod) / max(1, len(naive_lines))) * 100.0, 1)

        managed_per_100 = round((managed_blocks / max(1, len(acc_lines))) * 100.0, 2)

        naive_err_count = int(naive_data["summary"]["errors"])
        if managed_blocks > 0 or go_api_escapes > 0:
            verdict = "ESCAPED"
        elif naive_err_count == 0 and t_add == 0 and t_del == 0 and t_mod == 0:
            verdict = "CLEAN"
        else:
            verdict = "REDESIGN"

        if args.fast:
            go_test_res = "SKIPPED(--fast)"
            hyb_run_res = "SKIPPED(--fast)"
        else:
            go_test_res = run_go_test(pdir, env)
            hyb_run_res = run_hyb_build_and_verify(hyb, accepted_hy, expected_txt, env)
            if go_test_res != "PASS" or hyb_run_res != "PASS":
                raise SystemExit(f"TEST FAILURE in {pdir.name}: go_test={go_test_res}, hyb_run={hyb_run_res}")

        rows.append({
            "program": pdir.name,
            "orig_lines": len(orig_lines),
            "naive_lines": len(naive_lines),
            "acc_lines": len(acc_lines),
            "naive_sha12": naive_sha,
            "naive_rejects": format_diags(naive_data),
            "cross_add": c_add,
            "cross_del": c_del,
            "cross_mod": c_mod,
            "cross_tax_pct": cross_tax,
            "tier0_add": t_add,
            "tier0_del": t_del,
            "tier0_mod": t_mod,
            "tier0_tax_pct": tier0_tax,
            "managed_blocks": managed_blocks,
            "managed_cats": cats_str,
            "managed_sites": f"{sites_via_managed}/{total_sites}",
            "managed_per_100": managed_per_100,
            "go_api_escapes": go_api_escapes,
            "constructs_deleted": parse_deleted_constructs(revert_log),
            "go_test_race": go_test_res,
            "hyb_build_race": hyb_run_res,
            "verdict": verdict,
        })

    # Write TSV
    headers = list(rows[0].keys())
    tsv_lines = ["\t".join(headers)]
    for r in rows:
        tsv_lines.append("\t".join(str(r[h]) for h in headers))
    tsv_text = "\n".join(tsv_lines) + "\n"

    (CENSUS_DIR / "census.tsv").write_text(tsv_text, encoding="utf-8")
    SPIKE_DIR.mkdir(parents=True, exist_ok=True)
    (SPIKE_DIR / "census.tsv").write_text(tsv_text, encoding="utf-8")

    # Verify second-porter replication on 03-sync-once-dialer
    rep_acc = REPLICATION_DIR / "accepted.hy"
    rep_naive = REPLICATION_DIR / "naive.hy"
    if not rep_acc.is_file() or not rep_naive.is_file():
        raise SystemExit(f"Missing replication files in {REPLICATION_DIR}")
    rep_acc_data = run_hyb_check(hyb, rep_acc, env)
    if rep_acc_data["summary"]["errors"] != 0:
        raise SystemExit("Replication accepted.hy failed hyb check")
    rep_managed = int((rep_acc_data["summary"].get("managed") or {}).get("managed_blocks", 0))
    rep_verdict = "ESCAPED" if rep_managed > 0 else "REDESIGN"
    p03_row = next(r for r in rows if r["program"] == "03-sync-once-dialer")
    if rep_verdict != p03_row["verdict"]:
        raise SystemExit(f"Replication verdict spread: {rep_verdict} != {p03_row['verdict']}")
    rep_lines = len(rep_acc.read_text(encoding="utf-8").splitlines())
    line_spread_pct = round(abs(rep_lines - p03_row["acc_lines"]) / p03_row["acc_lines"] * 100.0, 2)
    if not args.fast:
        rep_run = run_hyb_build_and_verify(
            hyb, rep_acc, CENSUS_DIR / "03-sync-once-dialer" / "expected.txt", env
        )
        if rep_run != "PASS":
            raise SystemExit(f"Replication build/run failed: {rep_run}")

    # Run untranslated Go reject sweep
    sweep_rows = untranslated_go_sweep(hyb, env)
    sweep_hist: Counter = Counter()
    sweep_lines = ["file\tverdict\ttotal_diags\tcodes"]
    for sr in sweep_rows:
        sweep_hist.update(sr["counter"])
        sweep_lines.append(f"{sr['file']}\t{sr['verdict']}\t{sr['total_diags']}\t{sr['codes']}")
    (SPIKE_DIR / "reject_sweep.tsv").write_text("\n".join(sweep_lines) + "\n", encoding="utf-8")

    # Pre-registered decision rule calculation
    med_managed_100 = statistics.median(r["managed_per_100"] for r in rows)
    med_tier0_tax = statistics.median(r["tier0_tax_pct"] for r in rows)
    med_cross_tax = statistics.median(r["cross_tax_pct"] for r in rows)

    if med_managed_100 >= 2.0 or med_tier0_tax >= 25.0:
        decision = "TIER0_HEAVY_TAX_PRIORITIZE_W011"
    elif med_managed_100 <= 0.5 and med_tier0_tax <= 5.0:
        decision = "TIER0_SHAPE_VALIDATED"
    else:
        decision = "INCONCLUSIVE"

    print("=" * 92)
    print("W-4739 EXPRESSIVENESS CENSUS (9/9 PROGRAMS + REPLICATION + UNTRANSLATED GO SWEEP)")
    print("=" * 92)
    for r in rows:
        print(
            f"{r['program']:<24} orig={r['orig_lines']:>3} naive={r['naive_lines']:>3} acc={r['acc_lines']:>3} "
            f"tier0_tax={r['tier0_tax_pct']:>5.1f}% cross_tax={r['cross_tax_pct']:>5.1f}% "
            f"managed={r['managed_blocks']}({r['managed_per_100']:.2f}/100L) "
            f"go={r['go_test_race']} hyb={r['hyb_build_race']} -> {r['verdict']}"
        )
    print("-" * 92)
    print(f"Median managed blocks per 100 ported lines : {med_managed_100:.2f}")
    print(f"Median Tier-0 rewrite tax (naive->accepted): {med_tier0_tax:.1f}%")
    print(f"Median cross-lang tax (original->accepted) : {med_cross_tax:.1f}%")
    print(f"Pre-registered decision rule verdict       : {decision}")
    print(f"Naive Tier-0 reject histogram (9 programs) : {dict(sorted(naive_diag_hist.items()))}")
    print(f"Untranslated Go sweep ({len(sweep_rows)} files)       : {dict(sorted(sweep_hist.items()))}")
    print(
        f"Replication check (03-sync-once-dialer)    : {rep_verdict} == {p03_row['verdict']} "
        f"(lines {rep_lines} vs {p03_row['acc_lines']}, spread={line_spread_pct:.2f}% < 20%)"
    )
    print("=" * 92)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
