package authorizer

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

// SumMap / SumUnion fold every scenario into one number (exhaustive differential in one run).
func SumMap() int {
	s := 0
	for c := 0; c < 54; c++ {
		s = s*31 + DriveMap(c)
		s %= 1000003
	}
	return s
}

func SumUnion() int {
	s := 0
	for c := 0; c < 686; c++ {
		s = s*31 + DriveUnion(c)
		s %= 1000003
	}
	return s
}
