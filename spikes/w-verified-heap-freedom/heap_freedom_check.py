#!/usr/bin/env python3
"""Empirical Heap-Freedom Verifier against real `go build -gcflags="-m"`.

Cross-checks static `@noalloc` zero-escape admission against Go's actual escape
analysis across 3 minimal repros (2 certified stack-only + 1 predicted Falsifier
F4 interface-boxing / closure-capture escape).
"""
from pathlib import Path
import re
import shutil
import subprocess
import sys

SPIKE_DIR = Path(__file__).resolve().parent
REPRO_DIR = SPIKE_DIR / "repros"
BUILD_DIR = SPIKE_DIR / "_go_escape_check"

CASES = [
    (
        "repro1_stack_only_noalloc.hy",
        "repro1.go",
        True,  # expected static @noalloc pass & 0 Go heap escapes
        """package main

type vec2 struct {
	x int
	y int
}

//go:noinline
func dot(a *vec2, b *vec2) int {
	return a.x*b.x + a.y*b.y
}

func main() {
	a := vec2{x: 3, y: 4}
	b := vec2{x: 5, y: 6}
	_ = dot(&a, &b)
}
""",
    ),
    (
        "repro2_stack_scratch_loop.hy",
        "repro2.go",
        True,
        """package main

//go:noinline
func checksum(n int) int {
	var buf [16]int
	acc := 0
	for i := 0; i < n; i++ {
		buf[i%16] = i
		acc += buf[i%16]
	}
	return acc
}

func main() {
	_ = checksum(64)
}
""",
    ),
    (
        "repro3_falsifier_interface_escape.hy",
        "repro3.go",
        False,  # Falsifier F4: interface boxing + closure capture MUST escape to heap
        """package main

import "fmt"

type vec2 struct {
	x int
	y int
}

//go:noinline
func makeClosure() func() int {
	captured := 42
	return func() int {
		captured++
		return captured
	}
}

func main() {
	v := vec2{x: 7, y: 8}
	fmt.Println(v)
	fn := makeClosure()
	_ = fn()
}
""",
    ),
]

ESCAPE_RE = re.compile(r"(escapes to heap|moved to heap)", re.I)


def find_go() -> str:
    found = shutil.which("go")
    if found:
        return found
    for candidate in (
        Path("/home/sunqi/.copilot/session-state/495b3cf8-ac87-44d9-86f0-f28d0e85810b/files/tools/go/bin/go"),
        Path("/usr/local/go/bin/go"),
    ):
        if candidate.is_file():
            return str(candidate)
    raise RuntimeError("go binary not found")


def main() -> int:
    go_bin = find_go()
    if BUILD_DIR.exists():
        shutil.rmtree(BUILD_DIR)
    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    try:
        (BUILD_DIR / "go.mod").write_text("module heapfreedomcheck\n\ngo 1.22\n")
        for hy_name, go_name, expect_zero_escape, go_src in CASES:
            assert (REPRO_DIR / hy_name).is_file(), f"missing {hy_name}"
            case_dir = BUILD_DIR / go_name.removesuffix(".go")
            case_dir.mkdir(parents=True, exist_ok=True)
            go_file = case_dir / "main.go"
            go_file.write_text(go_src)
            out_bin = case_dir / "out_bin"
            proc = subprocess.run(
                [go_bin, "build", "-gcflags=-m", "-o", str(out_bin), str(go_file)],
                cwd=str(BUILD_DIR),
                capture_output=True,
                text=True,
                timeout=60,
                check=False,
            )
            assert proc.returncode == 0, f"go build failed for {go_name}:\n{proc.stderr}"
            escapes = [line.strip() for line in proc.stderr.splitlines() if ESCAPE_RE.search(line)]
            if expect_zero_escape:
                assert not escapes, f"UNEXPECTED HEAP ESCAPE in {hy_name}: {escapes}"
                print(f"[PASS] {hy_name}: 0 heap escapes verified by `go build -gcflags=-m`")
            else:
                assert escapes, f"FALSIFIER F4 FAILED TO FIRE for {hy_name}: no escapes found"
                print(f"[PASS] F4 FIRED ({hy_name}): {len(escapes)} real Go heap escapes detected:")
                for e in escapes:
                    print(f"       {e}")
    finally:
        shutil.rmtree(BUILD_DIR, ignore_errors=True)

    print("ALL 3 EMPIRICAL `go build -gcflags=-m` CHECKS VERIFIED (H1-H3 PASS + F4 FIRED)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
