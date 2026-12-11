#!/usr/bin/env python3
"""Snapshot every open PR on limitlessprojects/Go-Hybrid via GraphQL.

Captures per-PR: number, age, last update, author, draft, mergeable,
mergeStateStatus, labels, CI rollup state, check-suite conclusions,
comment count. Writes JSON + prints distributions. Read-only (GraphQL pool).
"""
import json, os, sys, tempfile, time, urllib.error, urllib.request
from collections import Counter
from datetime import datetime, timezone

REPO_OWNER, REPO_NAME = "limitlessprojects", "Go-Hybrid"
REST_PROTECTED = {"triage:wildcard-hold", "triage:pareto", "triage:keep"}

QUERY = """
query($cursor: String) {
  repository(owner: "%s", name: "%s") {
    pullRequests(first: 40, after: $cursor, states: OPEN,
                 orderBy: {field: CREATED_AT, direction: DESC}) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number title createdAt updatedAt isDraft
        author { login }
        mergeable mergeStateStatus
        labels(first: 20) { nodes { name } }
        comments { totalCount }
        commits(last: 1) { nodes { commit {
          statusCheckRollup { state }
        } } }
      }
    }
  }
}
""" % (REPO_OWNER, REPO_NAME)


def get_token():
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN") or ""
    if not token:
        raise SystemExit("GH_TOKEN missing")
    return token


def get_out_path():
    return os.environ.get("SURVEY_OUT", os.path.join(
        os.environ.get("TRIAGE_STATE_DIR", "/tmp/gh-triage"), "queue_snapshot.json"))


def gql(query, variables, token=None):
    tok = token if token is not None else get_token()
    body = json.dumps({"query": query, "variables": variables}).encode()
    req = urllib.request.Request("https://api.github.com/graphql", method="POST", data=body,
        headers={"Authorization": f"Bearer {tok}", "User-Agent": "gh-survey",
                 "Content-Type": "application/json"})
    for attempt in range(5):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.loads(r.read())
        except urllib.error.HTTPError as e:
            if e.code in (403, 429, 502):
                retry_after = e.headers.get("Retry-After")
                if retry_after:
                    wait = int(retry_after) + 2
                else:
                    reset = e.headers.get("X-RateLimit-Reset")
                    wait = max(20, int(reset) - int(time.time()) + 2) if reset else 120
                print(f"  rate-limited, sleeping {wait}s", flush=True)
                time.sleep(min(wait, 600))
                continue
            if e.code >= 500:
                time.sleep(10 * (attempt + 1))
                continue
            print(f"  HTTP {e.code}: {e.read()[:300]}", flush=True)
            raise
        except Exception as ex:
            print(f"  retry after err: {ex}", flush=True)
            time.sleep(10 * (attempt + 1))
    raise SystemExit("GraphQL failed after retries")


def fetch_all_prs(gql_fn=gql, sleep_fn=time.sleep):
    prs, cursor, pages = [], None, 0
    while True:
        d = gql_fn(QUERY, {"cursor": cursor})
        if not isinstance(d, dict) or d.get("errors"):
            errs = d.get("errors", [])[:2] if isinstance(d, dict) else d
            raise RuntimeError(f"GraphQL errors: {errs}")
        repo = (d.get("data") or {}).get("repository")
        conn = repo.get("pullRequests") if isinstance(repo, dict) else None
        if not isinstance(conn, dict) or not isinstance(conn.get("nodes"), list):
            raise RuntimeError("GraphQL response missing repository.pullRequests.nodes")
        prs.extend(conn["nodes"])
        pages += 1
        print(f"page {pages}: +{len(conn['nodes'])} (total {len(prs)})", flush=True)
        page_info = conn.get("pageInfo")
        if not isinstance(page_info, dict) or "hasNextPage" not in page_info:
            raise RuntimeError("GraphQL response missing pullRequests.pageInfo")
        if not page_info.get("hasNextPage"):
            break
        cursor = page_info.get("endCursor")
        if not cursor:
            raise RuntimeError("GraphQL pageInfo hasNextPage without endCursor")
        sleep_fn(1)
    return prs


def apply_rest_mergeability(pr_node, rest_pr):
    """Apply REST ground-truth mergeability without misclassifying null as CONFLICTING."""
    mergeable = rest_pr.get("mergeable") if isinstance(rest_pr, dict) else None
    if mergeable is True:
        pr_node["mergeable"] = "MERGEABLE"
    elif mergeable is False:
        pr_node["mergeable"] = "CONFLICTING"
    else:
        pr_node["mergeable"] = "UNKNOWN"
    raw_state = rest_pr.get("mergeable_state") if isinstance(rest_pr, dict) else None
    pr_node["mergeStateStatus"] = str(raw_state or "unknown").upper()


def write_snapshot_atomic(out_path, prs):
    out_abs = os.path.abspath(out_path)
    parent = os.path.dirname(out_abs)
    if parent:
        os.makedirs(parent, exist_ok=True)
    tmp_path = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=parent or ".", prefix=".queue_snapshot-", delete=False
        ) as f:
            tmp_path = f.name
            json.dump(prs, f, indent=1, default=str)
        os.replace(tmp_path, out_abs)
    finally:
        if tmp_path is not None and os.path.exists(tmp_path):
            os.remove(tmp_path)


def dist(items, key, title):
    c = Counter(str(i.get(key)) for i in items)
    print(f"\n{title}")
    for k, v in c.most_common(12):
        print(f"  {k:35s} {v}")


def main(gql_fn=None, rest_fetch_fn=None, out_path=None, sleep_fn=time.sleep):
    token = get_token() if (gql_fn is None or rest_fetch_fn is None) else None
    out = out_path if out_path is not None else get_out_path()
    _gql = gql_fn if gql_fn is not None else (lambda q, v: gql(q, v, token=token))
    try:
        prs = fetch_all_prs(gql_fn=_gql, sleep_fn=sleep_fn)
    except RuntimeError as ex:
        print(f"queue_snapshot failed: {ex}", file=sys.stderr, flush=True)
        return 1

    now = datetime.now(timezone.utc)
    for p in prs:
        p["_age_days"] = round((now - datetime.fromisoformat(p["createdAt"].replace("Z", "+00:00"))).total_seconds() / 86400, 1)
        p["_idle_days"] = round((now - datetime.fromisoformat(p["updatedAt"].replace("Z", "+00:00"))).total_seconds() / 86400, 1)
        commit_nodes = ((p.get("commits") or {}).get("nodes") or [])
        cs = commit_nodes[0].get("commit") if commit_nodes and isinstance(commit_nodes[0], dict) else None
        p["_ci_rollup"] = cs["statusCheckRollup"]["state"] if cs and cs.get("statusCheckRollup") else "NONE"
        p["_suite_concls"] = {}
        label_nodes = ((p.get("labels") or {}).get("nodes") or [])
        p["_labels"] = [l["name"] for l in label_nodes if isinstance(l, dict) and l.get("name")]

    rest_target = [p for p in prs if p["_ci_rollup"] == "SUCCESS" and not p.get("isDraft")
                   and not (set(p["_labels"]) & REST_PROTECTED)]
    print(f"\nREST mergeability fixup: {len(rest_target)} green-CI hold-free PRs", flush=True)
    fixed = 0
    for p in rest_target:
        try:
            if rest_fetch_fn is not None:
                pr = rest_fetch_fn(p["number"])
            else:
                req = urllib.request.Request(
                    f"https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/pulls/{p['number']}",
                    headers={"Authorization": f"Bearer {token}", "Accept": "application/vnd.github+json",
                             "User-Agent": "queue-snapshot"})
                with urllib.request.urlopen(req, timeout=30) as r:
                    pr = json.loads(r.read().decode())
            apply_rest_mergeability(p, pr)
            fixed += 1
            sleep_fn(0.5)
        except urllib.error.HTTPError as e:
            if e.code in (403, 429):
                print(f"  rate-limited at #{p['number']} — fixup stops early", flush=True)
                break
            print(f"  #{p['number']}: HTTP {e.code}", flush=True)
        except Exception as ex:
            print(f"  #{p['number']}: {ex}", flush=True)
    print(f"mergeability fixed for {fixed}/{len(rest_target)}", flush=True)

    write_snapshot_atomic(out, prs)

    print(f"\n=== {len(prs)} open PRs ===")
    dist(prs, "_age_days", "AGE BUCKETS:")
    b = Counter("0-1d" if p["_age_days"] < 1 else "1-3d" if p["_age_days"] < 3 else "3-5d" if p["_age_days"] < 5 else "5-10d" if p["_age_days"] < 10 else "10-21d" if p["_age_days"] < 21 else "21d+" for p in prs)
    for k in ["0-1d", "1-3d", "3-5d", "5-10d", "10-21d", "21d+"]:
        print(f"  {k:8s} {b.get(k, 0)}")
    dist(prs, "_ci_rollup", "CI ROLLUP:")
    dist(prs, "mergeable", "MERGEABLE:")
    dist(prs, "mergeStateStatus", "MERGE STATE:")
    prot = [p for p in prs if any(l.startswith("triage:") and l not in ("triage:new", "triage:conflicts", "triage:behind", "triage:stale", "triage:duplicate", "triage:tests") for l in p["_labels"])]
    print(f"\nprotected-label PRs: {len(prot)}")
    for p in prot[:20]:
        print(f"  #{p['number']} {p['_labels']}")
    print(f"\ndrafts: {sum(1 for p in prs if p.get('isDraft'))}")
    old_unprot = [p for p in prs if p["_age_days"] >= 5 and not any(l in ("triage:wildcard-hold", "triage:pareto", "triage:keep") for l in p["_labels"])]
    print(f"age>=5d, unprotected: {len(old_unprot)}")
    ci_fail = [p for p in old_unprot if p["_ci_rollup"] == "FAILURE"]
    ci_ok = [p for p in old_unprot if p["_ci_rollup"] == "SUCCESS"]
    ci_none = [p for p in old_unprot if p["_ci_rollup"] in ("NONE", "EXPECTED")]
    print(f"  of which CI FAILURE: {len(ci_fail)} | CI SUCCESS: {len(ci_ok)} | NONE/EXPECTED: {len(ci_none)}")
    conf = [p for p in prs if p["mergeable"] == "CONFLICTING"]
    print(f"CONFLICTING (any age): {len(conf)}")
    print(f"\nsaved -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
