-- Hand-written, from the Aeneas template `TypesExternal_Template.lean`: the types of the Cedar
-- adapter (`crates/core/src/cedar_adapter.rs`), which hold `cedar-policy` values and are not
-- translated. Each is an `opaque` type (no axiom): nothing is known about it beyond its name, and
-- what the equivalence theorems need of it is stated as a named hypothesis (`KcaAeneas.CedarBoundary`).
module
public import Aeneas
@[expose] public section
open Aeneas Aeneas.Std Result ControlFlow Error
set_option linter.dupNamespace false
set_option linter.hashCommand false
set_option linter.unusedVariables false
set_option linter.style.whitespace false
set_option linter.style.setOption false
set_option linter.style.longLine false
set_option linter.internalConstructors false

/- You can set the `maxHeartbeats` value with the `-max-heartbeats` CLI option -/
set_option maxHeartbeats 1000000

/- You can set the `maxRecDepth` value with the `-max-recdepth` CLI option -/
set_option maxRecDepth 2048

/-- [kca_core::cedar_adapter::PartialInput]
    Source: 'crates/core/src/cedar_adapter.rs', lines 180:0-184:1
    Visibility: public -/
opaque cedar_adapter.PartialInput : Type

/-- [kca_core::cedar_adapter::ConcreteInput]
    Source: 'crates/core/src/cedar_adapter.rs', lines 220:0-224:1
    Visibility: public -/
opaque cedar_adapter.ConcreteInput : Type

/-- [kca_core::cedar_adapter::Policies]
    Source: 'crates/core/src/cedar_adapter.rs', lines 115:0-119:1
    Visibility: public -/
opaque cedar_adapter.Policies : Type

/-- [kca_core::cedar_adapter::Schema]
    Source: 'crates/core/src/cedar_adapter.rs', lines 77:0-77:40
    Visibility: public -/
opaque cedar_adapter.Schema : Type

/-- [kca_core::cedar_adapter::DecodedResidualPolicy]
    Source: 'crates/core/src/cedar_adapter.rs', lines 378:0-381:1
    Visibility: public -/
opaque cedar_adapter.DecodedResidualPolicy : Type

