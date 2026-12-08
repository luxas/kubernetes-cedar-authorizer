// STUB (poc/golean): replaces k8s.io/apimachinery/pkg/labels, whose closure needs
// regexp (package-level regexp.MustCompile kills golean's export).  The authorizer
// uses only the types labels.Requirement(s); the declarations are copied verbatim
// from labels/selector.go (struct fields included, methods omitted).
package labels

import "k8s_io/apimachinery/pkg/selection"

type Requirement struct {
	key      string
	operator selection.Operator
	// In huge majority of cases we have at most one value here.
	// It is generally faster to operate on a single-element slice
	// than on a single-element map, so we have a slice here.
	strValues []string
}

type Requirements []Requirement
