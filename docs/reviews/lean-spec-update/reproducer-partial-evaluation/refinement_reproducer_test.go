/*
Reproducer: partial evaluation of a ConditionsMap is not a refinement.

Property under test (refinement). Let o be a total interpretation of the
conditions (every condition is true, false, or an error). Let p be a partial
evaluator that is SOUND with respect to o: whenever p returns a result other
than "unevaluatable", it is the result o gives. Then evaluating a decision
partially with p, and the remainder with o, must give the same Decision as
evaluating everything with o:

	full(partial(d, p), o) == full(d, o)

A second, weaker property is measured as well (error output): the error returned
next to the Decision is the same in both evaluation orders.

This file is compiled into the real package
k8s.io/apiserver/pkg/authorization/authorizer through `go test -overlay`
(see run.sh). It uses only exported API.
*/
package authorizer_test

import (
	"context"
	"errors"
	"fmt"
	"sort"
	"strings"
	"testing"

	"k8s.io/apiserver/pkg/authorization/authorizer"
)

// result is what an interpretation says about one condition.
type result int

const (
	resultFalse result = iota
	resultTrue
	resultError
)

func (r result) String() string { return [...]string{"false", "true", "error"}[r] }

func (r result) toConditionEvaluationResult() authorizer.ConditionEvaluationResult {
	switch r {
	case resultTrue:
		return authorizer.ConditionEvaluationResultBoolean(true)
	case resultFalse:
		return authorizer.ConditionEvaluationResultBoolean(false)
	default:
		return authorizer.ConditionEvaluationResultError(errors.New("evaluation error"))
	}
}

// totalInterpretation is o: it answers for every condition, never "unevaluatable".
func totalInterpretation(o map[string]result) authorizer.MaybeEvaluateConditionFunc {
	return func(_ context.Context, c authorizer.Condition, _ authorizer.ConditionsData) authorizer.ConditionEvaluationResult {
		return o[c.GetID()].toConditionEvaluationResult()
	}
}

// soundPartialEvaluator is p: for the conditions in `evaluates` it answers exactly what o
// answers, for every other condition it answers "unevaluatable". It is sound by construction.
func soundPartialEvaluator(o map[string]result, evaluates map[string]bool) authorizer.MaybeEvaluateConditionFunc {
	return func(_ context.Context, c authorizer.Condition, _ authorizer.ConditionsData) authorizer.ConditionEvaluationResult {
		if !evaluates[c.GetID()] {
			return authorizer.ConditionsEvaluationResultUnevaluatable()
		}
		return o[c.GetID()].toConditionEvaluationResult()
	}
}

// fullWithError evaluates d with a total interpretation and returns the unconditional Decision
// and the text of the error returned with it ("" for a nil error).
func fullWithError(t *testing.T, d authorizer.ConditionsAwareDecision, o map[string]result) (authorizer.Decision, string) {
	t.Helper()
	evaluated := authorizer.PartiallyEvaluateConditionsAwareDecision(context.Background(), d, nil, totalInterpretation(o))
	if !evaluated.IsUnconditional() {
		t.Fatalf("a total interpretation left a conditional decision: %v", evaluated)
	}
	decision, _, err := evaluated.UnconditionalPartsOrError()
	if err != nil {
		return decision, err.Error()
	}
	return decision, ""
}

// full is fullWithError without the error text.
func full(t *testing.T, d authorizer.ConditionsAwareDecision, o map[string]result) authorizer.Decision {
	t.Helper()
	decision, _ := fullWithError(t, d, o)
	return decision
}

func partial(d authorizer.ConditionsAwareDecision, o map[string]result, evaluates map[string]bool) authorizer.ConditionsAwareDecision {
	return authorizer.PartiallyEvaluateConditionsAwareDecision(context.Background(), d, nil, soundPartialEvaluator(o, evaluates))
}

func conditions(ids ...string) []authorizer.Condition {
	out := make([]authorizer.Condition, 0, len(ids))
	for _, id := range ids {
		out = append(out, authorizer.GenericCondition{ID: id})
	}
	return out
}

func decisionName(d authorizer.Decision) string {
	switch d {
	case authorizer.DecisionAllow:
		return "Allow"
	case authorizer.DecisionDeny:
		return "Deny"
	case authorizer.DecisionNoOpinion:
		return "NoOpinion"
	}
	return fmt.Sprintf("Decision(%d)", d)
}

// rank orders decisions by permissiveness: Deny < NoOpinion < Allow.
func rank(d authorizer.Decision) int {
	switch d {
	case authorizer.DecisionDeny:
		return 0
	case authorizer.DecisionNoOpinion:
		return 1
	default:
		return 2
	}
}

// TestRefinementCounterexampleConditionsMap is the smallest failing case.
//
//	Allow conditions: [a1, a2]
//	o:  a1 = error, a2 = true        (full evaluation: a2 is true, true > error, so Allow)
//	p:  a1 = error, a2 = unevaluatable   (sound: its only answer, for a1, is o's answer)
func TestRefinementCounterexampleConditionsMap(t *testing.T) {
	d := authorizer.ConditionsAwareDecisionConditionsMap(nil, nil, conditions("example.com/a1", "example.com/a2"))
	o := map[string]result{"example.com/a1": resultError, "example.com/a2": resultTrue}
	evaluates := map[string]bool{"example.com/a1": true}

	direct := full(t, d, o)
	refined := partial(d, o, evaluates)
	viaPartial := full(t, refined, o)

	t.Logf("full(d, o)             = %s", decisionName(direct))
	t.Logf("partial(d, p)          = %v", refined)
	t.Logf("full(partial(d, p), o) = %s", decisionName(viaPartial))
	if direct != viaPartial {
		t.Errorf("refinement violated: full evaluation gives %s, partial then full gives %s",
			decisionName(direct), decisionName(viaPartial))
	}
}

// TestRefinementCounterexampleUnion shows the same step inside a union turning an Allow into
// an unconditional Deny: the first authorizer's Allow is lost, so the second one's Deny wins.
func TestRefinementCounterexampleUnion(t *testing.T) {
	var union authorizer.ConditionsAwareDecisionUnion
	union.Add("first", authorizer.ConditionsAwareDecisionConditionsMap(nil, nil, conditions("example.com/a1", "example.com/a2")))
	union.Add("second", authorizer.ConditionsAwareDecisionDeny("second authorizer denies", nil))
	d := union.ToDecision()

	o := map[string]result{"example.com/a1": resultError, "example.com/a2": resultTrue}
	evaluates := map[string]bool{"example.com/a1": true}

	direct := full(t, d, o)
	refined := partial(d, o, evaluates)
	viaPartial := full(t, refined, o)

	t.Logf("full(d, o)             = %s", decisionName(direct))
	t.Logf("partial(d, p)          = %v", refined)
	t.Logf("full(partial(d, p), o) = %s", decisionName(viaPartial))
	if direct != viaPartial {
		t.Errorf("refinement violated: full evaluation gives %s, partial then full gives %s",
			decisionName(direct), decisionName(viaPartial))
	}
}

// TestRefinementAllowErrorIsStillReported guards the error output of the fix. Allow conditions
// [a1, a2]; a1 errors, a2 is unevaluatable for p and false for o. Full evaluation reports
// NoOpinion together with a1's error. Partial then full must report the same error: a fix that
// dropped the errored condition from the residual ConditionsMap would lose it.
func TestRefinementAllowErrorIsStillReported(t *testing.T) {
	d := authorizer.ConditionsAwareDecisionConditionsMap(nil, nil, conditions("example.com/a1", "example.com/a2"))
	o := map[string]result{"example.com/a1": resultError, "example.com/a2": resultFalse}
	evaluates := map[string]bool{"example.com/a1": true}

	direct, directErr := fullWithError(t, d, o)
	refined := partial(d, o, evaluates)
	viaPartial, viaPartialErr := fullWithError(t, refined, o)

	t.Logf("full(d, o)             = %s, error %q", decisionName(direct), directErr)
	t.Logf("partial(d, p)          = %v", refined)
	t.Logf("full(partial(d, p), o) = %s, error %q", decisionName(viaPartial), viaPartialErr)
	if direct != viaPartial {
		t.Errorf("refinement violated: full evaluation gives %s, partial then full gives %s", decisionName(direct), decisionName(viaPartial))
	}
	if directErr == "" {
		t.Fatalf("vacuous: full evaluation reported no error")
	}
	if directErr != viaPartialErr {
		t.Errorf("error output differs: full evaluation reports %q, partial then full reports %q", directErr, viaPartialErr)
	}
}

// TestRefinementExhaustive checks the property for every ConditionsMap with up to two
// conditions per effect, every total interpretation o, and every sound partial evaluator p.
func TestRefinementExhaustive(t *testing.T) {
	const maxPerEffect = 2
	checked, violations, morePermissive := 0, 0, 0
	histogram := map[string]int{}
	errorDifferences := map[string]int{}
	var firstViolation, firstErrorDifference string

	for nDeny := 0; nDeny <= maxPerEffect; nDeny++ {
		for nNoOpinion := 0; nNoOpinion <= maxPerEffect; nNoOpinion++ {
			for nAllow := 0; nAllow <= maxPerEffect; nAllow++ {
				var ids []string
				name := func(effect string, i int) string {
					id := fmt.Sprintf("example.com/%s%d", effect, i+1)
					ids = append(ids, id)
					return id
				}
				var deny, noOpinion, allow []string
				for i := 0; i < nDeny; i++ {
					deny = append(deny, name("deny", i))
				}
				for i := 0; i < nNoOpinion; i++ {
					noOpinion = append(noOpinion, name("noopinion", i))
				}
				for i := 0; i < nAllow; i++ {
					allow = append(allow, name("allow", i))
				}
				d := authorizer.ConditionsAwareDecisionConditionsMap(conditions(deny...), conditions(noOpinion...), conditions(allow...))

				interpretations := 1
				for range ids {
					interpretations *= 3
				}
				for code := 0; code < interpretations; code++ {
					o := map[string]result{}
					rest := code
					for _, id := range ids {
						o[id] = result(rest % 3)
						rest /= 3
					}
					direct, directErr := fullWithError(t, d, o)

					for mask := 0; mask < 1<<len(ids); mask++ {
						evaluates := map[string]bool{}
						for i, id := range ids {
							evaluates[id] = mask&(1<<i) != 0
						}
						viaPartial, viaPartialErr := fullWithError(t, partial(d, o, evaluates), o)
						checked++
						if viaPartial == direct && viaPartialErr != directErr {
							errorDifferences[decisionName(direct)]++
							if firstErrorDifference == "" {
								firstErrorDifference = fmt.Sprintf("%s: full reports %q, partial then full reports %q",
									describe(deny, noOpinion, allow, o, evaluates), directErr, viaPartialErr)
							}
						}

						// One-sided safety: never more permissive, and a Deny is never lost.
						if rank(viaPartial) > rank(direct) || (direct == authorizer.DecisionDeny && viaPartial != authorizer.DecisionDeny) {
							morePermissive++
						}
						if viaPartial == direct {
							continue
						}
						violations++
						histogram[decisionName(direct)+" -> "+decisionName(viaPartial)]++
						if firstViolation == "" {
							firstViolation = describe(deny, noOpinion, allow, o, evaluates)
						}
					}
				}
			}
		}
	}

	t.Logf("checked %d (map, interpretation, sound partial evaluator) triples", checked)
	t.Logf("refinement violations: %d", violations)
	keys := make([]string, 0, len(histogram))
	for k := range histogram {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	for _, k := range keys {
		t.Logf("  full -> partial then full: %s: %d", k, histogram[k])
	}
	t.Logf("cases where partial evaluation is MORE permissive, or loses a Deny: %d", morePermissive)
	// Measured, not asserted: same Decision but a different error next to it.
	for _, k := range []string{"Deny", "NoOpinion", "Allow"} {
		t.Logf("same decision %s, different error output: %d", k, errorDifferences[k])
	}
	if firstErrorDifference != "" {
		t.Logf("first error output difference: %s", firstErrorDifference)
	}
	if checked == 0 {
		t.Fatal("vacuous: nothing was checked")
	}
	if morePermissive != 0 {
		t.Errorf("partial evaluation was more permissive than full evaluation in %d cases", morePermissive)
	}
	if violations != 0 {
		t.Errorf("refinement violated in %d of %d cases; first: %s", violations, checked, firstViolation)
	}
}

// TestRefinementExhaustiveUnion checks the property for unions of two ConditionsMaps drawn from
// a few small shapes, again for every total interpretation and every sound partial evaluator.
func TestRefinementExhaustiveUnion(t *testing.T) {
	type shape struct{ deny, noOpinion, allow int }
	shapes := []shape{{0, 0, 1}, {0, 0, 2}, {1, 0, 0}, {1, 0, 1}, {0, 1, 1}}
	checked, violations, morePermissive := 0, 0, 0
	histogram := map[string]int{}

	for _, first := range shapes {
		for _, second := range shapes {
			var ids []string
			build := func(authorizerName string, sh shape) authorizer.ConditionsAwareDecision {
				list := func(effect string, n int) []authorizer.Condition {
					var out []string
					for i := 0; i < n; i++ {
						id := fmt.Sprintf("example.com/%s-%s%d", authorizerName, effect, i+1)
						ids = append(ids, id)
						out = append(out, id)
					}
					return conditions(out...)
				}
				return authorizer.ConditionsAwareDecisionConditionsMap(list("deny", sh.deny), list("noopinion", sh.noOpinion), list("allow", sh.allow))
			}
			var union authorizer.ConditionsAwareDecisionUnion
			union.Add("first", build("first", first))
			union.Add("second", build("second", second))
			d := union.ToDecision()
			if !d.IsUnion() {
				t.Fatalf("expected a union, got %v", d)
			}

			interpretations := 1
			for range ids {
				interpretations *= 3
			}
			for code := 0; code < interpretations; code++ {
				o := map[string]result{}
				rest := code
				for _, id := range ids {
					o[id] = result(rest % 3)
					rest /= 3
				}
				direct := full(t, d, o)
				for mask := 0; mask < 1<<len(ids); mask++ {
					evaluates := map[string]bool{}
					for i, id := range ids {
						evaluates[id] = mask&(1<<i) != 0
					}
					viaPartial := full(t, partial(d, o, evaluates), o)
					checked++
					if rank(viaPartial) > rank(direct) || (direct == authorizer.DecisionDeny && viaPartial != authorizer.DecisionDeny) {
						morePermissive++
					}
					if viaPartial != direct {
						violations++
						histogram[decisionName(direct)+" -> "+decisionName(viaPartial)]++
					}
				}
			}
		}
	}

	t.Logf("checked %d (union of two maps, interpretation, sound partial evaluator) triples", checked)
	t.Logf("refinement violations: %d", violations)
	keys := make([]string, 0, len(histogram))
	for k := range histogram {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	for _, k := range keys {
		t.Logf("  full -> partial then full: %s: %d", k, histogram[k])
	}
	t.Logf("cases where partial evaluation is MORE permissive, or loses a Deny: %d", morePermissive)
	if checked == 0 {
		t.Fatal("vacuous: nothing was checked")
	}
	if morePermissive != 0 {
		t.Errorf("partial evaluation was more permissive than full evaluation in %d cases", morePermissive)
	}
	if violations != 0 {
		t.Errorf("refinement violated in %d of %d cases", violations, checked)
	}
}

func describe(deny, noOpinion, allow []string, o map[string]result, evaluates map[string]bool) string {
	show := func(effect string, ids []string) string {
		parts := make([]string, 0, len(ids))
		for _, id := range ids {
			p := "unevaluatable"
			if evaluates[id] {
				p = o[id].String()
			}
			parts = append(parts, fmt.Sprintf("%s(o=%s, p=%s)", strings.TrimPrefix(id, "example.com/"), o[id], p))
		}
		return effect + "=[" + strings.Join(parts, ", ") + "]"
	}
	return show("deny", deny) + " " + show("noOpinion", noOpinion) + " " + show("allow", allow)
}
