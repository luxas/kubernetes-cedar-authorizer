import K8sAuthz.Bridge
import K8sAuthz.BridgePartialEvaluation
import union.union_properties
import authorizer.conditionsunion_properties

/-!
# `K8sAuthz.BridgeUnion`: the mirror's union handler is the specification's union

The mirror's `union.unionAuthzHandler` (Go `pkg/authorization/union/union.go`) is compared with
`K8sAuthz.union` (`K8sAuthz.Spec.Union`) through the translation of `K8sAuthz.Bridge`.

`mirrorWorld` is the specification's world at the mirror's types. An authorizer of the mirror
*corresponds* to an authorizer of the specification when the three methods agree under the
translation. This is a relation and not a function, because the mirror's `EvaluateConditions`
takes a mirror decision, which carries reason and error text that the specification's decision does
not have. A mirror authorizer has a translation exactly when its `EvaluateConditions` decision does
not depend on that text (`exists_corresponds_iff`).

For members that correspond:

* `Authorize` is the specification's `unionAuthorize`, with no further premise;
* `ConditionsAwareAuthorize` is the specification's, provided that the names the builder `Add`s are
  DNS-1123 subdomains whenever the specification accepts them (the specification's `namesAreValid`
  does not test DNS-1123, the mirror's builder does; a counterexample is proved);
* `EvaluateConditions` is the specification's, provided the routing table `nameToAuthorizer`
  routes every name to the member of that name. `New` establishes this, and a hand-built handler
  with another table does not (a counterexample is proved).

Together these give `Corresponds` for the handler itself, so a mirror union used as a member of
another mirror union is covered.
The bridge covers decisions. Reason and error text are not translated; the paths on which the
handler reports an error are pinned on the mirror alone, at the end of this file.
-/

namespace K8sAuthz.Bridge

open K8sAuthz

/-- The specification's world at the mirror's types. Consistency is not used by the union. -/
abbrev mirrorWorld : K8sAuthz.World :=
  ⟨_root_.union.Attributes, authorizer.ConditionsData, fun _ _ => True⟩

/-- A mirror authorizer and a specification authorizer agree under the translation: the
specification's `authorize` is the translated `Authorize`, its `conditionsAwareAuthorize` is the
translated `ConditionsAwareAuthorize`, and its `evaluateConditions` of a translated decision is
the translated `EvaluateConditions` of any mirror decision that translates to it. -/
structure Corresponds (mirror : _root_.union.Authorizer) (specification : K8sAuthz.Authorizer mirrorWorld) :
    Prop where
  authorize : ∀ a, specification.authorize a = toDecision (mirror.Authorize a).1
  conditionsAwareAuthorize : ∀ a,
    specification.conditionsAwareAuthorize a = toConditionsAwareDecision (mirror.ConditionsAwareAuthorize a)
  evaluateConditions : ∀ x d,
    specification.evaluateConditions (toConditionsAwareDecision x) d =
      toDecision (mirror.EvaluateConditions x d).1

/-- Named members correspond: same names in the same order, authorizers correspond. -/
inductive NamedCorresponds : List _root_.union.NamedAuthorizer →
    List (K8sAuthz.NamedAuthorizer mirrorWorld) → Prop
  | nil : NamedCorresponds [] []
  | cons {m : _root_.union.NamedAuthorizer} {s : K8sAuthz.NamedAuthorizer mirrorWorld}
      {mirror : List _root_.union.NamedAuthorizer} {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} :
      m.AuthorizerName = s.authorizerName → Corresponds m.Authorizer s.authorizer →
      NamedCorresponds mirror specification → NamedCorresponds (m :: mirror) (s :: specification)

/-- The names of the mirror's members. -/
theorem NamedCorresponds.names {mirror : List _root_.union.NamedAuthorizer}
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} (h : NamedCorresponds mirror specification) :
    mirror.map (·.AuthorizerName) = specification.map (·.authorizerName) := by
  induction h with
  | nil => rfl
  | cons hh _ _ ih => simp [hh, ih]

theorem toDecision_injective {x y : authorizer.Decision} (h : toDecision x = toDecision y) : x = y := by
  cases x <;> cases y <;> simp_all [toDecision]

/-! ### `namesAreValid` is non-empty and distinct -/

theorem namesAreValid_iff (names : List String) :
    namesAreValid names = true ↔ (∀ n ∈ names, n.length ≠ 0) ∧ names.Nodup := by
  induction names with
  | nil => simp [namesAreValid]
  | cons n rest ih =>
    simp only [namesAreValid, Bool.and_eq_true, bne_iff_ne, ne_eq, Bool.not_eq_true', List.contains_eq_any_beq,
      List.any_eq_false, beq_iff_eq, ih, List.mem_cons, forall_eq_or_imp, List.nodup_cons]
    constructor
    · rintro ⟨⟨h1, h2⟩, h3, h4⟩
      exact ⟨⟨fun h => h1 (by simpa using h), h3⟩, fun hm => h2 n hm rfl, h4⟩
    · rintro ⟨⟨h1, h3⟩, h2, h4⟩
      exact ⟨⟨fun h => h1 (by simp [h]), fun x hx hxn => h2 (hxn ▸ hx)⟩, h3, h4⟩

/-! ### Which mirror authorizers have a translation -/

/-- The mirror's `EvaluateConditions` decision does not depend on the reason and error text. -/
def EvaluatesByTranslation (mirror : _root_.union.Authorizer) : Prop :=
  ∀ x y d, toConditionsAwareDecision x = toConditionsAwareDecision y →
    (mirror.EvaluateConditions x d).1 = (mirror.EvaluateConditions y d).1

open Classical in
/-- The specification authorizer of a mirror authorizer whose evaluation is by translation:
`evaluateConditions` of a translated decision is the mirror's on a preimage. It has no
interpretation. -/
noncomputable def translate (mirror : _root_.union.Authorizer) : K8sAuthz.Authorizer mirrorWorld where
  authorize a := toDecision (mirror.Authorize a).1
  conditionsAwareAuthorize a := toConditionsAwareDecision (mirror.ConditionsAwareAuthorize a)
  evaluateConditions x d :=
    if h : ∃ y, toConditionsAwareDecision y = x then toDecision (mirror.EvaluateConditions h.choose d).1
    else .noOpinion
  interpretation _ := none

/-- The specification authorizer `translate` builds corresponds to the mirror authorizer. -/
theorem corresponds_translate {mirror : _root_.union.Authorizer} (h : EvaluatesByTranslation mirror) :
    Corresponds mirror (translate mirror) := by
  refine ⟨fun _ => rfl, fun _ => rfl, fun x d => ?_⟩
  have hex : ∃ y, toConditionsAwareDecision y = toConditionsAwareDecision x := ⟨x, rfl⟩
  simp only [translate, hex, ↓reduceDIte]
  rw [h _ x d hex.choose_spec]

/-- **A mirror authorizer has a translation exactly when its `EvaluateConditions` decision does
not depend on the reason and error text.** -/
theorem exists_corresponds_iff (mirror : _root_.union.Authorizer) :
    (∃ specification, Corresponds mirror specification) ↔ EvaluatesByTranslation mirror := by
  constructor
  · rintro ⟨specification, h⟩ x y d hxy
    have h1 := h.evaluateConditions x d
    have h2 := h.evaluateConditions y d
    rw [hxy] at h1
    exact toDecision_injective (h1.symm.trans h2)
  · intro h
    exact ⟨translate mirror, corresponds_translate h⟩

/-- A mirror authorizer whose `EvaluateConditions` reads the reason text of the decision it is
given: Allow when the reason is empty, Deny otherwise. -/
def readsReason : _root_.union.Authorizer where
  Authorize _ := (.NoOpinion, "", none)
  ConditionsAwareAuthorize _ := .noOpinion "" none
  EvaluateConditions x _ :=
    match x with
    | .noOpinion r _ => (if r.length = 0 then .Allow else .Deny, "", none)
    | _ => (.NoOpinion, "", none)

/-- An authorizer that reads reason text has no translation (given some `ConditionsData`, which the
mirror leaves opaque). -/
theorem readsReason_has_no_translation (d : authorizer.ConditionsData) :
    ¬ ∃ specification, Corresponds readsReason specification := by
  rw [exists_corresponds_iff]
  intro h
  have := h (.noOpinion "" none) (.noOpinion "r" none) d rfl
  simp [readsReason] at this

/-! ### `Authorize` -/

theorem authorizeLoop_toDecision (a : _root_.union.Attributes) :
    ∀ {mirror : List _root_.union.NamedAuthorizer} {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)},
      NamedCorresponds mirror specification → ∀ errlist reasonlist,
      toDecision (_root_.union.authorizeLoop a mirror errlist reasonlist).1 = unionAuthorize specification a
  | _, _, .nil, _, _ => rfl
  | _, _, .cons (m := m) _ hc hrest, errlist, reasonlist => by
    have h := hc.authorize a
    rcases hz : m.Authorizer.Authorize a with ⟨decision, reason, err⟩
    rw [hz] at h
    unfold _root_.union.authorizeLoop
    simp only [hz, unionAuthorize, h]
    cases decision with
    | NoOpinion =>
      simpa [toDecision, firstNonNoOpinion] using authorizeLoop_toDecision a hrest _ _
    | _ => simp [toDecision, firstNonNoOpinion]

/-- **`Authorize`.** For corresponding members the handler's `Authorize` decision is the
specification union's `authorize`. There is no other premise: not `New`, not the routing table, no
name is tested. -/
theorem authorize_toDecision (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (h : NamedCorresponds handler.chain specification) (a : _root_.union.Attributes) :
    toDecision (handler.Authorize a).1 = (K8sAuthz.union specification).authorize a :=
  authorizeLoop_toDecision a h [] []

/-! ### Routing -/

/-- A routing table routes every name to the authorizer that the specification's `findAuthorizer`
finds, and routes a name the specification does not know to nothing. -/
def Routes (table : List (String × _root_.union.Authorizer))
    (specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)) : Prop :=
  ∀ name, (_root_.union.lookup table name = none ∧ findAuthorizer specification name = none) ∨
    ∃ z s, _root_.union.lookup table name = some z ∧ findAuthorizer specification name = some s ∧
      Corresponds z s

theorem routes_find {mirror : List _root_.union.NamedAuthorizer}
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} (h : NamedCorresponds mirror specification)
    (name : String) :
    ((mirror.find? (fun z => z.AuthorizerName == name)).map (·.Authorizer) = none ∧
      findAuthorizer specification name = none) ∨
    ∃ z s, (mirror.find? (fun z => z.AuthorizerName == name)).map (·.Authorizer) = some z ∧
      findAuthorizer specification name = some s ∧ Corresponds z s := by
  induction h with
  | nil => exact Or.inl ⟨rfl, rfl⟩
  | @cons m s _ _ hn hc _ ih =>
    by_cases hk : s.authorizerName = name
    · right
      refine ⟨m.Authorizer, s.authorizer, ?_, ?_, hc⟩
      · simp [List.find?_cons, hn, hk]
      · simp [findAuthorizer, hk]
    · have hk' : ¬ m.AuthorizerName = name := hn ▸ hk
      simpa [List.find?_cons, hk', findAuthorizer, hk] using ih

/-- A handler built by `New` from corresponding members routes as the specification does. -/
theorem routes_of_new {chain : List _root_.union.NamedAuthorizer} {handler : _root_.union.unionAuthzHandler}
    (hnew : _root_.union.New chain = .ok handler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} (h : NamedCorresponds chain specification) :
    Routes handler.nameToAuthorizer specification := by
  intro name
  rw [_root_.union.P_46_New_lookup chain handler hnew name]
  exact routes_find h name

/-! ### `EvaluateConditions` -/

theorem evaluateAndClamp_toDecision (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (hr : Routes handler.nameToAuthorizer specification) (name : String)
    (sub : authorizer.ConditionsAwareDecision) (data : authorizer.ConditionsData)
    (hu : sub.IsUnconditional = false) :
    (findAuthorizer specification name = none →
      toDecision (handler.evaluateAndClamp name sub data).1 = (toConditionsAwareDecision sub).failureDecision) ∧
    (∀ A, findAuthorizer specification name = some A →
      toDecision (handler.evaluateAndClamp name sub data).1 =
        (K8sAuthz.guard A).evaluateConditions (toConditionsAwareDecision sub) data) := by
  have hunc : (toConditionsAwareDecision sub).isUnconditional = false := by
    rw [isUnconditional_toConditionsAwareDecision]; exact hu
  have hpd := (possibleDecisions_toConditionsAwareDecision sub).1
  unfold _root_.union.unionAuthzHandler.evaluateAndClamp _root_.union.unionAuthzHandler.evaluateConditions
  rcases hr name with ⟨h1, h2⟩ | ⟨z, s, h1, h2, hc⟩
  · refine ⟨fun _ => ?_, fun A hA => absurd (h2.symm.trans hA) (by simp)⟩
    rw [h1]
    simp only
    split <;> simp [failureDecision_toConditionsAwareDecision]
  · refine ⟨fun h => absurd (h2.symm.trans h) (by simp), fun A hA => ?_⟩
    rw [h2] at hA
    cases hA
    rw [h1]
    simp only [K8sAuthz.guard, hunc, Bool.false_eq_true, ↓reduceIte, hc.evaluateConditions, hpd,
      toDecisionSet_has]
    split <;> simp [failureDecision_toConditionsAwareDecision]

theorem evaluateChild_toDecision (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (hr : Routes handler.nameToAuthorizer specification) (name : String)
    (sub : authorizer.ConditionsAwareDecision) (data : authorizer.ConditionsData) :
    toDecision (handler.evalChild name sub data).1 =
      evaluateChild specification data name (toConditionsAwareDecision sub) := by
  cases sub with
  | deny r e => rfl
  | allow r e => rfl
  | noOpinion r e => rfl
  | conditionsMap m =>
    have h := evaluateAndClamp_toDecision handler hr name (.conditionsMap m) data rfl
    simp only [_root_.union.unionAuthzHandler.evalChild, evaluateChild, toConditionsAwareDecision]
    cases hf : findAuthorizer specification name with
    | none => exact h.1 hf
    | some A => exact h.2 A hf
  | union l =>
    have h := evaluateAndClamp_toDecision handler hr name (.union l) data rfl
    simp only [_root_.union.unionAuthzHandler.evalChild, evaluateChild, toConditionsAwareDecision]
    cases hf : findAuthorizer specification name with
    | none => exact h.1 hf
    | some A => exact h.2 A hf

theorem evaluateLoop_toDecision (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (hr : Routes handler.nameToAuthorizer specification) (data : authorizer.ConditionsData) :
    ∀ (children : List (String × authorizer.ConditionsAwareDecision)) errlist reasonlist,
      toDecision (_root_.union.evaluateLoop handler data children errlist reasonlist).1 =
        unionEvaluateConditions specification data (toConditionsAwareDecisionChildren children)
  | [], _, _ => rfl
  | (name, sub) :: rest, errlist, reasonlist => by
    have h := evaluateChild_toDecision handler hr name sub data
    rcases hz : handler.evalChild name sub data with ⟨decision, reason, err⟩
    rw [hz] at h
    unfold _root_.union.evaluateLoop
    simp only [hz, toConditionsAwareDecisionChildren, unionEvaluateConditions, ← h]
    cases decision with
    | NoOpinion =>
      simpa [toDecision, firstNonNoOpinion] using evaluateLoop_toDecision handler hr data rest _ _
    | _ => simp [toDecision, firstNonNoOpinion]

/-- **`EvaluateConditions`.** If the routing table routes as the specification's `findAuthorizer`
does, the handler's `EvaluateConditions` decision is the specification union's `evaluateConditions`,
for every mirror decision `x` (a union or not). No DNS-1123 premise and no premise on `chain`:
`EvaluateConditions` reads only the routing table. -/
theorem evaluateConditions_toDecision (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (hr : Routes handler.nameToAuthorizer specification)
    (x : authorizer.ConditionsAwareDecision) (data : authorizer.ConditionsData) :
    toDecision (handler.EvaluateConditions x data).1 =
      (K8sAuthz.union specification).evaluateConditions (toConditionsAwareDecision x) data := by
  cases x with
  | union l =>
    simp only [_root_.union.unionAuthzHandler.EvaluateConditions, authorizer.ConditionsAwareDecision.IsUnion,
      authorizer.ConditionsAwareDecision.UnionedDecisions, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
      toConditionsAwareDecision, K8sAuthz.union]
    exact evaluateLoop_toDecision handler hr data l [] []
  | deny r e => exact (failureDecision_toConditionsAwareDecision (.deny r e)).symm
  | allow r e => exact (failureDecision_toConditionsAwareDecision (.allow r e)).symm
  | noOpinion r e => exact (failureDecision_toConditionsAwareDecision (.noOpinion r e)).symm
  | conditionsMap m => exact (failureDecision_toConditionsAwareDecision (.conditionsMap m)).symm

/-! ### `New` -/

theorem lookup_isSome_iff (table : List (String × _root_.union.Authorizer)) (name : String) :
    (_root_.union.lookup table name).isSome = true ↔ name ∈ table.map (·.1) := by
  unfold _root_.union.lookup
  rw [Option.isSome_map]
  rw [List.find?_isSome]
  simp

theorem buildNameToAuthorizer_ok_iff : ∀ (handlers : List _root_.union.NamedAuthorizer)
    (table : List (String × _root_.union.Authorizer)),
    (∃ table', _root_.union.buildNameToAuthorizer handlers table = .ok table') ↔
      (∀ z ∈ handlers, z.AuthorizerName.length ≠ 0) ∧ (handlers.map (·.AuthorizerName)).Nodup ∧
      ∀ z ∈ handlers, z.AuthorizerName ∉ table.map (·.1)
  | [], table => by simp [_root_.union.buildNameToAuthorizer]
  | z :: rest, table => by
    unfold _root_.union.buildNameToAuthorizer
    by_cases h0 : z.AuthorizerName.length == 0
    · simp only [h0, ↓reduceIte]
      constructor
      · rintro ⟨_, h⟩; cases h
      · rintro ⟨h, _⟩
        exact absurd (by simpa using h0) (h z (by simp))
    · have h0' : z.AuthorizerName.length ≠ 0 := by simpa using h0
      by_cases h1 : (_root_.union.lookup table z.AuthorizerName).isSome = true
      · simp only [h0, h1, Bool.false_eq_true, ↓reduceIte]
        constructor
        · rintro ⟨_, h⟩; cases h
        · rintro ⟨_, _, h⟩
          exact absurd ((lookup_isSome_iff _ _).1 h1) (h z (by simp))
      · have h1' : z.AuthorizerName ∉ table.map (·.1) := fun h => h1 ((lookup_isSome_iff _ _).2 h)
        simp only [h0, h1, Bool.false_eq_true, ↓reduceIte]
        rw [buildNameToAuthorizer_ok_iff rest]
        simp only [List.mem_cons, forall_eq_or_imp, List.map_cons, List.nodup_cons, List.map_append,
          List.map_cons, List.map_nil, List.mem_append, List.mem_singleton, not_or]
        constructor
        · rintro ⟨a1, a2, a3⟩
          refine ⟨⟨h0', a1⟩, ⟨?_, a2⟩, h1', fun y hy => (a3 y hy).1⟩
          intro hm
          obtain ⟨y, hy, hyz⟩ := List.mem_map.1 hm
          exact (a3 y hy).2.1 hyz
        · rintro ⟨⟨_, b1⟩, ⟨b2, b3⟩, _, b4⟩
          refine ⟨b1, b3, fun y hy => ⟨b4 y hy, ?_, by simp⟩⟩
          intro hyz
          exact b2 (List.mem_map.2 ⟨y, hy, hyz⟩)

/-- **`New` succeeds exactly when the specification's `namesAreValid` holds** for the names of the
handlers (non-empty and pairwise distinct). -/
theorem new_ok_iff_namesAreValid (handlers : List _root_.union.NamedAuthorizer) :
    (∃ handler, _root_.union.New handlers = .ok handler) ↔
      namesAreValid (handlers.map (·.AuthorizerName)) = true := by
  rw [namesAreValid_iff]
  have : (∃ handler, _root_.union.New handlers = .ok handler) ↔
      ∃ table, _root_.union.buildNameToAuthorizer handlers [] = .ok table := by
    unfold _root_.union.New
    constructor
    · rintro ⟨handler, h⟩
      cases hb : _root_.union.buildNameToAuthorizer handlers [] with
      | error e => rw [hb] at h; cases h
      | ok table => exact ⟨table, rfl⟩
    · rintro ⟨table, h⟩
      exact ⟨_, by rw [h]⟩
  rw [this, buildNameToAuthorizer_ok_iff]
  simp only [List.map_nil, List.not_mem_nil, not_false_eq_true, implies_true, and_true, List.mem_map]
  constructor
  · rintro ⟨h1, h2⟩
    exact ⟨fun n ⟨z, hz, hzn⟩ => hzn ▸ h1 z hz, h2⟩
  · rintro ⟨h1, h2⟩
    exact ⟨fun z hz => h1 _ ⟨z, hz, rfl⟩, h2⟩

/-- The handler `New` returns keeps the chain it was given. -/
theorem new_chain {handlers : List _root_.union.NamedAuthorizer} {handler : _root_.union.unionAuthzHandler}
    (h : _root_.union.New handlers = .ok handler) : handler.chain = handlers := by
  unfold _root_.union.New at h
  cases hb : _root_.union.buildNameToAuthorizer handlers [] with
  | error e => rw [hb] at h; cases h
  | ok table => rw [hb] at h; cases h; rfl

/-- **`New` on corresponding members.** It succeeds exactly when the specification's `namesAreValid`
holds for the members' names; the handler's chain is the given members, and its routing table
routes as `findAuthorizer` does. -/
theorem new_of_namedCorresponds {chain : List _root_.union.NamedAuthorizer}
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} (h : NamedCorresponds chain specification) :
    ((∃ handler, _root_.union.New chain = .ok handler) ↔
      namesAreValid (specification.map (·.authorizerName)) = true) ∧
    ∀ handler, _root_.union.New chain = .ok handler →
      handler.chain = chain ∧ Routes handler.nameToAuthorizer specification := by
  refine ⟨?_, fun handler hnew => ⟨new_chain hnew, routes_of_new hnew h⟩⟩
  rw [← h.names]
  exact new_ok_iff_namesAreValid chain

/-! ### `ConditionsAwareAuthorize` -/

/-- The builder `caaLoop` ends with: the loop of `ConditionsAwareAuthorize` before `ToDecision`. -/
def conditionsAwareAuthorizeBuilder (a : _root_.union.Attributes) :
    List _root_.union.NamedAuthorizer → authorizer.ConditionsAwareDecisionUnion →
      authorizer.ConditionsAwareDecisionUnion
  | [], builder => builder
  | z :: rest, builder =>
    if (z.Authorizer.ConditionsAwareAuthorize a).ContainsUnconditionalAllowOrDeny then
      builder.Add z.AuthorizerName (z.Authorizer.ConditionsAwareAuthorize a)
    else
      conditionsAwareAuthorizeBuilder a rest
        (builder.Add z.AuthorizerName (z.Authorizer.ConditionsAwareAuthorize a))

theorem conditionsAwareAuthorizeLoop_eq_toDecision (a : _root_.union.Attributes) :
    ∀ (chain : List _root_.union.NamedAuthorizer) (builder : authorizer.ConditionsAwareDecisionUnion),
      _root_.union.caaLoop a chain builder = (conditionsAwareAuthorizeBuilder a chain builder).ToDecision
  | [], _ => rfl
  | z :: rest, builder => by
    simp only [_root_.union.caaLoop, conditionsAwareAuthorizeBuilder]
    split
    · rfl
    · exact conditionsAwareAuthorizeLoop_eq_toDecision a rest _

theorem builder_reachable (a : _root_.union.Attributes) :
    ∀ (chain : List _root_.union.NamedAuthorizer) (builder : authorizer.ConditionsAwareDecisionUnion),
      authorizer.ConditionsAwareDecisionUnion.Reachable (fun _ => True) builder →
      authorizer.ConditionsAwareDecisionUnion.Reachable (fun _ => True)
        (conditionsAwareAuthorizeBuilder a chain builder)
  | [], _, h => h
  | z :: rest, builder, h => by
    simp only [conditionsAwareAuthorizeBuilder]
    split
    · exact .add _ _ h trivial
    · exact builder_reachable a rest _ (.add _ _ h trivial)

/-- The children the builder collects are, translated, the children the specification keeps. -/
theorem builder_inner (a : _root_.union.Attributes) {chain : List _root_.union.NamedAuthorizer}
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} (h : NamedCorresponds chain specification) :
    ∀ (builder : authorizer.ConditionsAwareDecisionUnion), builder.containsUnconditionalAllowOrDeny = false →
      ∃ added, (conditionsAwareAuthorizeBuilder a chain builder).inner = builder.inner ++ added ∧
        toConditionsAwareDecisionChildren added = unionConditionsAwareAuthorize specification a := by
  induction h with
  | nil => intro builder _; exact ⟨[], by simp [conditionsAwareAuthorizeBuilder], rfl⟩
  | @cons m s rest specRest hn hc _ ih =>
    intro builder hflag
    have hs := hc.conditionsAwareAuthorize a
    have hcontains := (possibleDecisions_toConditionsAwareDecision (m.Authorizer.ConditionsAwareAuthorize a)).2
    obtain ⟨hinner, hnewflag, -, -⟩ := authorizer.ConditionsAwareDecisionUnion.Add_of_not_cua builder
      m.AuthorizerName (m.Authorizer.ConditionsAwareAuthorize a) hflag
    simp only [conditionsAwareAuthorizeBuilder, unionConditionsAwareAuthorize, hs, hcontains, ← hn]
    split
    · exact ⟨[(m.AuthorizerName, m.Authorizer.ConditionsAwareAuthorize a)], by rw [hinner],
        by simp [toConditionsAwareDecisionChildren]⟩
    · rename_i hno
      obtain ⟨added, h1, h2⟩ := ih _ (by rw [hnewflag]; simpa using hno)
      exact ⟨(m.AuthorizerName, m.Authorizer.ConditionsAwareAuthorize a) :: added,
        by rw [h1, hinner]; simp, by simp [toConditionsAwareDecisionChildren, h2]⟩

theorem builder_inner_prefix (a : _root_.union.Attributes) :
    ∀ (chain : List _root_.union.NamedAuthorizer) (builder : authorizer.ConditionsAwareDecisionUnion),
      builder.containsUnconditionalAllowOrDeny = false →
      ∃ extra, (conditionsAwareAuthorizeBuilder a chain builder).inner = builder.inner ++ extra
  | [], builder, _ => ⟨[], by simp [conditionsAwareAuthorizeBuilder]⟩
  | z :: rest, builder, hf => by
    obtain ⟨h1, h2, -, -⟩ := authorizer.ConditionsAwareDecisionUnion.Add_of_not_cua builder
      z.AuthorizerName (z.Authorizer.ConditionsAwareAuthorize a) hf
    simp only [conditionsAwareAuthorizeBuilder]
    split
    · exact ⟨[(z.AuthorizerName, z.Authorizer.ConditionsAwareAuthorize a)], by rw [h1]⟩
    · rename_i hno
      obtain ⟨extra, hextra⟩ := builder_inner_prefix a rest
        (builder.Add z.AuthorizerName (z.Authorizer.ConditionsAwareAuthorize a))
        (by rw [h2]; simpa using hno)
      exact ⟨(z.AuthorizerName, z.Authorizer.ConditionsAwareAuthorize a) :: extra, by rw [hextra, h1]; simp⟩

theorem hasConditionalAuthorizerName_false_of_nodup (builder : authorizer.ConditionsAwareDecisionUnion)
    (name : String) (decision : authorizer.ConditionsAwareDecision) (extra : List (String × authorizer.ConditionsAwareDecision))
    (h : ((builder.inner ++ (name, decision) :: extra).map (·.1)).Nodup) :
    builder.hasConditionalAuthorizerName name = false := by
  unfold authorizer.ConditionsAwareDecisionUnion.hasConditionalAuthorizerName
  rw [List.any_eq_false]
  intro x hx hb
  have hxn : x.1 = name := by simpa using hb
  simp only [List.map_append, List.map_cons, List.nodup_append, List.nodup_cons] at h
  exact h.2.2 x.1 (List.mem_map.2 ⟨x, hx, rfl⟩) name (by simp) hxn

/-- Names that are non-empty, DNS-1123 and distinct leave the builder without errors. -/
theorem builder_errs (a : _root_.union.Attributes) :
    ∀ (chain : List _root_.union.NamedAuthorizer) (builder : authorizer.ConditionsAwareDecisionUnion),
      builder.containsUnconditionalAllowOrDeny = false → builder.errs = [] →
      ((conditionsAwareAuthorizeBuilder a chain builder).inner.map (·.1)).Nodup →
      (∀ p ∈ (conditionsAwareAuthorizeBuilder a chain builder).inner,
        p.1.length ≠ 0 ∧ authorizer.IsDNS1123Subdomain p.1 = true) →
      (conditionsAwareAuthorizeBuilder a chain builder).errs = []
  | [], _, _, he, _, _ => he
  | z :: rest, builder, hflag, he, hnodup, hall => by
    obtain ⟨hinner, hnewflag, -, hiff⟩ := authorizer.ConditionsAwareDecisionUnion.Add_of_not_cua builder
      z.AuthorizerName (z.Authorizer.ConditionsAwareAuthorize a) hflag
    by_cases hc : (z.Authorizer.ConditionsAwareAuthorize a).ContainsUnconditionalAllowOrDeny = true
    · simp only [conditionsAwareAuthorizeBuilder, hc, ↓reduceIte] at hnodup hall ⊢
      rw [hiff]
      rw [hinner] at hnodup hall
      refine ⟨he, (hall (z.AuthorizerName, z.Authorizer.ConditionsAwareAuthorize a) (by simp)).1, ?_, (hall (z.AuthorizerName, z.Authorizer.ConditionsAwareAuthorize a) (by simp)).2⟩
      exact hasConditionalAuthorizerName_false_of_nodup builder _ (z.Authorizer.ConditionsAwareAuthorize a) [] (by simpa using hnodup)
    · have hno : ¬ (z.Authorizer.ConditionsAwareAuthorize a).ContainsUnconditionalAllowOrDeny = true := hc
      simp only [conditionsAwareAuthorizeBuilder, hc, Bool.false_eq_true, ↓reduceIte] at hnodup hall ⊢
      obtain ⟨extra, hextra⟩ := builder_inner_prefix a rest
        (builder.Add z.AuthorizerName (z.Authorizer.ConditionsAwareAuthorize a))
        (by rw [hnewflag]; simpa using hno)
      refine builder_errs a rest _ (by rw [hnewflag]; simpa using hno) ?_ hnodup hall
      rw [hiff]
      rw [hextra, hinner] at hnodup hall
      simp only [List.append_assoc, List.singleton_append] at hnodup hall
      refine ⟨he, (hall (z.AuthorizerName, z.Authorizer.ConditionsAwareAuthorize a) (by simp)).1, ?_, (hall (z.AuthorizerName, z.Authorizer.ConditionsAwareAuthorize a) (by simp)).2⟩
      exact hasConditionalAuthorizerName_false_of_nodup builder _ (z.Authorizer.ConditionsAwareAuthorize a) extra hnodup

/-- `ToDecision` of a reachable builder, translated, is the specification's `buildUnion` of the
translated children, when the builder has no errors exactly when the specification accepts the
names. -/
theorem toConditionsAwareDecision_toDecision {builder : authorizer.ConditionsAwareDecisionUnion}
    (hreachable : authorizer.ConditionsAwareDecisionUnion.Reachable (fun _ => True) builder)
    (hiff : builder.errs = [] ↔
      namesAreValid ((toConditionsAwareDecisionChildren builder.inner).map (·.1)) = true) :
    toConditionsAwareDecision builder.ToDecision =
      K8sAuthz.ConditionsAwareDecision.buildUnion (toConditionsAwareDecisionChildren builder.inner) := by
  have hset : (K8sAuthz.ConditionsAwareDecision.union (toConditionsAwareDecisionChildren builder.inner)).possibleDecisions =
      toDecisionSet builder.PossibleDecisions := by
    rw [hreachable.PD_eq]
    exact (possibleDecisions_toConditionsAwareDecision (.union builder.inner)).1
  by_cases he : builder.errs = []
  · have hvalid := hiff.1 he
    unfold authorizer.ConditionsAwareDecisionUnion.ToDecision
    simp only [he, List.length_nil, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
    rcases K8sAuthz.ConditionsAwareDecision.buildUnion_cases _ hvalid with ⟨y, hy, hb⟩ | ⟨hy, hb⟩
    · rw [hb]
      rw [hset] at hy
      cases hm : builder.PossibleDecisions.theOnly with
      | some only =>
        have := (toDecisionSet_theOnly _ only).1 hm
        rw [this] at hy
        cases hy
        simp only [hm]
        exact toConditionsAwareDecision_conditionsFromParts _ _ _
      | none =>
        have := (toDecisionSet_theOnly_none _).1 hm
        rw [this] at hy; cases hy
    · rw [hb]
      rw [hset] at hy
      have hm := (toDecisionSet_theOnly_none _).2 hy
      simp only [hm]
      rfl
  · have hinvalid : namesAreValid ((toConditionsAwareDecisionChildren builder.inner).map (·.1)) = false := by
      cases h : namesAreValid ((toConditionsAwareDecisionChildren builder.inner).map (·.1))
      · rfl
      · exact absurd (hiff.2 h) he
    rw [authorizer.ConditionsAwareDecisionUnion.P_34_errs_fail_closed builder he,
      toConditionsAwareDecision_conditionsFromParts]
    unfold K8sAuthz.ConditionsAwareDecision.buildUnion
    simp only [hinvalid, Bool.not_false, ↓reduceIte]
    rw [hreachable.FD_eq, ← failureDecision_toConditionsAwareDecision (.union builder.inner)]
    rfl

/-- **`ConditionsAwareAuthorize`.** For corresponding members, the handler's
`ConditionsAwareAuthorize` is, translated, the specification union's `conditionsAwareAuthorize`,
provided that whenever the specification accepts the names of the children it keeps
(`namesAreValid`: non-empty and distinct), each of them is a DNS-1123 subdomain. The mirror's
builder tests DNS-1123, the specification does not; `conditionsAwareAuthorize_needs_dns1123` shows
the premise cannot be dropped. There is no premise on the routing table or on `New`: the method
reads only the chain. A non-empty and distinct name list is tested by both sides alike, so no
premise is needed for it. -/
theorem conditionsAwareAuthorize_toConditionsAwareDecision (handler : _root_.union.unionAuthzHandler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (h : NamedCorresponds handler.chain specification) (a : _root_.union.Attributes)
    (hdns : namesAreValid ((unionConditionsAwareAuthorize specification a).map (·.1)) = true →
      ∀ name ∈ (unionConditionsAwareAuthorize specification a).map (·.1),
        authorizer.IsDNS1123Subdomain name = true) :
    toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) =
      (K8sAuthz.union specification).conditionsAwareAuthorize a := by
  unfold _root_.union.unionAuthzHandler.ConditionsAwareAuthorize
  rw [conditionsAwareAuthorizeLoop_eq_toDecision]
  have hreachable := builder_reachable a handler.chain {} .empty
  obtain ⟨added, hinner, hadded⟩ := builder_inner a h {} rfl
  have hinner' : (conditionsAwareAuthorizeBuilder a handler.chain {}).inner = added := by
    simpa using hinner
  have hchildren : toConditionsAwareDecisionChildren (conditionsAwareAuthorizeBuilder a handler.chain {}).inner =
      unionConditionsAwareAuthorize specification a := by rw [hinner', hadded]
  have hnames : ((toConditionsAwareDecisionChildren (conditionsAwareAuthorizeBuilder a handler.chain {}).inner).map
      (·.1)) = (conditionsAwareAuthorizeBuilder a handler.chain {}).inner.map (·.1) :=
    toConditionsAwareDecisionChildren_names _
  have hiff : (conditionsAwareAuthorizeBuilder a handler.chain {}).errs = [] ↔
      namesAreValid ((toConditionsAwareDecisionChildren
        (conditionsAwareAuthorizeBuilder a handler.chain {}).inner).map (·.1)) = true := by
    rw [hnames]
    constructor
    · intro he
      obtain ⟨hall, hnodup⟩ := hreachable.inv.names he
      exact namesAreValid_of_nodup _ (fun n hn => by
        obtain ⟨x, hx, rfl⟩ := List.mem_map.1 hn; exact (hall x hx).1) hnodup
    · intro hvalid
      obtain ⟨hnonempty, hnodup⟩ := (namesAreValid_iff _).1 hvalid
      have hN : (unionConditionsAwareAuthorize specification a).map (·.1) =
          (conditionsAwareAuthorizeBuilder a handler.chain {}).inner.map (·.1) := by
        rw [← hchildren]; exact hnames
      have hdns' := hdns (by rw [hN]; exact hvalid)
      refine builder_errs a handler.chain {} rfl rfl hnodup (fun p hp => ⟨hnonempty _ (List.mem_map.2 ⟨p, hp, rfl⟩),
        hdns' _ (by rw [hN]; exact List.mem_map.2 ⟨p, hp, rfl⟩)⟩)
  rw [toConditionsAwareDecision_toDecision hreachable hiff, hchildren]
  rfl

theorem unionConditionsAwareAuthorize_names_mem :
    ∀ (specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)) (a : _root_.union.Attributes),
      ∀ name ∈ (unionConditionsAwareAuthorize specification a).map (·.1),
        name ∈ specification.map (·.authorizerName)
  | [], _, name, h => by simp [unionConditionsAwareAuthorize] at h
  | member :: rest, a, name, h => by
    unfold unionConditionsAwareAuthorize at h
    split at h
    · simp at h; simp [h]
    · simp only [List.map_cons, List.mem_cons] at h
      rcases h with h | h
      · simp [h]
      · exact List.mem_cons_of_mem _ (unionConditionsAwareAuthorize_names_mem rest a name h)

/-- `ConditionsAwareAuthorize` when every member name is a DNS-1123 subdomain. -/
theorem conditionsAwareAuthorize_toConditionsAwareDecision_of_dns1123
    (handler : _root_.union.unionAuthzHandler) {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)}
    (h : NamedCorresponds handler.chain specification)
    (hdns : ∀ member ∈ handler.chain, authorizer.IsDNS1123Subdomain member.AuthorizerName = true)
    (a : _root_.union.Attributes) :
    toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) =
      (K8sAuthz.union specification).conditionsAwareAuthorize a := by
  refine conditionsAwareAuthorize_toConditionsAwareDecision handler h a (fun _ name hn => ?_)
  have := unionConditionsAwareAuthorize_names_mem specification a name hn
  rw [← h.names] at this
  obtain ⟨member, hmember, rfl⟩ := List.mem_map.1 this
  exact hdns member hmember

/-- **The handler corresponds.** A handler built by `New` from corresponding members whose names are
DNS-1123 subdomains corresponds to the specification's union of the members. A mirror union is then a
member of another mirror union, and the theorems above apply to it (nesting). -/
theorem corresponds_toAuthorizer {chain : List _root_.union.NamedAuthorizer}
    {handler : _root_.union.unionAuthzHandler} (hnew : _root_.union.New chain = .ok handler)
    {specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)} (h : NamedCorresponds chain specification)
    (hdns : ∀ member ∈ chain, authorizer.IsDNS1123Subdomain member.AuthorizerName = true) :
    Corresponds handler.toAuthorizer (K8sAuthz.union specification) := by
  have hchain : handler.chain = chain := new_chain hnew
  have h' : NamedCorresponds handler.chain specification := hchain ▸ h
  have hroutes := routes_of_new hnew h
  exact ⟨fun a => (authorize_toDecision handler h' a).symm,
    fun a => (conditionsAwareAuthorize_toConditionsAwareDecision_of_dns1123 handler h'
      (hchain ▸ hdns) a).symm,
    fun x d => (evaluateConditions_toDecision handler hroutes x d).symm⟩

/-! ### The premises cannot be dropped -/

/-- A mirror authorizer that allows everything, unconditionally. -/
def allowEverything : _root_.union.Authorizer where
  Authorize _ := (.Allow, "", none)
  ConditionsAwareAuthorize _ := .allow "" none
  EvaluateConditions _ _ := (.Allow, "", none)

theorem allowEverything_evaluatesByTranslation : EvaluatesByTranslation allowEverything :=
  fun _ _ _ _ => rfl

/-- **The DNS-1123 premise of `ConditionsAwareAuthorize` cannot be dropped.** For a name that is
not empty and not a DNS-1123 subdomain, a handler `New` accepts, whose only member allows: the
specification's union allows and the mirror's fails closed to NoOpinion. -/
theorem conditionsAwareAuthorize_needs_dns1123 (name : String) (hname : name.length ≠ 0)
    (hdns : authorizer.IsDNS1123Subdomain name = false) (a : _root_.union.Attributes) :
    ∃ (handler : _root_.union.unionAuthzHandler) (specification : List (K8sAuthz.NamedAuthorizer mirrorWorld)),
      _root_.union.New handler.chain = .ok handler ∧ NamedCorresponds handler.chain specification ∧
      namesAreValid (specification.map (·.authorizerName)) = true ∧
      toConditionsAwareDecision (handler.ConditionsAwareAuthorize a) =
        K8sAuthz.ConditionsAwareDecision.unconditional .noOpinion ∧
      (K8sAuthz.union specification).conditionsAwareAuthorize a =
        K8sAuthz.ConditionsAwareDecision.unconditional .allow := by
  obtain ⟨specificationAuthorizer, hcorrespond⟩ :=
    (exists_corresponds_iff allowEverything).2 allowEverything_evaluatesByTranslation
  obtain ⟨handler, hnew, hchain, hcaa⟩ := _root_.union.P_42_New_accepts_non_DNS1123 name hname hdns allowEverything
  have hnodup : namesAreValid [name] = true := by
    simp [namesAreValid]
    intro h; simp [h] at hname
  obtain ⟨error, herror⟩ := (hcaa a).2.2.2 "" none rfl
  refine ⟨handler, [⟨name, specificationAuthorizer⟩], by rw [hchain]; exact hnew, ?_, hnodup, ?_, ?_⟩
  · rw [hchain]
    exact .cons rfl hcorrespond .nil
  · rw [herror]; rfl
  · simp [K8sAuthz.union, unionConditionsAwareAuthorize, hcorrespond.conditionsAwareAuthorize,
      allowEverything, toConditionsAwareDecision, K8sAuthz.ConditionsAwareDecision.containsUnconditionalAllowOrDeny,
      K8sAuthz.ConditionsAwareDecision.buildUnion, hnodup, namesAreValid, K8sAuthz.ConditionsAwareDecision.possibleDecisions]
    rfl

/-- A map with one Allow condition: the possible decisions are Allow and NoOpinion. -/
def oneAllowCondition : authorizer.ConditionsMap :=
  { allowConditions := [{ ID := "example.com/allow" }] }

/-- **The routing premise of `EvaluateConditions` cannot be dropped.** A hand-built handler whose
chain is a corresponding, valid member list but whose `nameToAuthorizer` is empty (not what `New`
builds) fails closed to NoOpinion on a decision the member would evaluate to Allow. -/
theorem evaluateConditions_needs_routing (d : authorizer.ConditionsData) :
    ∃ (handler : _root_.union.unionAuthzHandler) (specification : List (K8sAuthz.NamedAuthorizer mirrorWorld))
      (x : authorizer.ConditionsAwareDecision),
      NamedCorresponds handler.chain specification ∧
      namesAreValid (specification.map (·.authorizerName)) = true ∧
      toDecision (handler.EvaluateConditions x d).1 = .noOpinion ∧
      (K8sAuthz.union specification).evaluateConditions (toConditionsAwareDecision x) d = .allow := by
  obtain ⟨specificationAuthorizer, hcorrespond⟩ :=
    (exists_corresponds_iff allowEverything).2 allowEverything_evaluatesByTranslation
  refine ⟨{ chain := [⟨"member", allowEverything⟩], nameToAuthorizer := [] },
    [⟨"member", specificationAuthorizer⟩], .union [("member", .conditionsMap oneAllowCondition)],
    .cons rfl hcorrespond .nil, rfl, rfl, ?_⟩
  have hevaluate := hcorrespond.evaluateConditions (.conditionsMap oneAllowCondition) d
  simp only [toConditionsAwareDecision] at hevaluate
  simp only [K8sAuthz.union, toConditionsAwareDecision, toConditionsAwareDecisionChildren, unionEvaluateConditions,
    evaluateChild, findAuthorizer, ↓reduceIte, K8sAuthz.guard, hevaluate]
  rfl

/-! ### The error component, on the mirror alone

`Corresponds` and the four method theorems compare decisions only; reason and error text are not
translated. Whether an error is reported is observable, though: the enforcer answers 500 instead
of 403 for a decision that is not Allow and carries an error (mirror `P_66`). So the paths on which
the handler fails closed, and the `Authorize` path that collects the members' errors, are pinned
here on the mirror. -/

/-- A decision that is not a union fails closed with an error (`union.go:134-136`). -/
theorem evaluateConditions_nonUnion_reportsError (handler : _root_.union.unionAuthzHandler)
    (x : authorizer.ConditionsAwareDecision) (hx : x.IsUnion = false) (data : authorizer.ConditionsData) :
    (handler.EvaluateConditions x data).2.2.isSome = true := by
  simp [_root_.union.unionAuthzHandler.EvaluateConditions, hx]

/-- A child whose name the routing table does not know fails closed with an error
(`union.go:188-194`). -/
theorem evaluateConditions_unknownName_reportsError (handler : _root_.union.unionAuthzHandler)
    (name : String) (child : authorizer.ConditionsAwareDecision) (data : authorizer.ConditionsData)
    (h : _root_.union.lookup handler.nameToAuthorizer name = none) :
    (handler.evaluateConditions name child data).2.2.isSome = true := by
  simp [_root_.union.unionAuthzHandler.evaluateConditions, h]

/-- A member result outside the child's possible decisions is clamped to the child's failure
decision, with an error (`union.go:160-165`). -/
theorem evaluateAndClamp_reportsError (handler : _root_.union.unionAuthzHandler)
    (name : String) (child : authorizer.ConditionsAwareDecision) (data : authorizer.ConditionsData)
    (h : child.PossibleDecisions.Has (handler.evaluateConditions name child data).1 = false) :
    (handler.evaluateAndClamp name child data).1 = child.FailureDecision ∧
      (handler.evaluateAndClamp name child data).2.2.isSome = true := by
  simp [_root_.union.unionAuthzHandler.evaluateAndClamp, h]

theorem appendErr_eq_nil_iff (errors : List authorizer.Err) (error : Option authorizer.Err) :
    _root_.union.appendErr errors error = [] ↔ errors = [] ∧ error = none := by
  cases error <;> simp [_root_.union.appendErr]

theorem aggregate_isSome_iff (errors : List authorizer.Err) :
    (authorizer.aggregate errors).isSome = true ↔ errors ≠ [] := by
  cases errors <;> simp [authorizer.aggregate]

/-- The loop of `Authorize` when every member answers NoOpinion: an error is reported exactly when
one was collected before or one of the members reports one (`union.go:83-99`). -/
theorem authorizeLoop_reportsError (a : _root_.union.Attributes) :
    ∀ (chain : List _root_.union.NamedAuthorizer) (errors : List authorizer.Err) (reasons : List String),
      (∀ member ∈ chain, (member.Authorizer.Authorize a).1 = .NoOpinion) →
      ((_root_.union.authorizeLoop a chain errors reasons).2.2.isSome = true ↔
        (errors ≠ [] ∨ ∃ member ∈ chain, (member.Authorizer.Authorize a).2.2.isSome = true))
  | [], errors, reasons, _ => by
    simp [_root_.union.authorizeLoop, aggregate_isSome_iff]
  | member :: rest, errors, reasons, hall => by
    have hmember := hall member (by simp)
    have hrest : ∀ m ∈ rest, (m.Authorizer.Authorize a).1 = .NoOpinion := fun m hm => hall m (by simp [hm])
    have ih := authorizeLoop_reportsError a rest
      (_root_.union.appendErr errors (member.Authorizer.Authorize a).2.2)
      (_root_.union.appendReason reasons member.AuthorizerName (member.Authorizer.Authorize a).2.1) hrest
    have hunfold : _root_.union.authorizeLoop a (member :: rest) errors reasons =
        _root_.union.authorizeLoop a rest
          (_root_.union.appendErr errors (member.Authorizer.Authorize a).2.2)
          (_root_.union.appendReason reasons member.AuthorizerName (member.Authorizer.Authorize a).2.1) := by
      have hmember' : (member.Authorizer.1 a).1 = .NoOpinion := hmember
      simp only [_root_.union.authorizeLoop, hmember']
    rw [hunfold, ih]
    have happend := appendErr_eq_nil_iff errors (member.Authorizer.Authorize a).2.2
    constructor
    · rintro (hne | ⟨m, hm, herror⟩)
      · by_cases he : errors = []
        · right
          refine ⟨member, by simp, ?_⟩
          cases herror' : (member.Authorizer.Authorize a).2.2 with
          | none => exact absurd (happend.2 ⟨he, herror'⟩) hne
          | some _ => rfl
        · exact Or.inl he
      · exact Or.inr ⟨m, by simp [hm], herror⟩
    · rintro (hne | ⟨m, hm, herror⟩)
      · exact Or.inl (fun h => hne (happend.1 h).1)
      · simp only [List.mem_cons] at hm
        rcases hm with rfl | hm
        · left
          intro h
          rw [(happend.1 h).2] at herror
          cases herror
        · exact Or.inr ⟨m, hm, herror⟩

/-- **`Authorize` reports the members' errors.** When every member answers NoOpinion, the union's
`Authorize` reports an error exactly when one of the members does. -/
theorem authorize_reportsError (handler : _root_.union.unionAuthzHandler) (a : _root_.union.Attributes)
    (hall : ∀ member ∈ handler.chain, (member.Authorizer.Authorize a).1 = .NoOpinion) :
    (handler.Authorize a).2.2.isSome = true ↔
      ∃ member ∈ handler.chain, (member.Authorizer.Authorize a).2.2.isSome = true := by
  have h := authorizeLoop_reportsError a handler.chain [] [] hall
  simp only [ne_eq, not_true_eq_false, false_or] at h
  exact h

end K8sAuthz.Bridge
