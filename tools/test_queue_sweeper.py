"""Offline regressions for #1525: the review window is measured from the
last reopen, not from created_at.

Every API call is a fixture — the suite never touches the network, and in
dry mode it hard-fails on any non-GET request, which is the sweeper's
"safe to run locally" promise."""
import contextlib
from datetime import datetime, timedelta, timezone
import importlib.util
import io
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "queue_sweeper", Path(__file__).with_name("queue_sweeper.py"))
SWEEPER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SWEEPER)

NOW = datetime(2026, 10, 24, 15, tzinfo=timezone.utc)
CUTOFF = NOW - timedelta(days=SWEEPER.MIN_AGE)


def stamp(value):
    return value.isoformat().replace("+00:00", "Z")


class FixedDateTime(datetime):
    """Patched over the module-global `datetime` so main()'s clock is frozen."""
    @classmethod
    def now(cls, tz=None):
        return NOW if tz is not None else NOW.replace(tzinfo=None)


def reopen_event(at):
    return {"event": "reopened", "created_at": stamp(at)}


class ReviewWindowPolicyTests(unittest.TestCase):
    def run_sweep(self, *, created_at=stamp(NOW - timedelta(days=20)),
                  updated_at=stamp(NOW - timedelta(hours=1)), pages=None,
                  labels=(), protected=(), dry=True, extra_args=(),
                  latest_response=None):
        pr = {"number": 42, "created_at": created_at, "updated_at": updated_at,
              "labels": [{"name": name} for name in labels],
              "title": "Offline contribution", "user": {"login": "fixture"},
              "state": "open", "merged_at": None}
        pages = pages or {}
        reads = []
        self.writes = []

        def offline_api(path, method="GET", body=None):
            if method == "GET":
                reads.append(path)
            else:
                self.assertFalse(dry, f"dry run must not write: {method} {path}")
                self.writes.append((path, method, body))
                return (200, {"state": "closed"}) if method == "PATCH" else (201, {})
            if path == "/repos/example/project":
                return 200, {"open_issues_count": 0}
            if path.startswith("/repos/example/project/pulls?"):
                return 200, [pr]
            if path == "/repos/example/project/pulls/42":
                return latest_response if latest_response is not None else (200, pr)
            prefix = "/repos/example/project/issues/42/events?per_page=100&page="
            if path.startswith(prefix):
                return pages.get(int(path[len(prefix):]), (200, []))
            raise AssertionError(f"unexpected API path: {path}")

        argv = ["queue_sweeper"] + (["--dry"] if dry else []) + list(extra_args)
        out = io.StringIO()
        with patch.object(SWEEPER, "TOK", "offline-fixture"), \
             patch.object(SWEEPER, "REPO", "example/project"), \
             patch.object(SWEEPER, "datetime", FixedDateTime), \
             patch.object(SWEEPER, "api", side_effect=offline_api), \
             patch.object(SWEEPER.time, "sleep"), \
             patch.object(SWEEPER, "config_protected_numbers", return_value=set(protected)), \
             patch.object(sys, "argv", argv), \
             contextlib.redirect_stdout(out):
            SWEEPER.main()
        return out.getvalue(), reads

    def assert_due(self, output, count):
        self.assertIn(f"due for close: {count}\n", output)

    # -- reopen inside the window protects ------------------------------------

    def test_reopen_inside_window_is_not_due(self):
        output, _ = self.run_sweep(pages={1: (200, [reopen_event(NOW - timedelta(hours=1))])})
        self.assert_due(output, 0)

    def test_reopen_on_a_later_event_page_is_not_due(self):
        output, reads = self.run_sweep(pages={
            1: (200, [{"event": "labeled"}] * 100),
            2: (200, [reopen_event(NOW)]),
        })
        self.assert_due(output, 0)
        self.assertTrue(any(p.endswith("page=2") for p in reads))

    def test_reopen_exactly_at_cutoff_is_still_inside_the_window(self):
        output, _ = self.run_sweep(pages={1: (200, [reopen_event(CUTOFF)])})
        self.assert_due(output, 0)

    # -- activity that is NOT a reopen does not renew --------------------------

    def test_recent_unrelated_activity_does_not_protect(self):
        output, _ = self.run_sweep(pages={1: (200, [{"event": "labeled"}])})
        self.assert_due(output, 1)

    def test_reopen_older_than_the_window_does_not_protect(self):
        output, _ = self.run_sweep(pages={1: (200, [reopen_event(CUTOFF - timedelta(seconds=1))])})
        self.assert_due(output, 1)

    # -- unreadable history fails open (never close on a guess) ----------------

    def test_events_lookup_failure_keeps_the_pr(self):
        output, _ = self.run_sweep(pages={1: (403, None)})
        self.assert_due(output, 0)
        self.assertIn("reopen history unavailable", output)

    def test_malformed_history_keeps_the_pr(self):
        for events in ([None], [{"event": 42}],
                       [{"event": "reopened", "created_at": "not-a-time"}]):
            with self.subTest(events=events):
                output, _ = self.run_sweep(pages={1: (200, events)})
                self.assert_due(output, 0)

    def test_history_beyond_the_page_cap_keeps_the_pr(self):
        full = {n: (200, [{"event": "labeled"}] * 100)
                for n in range(1, SWEEPER.MAX_EVENT_PAGES + 1)}
        output, reads = self.run_sweep(pages=full)
        self.assert_due(output, 0)
        self.assertTrue(any(p.endswith(f"page={SWEEPER.MAX_EVENT_PAGES}") for p in reads))

    def test_unparseable_created_at_is_never_closed(self):
        for created in (None, "", "garbage"):
            with self.subTest(created_at=created):
                output, _ = self.run_sweep(created_at=created)
                self.assert_due(output, 0)

    # -- event lookups are spent only when they can matter ---------------------

    def test_old_updated_at_skips_the_events_lookup(self):
        output, reads = self.run_sweep(updated_at=stamp(CUTOFF - timedelta(seconds=1)))
        self.assert_due(output, 1)
        self.assertEqual([p for p in reads if "/events" in p], [])

    def test_fresh_arrival_skips_the_events_lookup(self):
        output, reads = self.run_sweep(created_at=stamp(CUTOFF))
        self.assert_due(output, 0)
        self.assertEqual([p for p in reads if "/events" in p], [])

    def test_missing_updated_at_still_consults_events(self):
        output, reads = self.run_sweep(updated_at=None, pages={1: (200, [reopen_event(NOW)])})
        self.assert_due(output, 0)
        self.assertTrue(any("/events" in p for p in reads))

    def test_existing_protections_short_circuit_before_events(self):
        for kwargs in ({"labels": ["triage:keep"]}, {"protected": [42]}):
            with self.subTest(**kwargs):
                output, reads = self.run_sweep(**kwargs)
                self.assert_due(output, 0)
                self.assertEqual([p for p in reads if "/events" in p], [])

    def test_full_first_page_forces_the_next_page_before_aging(self):
        output, reads = self.run_sweep(pages={1: (200, [{"event": "labeled"}] * 100)})
        self.assert_due(output, 1)
        self.assertTrue(any(p.endswith("page=2") for p in reads))

    # -- the written close reply cites the configured window, not the PR age ---

    def test_close_comment_shows_the_review_window_not_the_age(self):
        for window in ("3", "5"):
            with self.subTest(min_age=window):
                output, _ = self.run_sweep(dry=False,
                                           extra_args=("--min-age", window))
                self.assert_due(output, 1)
                self.assertIn("DONE: closed=1 fails=0", output)
                self.assertEqual([m for _, m, _ in self.writes], ["PATCH", "POST"])
                comment = self.writes[1][2]["body"]
                self.assertIn(f"review window ({window} days)", comment)
                self.assertNotIn("20 days", comment)

    def latest_pr(self):
        return dict(number=42, state="open", merged_at=None,
                    created_at=stamp(NOW - timedelta(days=20)),
                    updated_at=stamp(NOW - timedelta(hours=1)), labels=[])

    def test_newly_protected_label_prevents_snapshot_candidate_closure(self):
        for label in SWEEPER.PROTECTED_LABELS:
            with self.subTest(label=label):
                latest = self.latest_pr()
                latest["labels"] = [{"name": label}]
                output, reads = self.run_sweep(dry=False, latest_response=(200, latest))
                self.assert_due(output, 1)  # The original snapshot was eligible.
                self.assertEqual(self.writes, [], output)
                self.assertIn("/repos/example/project/pulls/42", reads)

    def test_closed_or_merged_candidate_is_not_patched_or_commented(self):
        for changes in ({"state": "closed"}, {"merged_at": stamp(NOW)}):
            with self.subTest(changes=changes):
                latest = self.latest_pr()
                latest.update(changes)
                output, _ = self.run_sweep(dry=False, latest_response=(200, latest))
                self.assertEqual(self.writes, [], output)

    def test_fresh_reopen_after_snapshot_is_checked_before_close(self):
        latest = self.latest_pr()
        output, reads = self.run_sweep(
            dry=False, updated_at=stamp(CUTOFF - timedelta(days=1)),
            latest_response=(200, latest), pages={1: (200, [reopen_event(NOW)])})
        self.assert_due(output, 1)
        self.assertEqual(self.writes, [], output)
        self.assertTrue(any("/events" in path for path in reads))

    def test_unreadable_or_malformed_latest_candidate_is_never_closed(self):
        bad_labels = self.latest_pr()
        bad_labels["labels"] = [None]
        bad_created = self.latest_pr()
        bad_created["created_at"] = "invalid"
        wrong_pr = self.latest_pr()
        wrong_pr["number"] = 43
        for response in ((403, None), (404, None), (200, None),
                         (200, []), (200, {}), (200, bad_labels),
                         (200, bad_created), (200, wrong_pr)):
            with self.subTest(response=response):
                output, _ = self.run_sweep(dry=False, latest_response=response)
                self.assertEqual(self.writes, [], output)

    def test_unverifiable_refreshed_reopen_history_keeps_candidate(self):
        output, _ = self.run_sweep(
            dry=False, updated_at=stamp(CUTOFF - timedelta(days=1)),
            latest_response=(200, self.latest_pr()), pages={1: (403, None)})
        self.assert_due(output, 1)
        self.assertEqual(self.writes, [], output)

    def test_still_stale_candidate_can_close_after_latest_read(self):
        output, reads = self.run_sweep(dry=False)
        self.assertIn("/repos/example/project/pulls/42", reads)
        self.assertEqual([method for _, method, _ in self.writes], ["PATCH", "POST"])
        self.assertIn("DONE: closed=1 fails=0", output)

    def test_dry_run_does_not_refresh_or_mutate_candidates(self):
        output, reads = self.run_sweep(dry=True)
        self.assertEqual(self.writes, [])
        self.assertNotIn("/repos/example/project/pulls/42", reads)
        self.assertIn("DRY RUN", output)

    def test_later_candidate_protected_during_first_close_survives(self):
        first = self.latest_pr()
        second = self.latest_pr()
        second["number"] = 43
        writes = []
        first_closed = False

        def offline_api(path, method="GET", body=None):
            nonlocal first_closed
            if method != "GET":
                writes.append((path, method))
                if method == "PATCH" and path.endswith("/42"):
                    first_closed = True
                return (200, {}) if method == "PATCH" else (201, {})
            if path.startswith("/repos/example/project/pulls?"):
                return 200, [first, second]
            if path == "/repos/example/project/pulls/42":
                return 200, first
            if path == "/repos/example/project/pulls/43":
                latest = dict(second)
                if first_closed:
                    latest["labels"] = [{"name": "triage:keep"}]
                return 200, latest
            if "/events?" in path:
                return 200, []
            if path == "/repos/example/project":
                return 200, {"open_issues_count": 0}
            raise AssertionError(f"unexpected API path: {path}")

        with patch.object(SWEEPER, "TOK", "offline-fixture"), \
             patch.object(SWEEPER, "REPO", "example/project"), \
             patch.object(SWEEPER, "datetime", FixedDateTime), \
             patch.object(SWEEPER, "api", side_effect=offline_api), \
             patch.object(SWEEPER.time, "sleep"), \
             patch.object(SWEEPER, "config_protected_numbers", return_value=set()), \
             patch.object(sys, "argv", ["queue_sweeper"]), \
             contextlib.redirect_stdout(io.StringIO()):
            SWEEPER.main()
        self.assertEqual(writes, [
            ("/repos/example/project/pulls/42", "PATCH"),
            ("/repos/example/project/issues/42/comments", "POST"),
        ])


if __name__ == "__main__":
    unittest.main()
