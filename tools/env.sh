#!/usr/bin/env bash
# tools/env.sh — pinned environment for every session (source me).
# Per SPEC.md §2: pin Go and Rust; do not float. Record changes in PLAN.md Decision Log.

export GO_TARBALL_ROOT="/home/opc/tools/go"
export RUSTUP_HOME="/home/opc/.rustup"
export CARGO_HOME="/home/opc/.cargo"

export PATH="/home/opc/tools/go/bin:/home/opc/.cargo/bin:$PATH"

# Pinned toolchains (verified 2026-10-11, sandbox: 2 CPU / 4 GB RAM / 9.9 GB disk)
export PINNED_GO="go1.27.4"        # installed at /home/opc/tools/go
export PINNED_RUST="1.99.0"        # via rustup, stable 2026-09-28

# Resource-governor defaults (SPEC.md §2): at most -j2 everywhere
export CARGO_BUILD_JOBS=2
export GOFLAGS="-p=2"
export MAKEFLAGS="-j2"
export CARGO_TARGET_DIR="/home/opc/go-hybrid-target"   # one shared target dir
export CARGO_PROFILE_DEV_DEBUG=0
export RUSTFLAGS="-C link-arg=-Wl,--no-keep-memory"  # kinder linking on 4 GB RAM

# Kaggle CLI (venv) — token at ~/.kaggle/access_token (KGAT_..., chmod 600)
export KAGGLE_CLI="/home/opc/.venv/bin/kaggle"

# Heavy-job lock (SPEC.md §2 Resource Governor): wrap builds/tests/benchmarks with
#   flock /tmp/heavy.lock nice -n10 timeout <secs> <command>
export HEAVY_LOCK="/tmp/heavy.lock"

# Verify pins quickly: `source tools/env.sh && tools/env.sh --check`
check() {
  go version 2>/dev/null | rg -q "$PINNED_GO" || echo "WARN: go != $PINNED_GO"
  rustc --version 2>/dev/null | rg -q "$PINNED_RUST" || echo "WARN: rustc != $PINNED_RUST"
  df -h / | tail -1
  free -m | head -2
}

# ==== inline check when invoked directly ====
if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  echo "Go:      $(go version 2>/dev/null || echo MISSING)"
  echo "Rust:    $(rustc --version 2>/dev/null || echo MISSING)"
  echo "Cargo:   $(cargo --version 2>/dev/null || echo MISSING)"
  echo "Kaggle:  $($KAGGLE_CLI --version 2>/dev/null || echo MISSING)"
  echo "Cores:   $(nproc)   Disk: $(df -h / | tail -1 | awk '{print $4}') free"
fi
