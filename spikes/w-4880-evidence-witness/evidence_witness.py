#!/usr/bin/env python3
"""evidence_witness.py -- executable verifier for Wildcard issue #4880
("bind a computed result to the identity of the inputs it was computed from").

The gap, in this repo, TODAY:

  tests/checker-corpus/*.hy each carry a hand-written `// EXPECTED-VERDICT:`
  header. `tools/check_claims_links.py` resolves the GUARANTEES.md claims
  table's evidence links and checks that a cited corpus file's verdict
  marker agrees with the row's (accept)/(reject)/(managed) marker.

  What is bound:  the evidence -> a PATH, and a COMMENT.
  What is NOT:     the program's CONTENT, and the CHECKER BUILD that produced
                   the verdict.

  So: edit a cited corpus program's body, leave its marker byte-identical,
  and the guarantee row that cites it still passes every evidence tool.

This module implements the proposed binding -- a witness over
(program content hash, checker build id) -- and checks it against the real
repo, so the claim is measured, not asserted.

stdlib only. Run:  python3 evidence_witness.py
Exit: 0 = all criteria met and all falsifiers fired.
"""

import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile


def _find_repo():
    """Walk up from this file until the repo root is found.

    The spike lives at <repo>/spikes/<slug>/, so three levels up is the root
    in the repo; walking up also makes the spike runnable from a staging
    copy that sits outside the repo (e.g. before it is published).
    """
    env = os.environ.get("HYBRID_REPO_ROOT")
    if env and os.path.isfile(os.path.join(env, "GUARANTEES.md")):
        return os.path.abspath(env)
    d = os.path.abspath(os.path.dirname(__file__))
    for _ in range(8):
        if os.path.isfile(os.path.join(d, "GUARANTEES.md")) and \
           os.path.isdir(os.path.join(d, "tests", "checker-corpus")):
            return d
        parent = os.path.dirname(d)
        if parent == d:
            break
        d = parent
    # No repo found. Say so plainly instead of dying later with a
    # FileNotFoundError on GUARANTEES.md that looks like a bug in the spike.
    sys.stderr.write(
        "ERROR: could not locate the Go-Hybrid repo root.\n"
        "       This spike measures the REAL repo's tools (check_claims_links.py,\n"
        "       corpus_harness.py, tests/checker-corpus/) and cannot run outside it.\n"
        "       Run it from a clone of the repo, or set HYBRID_REPO_ROOT=/path/to/repo\n")
    raise SystemExit(2)


REPO = _find_repo()
CLAIMS_TOOL = os.path.join(REPO, "tools", "check_claims_links.py")
CORPUS = os.path.join(REPO, "tests", "checker-corpus")
GUARANTEES = os.path.join(REPO, "GUARANTEES.md")
BUILD_ID = "hyb-main-762d806"


def content_hash(program_text):
    """Hash the program's CODE, ignoring comments and blank lines.

    The verdict marker IS a comment, so it must not be part of what it
    certifies -- otherwise a stale marker could be made to match itself.
    """
    code = []
    for line in program_text.split("\n"):
        s = line.strip()
        if s.startswith("//") or not s:
            continue
        code.append(s)
    return hashlib.sha256("\n".join(code).encode()).hexdigest()


class Witness(object):
    def __init__(self, program_hash, build_id, verdict):
        self.program_hash = program_hash
        self.build_id = build_id
        self.verdict = verdict


def verify(witness, program_text, current_build_id):
    """The proposed binding. Returns (status, reason)."""
    h = content_hash(program_text)
    if witness.program_hash != h:
        return ("STALE",
                "the program's code changed since the witness was minted "
                "(witness %s, file %s)" % (witness.program_hash[:16], h[:16]))
    if witness.build_id != current_build_id:
        return ("STALE-BUILD",
                "the verdict was produced by checker build %s, not %s"
                % (witness.build_id, current_build_id))
    return ("VALID", "the witness matches the program and the build")


def row_status(witness, program_text, build):
    st, _ = verify(witness, program_text, build)
    return "SATISFIED" if st == "VALID" else "STALE-EVIDENCE"


def marker_only_check(program_text, expected_marker):
    """TODAY's scheme, reproduced: read the marker out of the comment and
    compare it. The program's content is never consulted."""
    for line in program_text.split("\n"):
        s = line.strip()
        if s.startswith("//") and "EXPECTED-VERDICT" in s:
            return s == expected_marker
    return False


HY_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "hy")
ORIG_HY = "01-cited-program-original.hy"
MUTATED_HY = "02-cited-program-code-mutated.hy"
FLIPPED_HY = "03-cited-program-class-flipped.hy"


def read_hy(name):
    path = os.path.join(HY_DIR, name)
    if not os.path.isfile(path):
        raise SystemExit("MISSING PROGRAM: %s" % path)
    with open(path) as fh:
        return fh.read()


def cited_corpus_program():
    """The first claims-table row that cites a corpus program.

    The three .hy files shipped in hy/ are the three states of THAT program:
    the original, the code-mutated one (verdict marker byte-identical), and
    the control whose verdict class was flipped. They are read from disk so
    the files the RESULTS.md names are the files the gate acts on."""
    text = open(GUARANTEES).read()
    m = re.search(r"corpus \[(\d+)\]\((tests/checker-corpus/[^)]+\.hy)\)", text)
    if not m:
        return None, None, None
    path = os.path.join(REPO, m.group(2))
    return m.group(1), m.group(2), open(path).read()


def run_claims_tool(root):
    r = subprocess.run([sys.executable, os.path.join(root, "tools", "check_claims_links.py")],
                       cwd=root, capture_output=True, text=True, timeout=300)
    return r.returncode, (r.stdout or "") + (r.stderr or "")


def run_corpus_harness(root, bin_path):
    r = subprocess.run([sys.executable, os.path.join(root, "tools", "corpus_harness.py"),
                        "--bin", bin_path],
                       cwd=root, capture_output=True, text=True, timeout=900)
    return r.returncode, (r.stdout or "") + (r.stderr or "")


HYB_CANDIDATES = [
    os.path.join(REPO, "compiler", "target", "release", "hyb"),
    os.path.join(REPO, "compiler", "target", "debug", "hyb"),
]


def find_hyb():
    for c in HYB_CANDIDATES:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


def code_level_mutation(text):
    """Change the CODE of a corpus program, leaving every comment -- and
    therefore the EXPECTED-VERDICT marker -- byte-identical.

    The edit has to be at the code level: content_hash() deliberately
    ignores comments (the verdict marker is itself a comment, so it must
    not be able to certify itself), and a comment-only edit does not
    change what the program demonstrates either. The honest mutation is
    one that changes the program's content while keeping its verdict
    class, so that every evidence tool still reports the row satisfied.
    """
    m = re.search(r"^const\s+(\w+)\s*=\s*(\d+)\s*$", text, re.M)
    if m:
        return text[:m.start(2)] + str(int(m.group(2)) + 4) + text[m.end(2):]
    return None


def sandbox():
    """A copy of the repo the tool can run against."""
    d = tempfile.mkdtemp(prefix="evidence_witness_")
    shutil.copytree(REPO, d, dirs_exist_ok=True,
                    ignore=shutil.ignore_patterns("target", ".git", "spikes",
                                                  "benchmarks", "jobs",
                                                  "automation", "worker",
                                                  "interfaces"))
    return d


def run_tests():
    failures = []

    def check(label, got, want):
        ok = (got == want)
        print("%-8s want=%-16s got=%-16s %s"
              % (label, want, got, "OK" if ok else "FAIL"))
        if not ok:
            failures.append(label)

    cid, rel, orig = cited_corpus_program()
    if not orig:
        print("FAIL: no claims-table row cites a corpus program")
        return 1
    print("claims row cites corpus %s -> %s" % (cid, rel))

    # ---- A0: baseline ----
    rc0, out0 = run_claims_tool(REPO)
    check("A0", "CLEAN" if rc0 == 0 else "DIRTY", "CLEAN")
    print("       %s" % out0.strip()[:160])

    vm = re.search(r"^//\s*EXPECTED-VERDICT:.*$", orig, re.M)
    marker = vm.group(0) if vm else ""

    # ---- A1: the gap -- edit the CODE, keep the marker byte-identical ----
    box = sandbox()
    target = os.path.join(box, rel)
    # the shipped .hy is the same edit the in-place mutation makes; read it
    # so the file the RESULTS.md names IS the file that is measured
    mutated = read_hy(MUTATED_HY)
    if mutated is None:
        print("FAIL: could not build a code-level mutation of %s" % rel)
        return 1
    open(target, "w").write(mutated)
    rc1, out1 = run_claims_tool(box)
    check("A1", "PASSES" if rc1 == 0 else "FAILS", "PASSES")
    print("       the mutated corpus still satisfies the claims table: %s" % (rc1 == 0))
    print("       %s" % out1.strip()[:160])
    print("       the verdict marker is byte-identical: %s" % (
        marker_only_check(mutated, marker) == marker_only_check(orig, marker)))

    # ---- A2: control -- also flip the verdict CLASS ----
    ctrl = read_hy(FLIPPED_HY)
    open(target, "w").write(ctrl)
    rc2, out2 = run_claims_tool(box)
    check("A2", "FAILS" if rc2 != 0 else "PASSES", "FAILS")
    print("       the tool DOES check the marker (class check works): %s" % (rc2 != 0))
    print("       %s" % out2.strip()[:160])
    shutil.rmtree(box, ignore_errors=True)

    # ---- A3: what is actually bound ----
    mh = hashlib.sha256(marker.encode()).hexdigest()[:16]
    bh = hashlib.sha256(re.sub(r"^//.*$", "", orig, flags=re.M).encode()).hexdigest()[:16]
    ch = content_hash(orig)[:16]
    print("A3      marker text sha256[:16] = %s   <- what the tool checks" % mh)
    print("        program body sha256[:16] = %s   <- NOT part of the check" % bh)
    print("        program code  sha256[:16] = %s   <- what a witness would bind" % ch)

    # ---- A4: the SECOND evidence tool, on the same mutation ----
    # tools/check_claims_links.py is not the only tool that reads the corpus:
    # tools/corpus_harness.py re-runs the checker over every corpus program.
    # Measure it too, so the claim is bounded by what was actually measured.
    hyb = find_hyb()
    if not hyb:
        print("A4      SKIP: no hyb binary; corpus_harness not exercised")
    else:
        box2 = sandbox()
        open(os.path.join(box2, rel), "w").write(mutated)
        rc4, out4 = run_corpus_harness(box2, hyb)
        check("A4", "PASSES" if rc4 == 0 else "FAILS", "PASSES")
        print("       corpus_harness on the mutated corpus: exit %d" % rc4)
        print("       %s" % out4.strip()[:200])
        shutil.rmtree(box2, ignore_errors=True)

    # ---- STEP B: the proposed binding ----
    print("\n-- the proposed binding --")
    w = Witness(content_hash(orig), BUILD_ID, "ACCEPT")
    check("P1", verify(w, orig, BUILD_ID)[0], "VALID")
    w2 = Witness(content_hash(orig), BUILD_ID, "ACCEPT")
    st2, why2 = verify(w2, mutated, BUILD_ID)
    check("P2", st2, "STALE")
    print("       %s" % why2)
    w3 = Witness(content_hash(orig), "hyb-main-af9d985", "ACCEPT")
    st3, why3 = verify(w3, orig, BUILD_ID)
    check("P3", st3, "STALE-BUILD")
    print("       %s" % why3)
    check("P4", row_status(w2, mutated, BUILD_ID), "STALE-EVIDENCE")
    check("P4", row_status(w, orig, BUILD_ID), "SATISFIED")

    # ---- falsifiers ----
    print("\n-- falsifiers (must FIRE) --")
    f1 = marker_only_check(mutated, marker)
    print("F1      today's marker-only scheme must MISS the edited program: %s"
          % ("FIRED" if f1 else "DID NOT FIRE"))
    if not f1:
        failures.append("F1")

    class HashOnly(object):
        def __init__(self, h):
            self.program_hash = h

    def hash_only(wit, program_text, build):
        return "VALID" if wit.program_hash == content_hash(program_text) else "STALE"

    f2 = hash_only(HashOnly(content_hash(orig)), orig, "hyb-main-af9d985")
    print("F2      a content hash ALONE wrongly ACCEPTS a foreign build: %s"
          % ("FIRED" if f2 == "VALID" else "DID NOT FIRE"))
    if f2 != "VALID":
        failures.append("F2")

    print("\n%s" % ("ALL CRITERIA MET AND ALL FALSIFIERS FIRED"
                    if not failures else "FAILURES: %s" % failures))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(run_tests())
