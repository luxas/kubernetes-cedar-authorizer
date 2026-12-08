import Demo.Proofs.ConditionsMap
namespace Demo
example : (⟨[1], [], [2]⟩ : ConditionsMap Nat).evaluate (fun c => if c = 2 then .true else .false) = .allow := by decide
end Demo
