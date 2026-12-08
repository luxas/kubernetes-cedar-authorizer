package union

// Differential driver (poc/golean) for the REAL union authorizer: int -> int entry points.
// Written for the PoC; the only non-K8s code in this package.

import (
	"context"

	authorizer "k8s_io/apiserver/pkg/authorization/authorizer"
)

// fake is a sub-authorizer with a fixed answer.
type fake struct {
	dec    authorizer.Decision
	reason string
	cad    authorizer.ConditionsAwareDecision
}

func (f fake) Authorize(ctx context.Context, a authorizer.Attributes) (authorizer.Decision, string, error) {
	return f.dec, f.reason, nil
}
func (f fake) ConditionsAwareAuthorize(ctx context.Context, a authorizer.Attributes) authorizer.ConditionsAwareDecision {
	return f.cad
}
func (f fake) EvaluateConditions(ctx context.Context, d authorizer.ConditionsAwareDecision, data authorizer.ConditionsData) (authorizer.Decision, string, error) {
	return authorizer.DecisionNoOpinion, "", nil
}

func mk(c int) fake {
	switch c {
	case 0:
		return fake{authorizer.DecisionAllow, "allowed", authorizer.ConditionsAwareDecisionAllow("allowed", nil)}
	case 1:
		return fake{authorizer.DecisionDeny, "denied", authorizer.ConditionsAwareDecisionDeny("denied", nil)}
	}
	return fake{authorizer.DecisionNoOpinion, "", authorizer.ConditionsAwareDecisionNoOpinion("", nil)}
}

func chain(code int) []NamedAuthorizer {
	names := []string{"a", "b", "c"}
	if (code/27)%2 == 1 {
		names = []string{"a", "a", "c"} // duplicate name => New must fail
	}
	var out []NamedAuthorizer
	c := code % 27
	for i := 0; i < 3; i++ {
		out = append(out, NamedAuthorizer{AuthorizerName: names[i], Authorizer: mk(c % 3)})
		c /= 3
	}
	return out
}

// DriveAuthorize: -1 if New fails, else decision*100 + len(reason)  (code 0..53)
func DriveAuthorize(code int) int {
	u, err := New(chain(code)...)
	if err != nil {
		return -1
	}
	d, reason, _ := u.Authorize(noCtx, nil)
	return int(d)*100 + len(reason)
}

// DriveCAD: kind of the ConditionsAwareDecision the union returns for the same chain.
// Reaches the iterator-using code path (collectReasonsAndErrors) for unconditional leaves.
func DriveCAD(code int) int {
	u, err := New(chain(code)...)
	if err != nil {
		return -1
	}
	d := u.ConditionsAwareAuthorize(noCtx, nil)
	k := 0
	switch {
	case d.IsAllow():
		k = 1
	case d.IsNoOpinion():
		k = 2
	case d.IsDeny():
		k = 3
	}
	return k*1000 + len(d.Reason())
}

// noCtx: golean models no `context` package function (context.Background is refused), and the
// union code never reads ctx, so a nil Context is passed.
var noCtx context.Context
