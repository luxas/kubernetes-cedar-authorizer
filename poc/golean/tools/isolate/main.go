// isolate: cut the "pure" part of a set of Go packages out of a large tree, deterministically.
//
//	isolate -tree K8S_EXPORT -config CONFIG.json -out OUT
//
// K8S_EXPORT holds `staging/src/<import path>` and `vendor/<import path>` (a `git archive` of the
// pinned kubernetes commit). The tool type-checks the root packages and everything they import
// (go/types, standard library from source), computes which package-level declarations are
// REACHABLE from the configured roots, and writes only those declarations to OUT/src/<path>, as a
// GOPATH tree. It is modelled on github.com/luxas/go-to-rust, where the same isolation of the
// conditional-authorization code was done by hand.
//
// What is written (and nothing else):
//
//   - every kept declaration is the upstream source text, byte for byte, with its doc comment;
//   - import blocks are regenerated to what the kept declarations use; a non-standard import
//     path has every '.' replaced by '_' (golean accepts only dot-free local import paths);
//   - the edits listed in the config, each recorded in OUT/ISOLATION.txt with file:line:
//     "stubs" (a function body replaced, for code that cannot be translated, e.g. regexp),
//     "replace" (one exact piece of text inside one function replaced),
//     "iterators" (package iter -> the local package pociter, see below),
//     "errorfWtoV" (fmt.Errorf verb %w -> %v; golean's fmt model has no %w).
//
// Reachability (conservative): a declaration is kept if a kept declaration mentions it. A method
// is also kept when it can be called without being mentioned: its type T is kept and T (or *T)
// implements an interface I that has this method, where I is an interface that kept code
// mentions, an interface in the signature of a standard-library function that kept code uses,
// or one of the interfaces fmt and errors look for by reflection (error, String() string,
// GoString() string, Unwrap() error, Unwrap() []error, Is(error) bool, As(any) bool). Promoted
// methods of embedded types are followed. For a generic type the rule is by method name only.
// A const group is kept whole (iota). `func init` is never kept and is reported.
//
// Iterators: `iter.Seq[V]` / `iter.Seq2[K,V]` become `pociter.Seq[V]` / `pociter.Seq2[K,V]`, local
// types with the SAME definitions, so every function that produces an iterator keeps its text.
// A range-over-func loop `for k, v := range seq {` becomes
// `for _, pociterKV := range pociter.Collect2(seq) {` + `k, v := pociterKV.K, pociterKV.V`:
// the sequence is drained into a slice first and the loop body is untouched (break, continue
// and return keep their meaning). This is equivalent whenever the producer has no side effects
// and terminates, which holds for the producers here (they walk a stored slice).
package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"go/ast"
	"go/build"
	"go/format"
	"go/importer"
	"go/parser"
	"go/token"
	"go/types"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

type rootSpec struct {
	Package string   `json:"package"`
	Files   []string `json:"files"` // every declaration of these files is a root
	Names   []string `json:"names"` // or single declarations: "Func", "Type", "Type.Method"
}

type stubSpec struct {
	Package string `json:"package"`
	Func    string `json:"func"`
	Body    string `json:"body"` // replacement for the function body, braces included
	Why     string `json:"why"`
}

type replaceSpec struct {
	Package string `json:"package"`
	Func    string `json:"func"`
	Old     string `json:"old"` // must occur exactly once inside the function
	New     string `json:"new"`
	Why     string `json:"why"`
}

type config struct {
	Roots      []rootSpec          `json:"roots"`
	TestFiles  map[string][]string `json:"testFiles"` // package -> _test.go files to load (and usable as root files)
	Stubs      []stubSpec          `json:"stubs"`
	Replace    []replaceSpec       `json:"replace"`
	Iterators  bool                `json:"iterators"`
	ErrorfWtoV bool                `json:"errorfWtoV"`
}

const iterPkg = "pociter"

const iterSource = `// Package pociter stands in for the standard library package "iter" in the isolated tree.
// It is written by poc/golean/tools/isolate; do not edit.
//
// golean's frontend refuses an instantiation of the imported generic types iter.Seq and
// iter.Seq2 and has no range-over-func. Seq and Seq2 below have the same definitions as in
// package iter, so a function that returns an iterator keeps its upstream text. A loop
// "for k, v := range seq" is rewritten to range over Collect2(seq) (Collect for a Seq): the
// sequence is drained into a slice, then ranged over.
package pociter

// Seq is iter.Seq.
type Seq[V any] func(yield func(V) bool)

// Seq2 is iter.Seq2.
type Seq2[K, V any] func(yield func(K, V) bool)

// Pair is one element of a drained Seq2.
type Pair[K, V any] struct {
	K K
	V V
}

// Collect returns the elements of seq, in order. The parameter is the plain func type, so a Seq
// and an iter.Seq are both accepted.
func Collect[V any](seq func(yield func(V) bool)) []V {
	var out []V
	seq(func(v V) bool {
		out = append(out, v)
		return true
	})
	return out
}

// Collect2 returns the elements of seq, in order (see Collect).
func Collect2[K, V any](seq func(yield func(K, V) bool)) []Pair[K, V] {
	var out []Pair[K, V]
	seq(func(k K, v V) bool {
		out = append(out, Pair[K, V]{K: k, V: v})
		return true
	})
	return out
}
`

type edit struct {
	start, end int
	text       string
	note       string
}

type unit struct {
	pkg        *srcPkg
	file       *srcFile
	kind       string // func, method, const, type, var, blank, init
	name       string
	node       ast.Node // what is walked
	gen        *ast.GenDecl
	grouped    bool // a spec inside a parenthesized type/var group
	start      int
	end        int
	keep       bool
	walked     bool
	recvBase   string
	imports    map[string]bool // original import paths used
	iter       bool            // uses pociter after the rewrite
	addedIface *types.TypeName
}

type srcFile struct {
	name   string
	src    []byte
	ast    *ast.File
	tf     *token.File
	units  []*unit
	edits  []edit
	isTest bool
}

type srcPkg struct {
	path   string // import path ("…_test" suffix for an external test package)
	outDir string // import path of the directory it is written to
	dir    string
	types  *types.Package
	info   *types.Info
	files  []*srcFile
	errs   []types.Error
	unitOf map[types.Object]*unit
	all    []*unit
}

type loader struct {
	tree  string
	fset  *token.FileSet
	std   types.ImporterFrom
	ctx   build.Context
	cfg   *config
	pkgs  map[string]*srcPkg
	order []*srcPkg
	notes []string
}

func fatalf(format string, a ...any) {
	fmt.Fprintf(os.Stderr, "isolate: "+format+"\n", a...)
	os.Exit(1)
}

func (l *loader) dirFor(path string) string {
	for _, d := range []string{filepath.Join(l.tree, "staging/src", path), filepath.Join(l.tree, "vendor", path)} {
		if st, err := os.Stat(d); err == nil && st.IsDir() {
			return d
		}
	}
	return ""
}

func (l *loader) Import(path string) (*types.Package, error) { return l.ImportFrom(path, "", 0) }

func (l *loader) ImportFrom(path, dir string, mode types.ImportMode) (*types.Package, error) {
	if path == "unsafe" {
		return types.Unsafe, nil
	}
	if d := l.dirFor(path); d != "" {
		p, err := l.load(path, d, false)
		if err != nil {
			return nil, err
		}
		return p.types, nil
	}
	return l.std.ImportFrom(path, dir, mode)
}

// load parses and type-checks one source package (xtest: its external test package).
func (l *loader) load(path, dir string, xtest bool) (*srcPkg, error) {
	key := path
	if xtest {
		key += "_test"
	}
	if p, ok := l.pkgs[key]; ok {
		if p == nil {
			return nil, fmt.Errorf("import cycle through %s", key)
		}
		return p, nil
	}
	l.pkgs[key] = nil
	bp, err := l.ctx.ImportDir(dir, 0)
	if err != nil {
		if _, ok := err.(*build.NoGoError); !ok && bp == nil {
			return nil, err
		}
	}
	want := map[string]bool{}
	for _, f := range l.cfg.TestFiles[path] {
		want[f] = true
	}
	var names []string
	if xtest {
		for _, f := range bp.XTestGoFiles {
			if want[f] {
				names = append(names, f)
			}
		}
	} else {
		names = append(names, bp.GoFiles...)
		for _, f := range bp.TestGoFiles {
			if want[f] {
				names = append(names, f)
			}
		}
	}
	sort.Strings(names)
	p := &srcPkg{path: key, outDir: path, dir: dir, unitOf: map[types.Object]*unit{}}
	var files []*ast.File
	for _, n := range names {
		src, err := os.ReadFile(filepath.Join(dir, n))
		if err != nil {
			return nil, err
		}
		src = l.applyStubs(path, n, src)
		f, err := parser.ParseFile(l.fset, filepath.Join(dir, n), src, parser.ParseComments|parser.SkipObjectResolution)
		if err != nil {
			return nil, err
		}
		p.files = append(p.files, &srcFile{name: n, src: src, ast: f, tf: l.fset.File(f.Pos()), isTest: strings.HasSuffix(n, "_test.go")})
		files = append(files, f)
	}
	p.info = &types.Info{
		Defs:       map[*ast.Ident]types.Object{},
		Uses:       map[*ast.Ident]types.Object{},
		Types:      map[ast.Expr]types.TypeAndValue{},
		Selections: map[*ast.SelectorExpr]*types.Selection{},
	}
	conf := types.Config{
		Importer: l,
		Sizes:    types.SizesFor("gc", "amd64"),
		Error: func(err error) {
			if te, ok := err.(types.Error); ok {
				p.errs = append(p.errs, te)
			}
		},
	}
	p.types, _ = conf.Check(key, l.fset, files, p.info)
	l.pkgs[key] = p
	l.order = append(l.order, p)
	p.index(l)
	return p, nil
}

// applyStubs replaces the bodies of configured functions before parsing, so that the stub is
// type-checked and traced like any other code.
func (l *loader) applyStubs(path, name string, src []byte) []byte {
	for _, s := range l.cfg.Stubs {
		if s.Package != path {
			continue
		}
		f, err := parser.ParseFile(token.NewFileSet(), name, src, parser.SkipObjectResolution)
		if err != nil {
			fatalf("%s/%s: %v", path, name, err)
		}
		for _, d := range f.Decls {
			fd, ok := d.(*ast.FuncDecl)
			if !ok || fd.Body == nil || funcName(fd) != s.Func {
				continue
			}
			a, b := int(fd.Body.Lbrace)-int(f.FileStart), int(fd.Body.Rbrace)-int(f.FileStart)+1
			src = []byte(string(src[:a]) + s.Body + string(src[b:]))
			l.notes = append(l.notes, fmt.Sprintf("stub     %s.%s (%s): body replaced; reason: %s", path, s.Func, name, s.Why))
		}
	}
	for _, r := range l.cfg.Replace {
		if r.Package != path {
			continue
		}
		f, err := parser.ParseFile(token.NewFileSet(), name, src, parser.SkipObjectResolution)
		if err != nil {
			fatalf("%s/%s: %v", path, name, err)
		}
		for _, d := range f.Decls {
			fd, ok := d.(*ast.FuncDecl)
			if !ok || funcName(fd) != r.Func {
				continue
			}
			a, b := int(fd.Pos())-int(f.FileStart), int(fd.End())-int(f.FileStart)
			if strings.Count(string(src[a:b]), r.Old) != 1 {
				fatalf("replace %s.%s: the old text must occur exactly once in the function, found %d", path, r.Func, strings.Count(string(src[a:b]), r.Old))
			}
			src = []byte(string(src[:a]) + strings.Replace(string(src[a:b]), r.Old, r.New, 1) + string(src[b:]))
			l.notes = append(l.notes, fmt.Sprintf("replace  %s.%s (%s): %q -> %q; reason: %s", path, r.Func, name, r.Old, r.New, r.Why))
		}
	}
	return src
}

func funcName(fd *ast.FuncDecl) string {
	if fd.Recv == nil || len(fd.Recv.List) == 0 {
		return fd.Name.Name
	}
	return recvBase(fd.Recv.List[0].Type) + "." + fd.Name.Name
}

func recvBase(e ast.Expr) string {
	for {
		switch t := e.(type) {
		case *ast.StarExpr:
			e = t.X
		case *ast.ParenExpr:
			e = t.X
		case *ast.IndexExpr:
			e = t.X
		case *ast.IndexListExpr:
			e = t.X
		case *ast.Ident:
			return t.Name
		default:
			return ""
		}
	}
}

func (f *srcFile) off(p token.Pos) int { return f.tf.Offset(p) }

func (f *srcFile) lineStart(o int) int {
	for o > 0 && f.src[o-1] != '\n' {
		o--
	}
	return o
}

func (f *srcFile) lineEnd(o int) int {
	for o < len(f.src) && f.src[o] != '\n' {
		o++
	}
	return o
}

// index creates the units (declarations) of a package.
func (p *srcPkg) index(l *loader) {
	for _, f := range p.files {
		for _, d := range f.ast.Decls {
			switch d := d.(type) {
			case *ast.FuncDecl:
				start := d.Pos()
				if d.Doc != nil {
					start = d.Doc.Pos()
				}
				u := &unit{pkg: p, file: f, kind: "func", name: funcName(d), node: d, start: f.off(start), end: f.lineEnd(f.off(d.End()))}
				if d.Recv != nil {
					u.kind, u.recvBase = "method", recvBase(d.Recv.List[0].Type)
				} else if d.Name.Name == "init" {
					u.kind = "init"
				}
				if o := p.info.Defs[d.Name]; o != nil && u.kind != "init" {
					p.unitOf[o] = u
				}
				f.units = append(f.units, u)
			case *ast.GenDecl:
				if d.Tok == token.IMPORT {
					continue
				}
				start := d.Pos()
				if d.Doc != nil {
					start = d.Doc.Pos()
				}
				whole := d.Tok == token.CONST || !d.Lparen.IsValid()
				var wu *unit
				if whole {
					wu = &unit{pkg: p, file: f, kind: d.Tok.String(), node: d, gen: d, start: f.off(start), end: f.lineEnd(f.off(d.End()))}
					f.units = append(f.units, wu)
				}
				for _, s := range d.Specs {
					u := wu
					if u == nil {
						sp := s.Pos()
						switch s := s.(type) {
						case *ast.TypeSpec:
							if s.Doc != nil {
								sp = s.Doc.Pos()
							}
						case *ast.ValueSpec:
							if s.Doc != nil {
								sp = s.Doc.Pos()
							}
						}
						u = &unit{pkg: p, file: f, kind: d.Tok.String(), node: s, gen: d, grouped: true,
							start: f.lineStart(f.off(sp)), end: f.lineEnd(f.off(s.End()))}
						f.units = append(f.units, u)
					}
					var ids []*ast.Ident
					switch s := s.(type) {
					case *ast.TypeSpec:
						ids = []*ast.Ident{s.Name}
					case *ast.ValueSpec:
						ids = s.Names
					}
					blank := len(ids) > 0
					for _, id := range ids {
						if id.Name != "_" {
							blank = false
						}
						if u.name == "" || (u.name == "_" && id.Name != "_") {
							u.name = id.Name
						}
						if o := p.info.Defs[id]; o != nil {
							p.unitOf[o] = u
						}
					}
					if blank && d.Tok == token.VAR && (!whole || len(d.Specs) == 1) {
						u.kind = "blank"
					}
				}
			}
		}
		p.all = append(p.all, f.units...)
	}
}

type isolator struct {
	l           *loader
	queue       []*unit
	ifaces      []*types.Interface // interfaces through which a kept value's methods may be called
	seenIf      map[*types.Interface]bool
	problems    []string
	src         map[*types.Package]*srcPkg
	reformatted int
}

func (iso *isolator) keep(u *unit) bool {
	if u == nil || u.keep || u.kind == "init" {
		return false
	}
	u.keep = true
	iso.queue = append(iso.queue, u)
	return true
}

func (iso *isolator) addIface(t types.Type) {
	if t == nil {
		return
	}
	if it, ok := t.Underlying().(*types.Interface); ok && it.NumMethods() > 0 && !iso.seenIf[it] {
		iso.seenIf[it] = true
		iso.ifaces = append(iso.ifaces, it)
	}
}

// reach marks the declaration of obj (an object mentioned by kept code).
func (iso *isolator) reach(obj types.Object) {
	if obj == nil || obj.Pkg() == nil {
		return
	}
	sp := iso.src[obj.Pkg()]
	if sp == nil { // standard library: remember which interface methods it may call on our values
		iso.ifaceMethods(obj.Type(), 0)
		return
	}
	switch o := obj.(type) {
	case *types.Func:
		o = o.Origin()
		if sig, ok := o.Type().(*types.Signature); ok && sig.Recv() != nil {
			if types.IsInterface(sig.Recv().Type()) {
				iso.addIface(sig.Recv().Type())
				return
			}
		}
		iso.keep(sp.unitOf[o])
	case *types.Var:
		if o.IsField() || o.Parent() != o.Pkg().Scope() {
			return
		}
		iso.keep(sp.unitOf[o.Origin()])
	case *types.TypeName, *types.Const:
		if obj.Parent() != obj.Pkg().Scope() {
			return
		}
		iso.keep(sp.unitOf[obj])
	}
}

// ifaceMethods collects the interface types in the type of a standard-library object.
func (iso *isolator) ifaceMethods(t types.Type, depth int) {
	if t == nil || depth > 3 {
		return
	}
	switch t := t.(type) {
	case *types.Named, *types.Interface:
		iso.addIface(t)
	case *types.Alias:
		iso.ifaceMethods(types.Unalias(t), depth)
	case *types.Signature:
		for i := 0; i < t.Params().Len(); i++ {
			iso.ifaceMethods(t.Params().At(i).Type(), depth+1)
		}
		for i := 0; i < t.Results().Len(); i++ {
			iso.ifaceMethods(t.Results().At(i).Type(), depth+1)
		}
	case *types.Pointer:
		iso.ifaceMethods(t.Elem(), depth+1)
	case *types.Slice:
		iso.ifaceMethods(t.Elem(), depth+1)
	case *types.Array:
		iso.ifaceMethods(t.Elem(), depth+1)
	case *types.Map:
		iso.ifaceMethods(t.Elem(), depth+1)
	}
}

// rangeFunc reports the number of yield parameters if t is a range-over-func iterator type.
func rangeFunc(t types.Type) (int, bool) {
	if t == nil {
		return 0, false
	}
	sig, ok := t.Underlying().(*types.Signature)
	if !ok || sig.Params().Len() != 1 || sig.Results().Len() != 0 {
		return 0, false
	}
	y, ok := sig.Params().At(0).Type().Underlying().(*types.Signature)
	if !ok || y.Results().Len() != 1 {
		return 0, false
	}
	if b, ok := y.Results().At(0).Type().Underlying().(*types.Basic); !ok || b.Kind() != types.Bool {
		return 0, false
	}
	return y.Params().Len(), true
}

func (iso *isolator) problem(u *unit, pos token.Pos, format string, a ...any) {
	iso.problems = append(iso.problems, fmt.Sprintf("%s: %s", iso.l.fset.Position(pos), fmt.Sprintf(format, a...)))
}

func (iso *isolator) note(f *srcFile, u *unit, pos token.Pos, what string) {
	iso.l.notes = append(iso.l.notes, fmt.Sprintf("%-8s %s/%s:%d (%s)", what, u.pkg.outDir, f.name, iso.l.fset.Position(pos).Line, u.name))
}

// walk traces what a kept declaration mentions and records the edits inside it.
func (iso *isolator) walk(u *unit) {
	if u.walked {
		return
	}
	u.walked = true
	u.imports = map[string]bool{}
	p, f, cfg := u.pkg, u.file, iso.l.cfg
	skip := map[*ast.Ident]bool{}
	text := func(n ast.Node) string { return string(f.src[f.off(n.Pos()):f.off(n.End())]) }
	ast.Inspect(u.node, func(n ast.Node) bool {
		switch n := n.(type) {
		case *ast.InterfaceType:
			iso.addIface(p.info.TypeOf(n))
		case *ast.SelectorExpr:
			x, ok := n.X.(*ast.Ident)
			if !ok {
				break
			}
			pn, ok := p.info.Uses[x].(*types.PkgName)
			if !ok || pn.Imported().Path() != "iter" || !cfg.Iterators {
				break
			}
			if n.Sel.Name != "Seq" && n.Sel.Name != "Seq2" {
				iso.problem(u, n.Pos(), "iter.%s is not supported by the iterator rewrite", n.Sel.Name)
				break
			}
			skip[x] = true
			u.iter = true
			f.edits = append(f.edits, edit{f.off(x.Pos()), f.off(x.End()), iterPkg, ""})
			iso.note(f, u, n.Pos(), "iterType")
		case *ast.RangeStmt:
			np, ok := rangeFunc(p.info.TypeOf(n.X))
			if !ok || !cfg.Iterators {
				break
			}
			indent := string(f.src[f.lineStart(f.off(n.For)):f.off(n.For)]) + "\t"
			key, val := "_", "_"
			if n.Key != nil {
				key = text(n.Key)
			}
			if n.Value != nil {
				val = text(n.Value)
			}
			var head string
			switch {
			case np == 1 && n.Key == nil:
				head = fmt.Sprintf("for range %s.Collect(%s) {", iterPkg, text(n.X))
			case np == 1:
				head = fmt.Sprintf("for _, %s %s range %s.Collect(%s) {", key, n.Tok, iterPkg, text(n.X))
			case np == 2 && key == "_" && val == "_":
				head = fmt.Sprintf("for range %s.Collect2(%s) {", iterPkg, text(n.X))
			case np == 2:
				head = fmt.Sprintf("for _, pociterKV := range %s.Collect2(%s) {\n%s%s, %s %s pociterKV.K, pociterKV.V",
					iterPkg, text(n.X), indent, key, val, n.Tok)
			default:
				iso.problem(u, n.Pos(), "range over a func with %d yield parameters is not supported", np)
				return true
			}
			u.iter = true
			f.edits = append(f.edits, edit{f.off(n.For), f.off(n.Body.Lbrace) + 1, head, ""})
			iso.note(f, u, n.Pos(), "iterLoop")
		case *ast.CallExpr:
			if !cfg.ErrorfWtoV || len(n.Args) == 0 {
				break
			}
			sel, ok := n.Fun.(*ast.SelectorExpr)
			if !ok {
				break
			}
			if fn, ok := p.info.Uses[sel.Sel].(*types.Func); !ok || fn.Pkg() == nil || fn.Pkg().Path() != "fmt" || fn.Name() != "Errorf" {
				break
			}
			if lit, ok := n.Args[0].(*ast.BasicLit); ok && lit.Kind == token.STRING && strings.Contains(lit.Value, "%w") {
				f.edits = append(f.edits, edit{f.off(lit.Pos()), f.off(lit.End()), strings.ReplaceAll(lit.Value, "%w", "%v"), ""})
				iso.note(f, u, n.Pos(), "errorfW")
			}
		case *ast.Ident:
			if skip[n] {
				break
			}
			obj := p.info.Uses[n]
			if pn, ok := obj.(*types.PkgName); ok {
				u.imports[pn.Imported().Path()] = true
				break
			}
			iso.reach(obj)
		}
		return true
	})
}

// magicIfaces are the interfaces fmt and errors look for by reflection.
func magicIfaces() []types.Type {
	str, boolT := types.Typ[types.String], types.Typ[types.Bool]
	errT := types.Universe.Lookup("error").Type()
	anyT := types.Universe.Lookup("any").Type()
	mk := func(name string, params []types.Type, result types.Type) types.Type {
		var ps []*types.Var
		for _, t := range params {
			ps = append(ps, types.NewVar(token.NoPos, nil, "", t))
		}
		sig := types.NewSignatureType(nil, nil, nil, types.NewTuple(ps...), types.NewTuple(types.NewVar(token.NoPos, nil, "", result)), false)
		return types.NewInterfaceType([]*types.Func{types.NewFunc(token.NoPos, nil, name, sig)}, nil).Complete()
	}
	return []types.Type{errT, mk("String", nil, str), mk("GoString", nil, str), mk("Unwrap", nil, errT),
		mk("Unwrap", nil, types.NewSlice(errT)), mk("Is", []types.Type{errT}, boolT), mk("As", []types.Type{anyT}, boolT)}
}

// run computes the kept set (fixpoint over mentions and the method rule).
func (iso *isolator) run() {
	for _, t := range magicIfaces() {
		iso.addIface(t)
	}
	for {
		for len(iso.queue) > 0 {
			u := iso.queue[0]
			iso.queue = iso.queue[1:]
			iso.walk(u)
		}
		changed := false
		names := map[string]bool{"Format": true}
		for _, it := range iso.ifaces {
			for i := 0; i < it.NumMethods(); i++ {
				names[it.Method(i).Name()] = true
			}
		}
		for _, p := range iso.l.order {
			for _, u := range p.all {
				switch {
				case u.keep && u.kind == "type":
					ts, ok := u.node.(*ast.TypeSpec)
					if !ok {
						ts, ok = u.gen.Specs[0].(*ast.TypeSpec)
					}
					tn, _ := p.info.Defs[ts.Name].(*types.TypeName)
					if !ok || tn == nil {
						continue
					}
					if ts.TypeParams != nil { // generic: by name
						for _, m := range p.all {
							if m.kind == "method" && m.recvBase == ts.Name.Name && names[strings.TrimPrefix(m.name, m.recvBase+".")] && iso.keep(m) {
								changed = true
							}
						}
						continue
					}
					if u.addedIface != tn { // an interface type declared here can be implemented by kept types
						u.addedIface = tn
						iso.addIface(tn.Type())
					}
					for _, recv := range []types.Type{tn.Type(), types.NewPointer(tn.Type())} {
						for _, it := range iso.ifaces {
							if !types.Implements(recv, it) {
								continue
							}
							for i := 0; i < it.NumMethods(); i++ {
								obj, _, _ := types.LookupFieldOrMethod(recv, true, tn.Pkg(), it.Method(i).Name())
								fn, ok := obj.(*types.Func)
								if !ok || fn.Pkg() == nil {
									continue
								}
								if sp := iso.src[fn.Pkg()]; sp != nil && iso.keep(sp.unitOf[fn.Origin()]) {
									changed = true
								}
							}
						}
					}
				case !u.keep && u.kind == "blank": // `var _ I = T{}`: kept when everything it mentions is kept anyway
					ok := true
					ast.Inspect(u.node, func(n ast.Node) bool {
						if id, isID := n.(*ast.Ident); isID {
							if o := p.info.Uses[id]; o != nil && o.Pkg() != nil {
								if sp := iso.src[o.Pkg()]; sp != nil {
									if ou := sp.unitOf[o]; ou == nil || !ou.keep {
										ok = false
									}
								}
							}
						}
						return ok
					})
					if ok && iso.keep(u) {
						changed = true
					}
				}
			}
		}
		if !changed && len(iso.queue) == 0 {
			return
		}
	}
}

func rewritePath(path string) string { return strings.ReplaceAll(path, ".", "_") }

// textOf returns src[a:b] with the file's edits applied.
func (f *srcFile) textOf(a, b int) string {
	var es []edit
	for _, e := range f.edits {
		if e.start >= a && e.end <= b {
			es = append(es, e)
		}
	}
	sort.Slice(es, func(i, j int) bool { return es[i].start < es[j].start })
	var sb strings.Builder
	at := a
	for _, e := range es {
		if e.start < at {
			fatalf("%s: overlapping edits at offset %d", f.name, e.start)
		}
		sb.Write(f.src[at:e.start])
		sb.WriteString(e.text)
		at = e.end
	}
	sb.Write(f.src[at:b])
	return sb.String()
}

func (iso *isolator) emitFile(p *srcPkg, f *srcFile) (string, bool) {
	anyKept := false
	imports := map[string]bool{}
	usesIter := false
	for _, u := range f.units {
		if u.keep {
			anyKept = true
			for k := range u.imports {
				imports[k] = true
			}
			usesIter = usesIter || u.iter
		}
	}
	if !anyKept {
		return "", false
	}
	var sb strings.Builder
	dropped := false
	for _, line := range strings.SplitAfter(string(f.src[:f.off(f.ast.Name.End())]), "\n") {
		if strings.HasPrefix(line, "//go:build ") || strings.HasPrefix(line, "// +build ") {
			dropped = true
			continue
		}
		if dropped && strings.TrimSpace(line) == "" { // the blank line that followed the constraint
			dropped = false
			continue
		}
		dropped = false
		sb.WriteString(line)
	}
	sb.WriteString("\n")
	// imports: standard library first, then the rest; names kept as written upstream.
	type imp struct{ name, path string }
	var std, other []imp
	for _, is := range f.ast.Imports {
		path := strings.Trim(is.Path.Value, `"`)
		if !imports[path] {
			continue
		}
		delete(imports, path)
		i := imp{path: path}
		if is.Name != nil {
			i.name = is.Name.Name + " "
		}
		if iso.l.dirFor(path) != "" {
			i.path = rewritePath(path)
			other = append(other, i)
		} else {
			std = append(std, i)
		}
	}
	if len(imports) != 0 {
		fatalf("%s/%s: imports used but not found in the import block: %v", p.path, f.name, imports)
	}
	if usesIter {
		other = append(other, imp{path: iterPkg})
	}
	less := func(s []imp) { sort.Slice(s, func(i, j int) bool { return s[i].path < s[j].path }) }
	less(std)
	less(other)
	if len(std)+len(other) > 0 {
		sb.WriteString("\nimport (\n")
		for _, i := range std {
			fmt.Fprintf(&sb, "\t%s%q\n", i.name, i.path)
		}
		if len(std) > 0 && len(other) > 0 {
			sb.WriteString("\n")
		}
		for _, i := range other {
			fmt.Fprintf(&sb, "\t%s%q\n", i.name, i.path)
		}
		sb.WriteString(")\n")
	}
	prevEnd := -1
	for _, d := range f.ast.Decls {
		gd, isGen := d.(*ast.GenDecl)
		var us []*unit
		for _, u := range f.units {
			if u.keep && (u.node == d || (isGen && u.gen == gd)) {
				us = append(us, u)
			}
		}
		if len(us) == 0 {
			continue
		}
		// between two kept declarations that were neighbours upstream, keep the upstream spacing
		dstart := f.off(d.Pos())
		if isGen && gd.Doc != nil {
			dstart = f.off(gd.Doc.Pos())
		} else if fd, ok := d.(*ast.FuncDecl); ok && fd.Doc != nil {
			dstart = f.off(fd.Doc.Pos())
		}
		if prevEnd >= 0 && strings.TrimSpace(string(f.src[prevEnd:dstart])) == "" {
			sb.WriteString(strings.TrimPrefix(string(f.src[prevEnd:dstart]), "\n"))
		} else {
			sb.WriteString("\n")
		}
		prevEnd = f.lineEnd(f.off(d.End()))
		if us[0].grouped {
			start := gd.Pos()
			if gd.Doc != nil {
				start = gd.Doc.Pos()
			}
			sb.WriteString(f.textOf(f.off(start), f.off(gd.Lparen)+1))
			sb.WriteString("\n")
			for _, u := range us {
				sb.WriteString(f.textOf(u.start, u.end))
				sb.WriteString("\n")
			}
			sb.WriteString(")\n")
			continue
		}
		sb.WriteString(f.textOf(us[0].start, us[0].end))
		sb.WriteString("\n")
	}
	out, err := format.Source([]byte(sb.String()))
	if err != nil {
		fatalf("%s/%s: the isolated file does not parse: %v", p.path, f.name, err)
	}
	if string(out) != sb.String() {
		iso.reformatted++
	}
	return string(out), true
}

func main() {
	tree := flag.String("tree", "", "export of the kubernetes tree (staging/src + vendor)")
	cfgPath := flag.String("config", "", "JSON configuration")
	out := flag.String("out", "", "output directory (must not exist, or be a previous output)")
	flag.Parse()
	if *tree == "" || *cfgPath == "" || *out == "" {
		flag.Usage()
		os.Exit(2)
	}
	raw, err := os.ReadFile(*cfgPath)
	if err != nil {
		fatalf("%v", err)
	}
	cfg := &config{}
	if err := json.Unmarshal(raw, cfg); err != nil {
		fatalf("%s: %v", *cfgPath, err)
	}
	if st, err := os.Stat(*out); err == nil && st.IsDir() {
		if _, err := os.Stat(filepath.Join(*out, "ISOLATION.txt")); err != nil {
			fatalf("refusing to replace %s: it is not a previous output of this tool", *out)
		}
		if err := os.RemoveAll(*out); err != nil {
			fatalf("%v", err)
		}
	}

	build.Default.GOOS, build.Default.GOARCH, build.Default.CgoEnabled = "linux", "amd64", false
	fset := token.NewFileSet()
	l := &loader{tree: *tree, fset: fset, ctx: build.Default, cfg: cfg, pkgs: map[string]*srcPkg{},
		std: importer.ForCompiler(fset, "source", nil).(types.ImporterFrom)}
	iso := &isolator{l: l, seenIf: map[*types.Interface]bool{}, src: map[*types.Package]*srcPkg{}}

	// load the root packages (and, through the importer, everything they import)
	type rootUnits struct {
		spec rootSpec
		pkgs []*srcPkg
	}
	var roots []rootUnits
	for _, r := range cfg.Roots {
		dir := l.dirFor(r.Package)
		if dir == "" {
			fatalf("root package %s not found under %s", r.Package, *tree)
		}
		p, err := l.load(r.Package, dir, false)
		if err != nil {
			fatalf("%s: %v", r.Package, err)
		}
		ru := rootUnits{spec: r, pkgs: []*srcPkg{p}}
		if len(cfg.TestFiles[r.Package]) > 0 {
			if x, err := l.load(r.Package, dir, true); err != nil {
				fatalf("%s (external tests): %v", r.Package, err)
			} else if len(x.files) > 0 {
				ru.pkgs = append(ru.pkgs, x)
			}
		}
		roots = append(roots, ru)
	}
	for _, p := range l.order {
		iso.src[p.types] = p
	}
	for _, r := range roots {
		found := map[string]bool{}
		for _, p := range r.pkgs {
			for _, u := range p.all {
				for _, fn := range r.spec.Files {
					if u.file.name == fn {
						found[fn] = true
						if u.kind != "blank" {
							iso.keep(u)
						}
					}
				}
				for _, n := range r.spec.Names {
					if u.name == n && u.kind != "blank" {
						found[n] = true
						iso.keep(u)
					}
				}
			}
		}
		for _, n := range append(append([]string{}, r.spec.Files...), r.spec.Names...) {
			if !found[n] {
				fatalf("root %s: %q matches no declaration", r.spec.Package, n)
			}
		}
	}
	iso.run()
	want := map[string]string{}
	for _, s := range cfg.Stubs {
		want[fmt.Sprintf("stub     %s.%s ", s.Package, s.Func)] = "stub " + s.Package + "." + s.Func
	}
	for _, r := range cfg.Replace {
		want[fmt.Sprintf("replace  %s.%s ", r.Package, r.Func)] = "replace " + r.Package + "." + r.Func
	}
	for prefix, what := range want {
		hit := false
		for _, n := range l.notes {
			hit = hit || strings.HasPrefix(n, prefix)
		}
		if !hit {
			fatalf("%s matched no function that was loaded", what)
		}
	}

	// a kept declaration must type-check
	typeErrs := 0
	for _, p := range l.order {
		for _, e := range p.errs {
			typeErrs++
			for _, u := range p.all {
				if u.keep && fset.File(e.Pos) == u.file.tf && u.file.off(e.Pos) >= u.start && u.file.off(e.Pos) < u.end {
					iso.problems = append(iso.problems, fmt.Sprintf("%s: type error inside kept declaration %s: %s", fset.Position(e.Pos), u.name, e.Msg))
				}
			}
		}
	}
	if len(iso.problems) > 0 {
		sort.Strings(iso.problems)
		fatalf("cannot isolate:\n  %s", strings.Join(iso.problems, "\n  "))
	}

	// write
	var man strings.Builder
	fmt.Fprintf(&man, "ISOLATION MANIFEST (poc/golean/tools/isolate; config %s)\n", filepath.Base(*cfgPath))
	fmt.Fprintf(&man, "options: iterators=%v errorfWtoV=%v stubs=%d replace=%d\n\n", cfg.Iterators, cfg.ErrorfWtoV, len(cfg.Stubs), len(cfg.Replace))
	pkgs := append([]*srcPkg{}, l.order...)
	sort.Slice(pkgs, func(i, j int) bool { return pkgs[i].path < pkgs[j].path })
	totalKept, totalAll, nPkgs, nFiles := 0, 0, 0, 0
	usesIter := false
	var dropped strings.Builder
	for _, p := range pkgs {
		kept, inits := 0, 0
		var gone []string
		for _, u := range p.all {
			switch {
			case u.keep:
				kept++
				usesIter = usesIter || u.iter
			case u.kind == "init":
				inits++
			default:
				gone = append(gone, u.name)
			}
		}
		totalAll += len(p.all)
		if kept == 0 {
			continue
		}
		nPkgs++
		totalKept += kept
		dir := filepath.Join(*out, "src", rewritePath(p.outDir))
		if err := os.MkdirAll(dir, 0o755); err != nil {
			fatalf("%v", err)
		}
		for _, f := range p.files {
			txt, ok := iso.emitFile(p, f)
			if !ok {
				continue
			}
			nFiles++
			if err := os.WriteFile(filepath.Join(dir, f.name), []byte(txt), 0o644); err != nil {
				fatalf("%v", err)
			}
		}
		fmt.Fprintf(&man, "package %-62s kept %3d of %3d declarations", p.path, kept, len(p.all))
		if inits > 0 {
			fmt.Fprintf(&man, "   (%d func init NOT kept)", inits)
		}
		man.WriteString("\n")
		if len(gone) > 0 {
			sort.Strings(gone)
			fmt.Fprintf(&dropped, "%s: %s\n", p.path, strings.Join(gone, " "))
		}
	}
	if usesIter {
		dir := filepath.Join(*out, "src", iterPkg)
		if err := os.MkdirAll(dir, 0o755); err != nil {
			fatalf("%v", err)
		}
		if err := os.WriteFile(filepath.Join(dir, iterPkg+".go"), []byte(iterSource), 0o644); err != nil {
			fatalf("%v", err)
		}
	}
	fmt.Fprintf(&man, "\ntotal: %d packages written (%d loaded), %d files, %d of %d declarations of the loaded packages kept\n",
		nPkgs, len(pkgs), nFiles, totalKept, totalAll)
	fmt.Fprintf(&man, "type errors in declarations that were NOT kept (missing imports under this toolchain): %d\n", typeErrs)
	fmt.Fprintf(&man, "files whose text gofmt changed after assembly: %d\n", iso.reformatted)
	fmt.Fprintf(&man, "\nedits (%d; every other kept declaration is upstream text, byte for byte):\n", len(l.notes))
	sort.Strings(l.notes)
	for _, n := range l.notes {
		fmt.Fprintf(&man, "  %s\n", n)
	}
	fmt.Fprintf(&man, "\ndeclarations not kept, per written package:\n%s", dropped.String())
	if err := os.WriteFile(filepath.Join(*out, "ISOLATION.txt"), []byte(man.String()), 0o644); err != nil {
		fatalf("%v", err)
	}
	fmt.Printf("isolate: %d packages, %d files, %d/%d declarations kept, %d edits -> %s\n", nPkgs, nFiles, totalKept, totalAll, len(l.notes), *out)
}
