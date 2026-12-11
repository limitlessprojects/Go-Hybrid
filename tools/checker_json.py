"""Decode the checker response without discarding duplicate object keys."""

import json


def _unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate checker JSON key {key!r}")
        result[key] = value
    return result


def load_checker_json(output):
    return json.loads(output, object_pairs_hook=_unique_object)
