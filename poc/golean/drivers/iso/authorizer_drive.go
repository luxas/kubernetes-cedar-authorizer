package authorizer

import (
	"context"
	"errors"
)

// Differential driver (poc/golean) for the ISOLATED tree (isolate/golean.json): the scenarios of
// drivers/authorizer_drive.go plus DriveEval and DrivePartial, which run the code that iterates
// (ConditionsMap.Evaluate, PartiallyEvaluateConditionsAwareDecision).
// Differential driver (poc/golean). Pure int -> int entry points over the REAL
// authorizer code: golean's CLI passes only int/bool/pointer arguments, so scenarios
// are encoded in an int. This file is the only code written for the PoC in this package.

func maskOf(set interface{ Has(Decision) bool }) int {
	m := 0
	if set.Has(DecisionDeny) {
		m |= 1
	}
	if set.Has(DecisionAllow) {
		m |= 2
	}
	if set.Has(DecisionNoOpinion) {
		m |= 4
	}
	return m
}

func kindOf(d ConditionsAwareDecision) int {
	switch {
	case d.IsAllow():
		return 1
	case d.IsNoOpinion():
		return 2
	case d.IsDeny():
		return 3
	case d.IsConditionsMap():
		return 4
	case d.IsUnion():
		return 5
	}
	return 0
}

func conds(prefix string, n int) []Condition {
	var cs []Condition
	for i := 0; i < n; i++ {
		id := prefix
		if i == 1 {
			id = prefix + "b"
		}
		cs = append(cs, GenericCondition{ID: id, Condition: "c"})
	}
	return cs
}

// mapDecision builds a ConditionsMap decision from code: counts of deny/noopinion/allow
// conditions (0..2 each) and a "duplicate ID" flag.
func mapDecision(code int) ConditionsAwareDecision {
	nd, nn, na, dup := code%3, (code/3)%3, (code/9)%3, (code/27)%2
	deny, noop, allow := conds("d", nd), conds("n", nn), conds("a", na)
	if dup == 1 && nd > 0 && na > 0 {
		allow = conds("d", na) // same IDs as the deny conditions
	}
	return ConditionsAwareDecisionConditionsMap(deny, noop, allow)
}

// DriveMap: kind*64 + failureDecision*8 + possibleDecisionsMask, of a constructed map decision (0..53).
func DriveMap(code int) int {
	d := mapDecision(code)
	return kindOf(d)*64 + int(d.FailureDecision())*8 + maskOf(d.PossibleDecisions())
}

// leaf code 0..6: Allow, Deny, NoOpinion, or one of four ConditionsMap shapes.
func leaf(c int) ConditionsAwareDecision {
	switch c {
	case 0:
		return ConditionsAwareDecisionAllow("r", nil)
	case 1:
		return ConditionsAwareDecisionDeny("r", nil)
	case 2:
		return ConditionsAwareDecisionNoOpinion("r", nil)
	case 3:
		return mapDecision(1) // 1 deny condition
	case 4:
		return mapDecision(9) // 1 allow condition
	case 5:
		return mapDecision(1 + 9) // deny + allow
	}
	return mapDecision(3 + 9) // noop + allow
}

// DriveUnion adds up to three named sub-decisions (code: 3 leaf digits base 7, name pattern
// bit) to a ConditionsAwareDecisionUnion and returns
// containsUnconditional*64 + failure*8 + possibleMask, plus 1000 * number of recorded errors (via ToDecision-free path).
func DriveUnion(code int) int {
	u := &ConditionsAwareDecisionUnion{}
	names := []string{"a", "b", "c"}
	if (code/343)%2 == 1 {
		names = []string{"a", "a", "c"} // duplicate authorizer name
	}
	c := code % 343
	for i := 0; i < 3; i++ {
		u.Add(names[i], leaf(c%7))
		c /= 7
	}
	r := int(u.FailureDecision())*8 + maskOf(u.PossibleDecisions())
	if u.ContainsUnconditionalAllowOrDeny() {
		r += 64
	}
	return r
}

// DriveEval evaluates a ConditionsMap decision. code = map shape (0..26: number of deny,
// no-opinion and allow conditions, base 3) + 27 * mode, where mode says, base 3, what the deny,
// no-opinion and allow conditions evaluate to (0 false, 1 true, 2 error). Result: the decision,
// whether an error came back, and the lengths of the reason and of the error text.
func DriveEval(code int) int {
	d := mapDecision(code % 27)
	if !d.IsConditionsMap() {
		return -1 - kindOf(d)
	}
	m := code / 27
	eval := func(ctx context.Context, c Condition, data ConditionsData) (bool, error) {
		mode := (m / 9) % 3
		switch c.GetID()[0] {
		case 'd':
			mode = m % 3
		case 'n':
			mode = (m / 3) % 3
		}
		switch mode {
		case 0:
			return false, nil
		case 1:
			return true, nil
		}
		return false, errors.New("evaluation failed")
	}
	dec, reason, err := d.ConditionsMap().Evaluate(nil, nil, eval)
	r := int(dec) + 100*len(reason)
	if err != nil {
		r += 10 + 100000*len(err.Error())
	}
	return r
}

// DrivePartial builds the union of three leaves (as DriveUnion) and partially evaluates it.
// code = leaves (0..342) + 343 * mode: every condition evaluates to false (0), true (1), or
// cannot be evaluated (2). Result: kind, failure decision and possible decisions of the outcome.
func DrivePartial(code int) int {
	u := &ConditionsAwareDecisionUnion{}
	c := code % 343
	for _, name := range []string{"a", "b", "c"} {
		u.Add(name, leaf(c%7))
		c /= 7
	}
	mode := code / 343
	maybe := func(ctx context.Context, c Condition, data ConditionsData) ConditionEvaluationResult {
		switch mode {
		case 0:
			return ConditionEvaluationResultBoolean(false)
		case 1:
			return ConditionEvaluationResultBoolean(true)
		}
		return ConditionsEvaluationResultUnevaluatable()
	}
	d := PartiallyEvaluateConditionsAwareDecision(nil, u.ToDecision(), nil, maybe)
	return kindOf(d)*64 + int(d.FailureDecision())*8 + maskOf(d.PossibleDecisions()) + 1000*len(d.Reason())
}
