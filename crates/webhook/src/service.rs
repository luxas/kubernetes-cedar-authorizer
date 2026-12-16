//! The two review endpoints as functions from a request body to an answer: no sockets here.
//!
//! Failing closed. A body that is no review of the expected kind is a 400 (the API server never
//! sends one). Everything after that answers 200 with an unconditional decision the API server
//! accepts: a 5xx would be retried and counted again. The fold of a conditional decision for a
//! client that does not handle conditions is `KubernetesAuthorizer::authorize`; this file does not repeat
//! it.

use crate::wire::*;
use kca_core::authorizer::{OpenRead, QueryAnswer, ReadPlan};
use kca_core::cedar_adapter::Schema;
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::conditions_map::ConditionsMap;
use kca_core::decision::Decision;
use kca_core::kubernetes::KubernetesAuthorizer;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;

/// An HTTP answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Reply {
    fn json(status: u16, value: &Value) -> Reply {
        Reply {
            status,
            body: serde_json::to_vec(value).unwrap_or_default(),
        }
    }

    /// A fixed message: nothing of the request is echoed.
    fn error(status: u16, message: &str) -> Reply {
        Reply::json(status, &json!({"error": message}))
    }
}

/// What answers the two questions about the objects a read can return (`kca_symcc::SymccOracle`; tests use doubles).
/// `(forbid, permit)`: see `kca_core::authorizer::read_decision`.
pub trait ReadOracle: Send + Sync {
    /// Get ready for this schema (compile it once, at start). `false`: it cannot be used, every answer will be `NoAnswer`.
    fn warm(&self, _schema: &Schema) -> bool {
        true
    }

    fn answer<'a>(
        &'a self,
        schema: &'a Schema,
        open: &'a OpenRead,
    ) -> Pin<Box<dyn Future<Output = (QueryAnswer, QueryAnswer)> + Send + 'a>>;
}

impl<Source: kca_symcc::SolverSource + 'static> ReadOracle for kca_symcc::SymccOracle<Source> {
    fn warm(&self, schema: &Schema) -> bool {
        kca_symcc::SymccOracle::warm(self, schema)
    }

    fn answer<'a>(
        &'a self,
        schema: &'a Schema,
        open: &'a OpenRead,
    ) -> Pin<Box<dyn Future<Output = (QueryAnswer, QueryAnswer)> + Send + 'a>> {
        Box::pin(kca_symcc::SymccOracle::answer(self, schema, open))
    }
}

pub struct Service {
    authorizer: KubernetesAuthorizer,
    /// `None`: no solver. A read that partial evaluation leaves open is then answered `NoAnswer` (never Allow).
    read_oracle: Option<Arc<dyn ReadOracle>>,
    /// `Some` only with `CEDAR_DEBUG_COUNTERS=1`.
    counters: Option<Mutex<BTreeMap<String, u64>>>,
    /// Tests only: panic inside the evaluation, to show that a panic fails closed.
    panic_in_evaluation: bool,
}

impl Service {
    pub fn new(authorizer: KubernetesAuthorizer, debug_counters: bool) -> Service {
        Service {
            authorizer,
            read_oracle: None,
            counters: debug_counters.then(|| Mutex::new(BTreeMap::new())),
            panic_in_evaluation: false,
        }
    }

    /// The solver that answers reads partial evaluation leaves open.
    pub fn with_read_oracle(mut self, oracle: Arc<dyn ReadOracle>) -> Service {
        if !oracle.warm(&self.authorizer.schema()) {
            tracing::warn!(
                "The schema does not compile for the solver: reads that need it are not allowed"
            );
        }
        self.read_oracle = Some(oracle);
        self
    }

    /// The decision of a read: what partial evaluation decided, or what the solver says about the objects the
    /// selectors can match. Runs on a blocking thread (the solver is asynchronous). Never a conditional decision:
    /// no enforcement point evaluates conditions for a read. Never Allow when the solver does not answer.
    fn read_decision(&self, attributes: &kca_core::kubernetes::Attributes) -> Decision {
        match self.authorizer.plan_read(attributes) {
            ReadPlan::Decided(decision) => decision,
            ReadPlan::Open(open) => {
                let (forbid, permit) =
                    match (&self.read_oracle, tokio::runtime::Handle::try_current()) {
                        (Some(oracle), Ok(handle)) => {
                            handle.block_on(oracle.answer(&self.authorizer.schema(), &open))
                        }
                        _ => (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer),
                    };
                KubernetesAuthorizer::finish_read(&open, forbid, permit)
            }
        }
    }

    /// Tests only: every evaluation panics where Cedar or the entity builder would.
    #[doc(hidden)]
    pub fn panicking_for_tests(mut self) -> Service {
        self.panic_in_evaluation = true;
        self
    }

    fn maybe_panic(&self) {
        if self.panic_in_evaluation {
            panic!("panic injected for a test");
        }
    }

    /// `GET /debug/counters`; `None` if the counters are off.
    pub fn counters(&self) -> Option<Reply> {
        let counters = self.counters.as_ref()?;
        let by_user = counters.lock().map(|map| map.clone()).unwrap_or_default();
        Some(Reply::json(
            200,
            &json!({"conditionsReviewsByUser": by_user}),
        ))
    }

    /// `POST /authorize`: a `SubjectAccessReview`.
    pub fn authorize(&self, body: &[u8]) -> Reply {
        let Ok(review) = serde_json::from_slice::<SubjectAccessReview>(body) else {
            return Reply::error(400, "not a SubjectAccessReview");
        };
        if review.type_meta.api_version != SAR_API_VERSION || review.type_meta.kind != SAR_KIND {
            return Reply::error(400, "expected authorization.k8s.io/v1 SubjectAccessReview");
        }
        let aware = AuthorizationOptions::supports_conditional_authorization(
            &review.spec.authorization_options,
        );
        let status = match review.spec.into_attributes() {
            // a non-resource request: not what this authorizer describes
            None => unconditional_status(Decision::NoOpinion),
            Some(attributes) => {
                // a panic in Cedar or the builder is a Deny, not a dropped connection
                catch_unwind(AssertUnwindSafe(|| {
                    self.maybe_panic();
                    if self.authorizer.is_read(&attributes) {
                        // a forbid that may apply to an object of the read (or a read the solver cannot
                        // decide) is a Deny of the policies: answered NoOpinion with the reason, as a forbid
                        // that matches outright is; Allow still needs every object of the read permitted
                        policies_status(self.read_decision(&attributes))
                    } else if aware {
                        aware_status(self.authorizer.conditions_aware_authorize(&attributes))
                    } else {
                        policies_status(self.authorizer.authorize(&attributes))
                    }
                }))
                .unwrap_or_else(|_| unconditional_status(Decision::Deny))
            }
        };
        Reply::json(
            200,
            &json!({"apiVersion": review.type_meta.api_version, "kind": review.type_meta.kind, "status": status}),
        )
    }

    /// `POST /conditionsreview`: an `AuthorizationConditionsReview`.
    pub fn conditions_review(&self, body: &[u8]) -> Reply {
        let Ok(review) = serde_json::from_slice::<AuthorizationConditionsReview>(body) else {
            return Reply::error(400, "not an AuthorizationConditionsReview");
        };
        if review.type_meta.api_version != ACR_API_VERSION || review.type_meta.kind != ACR_KIND {
            return Reply::error(
                400,
                "expected authorization.k8s.io/v1alpha1 AuthorizationConditionsReview",
            );
        }
        let Some(AuthorizationConditionsRequest {
            decision: Some(wire_decision),
            admission_request: Some(admission_request),
        }) = review.request
        else {
            return Reply::error(400, "the request has no decision or no admissionRequest");
        };
        if let Some(counters) = &self.counters {
            if let Ok(mut map) = counters.lock() {
                *map.entry(admission_request.username()).or_default() += 1;
            }
        }
        let uid = admission_request.uid.clone();
        let decision = match wire_decision.into_core() {
            Some(decision) => decision,
            // a decision this version cannot read: the API server accepts Deny only if it was possible
            None => return self.answer(&review.type_meta, &uid, Decision::Deny, None),
        };
        let conditions_data = admission_request.into_conditions_data();
        let evaluated = catch_unwind(AssertUnwindSafe(|| {
            self.maybe_panic();
            self.authorizer
                .evaluate_conditions(&decision, &conditions_data)
        }))
        .unwrap_or_else(|_| decision.failure_decision());
        self.answer(&review.type_meta, &uid, evaluated, Some(&decision))
    }

    /// The answer, never a decision the API server would refuse: it checks it against
    /// `PossibleDecisions` of the decision it sent, and a refused answer is an error to the caller.
    fn answer(
        &self,
        type_meta: &TypeMeta,
        uid: &str,
        decision: Decision,
        sent: Option<&ConditionsAwareDecision>,
    ) -> Reply {
        let decision = match sent {
            Some(sent) => possible_answer(sent, decision),
            None => decision,
        };
        Reply::json(
            200,
            &conditions_response(&type_meta.api_version, &type_meta.kind, uid, decision),
        )
    }
}

/// The `status` for a client that handles conditions. A map the API server would reject (its limits,
/// `conditions_map_is_valid`) or a union is not sent: the client gets what the fold gives. Core never
/// issues either today; this is the guard if it ever did.
pub fn aware_status(decision: ConditionsAwareDecision) -> Value {
    match decision {
        ConditionsAwareDecision::Unconditional(decision) => policies_status(decision),
        ConditionsAwareDecision::ConditionsMap(map) if conditions_map_is_valid(&map) => {
            let map = forbids_as_no_opinion(map);
            if map.allow_conditions.is_empty() {
                // only forbids could apply: no condition can allow, and a map needs an Allow or a Deny
                // condition, so the answer is NoOpinion now
                policies_status(Decision::Deny)
            } else {
                conditional_status(&map)
            }
        }
        other => policies_status(other.fold_down()),
    }
}

/// A residual forbid goes out as a NoOpinion condition, as the earlier webhook sent it (`DenyNoOpinion`): if
/// it is true the webhook abstains and a later authorizer such as RBAC decides. The order Deny > NoOpinion >
/// Allow keeps it above every Allow condition.
fn forbids_as_no_opinion(mut map: ConditionsMap) -> ConditionsMap {
    let forbids = std::mem::take(&mut map.deny_conditions);
    map.no_opinion_conditions.splice(0..0, forbids);
    map
}

/// The `status` of an unconditional decision of the policies. A Deny of the policies, a forbid that matches
/// outright, is answered NoOpinion with the reason (`status.denied` unset), as the earlier authorizer answered
/// it: a later authorizer such as RBAC still decides.
pub fn policies_status(decision: Decision) -> Value {
    match decision {
        Decision::Deny => {
            json!({"allowed": false, "reason": "no allow policy matched, or a forbid policy matched"})
        }
        other => unconditional_status(other),
    }
}

/// The answer to a conditions review: `evaluated`, unless the API server would refuse it because it is
/// not in `PossibleDecisions` of the decision it sent (`webhook.go`); then the failure decision. Core's
/// evaluation of a map never gives such an answer; this is the guard if it ever did.
pub fn possible_answer(sent: &ConditionsAwareDecision, evaluated: Decision) -> Decision {
    if sent.possible_decisions().has(evaluated) {
        evaluated
    } else {
        sent.failure_decision()
    }
}
