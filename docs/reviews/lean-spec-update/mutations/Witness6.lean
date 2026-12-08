import K8sAuthz.Spec.Authorizer
open K8sAuthz

/-- Under mutation 6 (`plainRefinements` accepts any map) the recipe `LawfulOfPlain` is false: the
toy authorizer satisfies its premises, but a map with a Deny condition is now a refinement and
evaluates to Deny where `full` allows. -/
abbrev boolWorld : World := ⟨Option Bool, Bool, fun a d => a = none ∨ a = some d⟩
def condition : Condition Bool := { id := "example.com/data-is-true" }
def toyFull : boolWorld.Attributes → boolWorld.ConditionsData → Decision :=
  fun _ (d : Bool) => if d then .allow else .noOpinion
def toyAuthorizer : Authorizer boolWorld where
  authorize a := match a with
    | some true => .allow
    | _ => .noOpinion
  conditionsAwareAuthorize a := match a with
    | some true => .unconditional .allow
    | some false => .unconditional .noOpinion
    | none => .conditionsMap ⟨[], [], [condition]⟩
  evaluateConditions x d := match x with
    | .conditionsMap m => m.evaluate (fun _ => if d then .true else .false)
    | x => x.failureDecision
  interpretation := fun (d : Bool) => some (fun _ => if d then .true else .false)

theorem recipe_false : ¬ LawfulOfPlain := by
  intro h
  have hL := @h boolWorld (fun _ _ => True) toyFull toyAuthorizer
    (by intro a; cases a with
        | none => decide
        | some b => cases b <;> decide)
    (by intro a; cases a with
        | none => decide
        | some b => cases b <;> decide)
    (by intro a inner h; cases a with
        | none => cases h
        | some b => cases b <;> cases h)
    (by intro h; exact absurd rfl (h none _))
    (by
      intro a d m f _ hissued _ c hmem
      left
      cases a with
      | none =>
        injection hissued with hissued
        subst hissued
        have hc : c = condition := by simpa [ConditionsMap.all] using hmem
        subst hc
        rfl
      | some b => cases b <;> cases hissued)
    (by intro a d decision hc h
        cases a with
        | none => cases h
        | some b =>
          have hd : b = d := by
            rcases hc with hc | hc
            · cases hc
            · exact Option.some.inj hc
          subst hd
          cases b <;> cases h <;> rfl)
    (by intro a d m hc h
        cases a with
        | none =>
          injection h with h
          subst h
          exact ⟨_, rfl, by cases d <;> rfl⟩
        | some b => cases b <;> cases h)
    (by intro d f m h
        injection h with h
        subst h
        rfl)
  have hbad := hL.exactEvaluate none true (Or.inl rfl) trivial (.conditionsMap ⟨[condition], [], []⟩)
    (Or.inr ⟨_, rfl⟩) rfl
  revert hbad
  decide
#print axioms recipe_false
