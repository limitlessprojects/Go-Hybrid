package main

import (
	"bytes"
	"fmt"
	"image"
	"image/color"
	"image/draw"
	"math/rand"
	"os"
	"os/exec"
	"path/filepath"
	"runtime/debug"
	"strings"
	"testing"
)

func read(t *testing.T, path string) []byte {
	t.Helper()
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func standard(src []byte, w, h int) []byte {
	gray := image.NewGray(image.Rect(0, 0, w, h))
	copy(gray.Pix, src)
	dst := image.NewPaletted(gray.Rect, color.Palette{color.Black, color.White})
	draw.FloydSteinberg.Draw(dst, dst.Rect, gray, gray.Rect.Min)
	return dst.Pix
}

func checkImage(t *testing.T, src []byte, w, h int, workers ...int) {
	t.Helper()
	want := standard(src, w, h)
	if !bytes.Equal(Serial(src, w, h), want) {
		t.Fatalf("serial differs from image/draw at %dx%d", w, h)
	}
	for _, n := range workers {
		if !bytes.Equal(Parallel(src, w, h, n), want) {
			t.Fatalf("generated code differs from image/draw at %dx%d with %d workers", w, h, n)
		}
	}
}

func TestOracle(t *testing.T) {
	levels := [...]byte{24, 128, 232}
	for _, w := range []int{2, 3} {
		for n := 0; n < 729; n++ {
			src := make([]byte, 6)
			digits := n
			for i := range src {
				src[i] = levels[digits%3]
				digits /= 3
			}
			checkImage(t, src, w, 6/w, 1)
		}
	}
	rng := rand.New(rand.NewSource(5009))
	shapes := []image.Point{
		{0, 0}, {0, 8}, {17, 0}, {1, 67}, {773, 1}, {2, 257}, {63, 7}, {64, 8}, {65, 9},
		{127, 16}, {128, 17}, {191, 23}, {192, 24}, {193, 25}, {385, 65}, {601, 89},
	}
	for _, size := range shapes {
		for pass := 0; pass < 3; pass++ {
			src := make([]byte, size.X*size.Y)
			if _, err := rng.Read(src); err != nil {
				t.Fatal(err)
			}
			if pass == 1 {
				for i := range src {
					src[i] = 126 + src[i]%4
				}
			}
			if pass == 2 {
				for i := range src {
					src[i] = byte(i*47 + (i/max(1, size.X))*17)
				}
			}
			checkImage(t, src, size.X, size.Y, 1, 2, 4, 8)
		}
	}
}

func TestCertificateAndGeneratedFile(t *testing.T) {
	src := read(t, "serial.go")
	edges, divisor, err := extract(src)
	if err != nil {
		t.Fatal(err)
	}
	want := []edge{{offset{1, 0}, 7}, {offset{-1, 1}, 3}, {offset{0, 1}, 5}, {offset{1, 1}, 1}}
	if len(edges) != len(want) || divisor != 16 {
		t.Fatalf("extracted %v / %d", edges, divisor)
	}
	for i := range want {
		if edges[i] != want[i] {
			t.Fatalf("edge %d is %v, want %v", i, edges[i], want[i])
		}
	}
	if got := infer(edges); got != (certificate{1, 3}) {
		t.Fatalf("inferred %+v", got)
	}
	for _, tc := range []struct {
		c     certificate
		valid bool
	}{
		{certificate{1, 3}, true}, {certificate{2, 3}, true}, {certificate{0, 3}, false},
		{certificate{1, 2}, false}, {certificate{2, 2}, false},
	} {
		if err := verify(edges, tc.c); (err == nil) != tc.valid {
			t.Fatalf("certificate %+v: %v", tc.c, err)
		}
	}
	got, err := compile(src)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, read(t, "parallel_gen.go")) {
		t.Fatal("run go generate to refresh parallel_gen.go")
	}
}

func replaceOnce(t *testing.T, src, old, replacement string) string {
	t.Helper()
	if strings.Count(src, old) != 1 {
		t.Fatalf("expected one occurrence of %q", old)
	}
	return strings.Replace(src, old, replacement, 1)
}

func TestRejectChangesOutsideSubset(t *testing.T) {
	src := string(read(t, "serial.go"))
	for _, tc := range []struct{ name, old, new string }{
		{"rounding", "sum[p]/divisor", "(sum[p]+8)/divisor"},
		{"per-edge rounding", "7 * e", "7 * (e / divisor)"},
		{"past write", "sum[p+1]", "sum[p-1]"},
		{"duplicate", "sum[p+stride-1]", "sum[p+stride+1]"},
		{"off-image write", "sum[p+stride-1]", "sum[p+stride-2]"},
		{"extra effect", "out[i] = q", "out[i] = q; println(q)"},
		{"different control", "x++", "x += 2"},
		{"aliased output", "make([]byte, len(src))", "src"},
		{"division by zero", "divisor = 16", "divisor = 0"},
		{"overflowing weight", "7 * e", "100000 * e"},
		{"shadowed builtin", "package main", "package main\nfunc min(a,b int32) int32 { return a }"},
		{"build constraint", "package main", "//go:build never\n\npackage main"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if code, err := compile([]byte(replaceOnce(t, src, tc.old, tc.new))); err == nil || len(code) != 0 {
				t.Fatal("unsupported source emitted code")
			}
		})
	}
}

// Compile three edited sources and their generated counterparts in an isolated
// Go package. Each pair must agree AND diverge from unmodified Serial.
func TestRunChangedSources(t *testing.T) {
	dir := t.TempDir()
	write := func(name string, data []byte) {
		if err := os.WriteFile(filepath.Join(dir, name), data, 0644); err != nil {
			t.Fatal(err)
		}
	}
	write("go.mod", read(t, "go.mod"))
	write("runtime.go", read(t, "runtime.go"))
	original := string(read(t, "serial.go"))
	write("original.go", []byte(original))
	noDiagonal := replaceOnce(t, original, "sum[p+stride-1] += 3 * e", "")
	var pairs []string
	for _, tc := range []struct {
		name, source string
		schedule     certificate
	}{
		{"Weight", replaceOnce(t, original, "7 * e", "13 * e"), certificate{1, 3}},
		{"Divisor", replaceOnce(t, original, "divisor = 16", "divisor = 8"), certificate{1, 3}},
		{"EastOnly", replaceOnce(t, replaceOnce(t, noDiagonal, "sum[p+stride] += 5 * e", ""), "sum[p+stride+1] += 1 * e", ""), certificate{0, 2}},
	} {
		edges, _, err := extract([]byte(tc.source))
		if err != nil {
			t.Fatal(err)
		}
		if c := infer(edges); c != tc.schedule {
			t.Fatalf("%s schedule = %+v", tc.name, c)
		}
		code, err := compile([]byte(tc.source))
		if err != nil {
			t.Fatal(err)
		}
		write("serial"+tc.name+".go", []byte(replaceOnce(t, tc.source, "func Serial(", "func Serial"+tc.name+"(")))
		write("parallel"+tc.name+".go", []byte(replaceOnce(t, string(code), "func Parallel(", "func Parallel"+tc.name+"(")))
		pairs = append(pairs, fmt.Sprintf("{%q,Serial%s,Parallel%s}", tc.name, tc.name, tc.name))
	}
	write("variants_test.go", []byte(fmt.Sprintf(`package main
import ("bytes"; "math/rand"; "testing")
func TestVariants(t *testing.T) {
	const w,h=515,49
	src:=make([]byte,w*h)
	rand.New(rand.NewSource(19)).Read(src)
	base:=Serial(src,w,h)
	for _,v:=range []struct{name string; serial func([]byte,int,int)[]byte; parallel func([]byte,int,int,int)[]byte}{%s} {
		want:=v.serial(src,w,h)
		if bytes.Equal(want,base){ t.Fatal(v.name,"unchanged oracle") }
		for _,n:=range []int{1,2,4,8}{
			if !bytes.Equal(v.parallel(src,w,h,n),want){t.Fatal(v.name,"mismatch at worker count",n)}
		}
	}
}`, strings.Join(pairs, ","))))
	args := []string{"test", "-count=1"}
	if info, ok := debug.ReadBuildInfo(); ok {
		for _, s := range info.Settings {
			if s.Key == "-race" && s.Value == "true" {
				args = append(args, "-race")
			}
		}
	}
	cmd := exec.Command("go", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "GOWORK=off")
	if log, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("compiled variants: %v\n%s", err, log)
	}
}
