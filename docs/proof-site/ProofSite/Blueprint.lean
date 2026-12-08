import Verso
import VersoManual
import VersoBlueprint
import VersoBlueprint.Commands.Graph
import VersoBlueprint.Commands.Summary
import ProofSite.Chapters.Interface
import ProofSite.Chapters.UnionEnforcement
import ProofSite.Chapters.Bridge
import ProofSite.Chapters.Mirror
import ProofSite.Chapters.Cedar
import ProofSite.Chapters.Hypotheses

open Verso.Genre
open Verso.Genre.Manual
open Informal

#doc (Manual) "Lean proofs of conditional authorization (kubernetes-cedar-authorizer)" =>

This site visualises the Lean proofs on branch `2-lean-interface` of `kubernetes-cedar-authorizer`:
the specification of the authorizer interface with its proofs and examples (`lean/K8sAuthz`), the vendored model of the Go code
(`lean/mirror`) and the dependency on Cedar's partial-evaluation soundness theorems.
The story is in `PLAN.md` section 3.1 and `docs/properties.md`.

Every node names a Lean declaration. The build resolves that name in the compiled environment and
fails if it is missing, so a rename in `lean/` breaks this site until the node is updated.
Dependency edges are inferred from the Lean terms (statement and proof), not drawn by hand.
The numbers on the generated summary (declaration counts, `sorry`, axioms per theorem) come from
the compiled environment, not from this text: see [facts.html](../facts.html).

Status of a node, shown as a tag:

 * `proved`: a Lean theorem without `sorry`.
 * `bridged`: proved over the mirror's real types.
 * `definition`: a Lean definition or structure.
 * `hypothesis`: a `Prop` (or an axiom) the reader must discharge; see the hypotheses chapter.
 * `negative`: a theorem showing that a natural-looking statement is false.
 * `not-mechanised`: stated in PLAN or the KEP, no Lean declaration. These are the known gaps.

Tags also carry the PLAN theorem id (`A-1` to `A-9`) and the KEP property number (`P-n`, from
`docs/properties.md`). A node tagged `statement` names two declarations: a `Prop` under
`lean/K8sAuthz/Spec/` and its proof under `lean/K8sAuthz/Proofs/`.

{include 0 ProofSite.Chapters.Interface}
{include 0 ProofSite.Chapters.UnionEnforcement}
{include 0 ProofSite.Chapters.Bridge}
{include 0 ProofSite.Chapters.Mirror}
{include 0 ProofSite.Chapters.Cedar}
{include 0 ProofSite.Chapters.Hypotheses}

{blueprint_graph (direction := LR)}
{blueprint_summary}
