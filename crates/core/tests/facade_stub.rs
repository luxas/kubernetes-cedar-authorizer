//! Pins the fail-closed answers of the stub `KubernetesAuthorizer`.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, ConditionsData, KubernetesAuthorizer};

#[test]
fn the_stub_fails_closed() {
    let authorizer = KubernetesAuthorizer::new("", &[], vec![], 128).unwrap();
    let attributes = Attributes::default();
    assert_eq!(authorizer.authorize(&attributes), Decision::NoOpinion);
    let decision = authorizer.conditions_aware_authorize(&attributes);
    assert_eq!(
        decision,
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    assert_eq!(
        authorizer.evaluate_conditions(&decision, &ConditionsData::default()),
        Decision::Deny
    );
}
