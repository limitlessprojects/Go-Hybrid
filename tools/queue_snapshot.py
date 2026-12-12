#!/usr/bin/env python3
"""Snapshot every open PR on limitlessprojects/Go-Hybrid via GraphQL.

Captures per-PR: number, age, last update, author, draft, mergeable,
mergeStateStatus, labels, CI rollup state, check-suite conclusions,
comment count. Writes JSON + prints distributions. Read-only (GraphQL pool).
"""
import email.utils
import json, os, sys, tempfile, time, urllib.error, urllib.request
from collections import Counter
from datetime import datetime, timezone

REPO_OWNER, REPO_NAME = "limitlessprojects", "Go-Hybrid"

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

REST_PROTECTED = {"triage:wildcard-hold", "triage:pareto", "triage:keep"}


def get_token():
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not token:
        raise SystemExit("GH_TOKEN or GITHUB_TOKEN not set")
    return token


def resolve_out_path():
    return os.environ.get("SURVEY_OUT") or os.path.join(
        os.environ.get("TRIAGE_STATE_DIR", "/tmp/gh-triage"), "queue_snapshot.json"
    )


def classify_rest_mergeable(value):
    """Preserve GitHub's tri-state REST mergeable value instead of folding None into CONFLICTING."""
    if value is True:
        return "MERGEABLE"
    if value is False:
        return "CONFLICTING"
    return "UNKNOWN"


def parse_retry_wait(headers, now=None):
    """Parse Retry-After (seconds or HTTP-date) or X-RateLimit-Reset safely."""
    current_now = time.time() if now is None else float(now)
    wait = None
    if headers is not None:
        retry_after = headers.get("Retry-After")
        if retry_after is not None:
            raw = str(retry_after).strip()
            try:
                wait = max(2, int(raw) + 2)
            except ValueError:
                try:
                    dt = email.utils.parsedate_to_datetime(raw)
                except (TypeError, ValueError):
                    dt = None
                if dt is not None:
                    if dt.tzinfo is None:
                        dt = dt.replace(tzinfo=timezone.utc)
                    wait = max(2, int(dt.timestamp() - current_now) + 2)
        if wait is None:
            reset = headers.get("X-RateLimit-Reset")
            if reset is not None:
                try:
                    wait = max(20, int(str(reset).strip()) - int(current_now) + 2)
                except ValueError:
                    wait = None
    if wait is None:
        wait = 120
    return min(wait, 600)


def write_snapshot(out_path, prs):
    """Write snapshot atomically in UTF-8, handling bare filenames in the cwd."""
    out_dir = os.path.dirname(os.path.abspath(out_path))
    os.makedirs(out_dir, exist_ok=True)
    tmp_path = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=out_dir, prefix=".queue-snapshot-", delete=False
        ) as f:
            tmp_path = f.name
            json.dump(prs, f, indent=1, default=str)
        os.replace(tmp_path, out_path)
        tmp_path = None
    finally:
        if tmp_path is not None and os.path.exists(tmp_path):
            os.remove(tmp_path)


def gql(query, variables, token=None):
    tok = get_token() if token is None else token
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
                wait = parse_retry_wait(e.headers)
                print(f"  rate-limited, sleeping {wait}s", flush=True)
                time.sleep(wait); continue
            if e.code >= 500:
                time.sleep(10 * (attempt + 1)); continue
            print(f"  HTTP {e.code}: {e.read()[:300]}", flush=True); raise
        except Exception as ex:
            print(f"  retry after err: {ex}", flush=True); time.sleep(10 * (attempt + 1))
    raise SystemExit("GraphQL failed after retries")


def dist(items, key, title):
    c = Counter(str(i.get(key)) for i in items)
    print(f"\n{title}")
    for k, v in c.most_common(12): print(f"  {k:35s} {v}")


def main():
    token = get_token()
    out_path = resolve_out_path()

    prs, cursor, pages = [], None, 0
    while True:
        d = gql(QUERY, {"cursor": cursor}, token=token)
        if not isinstance(d, dict) or d.get("errors"):
            errs = d.get("errors") if isinstance(d, dict) else d
            preview = errs[:2] if isinstance(errs, list) else errs
            print(f"GraphQL errors: {preview}", file=sys.stderr)
            raise SystemExit(f"GraphQL errors: {preview}")
        repo_data = (d.get("data") or {}).get("repository")
        conn = repo_data.get("pullRequests") if isinstance(repo_data, dict) else None
        if not isinstance(conn, dict) or not isinstance(conn.get("nodes"), list):
            print("GraphQL response missing pullRequests nodes", file=sys.stderr)
            raise SystemExit("GraphQL response missing pullRequests nodes")
        prs.extend(conn["nodes"])
        pages += 1
        print(f"page {pages}: +{len(conn['nodes'])} (total {len(prs)})", flush=True)
        page_info = conn.get("pageInfo") or {}
        if not page_info.get("hasNextPage"): break
        cursor = page_info.get("endCursor")
        time.sleep(1)

    now = datetime.now(timezone.utc)
    for p in prs:
        p["_age_days"] = round((now - datetime.fromisoformat(p["createdAt"].replace("Z", "+00:00"))).total_seconds() / 86400, 1)
        p["_idle_days"] = round((now - datetime.fromisoformat(p["updatedAt"].replace("Z", "+00:00"))).total_seconds() / 86400, 1)
        cs = p["commits"]["nodes"][0]["commit"] if p["commits"]["nodes"] else None
        p["_ci_rollup"] = cs["statusCheckRollup"]["state"] if cs and cs.get("statusCheckRollup") else "NONE"
        p["_suite_concls"] = {}
        p["_labels"] = [l["name"] for l in p["labels"]["nodes"]]

    # Session-195 fixup: GitHub computes mergeability lazily, so the bulk GraphQL
    # survey records UNKNOWN for nearly every open PR while individual REST GETs
    # return the real value. Walk the green-CI + non-draft + hold-free subset
    # (the only PRs whose merge state feeds a decision — land candidates) and
    # overwrite the surveyed fields with REST ground truth. Rate limits stop the
    # walk early; affected PRs simply keep their UNKNOWN survey values.
    rest_target = [p for p in prs if p["_ci_rollup"] == "SUCCESS" and not p["isDraft"]
                   and not (set(p["_labels"]) & REST_PROTECTED)]
    print(f"\nREST mergeability fixup: {len(rest_target)} green-CI hold-free PRs", flush=True)
    fixed = 0
    for p in rest_target:
        try:
            req = urllib.request.Request(
                f"https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/pulls/{p['number']}",
                headers={"Authorization": f"Bearer {token}", "Accept": "application/vnd.github+json",
                         "User-Agent": "queue-snapshot"})
            with urllib.request.urlopen(req, timeout=30) as r:
                pr = json.loads(r.read().decode())
            p["mergeable"] = classify_rest_mergeable(pr.get("mergeable"))
            p["mergeStateStatus"] = str(pr.get("mergeable_state") or "unknown").upper()
            fixed += 1
            time.sleep(0.5)
        except urllib.error.HTTPError as e:
            if e.code in (403, 429):
                print(f"  rate-limited at #{p['number']} — fixup stops early", flush=True)
                break
            print(f"  #{p['number']}: HTTP {e.code}", flush=True)
        except Exception as ex:
            print(f"  #{p['number']}: {ex}", flush=True)
    print(f"mergeability fixed for {fixed}/{len(rest_target)}", flush=True)

    write_snapshot(out_path, prs)

    print(f"\n=== {len(prs)} open PRs ===")
    dist(prs, "_age_days", "AGE BUCKETS:")
    b = Counter("0-1d" if p["_age_days"] < 1 else "1-3d" if p["_age_days"] < 3 else "3-5d" if p["_age_days"] < 5 else "5-10d" if p["_age_days"] < 10 else "10-21d" if p["_age_days"] < 21 else "21d+" for p in prs)
    for k in ["0-1d", "1-3d", "3-5d", "5-10d", "10-21d", "21d+"]:
        print(f"  {k:8s} {b.get(k, 0)}")
    dist(prs, "_ci_rollup", "CI ROLLUP:")
    dist(prs, "mergeable", "MERGEABLE:")
    dist(prs, "mergeStateStatus", "MERGE STATE:")
    prot = [p for p in prs if any(l.startswith("triage:") and l != "triage:new" and l != "triage:conflicts" and l != "triage:behind" and l != "triage:stale" and l != "triage:duplicate" and l != "triage:tests" for l in p["_labels"])]
    print(f"\nprotected-label PRs: {len(prot)}")
    for p in prot[:20]: print(f"  #{p['number']} {p['_labels']}")
    print(f"\ndrafts: {sum(1 for p in prs if p['isDraft'])}")
    old_unprot = [p for p in prs if p["_age_days"] >= 5 and not any(l in ("triage:wildcard-hold", "triage:pareto", "triage:keep") for l in p["_labels"])]
    print(f"age>=5d, unprotected: {len(old_unprot)}")
    ci_fail = [p for p in old_unprot if p["_ci_rollup"] == "FAILURE"]
    ci_ok = [p for p in old_unprot if p["_ci_rollup"] == "SUCCESS"]
    ci_none = [p for p in old_unprot if p["_ci_rollup"] in ("NONE", "EXPECTED")]
    print(f"  of which CI FAILURE: {len(ci_fail)} | CI SUCCESS: {len(ci_ok)} | NONE/EXPECTED: {len(ci_none)}")
    conf = [p for p in prs if p["mergeable"] == "CONFLICTING"]
    print(f"CONFLICTING (any age): {len(conf)}")
    print(f"\nsaved -> {out_path}")


if __name__ == "__main__":
    main()
