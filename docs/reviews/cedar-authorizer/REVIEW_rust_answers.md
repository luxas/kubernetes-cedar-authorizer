# Answers to the blind reviews of the Rust stage

## Round 1

Reports: `REVIEW_rust_equivalence_1.md`, `REVIEW_rust_mutations_1.md` (on 5e06000).

| Finding | Answer |
|---|---|
| Equivalence 1, A1 (trusted gap): a resource shape with a type the object converter cannot resolve (an entity-typed or extension-typed attribute) made `request` and `stored` look undeclared in both phases, so a `forbid` about the object never applied, without any error | Fixed. `SchemaTypes::attribute_type` returns `Result<Option<_>, _>`: "the shape cannot be resolved" is no longer "not declared". `KubernetesEntityBuilder::new` resolves the shape of every configured resource type and fails if one does not resolve (PLAN.md D-12, the load-time check that was missing); `build_partial` and `build_concrete` propagate the error (`ToPartial::Failed` is Deny, `to_concrete = None` is the failure decision). Tests: `a_shape_with_a_type_the_converter_cannot_resolve_is_an_error_not_undeclared` (unit), `a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object` (the reviewer's reproduction). |
| Equivalence 1: the Lean vectors use Lean's table codec, so the JSON codec is exercised only by `differential.rs`, whose grammar had only Booleans and arithmetic | Taken: seven more atoms in `differential.rs` (`like`, a set, a record, an entity literal, `is`, an extension value in an `if`, strings with a quote and a non-ASCII character), so those literals are kept in residual texts and round trip. |
| Equivalence 1, notes: `encode`'s `decoded.json != json` is close to a tautology; `has_error_node` and `mentions_action` reject a record literal with a key `error` or a `Var` entry | Kept. The first is the cheap half of the round-trip check (the text parses, has the shape of a residual policy, and Cedar accepts it); fidelity of Cedar's JSON codec is the named hypothesis `CodecRoundTrip` and is tested, not proved. The second only fails closed. |
| Equivalence 1, notes: a write on a subresource that is not in the `ResourceType` list is out of scope; `principal_of` carries no `extra`; no collision check of condition ids | Recorded in the report as limits: the list of resource types and the policy store belong to stage 5c. |
