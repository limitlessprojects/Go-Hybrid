#!/usr/bin/env bash
# run.sh — build + run the three-language workload triplet (PLAN row 18).
# Shapes are shared BY CONSTRUCTION (they are emitted by shape.py); this
# script just builds each twin its own way and prints the three result
# lines so the numbers land side by side:
#
#   Go    : the runtime module pattern (hybench histogram, no cgo needed
#           for the workloads themselves — the module just carries it)
#   Rust  : cargo build --release (std only, no deps)
#   Hybrid: hyb check + hyb build (the checker runs on every workload)
#
# Usage: benchmarks/workloads/run.sh [out.csv]
set -euo pipefail
CALLER_PWD="$PWD"
OUT_CSV="${1:-}"
if [ -n "$OUT_CSV" ]; then
  case "$OUT_CSV" in
    /*) ;;
    *) OUT_CSV="$CALLER_PWD/$OUT_CSV" ;;
  esac
fi

cd "$(dirname "$0")"
REPO=$(cd ../.. && pwd)
export PATH="$REPO/../tools/go/bin:$HOME/.cargo/bin:$PATH"
HYB=${HYB:-$REPO/compiler/target/release/hyb}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

record_csv_rows() {
  local lang="$1"
  local logfile="$2"
  local csv_rows="$3"
  awk -v lang="$lang" '
    /^(alloc|load) p50=[0-9]+ns p99=[0-9]+ns mean=[0-9.]+ns n=[0-9]+$/ {
      wl = $1
      p50 = $2; sub(/^p50=/, "", p50); sub(/ns$/, "", p50)
      p99 = $3; sub(/^p99=/, "", p99); sub(/ns$/, "", p99)
      mean = $4; sub(/^mean=/, "", mean); sub(/ns$/, "", mean)
      n = $5; sub(/^n=/, "", n)
      printf "%s,%s,%s,%s,%s,%s\n", lang, wl, p50, p99, mean, n
    }
  ' "$logfile" >> "$csv_rows"
}

CSV_ROWS="$WORK/rows.csv"
: > "$CSV_ROWS"

echo "== Go twin =="
mkdir -p "$WORK/gowl/wl"
printf 'module hybrid.program\n\ngo 1.26\n' > "$WORK/gowl/go.mod"
cp -r "$REPO/runtime/go/"* "$WORK/gowl/"
cp go/main.go "$WORK/gowl/main.go"
(cd "$WORK/gowl" && go build -o "$WORK/wl-go" .)
"$WORK/wl-go" | tee "$WORK/go.out"
record_csv_rows go "$WORK/go.out" "$CSV_ROWS"

echo "== Rust twin =="
(cd rust && cargo build --release --quiet)
./rust/target/release/workloads | tee "$WORK/rust.out"
record_csv_rows rust "$WORK/rust.out" "$CSV_ROWS"

echo "== Hybrid twins (hyb check + build; the checker runs) =="
"$HYB" check hy/load.hy
"$HYB" check hy/alloc.hy
# Keep builds outside an && list: errexit ignores a failed left-hand command
# in that list, which otherwise lets a failed build produce a green run.
"$HYB" build hy/load.hy -o "$WORK/wl-hy-load" >/dev/null
"$WORK/wl-hy-load" | tee "$WORK/hy-load.out"
record_csv_rows hybrid "$WORK/hy-load.out" "$CSV_ROWS"
"$HYB" build hy/alloc.hy -o "$WORK/wl-hy-alloc" >/dev/null
"$WORK/wl-hy-alloc" | tee "$WORK/hy-alloc.out"
record_csv_rows hybrid "$WORK/hy-alloc.out" "$CSV_ROWS"

if [ -n "$OUT_CSV" ]; then
  {
    echo "lang,workload,p50_ns,p99_ns,mean_ns,n"
    cat "$CSV_ROWS"
  } > "$OUT_CSV"
fi
