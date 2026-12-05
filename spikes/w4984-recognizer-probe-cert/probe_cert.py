from __future__ import annotations
from dataclasses import dataclass
from itertools import combinations
import json
import subprocess
from typing import Dict, FrozenSet, List, Optional, Sequence, Tuple


@dataclass(frozen=True)
class RevisionClass:
    class_id: str
    representative_commit: str
    tags: FrozenSet[str]


def extract_frozen_corpus(repo_root: str = ".", path: str = "compiler/crates/hy-syntax/src/lexer.rs", limit: int = 25) -> Tuple[List[str], List[RevisionClass]]:
    cmd = ["git", "log", f"-n{limit}", "--format=%H", "--", path]
    res = subprocess.run(cmd, cwd=repo_root, capture_output=True, text=True)
    commits = [c.strip() for c in res.stdout.splitlines() if c.strip()]
    universe: set[str] = set()
    raw: List[Tuple[str, FrozenSet[str]]] = []
    for sha in commits:
        blob = subprocess.run(["git", "show", f"{sha}:{path}"], cwd=repo_root, capture_output=True, text=True).stdout
        tokens = frozenset(w for w in blob.replace("(", " ").replace(")", " ").replace("{", " ").replace("}", " ").split() if w.isidentifier() and 3 <= len(w) <= 14)
        if tokens:
            raw.append((sha[:8], tokens))
            universe.update(tokens)
    sorted_tags = sorted(universe)[:48]
    tag_set = set(sorted_tags)
    classes: List[RevisionClass] = []
    seen: Dict[FrozenSet[str], str] = {}
    for sha, toks in raw:
        proj = toks & tag_set
        if proj not in seen:
            cid = f"C{len(classes)+1}_{sha}"
            seen[proj] = cid
            classes.append(RevisionClass(cid, sha, proj))
    return sorted_tags, classes


def hamming_on_pack(a: FrozenSet[str], b: FrozenSet[str], pack: Sequence[str]) -> int:
    return sum(1 for t in pack if (t in a) != (t in b))


def find_min_pack(universe: Sequence[str], classes: Sequence[RevisionClass], min_dist: int, max_k: int = 12) -> Optional[List[str]]:
    if len(classes) <= 1:
        return []
    for k in range(min_dist, min(max_k, len(universe)) + 1):
        for comb in combinations(universe, k):
            ok = True
            for i in range(len(classes)):
                for j in range(i + 1, len(classes)):
                    if hamming_on_pack(classes[i].tags, classes[j].tags, comb) < min_dist:
                        ok = False
                        break
                if not ok:
                    break
            if ok:
                return list(comb)
    return None


def decode_single_fault(observed: Dict[str, bool], classes: Sequence[RevisionClass], cert_pack: Sequence[str]) -> Optional[str]:
    best_id: Optional[str] = None
    for cls in classes:
        mismatches = sum(1 for t in cert_pack if (t in cls.tags) != observed[t])
        if mismatches <= 1:
            if best_id is not None:
                return None
            best_id = cls.class_id
    return best_id


def run_experiment() -> dict:
    universe, classes = extract_frozen_corpus()
    if len(classes) < 3:
        universe = [f"tok_{i}" for i in range(10)]
        classes = [
            RevisionClass("C1_base", "0000001", frozenset(["tok_0", "tok_1", "tok_2"])),
            RevisionClass("C2_alt1", "0000002", frozenset(["tok_3", "tok_4", "tok_5"])),
            RevisionClass("C3_alt2", "0000003", frozenset(["tok_0", "tok_3", "tok_6", "tok_7"])),
        ]
    witness_pairs = []
    for i in range(len(classes)):
        for j in range(i + 1, len(classes)):
            d = hamming_on_pack(classes[i].tags, classes[j].tags, universe)
            if d < 3:
                witness_pairs.append({"pair": [classes[i].class_id, classes[j].class_id], "full_distance": d})

    clean_pack = find_min_pack(universe, classes, min_dist=1, max_k=8)
    cert_pack = None if witness_pairs else find_min_pack(universe, classes, min_dist=3, max_k=12)

    fault_trials = 0
    fault_recovered = 0
    if cert_pack:
        for cls in classes:
            truth = {t: (t in cls.tags) for t in cert_pack}
            for flip_t in cert_pack:
                corrupted = dict(truth)
                corrupted[flip_t] = not corrupted[flip_t]
                fault_trials += 1
                if decode_single_fault(corrupted, classes, cert_pack) == cls.class_id:
                    fault_recovered += 1

    return {
        "issue": 4984,
        "corpus_classes": len(classes),
        "universe_size": len(universe),
        "clean_pack_size": len(clean_pack) if clean_pack is not None else None,
        "triplicated_clean_calls": (3 * len(clean_pack)) if clean_pack is not None else None,
        "distance3_cert_size": len(cert_pack) if cert_pack is not None else None,
        "distance3_cert_pack": cert_pack,
        "single_fault_trials": fault_trials,
        "single_fault_recovered": fault_recovered,
        "refuting_pairs_lt_3": witness_pairs[:5],
    }


if __name__ == "__main__":
    out = run_experiment()
    with open("spikes/w4984-recognizer-probe-cert/artifact-cert.json", "w", encoding="utf-8") as f:
        json.dump(out, f, indent=2)
    print(json.dumps(out, indent=2))
