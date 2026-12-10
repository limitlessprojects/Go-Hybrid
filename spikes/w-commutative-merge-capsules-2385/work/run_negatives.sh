#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

if ! command -v go >/dev/null 2>&1; then
  echo "FAIL: go toolchain not found in PATH" >&2
  exit 127
fi

check_negative() {
  local fixture="$1"
  if [[ ! -f "$fixture" ]]; then
    echo "FAIL: missing negative fixture $fixture" >&2
    exit 1
  fi
  local err
  if err="$(go build -o /dev/null "$fixture" 2>&1)"; then
    echo "FAIL: $fixture compiled unexpectedly" >&2
    exit 1
  fi
  if [[ "$err" != *"$fixture"* ]]; then
    echo "FAIL: go build failed for unrelated reason on $fixture:" >&2
    echo "$err" >&2
    exit 1
  fi
}

check_negative "negative/uam_after_shard_finish.go"
check_negative "negative/uam_after_capsule_settle.go"
echo "PASS: both negative witness tests rejected by go build"
