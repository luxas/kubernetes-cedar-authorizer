-- Hand-written, from the Aeneas template `FunsExternal_Template.lean`: the models of the
-- functions of the Rust standard library that Aeneas's library leaves external.
-- TRUSTED: each definition below is assumed to be what the Rust function does. The two functions
-- of the Cedar adapter are `opaque` constants: no definition and no axiom; what the theorems need
-- of them is a named hypothesis (`KcaAeneas.CedarBoundary`).
module
public import Aeneas
public import KcaCore.Types
@[expose] public section
open Aeneas Aeneas.Std Result ControlFlow Error
set_option linter.dupNamespace false
set_option linter.hashCommand false
set_option linter.unusedVariables false
set_option linter.style.whitespace false
set_option linter.style.setOption false
set_option linter.style.longLine false
set_option linter.internalConstructors false
set_option maxHeartbeats 1000000
set_option maxRecDepth 2048
open kca_core

/-- [core::hash::impls::{impl core::hash::Hash for isize}::hash]: reached only through
`#[derive(Hash)]` on `Decision`. No proof uses it; it stays an axiom (`#print axioms` shows
whether a theorem depends on it). -/
@[rust_fun "core::hash::impls::{core::hash::Hash<isize>}::hash"]
axiom Isize.Insts.CoreHashHash.hash
  {H : Type _} (HasherInst : core.hash.Hasher H) : Std.Isize → H → Result H

/-- The loop of `Iterator::any` on a slice iterator: call `f` on each remaining element in order,
stop at the first `true`. `i` is the index of the head of `rest` in the slice. -/
def core.slice.iter.Iter.anyLoop {T : Type _} {F : Type _}
    (fnMutInst : core.ops.function.FnMut F T Bool) (slice : Slice T) :
    List T → Nat → F → Result (Bool × core.slice.iter.Iter T)
  | [], i, _ => ok (false, ⟨slice, i⟩)
  | x :: rest, i, f => do
    let (b, f) ← fnMutInst.call_mut f x
    if b then ok (true, ⟨slice, i + 1⟩)
    else core.slice.iter.Iter.anyLoop fnMutInst slice rest (i + 1) f

/-- [core::slice::iter::{impl core::iter::traits::iterator::Iterator<&'a T> for core::slice::iter::Iter<'a, T>}::any]:
Rust (`library/core/src/slice/iter/macros.rs`): `while let Some(x) = self.next() { if f(x) { return true; } } false`.
Model: the loop over the elements from the iterator's index on, with the slice iterator state
`(slice, index)` of Aeneas's `core.slice.iter.Iter` (`IteratorSliceIter.next` advances the index by one). -/
@[rust_fun
  "core::slice::iter::{core::iter::traits::iterator::Iterator<core::slice::iter::Iter<'a, @T>, &'a @T>}::any"]
def core.slice.iter.Iter.Insts.CoreIterTraitsIteratorIteratorSharedAT.any
  {T : Type _} {F : Type _} (opsfunctionFnMutFTupleSharedATBoolInst :
  core.ops.function.FnMut F T Bool) :
  core.slice.iter.Iter T → F → Result (Bool × (core.slice.iter.Iter T)) :=
  fun it f => core.slice.iter.Iter.anyLoop opsfunctionFnMutFTupleSharedATBoolInst it.slice
    (it.slice.val.drop it.i) it.i f

/-- [core::option::{core::option::Option<T>}::as_ref]: `&Option<T>` to `Option<&T>`; a shared
reference is its value in Aeneas's model. -/
@[rust_fun "core::option::{core::option::Option<@T>}::as_ref"]
def core.option.Option.as_ref {T : Type _} : Option T → Result (Option T) := fun o => ok o

/-- [alloc::string::{impl Clone for String}::clone]: a copy of the string, which is its value. -/
@[rust_fun "alloc::string::{core::clone::Clone<alloc::string::String>}::clone"]
def alloc.string.String.Insts.CoreCloneClone.clone : String → Result String := fun s => ok s

/-- The UTF-8 bytes of a string, as Aeneas's `toStr` computes them for literals. -/
def kca_core.utf8Bytes (s : String) : List U8 :=
  s.toByteArray.toList.map
    (fun x => ⟨ x.toNat, by cases x; simp only [UInt8.toNat_ofBitVec, UScalarTy.U8_numBits_eq, Nat.reducePow]; omega ⟩)

/-- [alloc::string::{impl PartialEq<&str> for String}::eq]: byte-wise equality
(`library/alloc/src/string.rs`, `impl_eq!`: `PartialEq::eq(&self[..], &other[..])`). -/
@[rust_fun
  "alloc::string::{core::cmp::PartialEq<alloc::string::String, &'0 str>}::eq"]
def alloc.string.String.Insts.CoreCmpPartialEqShared0Str.eq
  : String → Str → Result Bool := fun s t => ok (decide (kca_core.utf8Bytes s = t.val))

/-- [alloc::string::{impl Deref<str> for String}::deref]: the bytes of the string. A Rust `String`
has at most `isize::MAX` bytes; a Lean `String` with more than `usize::MAX` bytes is no Rust value,
and the model panics on it. -/
@[rust_fun
  "alloc::string::{core::ops::deref::Deref<alloc::string::String, str>}::deref"]
def alloc.string.String.Insts.CoreOpsDerefDerefStr.deref
  : String → Result Str := fun s =>
  if h : (kca_core.utf8Bytes s).length ≤ Usize.max then ok (Slice.from (kca_core.utf8Bytes s) h) else fail .panic

/-- [kca_core::cedar_adapter::decode]: Cedar boundary, opaque. -/
opaque cedar_adapter.decode
  : Str → Result (Option cedar_adapter.DecodedResidualPolicy) := fun _ => .div

/-- [kca_core::cedar_adapter::DecodedResidualPolicy::evaluation_outcome]: Cedar boundary, opaque. -/
opaque cedar_adapter.DecodedResidualPolicy.evaluation_outcome
  :
  cedar_adapter.DecodedResidualPolicy → cedar_adapter.ConcreteInput →
    Result decision.BooleanOrError := fun _ _ => .div
