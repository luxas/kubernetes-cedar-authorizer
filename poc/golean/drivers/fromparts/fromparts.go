// Package fromparts is the root package of the ConditionsAwareDecisionFromParts case (poc/golean).
// It is the only hand-written Go in that case; everything it imports is produced by
// tools/isolate from the pinned Kubernetes source (isolate/fromparts.json).
package fromparts

import (
	"k8s_io/apiserver/pkg/authorization/authorizer"
)

// StrErr is an error whose whole state is its message. An error value of this type is a plain
// (heap-free) value, so the Lean side can pass "an error with message m" as an argument.
type StrErr string

func (e StrErr) Error() string { return string(e) }

// Observe calls the real ConditionsAwareDecisionFromParts and reads the result back through the
// exported methods only: kind (1 Allow, 2 NoOpinion, 3 Deny, 4 ConditionsMap, 5 Union), the
// reason, whether the error is nil, and the error text. It exists for the run against real Go,
// where a struct value cannot be compared with a Lean term; the Lean theorem calls
// ConditionsAwareDecisionFromParts itself.
func Observe(decision int, reason string, hasErr bool, errMsg string) (kind int, outReason string, errIsNil bool, errText string) {
	var err error
	if hasErr {
		err = StrErr(errMsg)
	}
	d := authorizer.ConditionsAwareDecisionFromParts(authorizer.Decision(decision), reason, err)
	switch {
	case d.IsAllow():
		kind = 1
	case d.IsNoOpinion():
		kind = 2
	case d.IsDeny():
		kind = 3
	case d.IsConditionsMap():
		kind = 4
	case d.IsUnion():
		kind = 5
	}
	if e := d.Error(); e != nil {
		return kind, d.Reason(), false, e.Error()
	}
	return kind, d.Reason(), true, ""
}
