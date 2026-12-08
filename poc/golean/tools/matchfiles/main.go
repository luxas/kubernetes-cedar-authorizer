// matchfiles DIR... : for each directory print the .go files gc would compile for
// linux/amd64 with release tags go1.1..go1.26 (cgo off, no extra tags), one per line "DIR/FILE".
// Used by stage.py so that golean's frontend (which refuses any platform/version build
// constraint) sees exactly the file set gc selects; this is gc's own selection, not ours.
package main

import (
	"fmt"
	"go/build"
	"os"
	"path/filepath"
	"strings"
)

func main() {
	ctx := build.Default
	ctx.GOOS, ctx.GOARCH, ctx.CgoEnabled = "linux", "amd64", false
	ctx.ReleaseTags = nil
	for i := 1; i <= 26; i++ {
		ctx.ReleaseTags = append(ctx.ReleaseTags, fmt.Sprintf("go1.%d", i))
	}
	for _, d := range os.Args[1:] {
		es, _ := os.ReadDir(d)
		for _, e := range es {
			n := e.Name()
			if !strings.HasSuffix(n, ".go") || strings.HasSuffix(n, "_test.go") {
				continue
			}
			if ok, err := ctx.MatchFile(d, n); err == nil && ok {
				fmt.Println(filepath.Join(d, n))
			}
		}
	}
}
