import Heap

/-!
# `UnconditionalPartsOrFailClosed` on a `ConditionsMap` decision, one shape per theorem (part B: one deny condition)

This Go branch formats its reason with `fmt.Sprintf` and `%v` of the sorted possible outcomes.
One kernel evaluation of it takes about 80 s and 12 GB, so each shape is its own theorem, and the
bound is 1 condition per effect, not 2. The eight shapes (each effect empty or not) are the ones
the Go code distinguishes. `MapCadSplitEq.lean` combines them.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

set_option maxHeartbeats 0 in
theorem failClosed_100 (d : authorizer.Condition) : FailClosedAgrees ⟨[d], [], []⟩ := by
  kernel_rfl

set_option maxHeartbeats 0 in
theorem failClosed_101 (d w : authorizer.Condition) : FailClosedAgrees ⟨[d], [], [w]⟩ := by
  kernel_rfl

set_option maxHeartbeats 0 in
theorem failClosed_110 (d n : authorizer.Condition) : FailClosedAgrees ⟨[d], [n], []⟩ := by
  kernel_rfl

set_option maxHeartbeats 0 in
theorem failClosed_111 (d n w : authorizer.Condition) : FailClosedAgrees ⟨[d], [n], [w]⟩ := by
  kernel_rfl

end Poc.Core
