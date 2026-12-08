import Heap

/-!
# `UnconditionalPartsOrFailClosed` on a `ConditionsMap` decision, one shape per theorem (part A: no deny condition)

This Go branch formats its reason with `fmt.Sprintf` and `%v` of the sorted possible outcomes.
One kernel evaluation of it takes about 80 s and 12 GB, so each shape is its own theorem, and the
bound is 1 condition per effect, not 2. The eight shapes (each effect empty or not) are the ones
the Go code distinguishes. `MapCadSplitEq.lean` combines them.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

set_option maxHeartbeats 0 in
theorem failClosed_000 : FailClosedAgrees ⟨[], [], []⟩ := by
  kernel_rfl

set_option maxHeartbeats 0 in
theorem failClosed_001 (w : authorizer.Condition) : FailClosedAgrees ⟨[], [], [w]⟩ := by
  kernel_rfl

set_option maxHeartbeats 0 in
theorem failClosed_010 (n : authorizer.Condition) : FailClosedAgrees ⟨[], [n], []⟩ := by
  kernel_rfl

set_option maxHeartbeats 0 in
theorem failClosed_011 (n w : authorizer.Condition) : FailClosedAgrees ⟨[], [n], [w]⟩ := by
  kernel_rfl

end Poc.Core
