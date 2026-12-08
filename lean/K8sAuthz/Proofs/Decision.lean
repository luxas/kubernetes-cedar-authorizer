import K8sAuthz.Spec.Decision

/-! # Proofs for `K8sAuthz.Spec.Decision`: facts about `DecisionSet` used by the other proofs -/

namespace K8sAuthz

namespace DecisionSet

theorem has_singleton (d e : Decision) : (singleton d).has e = decide (d = e) := by
  cases d <;> cases e <;> rfl

theorem theOnly_has {s : DecisionSet} {d e : Decision} (h : s.theOnly = some d) (he : s.has e = true) :
    e = d := by
  rcases s with ⟨a, b, c⟩
  cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> simp_all [theOnly, has]

theorem theOnly_mem {s : DecisionSet} {d : Decision} (h : s.theOnly = some d) : s.has d = true := by
  rcases s with ⟨a, b, c⟩
  cases a <;> cases b <;> cases c <;> cases d <;> simp_all [theOnly, has]

theorem theOnly_singleton (d : Decision) : (singleton d).theOnly = some d := by
  cases d <;> rfl

end DecisionSet

theorem firstNonNoOpinion_noOpinion_left (y : Decision) : firstNonNoOpinion .noOpinion y = y := rfl

theorem firstNonNoOpinion_of_ne {x : Decision} (h : x ≠ .noOpinion) (y : Decision) :
    firstNonNoOpinion x y = x := by
  simp [firstNonNoOpinion, h]

end K8sAuthz
