package hyverify

import (
	"fmt"
	"go/ast"
	"go/constant"
	"go/importer"
	"go/parser"
	"go/token"
	"go/types"
	"math"
	"strings"
)

// Finding is a post-emit soundness diagnostic produced directly from Go's
// canonical type-checker (go/types + go/constant) and fixed-point CFG walk.
type Finding struct {
	Code    string
	Line    int
	Message string
}

// Verifier reuses Go's default importer so repeated warm runs avoid reparsing
// stdlib export data (H3 latency measurement).
type Verifier struct {
	Importer      types.Importer
	StrictDynamic bool
}

func NewVerifier() *Verifier {
	return &Verifier{Importer: importer.Default()}
}

func (v *Verifier) VerifySource(filename, src string) ([]Finding, error) {
	fset := token.NewFileSet()
	file, err := parser.ParseFile(fset, filename, src, parser.ParseComments)
	if err != nil {
		return nil, err
	}

	managedLines := collectManagedLines(fset, file)

	info := &types.Info{
		Types:      make(map[ast.Expr]types.TypeAndValue),
		Defs:       make(map[*ast.Ident]types.Object),
		Uses:       make(map[*ast.Ident]types.Object),
		Selections: make(map[*ast.SelectorExpr]*types.Selection),
	}
	conf := types.Config{Importer: v.Importer}
	pkg, err := conf.Check("main", fset, []*ast.File{file}, info)
	if err != nil {
		return nil, err
	}

	var findings []Finding
	for _, decl := range file.Decls {
		fn, ok := decl.(*ast.FuncDecl)
		if !ok || fn.Body == nil {
			continue
		}
		findings = append(findings, v.checkFunc(fset, pkg, info, fn.Body, managedLines)...)
	}
	return findings, nil
}

func collectManagedLines(fset *token.FileSet, file *ast.File) map[int]bool {
	m := make(map[int]bool)
	for _, cg := range file.Comments {
		for _, c := range cg.List {
			if strings.Contains(c.Text, "hy:managed") {
				line := fset.Position(c.Pos()).Line
				m[line] = true
				m[line+1] = true
			}
		}
	}
	return m
}

// constKey canonicalizes ANY compile-time Go constant expression via go/constant:
// 1, 0x1, 0b1, 0o1, 01, 1+0, 'a' (97), 1.0, 1.00, 1e0, 0x1p0, -0.0 all map
// to identical canonical keys with zero syntactic special-casing.
func constKey(info *types.Info, e ast.Expr) (string, bool) {
	e = unparen(e)
	tv, ok := info.Types[e]
	if !ok || tv.Value == nil {
		return "", false
	}
	switch tv.Value.Kind() {
	case constant.Int, constant.Float:
		if iv := constant.ToInt(tv.Value); iv.Kind() == constant.Int {
			return "n:" + iv.ExactString(), true
		}
		f, _ := constant.Float64Val(tv.Value)
		if math.IsNaN(f) || math.IsInf(f, 0) {
			return "", false
		}
		if f == 0 {
			f = 0
		}
		return fmt.Sprintf("f:%016x", math.Float64bits(f)), true
	case constant.String:
		return "s:" + constant.StringVal(tv.Value), true
	default:
		return "", false
	}
}

func unparen(e ast.Expr) ast.Expr {
	for {
		p, ok := e.(*ast.ParenExpr)
		if !ok {
			return e
		}
		e = p.X
	}
}

func rootIdent(e ast.Expr) *ast.Ident {
	for {
		switch x := unparen(e).(type) {
		case *ast.Ident:
			return x
		case *ast.IndexExpr:
			e = x.X
		case *ast.SelectorExpr:
			e = x.X
		case *ast.StarExpr:
			e = x.X
		default:
			return nil
		}
	}
}

func varOf(info *types.Info, id *ast.Ident) *types.Var {
	if id == nil {
		return nil
	}
	if obj, ok := info.Defs[id].(*types.Var); ok {
		return obj
	}
	if obj, ok := info.Uses[id].(*types.Var); ok {
		return obj
	}
	return nil
}

// closureWritesCaptured runs a bounded fixed-point pass over any loops inside fl
// using exact types.Object identity for outer captures and closure-local aliases.
func closureWritesCaptured(info *types.Info, fl *ast.FuncLit) (string, bool) {
	isOuter := func(vr *types.Var) bool {
		if vr == nil {
			return false
		}
		p := vr.Pos()
		return p < fl.Pos() || p > fl.End()
	}

	tainted := make(map[*types.Var]string)
	localFns := make(map[*types.Var]*ast.FuncLit)

	var originOf func(e ast.Expr) (string, bool)
	originOf = func(e ast.Expr) (string, bool) {
		e = unparen(e)
		if u, ok := e.(*ast.UnaryExpr); ok && u.Op == token.AND {
			return originOf(u.X)
		}
		id := rootIdent(e)
		vr := varOf(info, id)
		if vr == nil {
			return "", false
		}
		if isOuter(vr) {
			return vr.Name(), true
		}
		if capName, ok := tainted[vr]; ok {
			return capName, true
		}
		return "", false
	}

	var walkStmts func(stmts []ast.Stmt) (string, bool)
	walkStmts = func(stmts []ast.Stmt) (string, bool) {
		for _, st := range stmts {
			switch s := st.(type) {
			case *ast.BlockStmt:
				if c, ok := walkStmts(s.List); ok {
					return c, true
				}
			case *ast.IfStmt:
				if s.Init != nil {
					if c, ok := walkStmts([]ast.Stmt{s.Init}); ok {
						return c, true
					}
				}
				if c, ok := walkStmts(s.Body.List); ok {
					return c, true
				}
				if s.Else != nil {
					if c, ok := walkStmts([]ast.Stmt{s.Else}); ok {
						return c, true
					}
				}
			case *ast.ForStmt:
				if s.Init != nil {
					if c, ok := walkStmts([]ast.Stmt{s.Init}); ok {
						return c, true
					}
				}
				for pass := 0; pass < 8; pass++ {
					beforeT := len(tainted)
					beforeF := fnMapDigest(localFns)
					if c, ok := walkStmts(s.Body.List); ok {
						return c, true
					}
					if s.Post != nil {
						if c, ok := walkStmts([]ast.Stmt{s.Post}); ok {
							return c, true
						}
					}
					if len(tainted) == beforeT && fnMapDigest(localFns) == beforeF {
						break
					}
				}
			case *ast.RangeStmt:
				for pass := 0; pass < 8; pass++ {
					beforeT := len(tainted)
					beforeF := fnMapDigest(localFns)
					if c, ok := walkStmts(s.Body.List); ok {
						return c, true
					}
					if len(tainted) == beforeT && fnMapDigest(localFns) == beforeF {
						break
					}
				}
			case *ast.AssignStmt:
				for i, lhs := range s.Lhs {
					var rhs ast.Expr
					if i < len(s.Rhs) {
						rhs = s.Rhs[i]
					}
					switch l := unparen(lhs).(type) {
					case *ast.Ident:
						vr := varOf(info, l)
						if vr == nil {
							continue
						}
						if isOuter(vr) {
							return vr.Name(), true
						}
						if rhs != nil {
							if lit, ok := unparen(rhs).(*ast.FuncLit); ok {
								localFns[vr] = lit
							}
							if capName, ok := originOf(rhs); ok {
								tainted[vr] = capName
							}
						}
					default:
						if capName, ok := originOf(lhs); ok {
							return capName, true
						}
					}
				}
			case *ast.IncDecStmt:
				if capName, ok := originOf(s.X); ok {
					return capName, true
				}
			case *ast.ExprStmt:
				if call, ok := unparen(s.X).(*ast.CallExpr); ok {
					if id, ok := unparen(call.Fun).(*ast.Ident); ok {
						if fnLit, ok := localFns[varOf(info, id)]; ok {
							if capName, hit := closureWritesCaptured(info, fnLit); hit {
								return capName, true
							}
						}
					}
				}
			}
		}
		return "", false
	}

	return walkStmts(fl.Body.List)
}

func fnMapDigest(m map[*types.Var]*ast.FuncLit) token.Pos {
	var sum token.Pos
	for _, fl := range m {
		sum += fl.Pos()
	}
	return sum
}

func (v *Verifier) checkFunc(fset *token.FileSet, pkg *types.Package, info *types.Info, body *ast.BlockStmt, managed map[int]bool) []Finding {
	// varClo[v][key] = capturedVarName ("" for scalar closure binding, "*" for wildcard)
	varClo := make(map[*types.Var]map[string]string)
	// varForeign[v][key] = true if entry holds a foreign package func
	varForeign := make(map[*types.Var]map[string]bool)
	// liveSlotLoans[mapVar][canonicalKey] = line (demonstrates canonical O8 key collision)
	liveSlotLoans := make(map[*types.Var]map[string]int)

	setClo := func(vr *types.Var, key, capName string) {
		if vr == nil {
			return
		}
		if varClo[vr] == nil {
			varClo[vr] = make(map[string]string)
		}
		varClo[vr][key] = capName
	}
	setForeign := func(vr *types.Var, key string) {
		if vr == nil {
			return
		}
		if varForeign[vr] == nil {
			varForeign[vr] = make(map[string]bool)
		}
		varForeign[vr][key] = true
	}

	isForeignFuncExpr := func(e ast.Expr) (bool, bool) {
		e = unparen(e)
		switch x := e.(type) {
		case *ast.SelectorExpr:
			if fn, ok := info.Uses[x.Sel].(*types.Func); ok && fn.Pkg() != nil && fn.Pkg() != pkg {
				return true, false
			}
		case *ast.Ident:
			vr := varOf(info, x)
			if vr != nil && varForeign[vr][""] {
				return true, false
			}
			if vr != nil {
				if _, isIface := vr.Type().Underlying().(*types.Interface); isIface {
					return false, true
				}
			}
		case *ast.IndexExpr:
			if vr := varOf(info, rootIdent(x.X)); vr != nil {
				if m := varForeign[vr]; m != nil {
					if k, ok := constKey(info, x.Index); ok {
						return m[k] || m["*"], false
					}
					return len(m) > 0, false
				}
			}
		case *ast.TypeAssertExpr:
			return false, true
		}
		return false, false
	}

	argMutatingCapture := func(e ast.Expr) (string, bool) {
		e = unparen(e)
		switch x := e.(type) {
		case *ast.FuncLit:
			return closureWritesCaptured(info, x)
		case *ast.Ident:
			vr := varOf(info, x)
			if vr != nil && varClo[vr] != nil {
				if c, ok := varClo[vr][""]; ok {
					return c, true
				}
			}
		case *ast.IndexExpr:
			if vr := varOf(info, rootIdent(x.X)); vr != nil && varClo[vr] != nil {
				if k, ok := constKey(info, x.Index); ok {
					if c, hit := varClo[vr][k]; hit {
						return c, true
					}
					if c, hit := varClo[vr]["*"]; hit {
						return c, true
					}
					return "", false
				}
				for _, c := range varClo[vr] {
					return c, true
				}
			}
		}
		return "", false
	}

	var findings []Finding
	ast.Inspect(body, func(n ast.Node) bool {
		switch node := n.(type) {
		case *ast.AssignStmt:
			for i, lhs := range node.Lhs {
				if i >= len(node.Rhs) {
					continue
				}
				rhs := unparen(node.Rhs[i])
				switch l := unparen(lhs).(type) {
				case *ast.Ident:
					vr := varOf(info, l)
					if vr == nil {
						continue
					}
					if fl, ok := rhs.(*ast.FuncLit); ok {
						if capName, hit := closureWritesCaptured(info, fl); hit {
							setClo(vr, "", capName)
						}
					} else if foreign, _ := isForeignFuncExpr(rhs); foreign {
						setForeign(vr, "")
					} else if comp, ok := rhs.(*ast.CompositeLit); ok {
						for idx, elt := range comp.Elts {
							if kv, ok := elt.(*ast.KeyValueExpr); ok {
								k, known := constKey(info, kv.Key)
								if !known {
									k = "*"
								}
								if fl, ok := unparen(kv.Value).(*ast.FuncLit); ok {
									if capName, hit := closureWritesCaptured(info, fl); hit {
										setClo(vr, k, capName)
									}
								} else if foreign, _ := isForeignFuncExpr(kv.Value); foreign {
									setForeign(vr, k)
								}
							} else {
								k := fmt.Sprintf("n:%d", idx)
								if fl, ok := unparen(elt).(*ast.FuncLit); ok {
									if capName, hit := closureWritesCaptured(info, fl); hit {
										setClo(vr, k, capName)
									}
								} else if foreign, _ := isForeignFuncExpr(elt); foreign {
									setForeign(vr, k)
								}
							}
						}
					} else if idxExpr, ok := rhs.(*ast.IndexExpr); ok {
						// Track map copy-out slot loans: a := m[1.0]; b := m[1.00]
						if mv := varOf(info, rootIdent(idxExpr.X)); mv != nil {
							if _, isMap := mv.Type().Underlying().(*types.Map); isMap {
								k, known := constKey(info, idxExpr.Index)
								if !known {
									k = "*"
								}
								if liveSlotLoans[mv] == nil {
									liveSlotLoans[mv] = make(map[string]int)
								}
								line := fset.Position(idxExpr.Pos()).Line
								if prev, exists := liveSlotLoans[mv][k]; exists || (k == "*" && len(liveSlotLoans[mv]) > 0) || liveSlotLoans[mv]["*"] > 0 {
									findings = append(findings, Finding{
										Code:    "HYB-E3102",
										Line:    line,
										Message: fmt.Sprintf("slot loan on %s with canonical key %q aliases live loan from line %d", mv.Name(), k, prev),
									})
								} else {
									liveSlotLoans[mv][k] = line
								}
							}
						}
					}
				case *ast.IndexExpr:
					vr := varOf(info, rootIdent(l.X))
					k, known := constKey(info, l.Index)
					if !known {
						k = "*"
					}
					if fl, ok := rhs.(*ast.FuncLit); ok {
						if capName, hit := closureWritesCaptured(info, fl); hit {
							setClo(vr, k, capName)
						}
					} else if foreign, _ := isForeignFuncExpr(rhs); foreign {
						setForeign(vr, k)
					}
				}
			}
		case *ast.CallExpr:
			line := fset.Position(node.Pos()).Line
			if managed[line] {
				return true
			}
			foreign, dynamic := isForeignFuncExpr(node.Fun)
			if !foreign && !(v.StrictDynamic && dynamic) {
				return true
			}
			for _, arg := range node.Args {
				if capName, hit := argMutatingCapture(arg); hit {
					code := "HYB-E3013"
					if !foreign && dynamic {
						code = "HYB-E3013-DYN"
					}
					findings = append(findings, Finding{
						Code:    code,
						Line:    line,
						Message: fmt.Sprintf("closure writing captured binding %q escapes into call", capName),
					})
				}
			}
		}
		return true
	})

	return findings
}
