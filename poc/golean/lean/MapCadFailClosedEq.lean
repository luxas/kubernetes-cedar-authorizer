import MapCadFailClosedA
import MapCadFailClosedB

/-!
# `UnconditionalPartsOrFailClosed` on a `ConditionsMap` decision: decision and nil error

Combines the eight per-shape theorems of `MapCadFailClosedA.lean` and `MapCadFailClosedB.lean`.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-- Bound 1 here, not 2; see `MapCadFailClosedA.lean` for why. Combines the eight shapes. -/
theorem mapUnconditionalPartsOrFailClosed_eq (m : authorizer.ConditionsMap) (h : Small 1 m) :
    FailClosedAgrees m := by
  obtain ⟨ds, ns, ws⟩ := m
  obtain ⟨hd, hn, hw⟩ := h
  simp only at hd hn hw
  -- the eight goals come in the order of the theorems' names (deny, then NoOpinion, then allow)
  upto1 ds using hd <;> upto1 ns using hn <;> upto1 ws using hw
  · exact failClosed_000
  · exact failClosed_001 _
  · exact failClosed_010 _
  · exact failClosed_011 _ _
  · exact failClosed_100 _
  · exact failClosed_101 _ _
  · exact failClosed_110 _ _
  · exact failClosed_111 _ _ _

end Poc.Core
