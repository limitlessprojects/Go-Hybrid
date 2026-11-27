#!/usr/bin/env bash
# tools/census.sh — Regenerate the W-4739 Expressiveness Census tables and
# verify all 9 ported programs + second-porter replication from committed files.
#
# Usage:
#   tools/census.sh [--fast] [--hyb-bin PATH]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# Ensure pinned Go & Rust toolchains are preferred if present on host
for p in /home/ubuntu/.local/toolchains/go/bin /home/z/tools/go/bin /home/ubuntu/.cargo/bin /home/z/.cargo/bin; do
    if [ -d "$p" ]; then
        PATH="$p:$PATH"
    fi
done
export PATH
export HYB_RUNTIME_DIR="${HYB_RUNTIME_DIR:-$ROOT/runtime}"

exec python3 "$ROOT/tools/census_generate.py" "$@"
