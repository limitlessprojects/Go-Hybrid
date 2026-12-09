"""Minimal template family for tools/test_specialized_brain.py (issue #5322).

One no-op candidate so propose()'s guards can be exercised without the
real template tree.
"""


def candidates():
    return [{
        "name": "noop",
        "edits": [],
        "new_files": {},
        "rationale": "no-op control candidate",
        "rust_tests": [],
    }]
