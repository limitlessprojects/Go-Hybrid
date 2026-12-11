#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

if ! command -v go >/dev/null 2>&1; then
  echo "FAIL: go toolchain not found on PATH" >&2
  exit 1
fi

check_rejected() {
  local file="$1"
  if [ ! -f "$file" ]; then
    echo "FAIL: missing negative witness file $file" >&2
    exit 1
  fi
  local out=""
  if out="$(go build -o /dev/null "$file" 2>&1)"; then
    echo "FAIL: $file compiled" >&2
    exit 1
  fi
  if ! printf '%s\n' "$out" | grep -qE 'cannot use|does not satisfy|does not match|in argument to'; then
    echo "FAIL: $file failed for an unexpected reason (not a type-state rejection):" >&2
    printf '%s\n' "$out" >&2
    exit 1
  fi
}

check_rejected negative/uam_after_shard_finish.go
check_rejected negative/uam_after_capsule_settle.go
echo "PASS: both negative witness tests rejected by go build"
