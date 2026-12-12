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
set -eo pipefail
cd "$(dirname "$0")"
REPO=$(cd ../.. && pwd)
export PATH="$REPO/../tools/go/bin:$HOME/.cargo/bin:$PATH"
HYB=${HYB:-$REPO/compiler/target/release/hyb}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

run_workloads() {
  echo "== Go twin =="
  mkdir -p "$WORK/gowl/wl"
  printf 'module hybrid.program\n\ngo 1.26\n' > "$WORK/gowl/go.mod"
  cp -r "$REPO/runtime/go/"* "$WORK/gowl/"
  cp go/main.go "$WORK/gowl/main.go"
  (cd "$WORK/gowl" && go build -o "$WORK/wl-go" . && "$WORK/wl-go")

  echo "== Rust twin =="
  (cd rust && cargo build --release --quiet && ./target/release/workloads)

  echo "== Hybrid twins (hyb check + build; the checker runs) =="
  "$HYB" check hy/load.hy
  "$HYB" check hy/alloc.hy
  # Keep builds outside an && list so a failed build stops the run.
  "$HYB" build hy/load.hy -o "$WORK/wl-hy-load" >/dev/null
  "$WORK/wl-hy-load"
  "$HYB" build hy/alloc.hy -o "$WORK/wl-hy-alloc" >/dev/null
  "$WORK/wl-hy-alloc"
}

if [ -z "${1:-}" ]; then
  run_workloads
  exit
fi

# Preserve console output and only replace the CSV after a complete run
# produces one metric row per language/workload pair.
run_workloads | tee "$WORK/metrics.log"
awk '
  BEGIN { OFS = ","; print "lang,workload,p50_ns,p99_ns,mean_ns,n" }
  $0 == "== Go twin ==" { lang = "go"; next }
  $0 == "== Rust twin ==" { lang = "rust"; next }
  $0 == "== Hybrid twins (hyb check + build; the checker runs) ==" {
    lang = "hybrid"; next
  }
  lang && $1 ~ /^(load|alloc)$/ && NF == 5 &&
      $2 ~ /^p50=[0-9]+ns$/ && $3 ~ /^p99=[0-9]+ns$/ &&
      $4 ~ /^mean=[0-9]+([.][0-9]+)?([eE][+-]?[0-9]+)?ns$/ &&
      $5 ~ /^n=[0-9]+$/ {
    seen[lang, $1]++
    print lang, $1, substr($2, 5, length($2) - 6),
        substr($3, 5, length($3) - 6), substr($4, 6, length($4) - 7), substr($5, 3)
  }
  END {
    split("go rust hybrid", langs)
    split("load alloc", workloads)
    for (i = 1; i <= 3; i++)
      for (j = 1; j <= 2; j++) {
        count = seen[langs[i], workloads[j]] + 0
        if (count != 1) {
          printf "expected one metric row for %s/%s; found %d\n",
              langs[i], workloads[j], count > "/dev/stderr"
          failed = 1
        }
      }
    if (failed) exit 1
  }
' "$WORK/metrics.log" > "$WORK/metrics.csv"
cat "$WORK/metrics.csv" > "$1"
