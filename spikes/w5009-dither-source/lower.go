package main

import (
	"bytes"
	"flag"
	"fmt"
	"go/ast"
	"go/format"
	"go/parser"
	"go/token"
	"os"
	"strconv"
	"strings"
)

// Only this complete standalone program shape is eligible. Normalize the
// divisor to one and remove the outgoing writes before comparing parsed trees
// in canonical Go notation. Any additional effect or declaration fails closed.
const frame = `package main
func Serial(src []byte, width, height int) []byte {
	const divisor = 1
	out := make([]byte, len(src))
	stride := width + 2
	sum := make([]int32, (height+1)*stride)
	for y := 0; y < height; y++ {
		for x := 0; x < width; x++ {
			i := y*width+x
			p := y*stride+x+1
			v := max(int32(0), min(int32(65535), int32(src[i])*257+sum[p]/divisor))
			q := byte(0)
			if v >= 32768 { q = 1 }
			out[i] = q
			e := v - int32(q)*65535
		}
	}
	return out
}`

type offset struct{ x, y int }
type edge struct {
	offset
	weight int
}
type certificate struct{ skew, columns int }

func form(n any) string {
	var b bytes.Buffer
	if err := format.Node(&b, token.NewFileSet(), n); err != nil {
		panic(err) // callers pass only parsed Go nodes
	}
	return b.String()
}

func natural(expr ast.Expr, maximum int) (int, bool) {
	lit, ok := expr.(*ast.BasicLit)
	if !ok || lit.Kind != token.INT {
		return 0, false
	}
	n, err := strconv.ParseUint(lit.Value, 0, 16)
	return int(n), err == nil && n > 0 && n <= uint64(maximum)
}

func readEdge(a *ast.AssignStmt) (edge, bool) {
	if a.Tok != token.ADD_ASSIGN || len(a.Lhs) != 1 || len(a.Rhs) != 1 {
		return edge{}, false
	}
	cell, ok := a.Lhs[0].(*ast.IndexExpr)
	mul, product := a.Rhs[0].(*ast.BinaryExpr)
	if !ok || form(cell.X) != "sum" || !product || mul.Op != token.MUL || form(mul.Y) != "e" {
		return edge{}, false
	}
	// In the padded serial array p is the current pixel; stride is one row.
	addresses := map[string]offset{
		"p + 1": {1, 0}, "p + stride - 1": {-1, 1},
		"p + stride": {0, 1}, "p + stride + 1": {1, 1},
	}
	d, supported := addresses[form(cell.Index)]
	w, bounded := natural(mul.X, 32)
	return edge{d, w}, supported && bounded
}

func extract(src []byte) ([]edge, int, error) {
	unsupported := fmt.Errorf("unsupported serial loop, use the original source")
	fset := token.NewFileSet()
	file, err := parser.ParseFile(fset, "serial.go", src, parser.SkipObjectResolution|parser.ParseComments)
	if err != nil {
		return nil, 0, err
	}
	for _, group := range file.Comments {
		for _, c := range group.List {
			body := strings.TrimSpace(strings.TrimPrefix(c.Text, "//"))
			if strings.HasPrefix(body, "go:") || strings.HasPrefix(body, "+build") {
				return nil, 0, unsupported
			}
		}
	}
	// Parse without comments so documentation cannot influence recognition.
	file, err = parser.ParseFile(token.NewFileSet(), "serial.go", src, parser.SkipObjectResolution)
	if err != nil || len(file.Decls) != 1 {
		return nil, 0, unsupported
	}
	fn, ok := file.Decls[0].(*ast.FuncDecl)
	if !ok || fn.Body == nil || len(fn.Body.List) != 6 {
		return nil, 0, unsupported
	}
	decl, ok := fn.Body.List[0].(*ast.DeclStmt)
	outer, loop := fn.Body.List[4].(*ast.ForStmt)
	if !ok || !loop || len(outer.Body.List) != 1 {
		return nil, 0, unsupported
	}
	group, ok := decl.Decl.(*ast.GenDecl)
	inner, loop := outer.Body.List[0].(*ast.ForStmt)
	if !ok || group.Tok != token.CONST || len(group.Specs) != 1 || !loop {
		return nil, 0, unsupported
	}
	spec, ok := group.Specs[0].(*ast.ValueSpec)
	if !ok || len(spec.Values) != 1 {
		return nil, 0, unsupported
	}
	divisor, ok := natural(spec.Values[0], 256)
	if !ok {
		return nil, 0, unsupported
	}
	spec.Values[0] = &ast.BasicLit{Kind: token.INT, Value: "1"}

	// Seven fixed statements compute and publish the residual. The entire
	// remaining suffix must consist of distinct supported weighted scatters.
	const prelude = 7
	if len(inner.Body.List) <= prelude || len(inner.Body.List) > prelude+4 {
		return nil, 0, unsupported
	}
	var edges []edge
	seen := make(map[offset]bool)
	for _, stmt := range inner.Body.List[prelude:] {
		assign, ok := stmt.(*ast.AssignStmt)
		if !ok {
			return nil, 0, unsupported
		}
		e, ok := readEdge(assign)
		if !ok || seen[e.offset] {
			return nil, 0, unsupported
		}
		seen[e.offset] = true
		edges = append(edges, e)
	}
	inner.Body.List = inner.Body.List[:prelude]
	want, err := parser.ParseFile(token.NewFileSet(), "frame.go", frame, parser.SkipObjectResolution)
	if err != nil {
		panic(err)
	}
	if form(file) != form(want) {
		return nil, 0, unsupported
	}
	return edges, divisor, nil
}

// Choose the smallest nonnegative skew that never moves an edge left in
// (u,y). A nonnegative step crosses at most ceil(step/tile size) boundaries.
func infer(edges []edge) certificate {
	c := certificate{columns: 1}
	for _, e := range edges {
		if e.x < 0 {
			c.skew = 1
		}
	}
	for _, e := range edges {
		du := e.x + c.skew*e.y
		lag := (du+tileWidth-1)/tileWidth + (e.y+tileHeight-1)/tileHeight
		c.columns = max(c.columns, lag+1)
	}
	return c
}

// Check a claimed schedule by enumerating tile residues, independently of
// the bound in infer. Strictly earlier consumers than the next aliasing
// writer are required even when both would run in different tiles.
func verify(edges []edge, c certificate) error {
	if c.skew < 0 || c.skew > 2 || c.columns < 1 || c.columns > 3 {
		return fmt.Errorf("certificate outside the spike's search space")
	}
	for _, e := range edges {
		for y := 0; y < tileHeight; y++ {
			for u := 0; u < tileWidth; u++ {
				// Start one tile to the right; integer division now gives
				// the mathematical floor even for the one-pixel left step.
				dc := (tileWidth+u+e.x+c.skew*e.y)/tileWidth - 1
				db := (y + e.y) / tileHeight
				lag := dc + db
				sameTileLater := dc == 0 && db == 0 && (e.y > 0 || e.y == 0 && e.x > 0)
				if lag < 0 || lag >= c.columns || lag == 0 && !sameTileLater {
					return fmt.Errorf("edge (%d,%d), tile residue (%d,%d), phase lag %d", e.x, e.y, u, y, lag)
				}
			}
		}
	}
	return nil
}

func coordinate(axis string, delta int) string {
	if delta == 0 {
		return axis
	}
	return fmt.Sprintf("%s%+d", axis, delta)
}

func compile(src []byte) ([]byte, error) {
	edges, divisor, err := extract(src)
	if err != nil {
		return nil, err
	}
	c := infer(edges)
	if err := verify(edges, c); err != nil {
		return nil, err
	}
	var terms []string
	for _, e := range edges {
		terms = append(terms, fmt.Sprintf("%d*s.at(%s,%s)", e.weight, coordinate("x", -e.x), coordinate("y", -e.y)))
	}
	return format.Source([]byte(fmt.Sprintf(`// Code generated by go generate. DO NOT EDIT.
package main
func Parallel(src []byte, width, height, workers int) []byte {
	return drawTiles(src, width, height, workers, %d, %d, %d, func(s *scratch, x,y int) int32 {
		return %s
	})
}
`, c.skew, c.columns, divisor, strings.Join(terms, "+"))))
}

func main() {
	in := flag.String("in", "serial.go", "standalone serial source")
	out := flag.String("out", "parallel_gen.go", "generated Go file")
	flag.Parse()
	src, err := os.ReadFile(*in)
	if err == nil {
		var result []byte
		result, err = compile(src)
		if err == nil {
			err = os.WriteFile(*out, result, 0644)
		}
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
