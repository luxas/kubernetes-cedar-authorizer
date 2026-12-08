// Package main is a tiny hand-written package in the style of the K8s
// authorizer code: a Decision enum, a struct with methods, a switch, a loop
// over a slice and an error. It is the smoke test for the golean frontend.
package main

import (
	"errors"
	"fmt"
)

type Decision int

const (
	DecisionDeny Decision = iota
	DecisionAllow
	DecisionNoOpinion
)

func (d Decision) String() string {
	switch d {
	case DecisionDeny:
		return "Deny"
	case DecisionAllow:
		return "Allow"
	case DecisionNoOpinion:
		return "NoOpinion"
	}
	return "?"
}

type Result struct {
	Decision Decision
	Reason   string
}

var errNoAuthorizers = errors.New("no authorizers")

// Union returns the first non-NoOpinion decision (like authorizer union).
func Union(ds []Decision) (Result, error) {
	if len(ds) == 0 {
		return Result{DecisionNoOpinion, ""}, errNoAuthorizers
	}
	for i, d := range ds {
		if d != DecisionNoOpinion {
			return Result{d, fmt.Sprintf("authorizer %d", i)}, nil
		}
	}
	return Result{DecisionNoOpinion, "none"}, nil
}

func (r Result) IsAllowed() bool { return r.Decision == DecisionAllow }

// Drive is the int-in/int-out entry for the interpreter: code encodes 3 decisions.
func Drive(code int) int {
	ds := []Decision{Decision(code % 3), Decision((code / 3) % 3), Decision((code / 9) % 3)}
	r, err := Union(ds)
	if err != nil {
		return -1
	}
	if r.IsAllowed() {
		return 100 + len(r.Reason)
	}
	return int(r.Decision)
}

func main() {
	for c := 0; c < 27; c++ {
		fmt.Printf("Drive %d %d\n", c, Drive(c))
	}
}
