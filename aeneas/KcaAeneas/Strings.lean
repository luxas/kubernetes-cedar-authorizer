import KcaAeneas.Correspondence

/-!
# `KcaAeneas.Strings`: Rust `String == &str` is Lean string equality

About the model of `PartialEq<&str> for String` in `Extracted/KcaCore/FunsExternal.lean`: comparing
the UTF-8 bytes of two strings is comparing the strings.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result

theorem byteArray_toList_eq (bs : ByteArray) : bs.toList = bs.data.toList := by
  have loop : ∀ (i : Nat) (r : List UInt8), ByteArray.toList.loop bs i r = r.reverse ++ bs.data.toList.drop i := by
    intro i r
    fun_induction ByteArray.toList.loop bs i r with
    | case1 i r h ih =>
      rw [ih]
      have hi : i < bs.data.toList.length := by rw [Array.length_toList]; exact h
      rw [List.drop_eq_getElem_cons hi]
      have hget : bs.get! i = bs.data.toList[i] := by
        rcases bs with ⟨data⟩
        simp only [ByteArray.get!, Array.getElem_toList]
        exact getElem!_pos data i (by simpa using hi)
      rw [hget]
      simp
    | case2 i r h =>
      have : bs.data.toList.length ≤ i := by rw [Array.length_toList]; exact Nat.le_of_not_lt h
      rw [List.drop_eq_nil_of_le this]
      simp
  simp [ByteArray.toList, loop]

theorem utf8Bytes_inj {s t : String} (h : kca_core.utf8Bytes s = kca_core.utf8Bytes t) : s = t := by
  unfold kca_core.utf8Bytes at h
  have hmap := List.map_injective_iff.mpr (fun (x y : UInt8) hxy => by
    have := congrArg UScalar.val hxy
    simp at this
    exact UInt8.toNat_inj.mp this) h
  rw [byteArray_toList_eq, byteArray_toList_eq] at hmap
  apply String.toByteArray_inj.mp
  cases hs : s.toByteArray
  cases ht : t.toByteArray
  rw [hs, ht] at hmap
  simp at hmap
  rw [hmap]

end KcaAeneas
