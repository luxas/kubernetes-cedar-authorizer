import Verso
import VersoManual
import VersoBlueprint
import K8sAuthz

open Verso.Genre
open Verso.Genre.Manual
open Informal

#doc (Manual) "Interface" =>

:::definition "dec" (lean := "K8sAuthz.Dec")
Three decisions.
:::

:::theorem "refines_sem" (lean := "K8sAuthz.refines_sem") (tags := "proved")
Refinement preserves semantics.
:::
