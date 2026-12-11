#!/usr/bin/env bash
# Spike 5 build + run (sandbox tier; also run verbatim by jobs/004 on the worker).
# Usage: bash spikes/spike5-errors/work/run.sh
# No pipes into `head` on live producers (SIGPIPE lesson from Spike 3's run.sh).
set -euo pipefail
cd "$(dirname "$0")"
WORK_DIR="$(pwd)"

# 1. Rust staticlib
(cd rust && cargo build --release -j2)
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  case "$CARGO_TARGET_DIR" in
    /*) LIBDIR="$CARGO_TARGET_DIR/release" ;;
    *)  LIBDIR="$WORK_DIR/rust/$CARGO_TARGET_DIR/release" ;;
  esac
  mkdir -p rust/target
  LIBDIR_ABS="$(realpath -m "$LIBDIR")"
  if [ "$LIBDIR_ABS" != "$(realpath -m "$WORK_DIR/rust/target/release")" ]; then
    ln -sfn "$LIBDIR_ABS" rust/target/release
  fi
fi
ls -la rust/target/release/libhyerr.a

cd go

# 2. gofmt + vet gates
gofmt -l . | tee ../fmt.out
test ! -s ../fmt.out
go vet ./... 2>&1 | tee ../vet.out
test ! -s ../vet.out

# 3. correctness probes (safe set, WITH race detector; panic probe spawns a child)
echo "=== safe probes (race) ==="
go test ./spike5/ -race -count=1 -v > ../probe.out 2>&1 || { cat ../probe.out; echo "PROBES FAILED"; exit 1; }
grep -E "^(--- (PASS|FAIL|SKIP)|ok|FAIL)" ../probe.out || true

# 4. benchmarks (count=10, both packages)
echo "=== benchmarks (count=10) ==="
go test ./hybridge/ -run '^$' -bench . -benchmem -count=10 > ../bench.sandbox.out 2>&1 || { cat ../bench.sandbox.out; exit 1; }
go test ./spike5/ -run '^$' -bench . -benchmem -count=10 >> ../bench.sandbox.out 2>&1 || { cat ../bench.sandbox.out; exit 1; }
grep -E "^Benchmark" ../bench.sandbox.out | head -40

python3 ../analyze.py ../bench.sandbox.out
echo "done: bench.sandbox.out, probe.out, fmt.out, vet.out"
