// Package core is the root package of the "core types" case (poc/golean). It is the only
// hand-written Go in that case; everything it imports is produced by tools/isolate from the
// pinned Kubernetes source (isolate/core.json). No theorem is about a function of this package:
// the theorems call the Kubernetes functions directly. This package provides the error type
// the theorems pass in, and Observe, used for the sample runs against real Go.
package core

import (
	"k8s_io/apiserver/pkg/authorization/authorizer"
)

// StrErr is an error whose whole state is its message, so an error value of this type holds no
// reference into the heap.
type StrErr string

func (e StrErr) Error() string { return string(e) }

func errOf(has bool, msg string) error {
	if has {
		return StrErr(msg)
	}
	return nil
}

func b2i(b bool) int {
	if b {
		return 1
	}
	return 0
}

func mask(d authorizer.ConditionsAwareDecision) int {
	m := 0
	s := d.PossibleDecisions()
	if s.Has(authorizer.DecisionDeny) {
		m |= 1
	}
	if s.Has(authorizer.DecisionAllow) {
		m |= 2
	}
	if s.Has(authorizer.DecisionNoOpinion) {
		m |= 4
	}
	return m*10 + s.Len()
}

// Observe builds an unconditional decision with the constructor chosen by ctor (0 Deny, 1 Allow,
// 2 NoOpinion, 3 FromParts(decision)) and reads it back through every method the theorems cover.
// flags packs the boolean methods, one decimal digit each, in the order IsAllow, IsNoOpinion,
// IsDeny, IsConditionsMap, IsUnion, IsUnconditional, ContainsUnconditionalAllowOrDeny.
func Observe(ctor, decision int, reason string, hasErr bool, errMsg string) (
	flags int, outReason string, errIsNil bool, errText string,
	possible int, failure int, failureName string,
	partsE int, partsEReason string, partsEErrNil bool,
	partsF int, partsFReason string, partsFErrNil bool,
	mapLen int,
) {
	err := errOf(hasErr, errMsg)
	var d authorizer.ConditionsAwareDecision
	switch ctor {
	case 0:
		d = authorizer.ConditionsAwareDecisionDeny(reason, err)
	case 1:
		d = authorizer.ConditionsAwareDecisionAllow(reason, err)
	case 2:
		d = authorizer.ConditionsAwareDecisionNoOpinion(reason, err)
	default:
		d = authorizer.ConditionsAwareDecisionFromParts(authorizer.Decision(decision), reason, err)
	}
	for _, b := range []bool{d.IsAllow(), d.IsNoOpinion(), d.IsDeny(), d.IsConditionsMap(), d.IsUnion(),
		d.IsUnconditional(), d.ContainsUnconditionalAllowOrDeny()} {
		flags = flags*10 + b2i(b)
	}
	outReason = d.Reason()
	errIsNil = d.Error() == nil
	if e := d.Error(); e != nil {
		errText = e.Error()
	}
	possible = mask(d)
	failure = int(d.FailureDecision())
	failureName = d.FailureDecision().String()
	pe, per, pee := d.UnconditionalPartsOrError()
	partsE, partsEReason, partsEErrNil = int(pe), per, pee == nil
	pf, pfr, pfe := d.UnconditionalPartsOrFailClosed()
	partsF, partsFReason, partsFErrNil = int(pf), pfr, pfe == nil
	cm := d.ConditionsMap()
	mapLen = cm.Length()
	return
}

// ObserveEval reads a ConditionEvaluationResult built by the constructor chosen by ctor
// (0 Boolean(b), 1 Error(err), 2 Unevaluatable) through its methods: the four predicates as
// decimal digits (IsTrue, IsFalse, IsError, IsUnevaluatable), and the error text.
func ObserveEval(ctor int, b bool, hasErr bool, errMsg string) (flags int, errIsNil bool, errText string) {
	var r authorizer.ConditionEvaluationResult
	switch ctor {
	case 0:
		r = authorizer.ConditionEvaluationResultBoolean(b)
	case 1:
		r = authorizer.ConditionEvaluationResultError(errOf(hasErr, errMsg))
	default:
		r = authorizer.ConditionsEvaluationResultUnevaluatable()
	}
	for _, x := range []bool{r.IsTrue(), r.IsFalse(), r.IsError(), r.IsUnevaluatable()} {
		flags = flags*10 + b2i(x)
	}
	errIsNil = r.Error() == nil
	if e := r.Error(); e != nil {
		errText = e.Error()
	}
	return
}
