#!/usr/bin/env python3
"""Go-Hybrid generic Kaggle worker kernel (SPEC.md §14.2).

This file NEVER changes between jobs. tools/job.py injects the current job
spec into JOB_JSON below before `kaggle kernels push`. The kernel:
  1. prints an environment report,
  2. clones the PUBLIC repo at the pinned SHA (no secrets needed),
  3. runs the repo's own tools/runner/runner.py against the injected job.json,
  4. leaves results in /kaggle/working/results/ (fetched via kernels output).

No tokens, no secrets, no pushing — worker output is data.
"""
import json
import os
import re
import shlex
import subprocess
import sys
import time
from urllib.parse import urlparse

# --- injected by tools/job.py at submit time (single data line, runner logic untouched) ---
JOB_JSON = None  # INJECTED_BY_tools/job.py
# ---------------------------------------------------------------------------------------

WORK = "/kaggle/working" if os.path.isdir("/kaggle/working") else os.path.abspath("./work")


DEFAULT_REPO = "https://github.com/limitlessprojects/Go-Hybrid.git"


def validate_repo(repo):
    """Validate repo URL strictly as an HTTPS remote without credentials or whitespace."""
    if repo is None or repo == "":
        return DEFAULT_REPO
    if not isinstance(repo, str):
        raise ValueError("invalid repo in JOB_JSON: {!r}".format(repo))
    if (not repo.strip() or repo != repo.strip() or repo.startswith("-")
            or any(c in repo for c in " \t\r\n\x00")):
        raise ValueError("invalid repo in JOB_JSON: {!r}".format(repo))
    parsed = urlparse(repo)
    if parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.password:
        raise ValueError("repo in JOB_JSON must be an unauthenticated https:// URL: {!r}".format(repo))
    return repo


def validate_sha(sha):
    """Validate git ref/SHA against option injection and path traversal."""
    if sha is None or sha == "":
        return "HEAD"
    if (not isinstance(sha, str) or not re.fullmatch(r"[A-Za-z0-9._-]+", sha)
            or sha.startswith("-") or sha.startswith(".") or ".." in sha):
        raise ValueError("invalid sha in JOB_JSON: {!r}".format(sha))
    return sha


def _safe_float(val, default=0.0):
    if isinstance(val, bool) or val is None:
        return default
    try:
        return float(val)
    except (TypeError, ValueError):
        return default


def format_summary(summary_path):
    """Load summary.json and return (dict, formatted_lines) without crashing on null steps or bad numbers."""
    with open(summary_path, encoding="utf-8") as f:
        s = json.load(f)
    if not isinstance(s, dict):
        raise ValueError("summary.json must be a JSON object")
    lines = [
        "\n=== JOB SUMMARY (job={}, ok={}, wall={:.0f}s) ===".format(
            s.get("job"), s.get("ok"), _safe_float(s.get("wall_clock_s"))
        )
    ]
    steps = s.get("steps")
    if isinstance(steps, list):
        for st in steps:
            if isinstance(st, dict):
                lines.append("  {} {} exit={} {:.1f}s".format(
                    st.get("kind"), st.get("name"), st.get("exit"), _safe_float(st.get("dur_s"))
                ))
    return s, lines


def sh(cmd, timeout=600, cwd=None):
    print("$ " + cmd, flush=True)
    try:
        p = subprocess.run(["/bin/sh", "-c", cmd], cwd=cwd, timeout=timeout,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        out = p.stdout.decode("utf-8", "replace")
        print(out[-3000:], flush=True)
        return p.returncode, out
    except subprocess.TimeoutExpired:
        print("<<TIMEOUT {}s>>".format(timeout), flush=True)
        return 124, ""
    except Exception as e:  # noqa: BLE001
        print("<<error: {}>>".format(e), flush=True)
        return 125, ""


def main():
    t0 = time.time()
    os.makedirs(WORK, exist_ok=True)
    os.chdir(WORK)

    print("=== Go-Hybrid worker kernel ===", flush=True)
    print("WORK dir: {}  start: {}".format(WORK, time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())), flush=True)

    # 1. quick env report (full report comes from runner.py)
    for c in ("nproc", "free -m | head -2", "df -h /kaggle 2>/dev/null | head -2",
              "go version 2>/dev/null || echo 'no go'", "rustc --version 2>/dev/null || echo 'no rust'"):
        sh(c, 30)

    if not JOB_JSON:
        print("FATAL: no JOB_JSON injected; this kernel is only meant to be pushed by tools/job.py", flush=True)
        sys.exit(2)

    try:
        job = json.loads(JOB_JSON)
    except Exception as e:  # noqa: BLE001
        print("FATAL: invalid JOB_JSON: {}".format(e), flush=True)
        sys.exit(2)
    if not isinstance(job, dict):
        print("FATAL: JOB_JSON must decode to a JSON object", flush=True)
        sys.exit(2)
    job_path = os.path.join(WORK, "job.json")
    with open(job_path, "w", encoding="utf-8") as f:
        json.dump(job, f, indent=2)

    # 2. clone the public repo at the pinned SHA
    try:
        repo = validate_repo(job.get("repo"))
        sha = validate_sha(job.get("sha"))
    except ValueError as e:
        print("FATAL: {}".format(e), flush=True)
        sys.exit(2)
    rc, _ = sh("git clone --quiet -- {} repo 2>&1".format(shlex.quote(repo)), 300)
    if rc == 0:
        rc, _ = sh("cd repo && git checkout --quiet {} 2>&1".format(shlex.quote(sha)), 60)
    if rc != 0:
        # fall back to codeload tarball (two-step so curl failures are never masked by /bin/sh pipes)
        rc, _ = sh(
            "rm -rf repo repo.tar.gz && mkdir repo && "
            "curl -fsSL --max-time 240 -o repo.tar.gz "
            "https://codeload.github.com/limitlessprojects/Go-Hybrid/tar.gz/{} && "
            "tar -xzf repo.tar.gz --strip-components=1 -C repo && rm -f repo.tar.gz".format(shlex.quote(sha)),
            300,
        )
        if rc != 0:
            sys.exit(rc)

    # 3. run the repo's runner
    results_dir = os.path.join(WORK, "results")
    rc, _ = sh("python3 repo/tools/runner/runner.py {} --results-dir {} --repo-dir repo".format(
        shlex.quote(job_path), shlex.quote(results_dir)), 7200)

    # 4. surface summary
    try:
        s, lines = format_summary(os.path.join(WORK, "results", "summary.json"))
        for line in lines:
            print(line, flush=True)
        if s.get("ok") is not True and rc == 0:
            rc = 1
    except Exception as e:  # noqa: BLE001
        print("no summary.json: {}".format(e), flush=True)
        if rc == 0:
            rc = 1

    print("\nTotal kernel time: {:.0f}s".format(time.time() - t0), flush=True)
    # exit code of the kernel reflects the job (0 = all steps green)
    sys.exit(rc)


if __name__ == "__main__":
    main()
