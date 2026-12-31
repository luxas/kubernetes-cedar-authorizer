use std::collections::{BTreeMap, BTreeSet};

use crate::cedar_adapter::{
    self, ActionCapability, DetailedDecision, ObjectVersions, RequestKind, ResourceType,
};
use crate::cedar_authorizer::verdict::{respond, AllowCause, NoOpinionCause, Unsupported, Verdict};
use crate::k8s_authorizer::{
    AdmissionRequest, Attributes, AuthorizerError, ConditionsAwareDecision,
    EmptyWildcardStringSelector, FailureDecision, KubernetesAuthorizer, ResourceAttributes,
    Response, Verb,
};
use crate::k8s_authorizer::{CombinedResource, RequestType};
use crate::k8s_authorizer::{StarWildcardStringSelector, UserInfo};
use crate::names::{
    ENTITY_OBJECTMETA, PRINCIPAL_NODE, PRINCIPAL_SERVICEACCOUNT, PRINCIPAL_UNAUTHENTICATEDUSER,
    PRINCIPAL_USER, RESOURCE_NONRESOURCEURL, RESOURCE_RESOURCE,
};
use crate::namespaces::NamespaceSource;
use crate::partial_input::{Attr, EntityData, PartialInput};
use crate::selector::{OpenRead, QueryAnswer, Selection, SelectorCheck};

// TODO: When the k8s API server turns an update or patch into a create; it uses the authorizer to check whether the
// create is allowed (unconditionally). It means that for a patch that is turned into a create:
// 1. There is a SAR "can principal P patch resource R?"
// 2. There is another SAR "can principal P create resource R?"
// 3. There is an admission request of "can principal P create this specific resource R?"
// If the step 1 is conditional, then step 3 will enforce the condition. But in order for step 2 to succeed as well
// (for a Cedar policy "principal can create or patch resource R when spec.foo=bar"), we need to carry the context from the
// authorizer to the admission controller from step 2 to 3 as well.
// Apparently, e.g. RBAC objects, RuntimeClasses, and some similar, set Strategy.AllowCreateOnUpdate==true. Test this out in practice.

// TODO: The webhook authorizer change for k8s upstream must use some context value to know whether the caller is capable of
// enforcing the condition being returned. In other words, as the authorizer is used in multiple places, make sure that we don't
// fold a "conditional" into an "allow", if the authorization caller cannot handle the special "conditional" responses.

// TODO: It is possible to change metadata using a status subresource for some core APIs like Services, see
// https://github.com/kubernetes/kubernetes/issues/45539. In this project, we could potentially (and optionally) tighten this
// through a forbid rule that only allows some specific actors (like well-known core controllers) to change metadata.

/// The resource entity, whether it is namespace-scoped (None: unknown), the type mismatches of its request and stored
/// objects by path prefix (see object_type_mismatch), and the object it cannot build, if any.
type BuiltResource = (
    EntityData,
    Option<bool>,
    Vec<(&'static str, String)>,
    Option<&'static str>,
);

// TODO: Disallow usage of "is k8s::Resource", such that we do not need to do authorization requests separately for "untyped" and "typed" variants?
//   If we make it such that (given you restrict the verb to some resource verb) you MUST keep the policy open to all typed variants, then
//   we probably have an easier time analyzing as well who has access to some given resource, and we don't need rewrites from untyped -> typed worlds.
pub struct CedarKubeAuthorizer<S: SelectorCheck> {
    policies: cedar_adapter::PolicySet,
    selector_check: S,
}

impl<S: SelectorCheck> CedarKubeAuthorizer<S> {
    // TODO: Add possibility to dynamically update the schema and policies later as well.
    /// `selector_check` decides the reads that are authorized by their selectors.
    pub fn new(policies: cedar_adapter::PolicySet, selector_check: S) -> Self {
        Self {
            policies,
            selector_check,
        }
    }

    fn construct_principal(user: &UserInfo) -> Result<EntityData, AuthorizerError> {
        // If the principal is any, it must match any user and use partial evaluation. Disregard any existing attributes.
        if crate::reading::is_any_username(&user.name) {
            return Ok(EntityData::unknown_attrs(PRINCIPAL_UNAUTHENTICATEDUSER));
        }

        let mut principal = EntityData::new(
            PRINCIPAL_USER,
            [
                ("username", Attr::String(user.name.clone())),
                (
                    "groups",
                    Attr::StringSet(user.groups.iter().cloned().collect::<BTreeSet<_>>()),
                ),
                ("extra", Attr::StringSetMap(user.extra.clone())),
            ],
        );
        principal.set("uid", user.uid.clone().map(Attr::String));

        // As Kubernetes reads a user name: a service account is system:serviceaccount:<namespace>:<name> with both
        // parts non-empty and no further colon, and a node is system:node:<name> with a non-empty name and the group
        // system:nodes (NodeIdentity, pkg/auth/nodeidentifier). Any other name, including a malformed one with either
        // prefix, is a plain user, which RBAC matches by its string and other policies may still allow.
        let service_account = user
            .name
            .strip_prefix("system:serviceaccount:")
            .and_then(|rest| rest.split_once(':'))
            .filter(|(ns, name)| !ns.is_empty() && !name.is_empty() && !name.contains(':'));
        let node_name = user
            .name
            .strip_prefix("system:node:")
            .filter(|name| !name.is_empty() && user.groups.iter().any(|g| g == "system:nodes"));

        if let Some((sa_namespace, sa_name)) = service_account {
            principal.set(
                "serviceAccountNamespace",
                Attr::String(sa_namespace.to_string()),
            );
            principal.set("serviceAccountName", Attr::String(sa_name.to_string()));

            /*if let Some(node_name) = user.extra.get(SERVICEACCOUNT_NODE_NAME_USERINFO_EXTRA_KEY) {
                entity_builder.add_attr("nodeName", node_name);
            }*/

            principal.entity_type = PRINCIPAL_SERVICEACCOUNT.to_string();
        } else if let Some(nodename) = node_name {
            principal.entity_type = PRINCIPAL_NODE.to_string();
            // TODO: Add some validation here
            principal.set("nodeName", Attr::String(nodename.to_string()));
        }

        Ok(principal)
    }

    /// The resource entity, whether the resource is namespaced (none: not known), the type mismatches of its request
    /// and stored objects by path prefix (see object_type_mismatch), and the object it cannot build, if any.
    fn construct_resource(
        &self,
        request_type: &RequestType,
        action_capability: &ActionCapability,
        action: &str,
    ) -> Result<BuiltResource, AuthorizerError> {
        let resource_attrs = match request_type {
            RequestType::NonResource(nonresource_attrs) => {
                return Ok((
                    EntityData::new(
                        RESOURCE_NONRESOURCEURL,
                        [(
                            "path",
                            Attr::string_or_unknown(match nonresource_attrs.path {
                                StarWildcardStringSelector::Any => None,
                                _ => Some(nonresource_attrs.path.to_string()),
                            }),
                        )],
                    ),
                    None,
                    vec![],
                    None,
                ))
            }
            RequestType::Resource(resource_attrs) => resource_attrs,
        };
        let mut resource = EntityData::new(
            RESOURCE_RESOURCE,
            [
                (
                    "apiGroup",
                    Attr::string_or_unknown(match resource_attrs.api_group {
                        StarWildcardStringSelector::Any => None,
                        _ => Some(resource_attrs.api_group.to_string()),
                    }),
                ),
                (
                    "resourceCombined",
                    // "*" and "*/<subresource>" stand for many resources: their resourceCombined is unknown, never
                    // the literal string.
                    Attr::string_or_unknown(match resource_attrs.resource {
                        CombinedResource::Any
                        | CombinedResource::AnyResourceSpecificSubresource { .. } => None,
                        _ => Some(resource_attrs.resource.to_string()),
                    }),
                ),
                (
                    "name",
                    Attr::string_or_unknown(match resource_attrs.name {
                        EmptyWildcardStringSelector::Any => None,
                        _ => Some(resource_attrs.name.to_string()),
                    }),
                ),
            ],
        );
        let namespace = Attr::string_or_unknown(match &resource_attrs.namespace {
            EmptyWildcardStringSelector::Any => None,
            EmptyWildcardStringSelector::Exact(ns_name) => Some(ns_name.clone()),
        });

        // A subresource has its own entity type in the schema, named resource_subresource
        // (e.g. core::serviceaccounts_token).
        let typed_resource = match &resource_attrs.resource {
            CombinedResource::ResourceOnly { resource } => Some((resource.as_str(), "")),
            CombinedResource::ResourceSubresource {
                resource,
                subresource,
            } => Some((resource.as_str(), subresource.as_str())),
            _ => None,
        };
        let resource_type = match (&resource_attrs.api_group, typed_resource) {
            (StarWildcardStringSelector::Exact(api_group), Some((resource, subresource))) => self
                .policies
                .schema_ref()
                .typed_resource(action, api_group, resource, subresource),
            _ => None,
        };
        let Some(resource_type) = resource_type else {
            // Untyped k8s::Resource case: the resource requested is not in the schema (discovery not being up to
            // date, or the requested resource being "virtual"), or there are several possible type matches.
            //
            // Here we cannot distinguish between namespace being "any" or "unset". We assume that the namespace is "any",
            // as we're arbitrarily selecting across a (possibly infinite) set of k8s resource types.
            // However, in theory all matched resources could be cluster-scoped (imagine apiGroup="foo" and resource="*"),
            // where all resources in apiGroup="foo" are cluster-scoped. If so, it would be better to make "resource has namespace"
            // queries return "false", but this we cannot know, we lose a little bit of precision here.
            // TODO: Create a Cedar issue to discuss whether "foo has bar" should be able to be unknown, which is what we want here.
            resource.set("namespace", namespace);
            // None here means that we don't know whether the resource is namespace-scoped or cluster-scoped.
            return Ok((resource, None, vec![], None));
        };
        let ResourceType {
            entity_type,
            has_namespace,
            has_namespace_metadata,
            kind,
            request,
            stored,
        } = resource_type;
        resource.entity_type = entity_type;

        // Only populate the namespace field if there is such an attribute in the schema.
        // The namespace is never set for a cluster-scoped resource
        // If the SAR specifies some exact namespace for a cluster-scoped resource,
        // the SAR value is ignored. TODO: Check if this is the case also for k8s RBAC.
        if has_namespace {
            resource.set("namespace", namespace);
        }

        // The type mismatch of the request or stored object, by path prefix (see object_type_mismatch).
        let mut object_mismatch: Vec<(&'static str, String)> = vec![];
        // The object ("request" or "stored") that the schema declares and the action has, but that cannot be built
        // (connect options are records), if any.
        let mut object_not_built: Option<&'static str> = None;

        match &resource_attrs.api_version {
            StarWildcardStringSelector::Exact(api_version) => {
                let api_group_version = match &resource_attrs.api_group {
                    StarWildcardStringSelector::Exact(api_group) => {
                        api_group_version(api_group, api_version)
                    }
                    StarWildcardStringSelector::Any => api_version.clone(),
                };

                // TODO: For now, we only populate the namespace metadata if conditional authorization is supported, in other words,
                // only when VAP is enabled. If decisions were computed directly based on namespace metadata (e.g. unconditional allow or deny),
                // then authorization would become state-dependent, and return varying results for the same SAR, depending on mutable etcd state.
                // In practice, the Node authorizer is state-dependent, but that is a specialized use-case, and we need to be careful to expose such things
                // to the policy author in a way that could be confusing. The general idea would be that authorization is stateless, and must return cacheable
                // responses, but then the enforcement point (e.g. the API server) is able to allow/deny individual requests based on data in etcd.
                // In the future, one could consider adding the ability to operate on namespace metadata for list, watch, deletecollection verbs as well,
                // those cannot be supported before the API server is able to enforce conditions for such requests.
                // It might also be unintuitive that the precondition on namespace metadata existing, is that the API version is an exact match.
                // Given these specific circumstances when this field is available, it is hard to say whether it is more confusing than helpful.
                if has_namespace_metadata
                    && action_capability.supports_conditional_decision(resource_attrs)
                {
                    resource.set(
                        "namespaceMetadata",
                        Attr::UnknownEntity(ENTITY_OBJECTMETA.to_string()),
                    );
                }

                // For verbs that do not carry request data, make "resource has request" return false. If the type
                // does not have a request, ok, don't add anything.
                if let (Some(request), true) = (&request, action_capability.has_request_object()) {
                    // Connect options (V1PodExecOptions) are record types, not entity types: the typed entity is
                    // built without a request object.
                    if !request.versions_are_entities {
                        object_not_built = Some("request");
                    } else {
                        object_mismatch.extend(
                            object_type_mismatch("request", kind.as_deref(), api_version, request)
                                .map(|m| ("resource.request", m)),
                        );
                        resource.set(
                            "request",
                            object(request, api_version, &api_group_version, kind.as_deref())?,
                        );
                    }
                }
                // For verbs that do not have stored data, make "resource has stored" return false. If the type does
                // not have a stored object, ok, don't add anything.
                if let (Some(stored), true) = (&stored, action_capability.has_stored_object()) {
                    // Connect options: the typed entity is built without a stored object.
                    if !stored.versions_are_entities {
                        object_not_built.get_or_insert("stored");
                    } else {
                        object_mismatch.extend(
                            object_type_mismatch("stored", kind.as_deref(), api_version, stored)
                                .map(|m| ("resource.stored", m)),
                        );
                        resource.set(
                            "stored",
                            object(stored, api_version, &api_group_version, kind.as_deref())?,
                        );
                    }
                }
            }
            // If the apiVersion is an any match, unlike the untyped case
            // (k8s::Resource), the specific resource entity type is used (e.g. core::pods). The objects of a request
            // are in one of the versions, which one is not known: each declared version may be there, so a forbid on
            // the object of a write, on the stored object or on a typed field of a read's object stays open. The
            // metadata of a read's object is beside the versions and the same in each: it still narrows what the read
            // selects. The guards of an exact version hold for each declared version: connect options are not built,
            // and a version whose type is not the object of the request is a mismatch when a condition reads it.
            // namespaceMetadata is set as in an exact version.
            StarWildcardStringSelector::Any => {
                if has_namespace_metadata
                    && action_capability.supports_conditional_decision(resource_attrs)
                {
                    resource.set(
                        "namespaceMetadata",
                        Attr::UnknownEntity(ENTITY_OBJECTMETA.to_string()),
                    );
                }
                if let (Some(request), true) = (&request, action_capability.has_request_object()) {
                    if !request.versions_are_entities {
                        object_not_built = Some("request");
                    } else {
                        object_mismatch.extend(
                            mismatch_in_any_version("request", kind.as_deref(), request)
                                .map(|m| ("resource.request", m)),
                        );
                        resource.set("request", object_in_any_version(request, kind.as_deref())?);
                    }
                }
                if let (Some(stored), true) = (&stored, action_capability.writes_a_stored_object())
                {
                    if !stored.versions_are_entities {
                        object_not_built.get_or_insert("stored");
                    } else {
                        object_mismatch.extend(
                            mismatch_in_any_version("stored", kind.as_deref(), stored)
                                .map(|m| ("resource.stored", m)),
                        );
                        resource.set("stored", object_in_any_version(stored, kind.as_deref())?);
                    }
                } else if let (Some(stored), true) = (
                    &stored,
                    action_capability.supports_selectors(resource_attrs),
                ) {
                    if !stored.versions_are_entities {
                        object_not_built.get_or_insert("stored");
                    } else if let Some(built) = metadata_only(stored, kind.as_deref())? {
                        object_mismatch.extend(
                            mismatch_in_any_version("stored", kind.as_deref(), stored)
                                .map(|m| ("resource.stored", m)),
                        );
                        resource.set("stored", built);
                    }
                }
            }
        }

        Ok((
            resource,
            Some(has_namespace),
            object_mismatch,
            object_not_built,
        ))
    }

    // INVARIANT: verb is validated to exist in the schema already.
    /// The verdict for one action.
    async fn is_authorized_for_action(
        &self,
        attrs: &Attributes,
        action: &str,
        kind: RequestKind,
    ) -> Result<Verdict, AuthorizerError> {
        let action_capability = self.policies.schema_ref().action_capabilities(kind, action);
        let principal = Self::construct_principal(&attrs.user)?;
        let (resource, namespace_scoped, object_mismatch, object_not_built) =
            self.construct_resource(&attrs.request_type, &action_capability, action)?;
        let resource_type = resource.entity_type.clone();

        let input = PartialInput {
            principal,
            action: action.to_string(),
            resource,
        };
        // A policy that reads an object this request cannot have built (the connect options of pods/exec) would
        // fold its body condition away and silently never fire: answer NoOpinion instead. A policy that does not
        // read it keeps its answer. The API server does send the connect options to a conditional authorizer for
        // create (its conditionalRequestClassifier makes create conditions-aware, and connect admission gets the
        // options as the object; luxas/kubernetes pkg/controlplane/apiserver/config.go and
        // staging/src/k8s.io/apiserver/pkg/endpoints/handlers/rest.go).
        // shortcut: the connect options are records, which the builder cannot leave unknown; build them as a typed
        // body when it can.
        if let Some(attr) = object_not_built {
            if self.policies.reads_an_object_not_built(&input, kind)? {
                return Ok(Verdict::NoOpinion(NoOpinionCause::ConnectOptionsNotBuilt(format!(
                    "the policies read the {attr} object of {resource_type}, but the authorizer does not build the \
                     connect options of a connect subresource yet"
                ))));
            }
        }

        Ok(match self.policies.evaluate(&input, kind)? {
            DetailedDecision::Allow(permitted_policy_ids) => {
                Verdict::Allow(AllowCause::Permits(permitted_policy_ids))
            }
            DetailedDecision::Conditional(residuals) => {
                //println!("conditional decision: {residuals}");

                // Fail closed when a condition reads a request or stored object whose type in the schema is not
                // the object of the request (see object_type_mismatch): the condition would read the wrong shape.
                if let Some((_, mismatch)) = object_mismatch
                    .iter()
                    .find(|(prefix, _)| residuals.reads(prefix))
                {
                    return Ok(Verdict::NoOpinion(NoOpinionCause::ObjectTypeMismatch(
                        mismatch.clone(),
                    )));
                }

                // Conditional Authorization is only supported for resource requests.
                // Thus, fold any non-resource request residual into NoOpinion.
                let resource_attrs = match &attrs.request_type {
                    RequestType::Resource(resource_attrs) => resource_attrs,
                    RequestType::NonResource(_) => {
                        return Ok(Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                            why: Unsupported::NonResourceRequest,
                            conditions: residuals,
                        }))
                    }
                };

                // For conditional authorization to be supported, apiGroup, apiVersion, and resource must be exact matches.
                // TODO: Should label selector authorization be allowed, even though we don't know the resource type?
                // https://github.com/upbound/kubernetes-cedar-authorizer/issues/34
                if action_capability.supports_conditional_decision(resource_attrs) {
                    // The namespace entity of the request is read by its path: a conditions review fills it from
                    // the looked-up Namespace.
                    let residuals = residuals.with_the_namespace_by_its_path()?;
                    if residuals.read_an_unknown_entity() {
                        // The conditions would read another entity of which only the id is known.
                        Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                            why: Unsupported::UnknownEntity,
                            conditions: Box::new(residuals),
                        })
                    } else {
                        Verdict::Conditional(Box::new(residuals))
                    }
                } else if action_capability.supports_selectors(resource_attrs) {
                    // Return the conditions as-is to a not-allowed SubjectAccessReview that did not populate the field selectors or label selectors,
                    // such that the caller can know what their permissions are through e.g. SelfSubjectAccessReview.
                    // By design, the condition and unknown_jsonpaths_to_uid are only cloned if this might be a possibility.
                    // If the selectors are both None; then with 99% probability the response will be a Deny, in which the clones need to
                    // be returned. (The 1% case is for when the condition is a tautology, e.g. "<residual> == <residual>").
                    /*let conditional_response_contents_if_not_authorized = match &attrs.request_type {
                        RequestType::Resource(resource_attrs) => {
                            if resource_attrs.field_selector.is_none() && resource_attrs.label_selector.is_none() {
                                Some((condition.clone(), unknown_jsonpaths_to_uid.clone()))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };*/

                    let answers = self
                        .selector_check
                        .all_selected_authorized(
                            self.policies.schema_ref(),
                            OpenRead {
                                residuals: *residuals,
                                selection: Selection {
                                    field_selector: resource_attrs.field_selector.as_ref(),
                                    label_selector: resource_attrs.label_selector.as_ref(),
                                    api_version: &resource_attrs.api_version,
                                    namespace_scoped: namespace_scoped.unwrap_or(true),
                                    name: &resource_attrs.name,
                                    namespace: &resource_attrs.namespace,
                                },
                            },
                        )
                        .await;
                    // Allowed only when no forbid applies to a selected object and some permit holds for each. A read
                    // the solver does not answer is an error of the request (HTTP 500): the API server's
                    // failurePolicy decides, never Allow.
                    // TODO: Name the policies, although we don't know exactly which allow policy fired, or which deny
                    // policy applies.
                    match answers {
                        // Which allow policies allow the objects is not known: the reason says that every selected
                        // object is allowed.
                        (QueryAnswer::Holds, QueryAnswer::Holds) => {
                            Verdict::Allow(AllowCause::EverySelectedObject)
                        }
                        // Returning the conditional response would be sound as long as the Cedar authorizer only can
                        // return NoOpinion responses (a conditional response is basically a NoOpinion with some extra
                        // data). If Cedar can start returning "actual" Deny responses in the future, the forbid
                        // question would tell a forbid that applies apart from no permit that holds.
                        // a forbid applies to a selected object: NoOpinion, as a forbid is; no policy id is known, so
                        // none is named
                        // (`Never` answers the permit question only; on the forbid one it is read as `Fails`)
                        (QueryAnswer::Fails | QueryAnswer::Never, _) => {
                            Verdict::NoOpinion(NoOpinionCause::NotEverySelectedObject)
                        }
                        // no forbid applies, and some selected object is not permitted: some may be, so the reason
                        // is that the selection is not all allowed
                        (QueryAnswer::Holds, QueryAnswer::Fails) => {
                            Verdict::NoOpinion(NoOpinionCause::NotEverySelectedObject)
                        }
                        // no forbid applies, and no permit holds for any selected object: no allow policy matched
                        (QueryAnswer::Holds, QueryAnswer::Never) => {
                            Verdict::NoOpinion(NoOpinionCause::NoPermit)
                        }
                        (QueryAnswer::NoAnswer, _)
                        | (QueryAnswer::Holds, QueryAnswer::NoAnswer) => {
                            return Err(AuthorizerError::Evaluation(
                                "the solver gave no answer for the objects of the read".to_string(),
                            ))
                        }
                    }
                } else {
                    // An exact group and resource gets here only when the action has no object to put conditions
                    // on (get, impersonate, a custom verb); else the request is not exact enough.
                    let why = if crate::reading::is_typed_resource(resource_attrs)
                        && !action_capability.has_request_object()
                        && !action_capability.has_stored_object()
                    {
                        Unsupported::ActionCannotCarryConditions
                    } else {
                        Unsupported::InexactResource
                    };
                    Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                        why,
                        conditions: residuals,
                    })
                }
            }
            DetailedDecision::Deny(forbidden_policy_ids) => {
                Verdict::NoOpinion(NoOpinionCause::Forbidden(forbidden_policy_ids))
            }
            DetailedDecision::NoOpinion => Verdict::NoOpinion(NoOpinionCause::NoPermit),
        })
    }
}

impl<S: SelectorCheck> CedarKubeAuthorizer<S> {
    /// The answer to a conditions review: the conditions this webhook wrote at authorization, evaluated on the
    /// object of the write, as the API server evaluates a conditions map (`ConditionsMap::evaluate`).
    ///
    /// - A decision that is not a conditions map of `cedar` conditions (another type, a condition of another type,
    ///   a text that is no policy) is not one this webhook wrote: its failure decision (Deny if it could deny, else
    ///   NoOpinion), so that the answer is one the API server takes for that decision. Never Allow.
    /// - When the request cannot be built (no admission request, an object that does not fit the schema, a
    ///   Namespace that cannot be read), the failure decision of the map: Deny if it has a Deny condition, else
    ///   NoOpinion. Never Allow.
    /// - A condition that fails to evaluate (an empty text, too long to be written) counts as an error of its effect.
    ///
    /// The Namespace of the write is looked up once, in `namespaces`, when a condition reads `namespaceMetadata` (on a
    /// type that declares it), or the namespace entity (`resource.namespace.name` on the generated schema); not
    /// otherwise. A failed lookup is the failure decision of the whole map: leaving the attribute absent would make a
    /// forbid guarded by `resource has namespaceMetadata` not apply.
    pub async fn evaluate_conditions(
        &self,
        decision: &ConditionsAwareDecision,
        admission: Option<&AdmissionRequest>,
        namespaces: &impl NamespaceSource,
    ) -> ConditionsAwareDecision {
        let written = decision.r#type == "ConditionsMap"
            && decision.deny.is_none()
            && decision.no_opinion.is_none()
            && decision.allow.is_none()
            && decision.union.is_none();
        let fail = |failure: FailureDecision, error: String| match failure {
            FailureDecision::Deny => ConditionsAwareDecision::deny(error.clone(), Some(error)),
            FailureDecision::NoOpinion => {
                ConditionsAwareDecision::no_opinion(error.clone(), Some(error))
            }
        };
        let map = match &decision.conditions_map {
            Some(map) if written => map,
            _ => {
                return fail(
                    decision.failure_decision(),
                    format!(
                        "a {:?} decision is not one this webhook wrote",
                        decision.r#type
                    ),
                )
            }
        };
        let conditions = || {
            map.deny_conditions
                .iter()
                .chain(&map.no_opinion_conditions)
                .chain(&map.allow_conditions)
        };
        for c in conditions() {
            let readable = c.r#type == cedar_adapter::CEDAR_CONDITION_TYPE
                && (c.condition.is_empty() || cedar_adapter::is_residual_policy(&c.condition));
            if !readable {
                return fail(
                    map.failure_decision(),
                    format!("condition {:?} is not one this webhook wrote", c.id),
                );
            }
        }
        let failure = |error: String| fail(map.failure_decision(), error);
        let Some(admission) = admission else {
            return failure("the review has no admission request".to_string());
        };
        let reads_the_namespace =
            conditions().any(|c| cedar_adapter::reads_the_namespace(&c.condition));
        let reads_the_namespace_metadata =
            conditions().any(|c| cedar_adapter::reads_the_namespace_metadata(&c.condition));
        let input = match self
            .concrete_input(
                admission,
                reads_the_namespace,
                reads_the_namespace_metadata,
                namespaces,
            )
            .await
        {
            Ok(input) => input,
            Err(error) => return failure(error.to_string()),
        };
        map.evaluate(|c| {
            if c.condition.is_empty() {
                return Err("the condition has no text: it was too long to be written".to_string());
            }
            input.evaluate(&c.condition)
        })
    }

    /// The request of a conditions review, of which everything is known. `reads_the_namespace`: a condition reads
    /// the namespace entity; `reads_the_namespace_metadata`: a condition reads `resource.namespaceMetadata`. Either
    /// way the Namespace is looked up.
    async fn concrete_input(
        &self,
        admission: &AdmissionRequest,
        reads_the_namespace: bool,
        reads_the_namespace_metadata: bool,
        namespaces: &impl NamespaceSource,
    ) -> Result<cedar_adapter::ConcreteInput, AuthorizerError> {
        let verb = match admission.operation.as_str() {
            "CREATE" => "create",
            "UPDATE" => "update",
            "DELETE" => "delete",
            "CONNECT" => "connect",
            other => {
                return Err(AuthorizerError::Evaluation(format!(
                    "an admission request of the operation {other:?}"
                )))
            }
        };
        let resource = &admission.resource;
        // The object is in the version of `resource`; a request in another version was authorized in that one.
        let requested = (
            admission.request_resource.as_ref().unwrap_or(resource),
            admission
                .request_sub_resource
                .as_ref()
                .unwrap_or(&admission.sub_resource),
        );
        if requested != (resource, &admission.sub_resource) {
            return Err(AuthorizerError::Evaluation(format!(
                "the request was for {:?}, the object is of {resource:?}",
                requested.0
            )));
        }
        let combined = match admission.sub_resource.as_str() {
            "" => resource.resource.clone(),
            sub => format!("{}/{sub}", resource.resource),
        };
        let request_type = RequestType::Resource(ResourceAttributes {
            namespace: EmptyWildcardStringSelector::Exact(admission.namespace.clone()),
            resource: combined.parse()?,
            name: EmptyWildcardStringSelector::Exact(admission.name.clone()),
            api_group: StarWildcardStringSelector::Exact(resource.group.clone()),
            api_version: StarWildcardStringSelector::Exact(resource.version.clone()),
            field_selector: None,
            label_selector: None,
        });
        let user = &admission.user_info;
        let principal = Self::construct_principal(&UserInfo {
            name: user.username.clone(),
            uid: user.uid.clone(),
            groups: user.groups.iter().cloned().collect(),
            extra: user.extra.clone().into_iter().collect(),
        })?;
        let schema = self.policies.schema_ref();
        let capability = schema.action_capabilities(RequestKind::Resource, verb);
        // A condition never reads an object whose type mismatches or that is not built: the authorizer answered
        // NoOpinion for those.
        let (mut resource_data, _, _, _) =
            self.construct_resource(&request_type, &capability, verb)?;
        let attrs = resource_data.attrs.get_or_insert_with(BTreeMap::new);
        // A type that declares namespaceMetadata (every namespaced type of demo/e2e.cedarschema) is evaluated without
        // it, and without a lookup, when no condition reads it.
        if !reads_the_namespace_metadata {
            attrs.remove("namespaceMetadata");
        }
        let has_namespace_metadata = attrs.contains_key("namespaceMetadata");
        // A cluster-scoped request has no namespace attribute, and no Namespace to look up.
        let namespace = match attrs.get("namespace") {
            Some(Attr::String(namespace)) if has_namespace_metadata || reads_the_namespace => {
                let metadata = namespaces.metadata(namespace).await.map_err(|e| {
                    AuthorizerError::Evaluation(format!("the Namespace {namespace:?}: {e}"))
                })?;
                Some(metadata)
            }
            _ if has_namespace_metadata => {
                return Err(AuthorizerError::Evaluation(
                    "resource.namespaceMetadata of a request without a namespace".to_string(),
                ))
            }
            _ => None,
        };
        if let (Some(metadata), true) = (&namespace, has_namespace_metadata) {
            attrs.insert(
                "namespaceMetadata".to_string(),
                Attr::Object(metadata.clone()),
            );
        }
        for (attr, object) in [
            ("request", &admission.object),
            ("stored", &admission.old_object),
        ] {
            let Some(Attr::Record(fields)) = attrs.get_mut(attr) else {
                continue;
            };
            let Some(object) = object else {
                return Err(AuthorizerError::Evaluation(format!(
                    "the admission request has no object for resource.{attr}"
                )));
            };
            for (key, value) in fields.iter_mut() {
                if let Attr::UnknownEntity(_) = value {
                    *value = Attr::Object(match key.as_str() {
                        "metadata" => object["metadata"].clone(),
                        _ => object.clone(),
                    });
                }
            }
        }
        self.policies.concrete_input(
            &PartialInput {
                principal,
                action: verb.to_string(),
                resource: resource_data,
            },
            namespace.as_ref(),
        )
    }
}

impl<S: SelectorCheck> KubernetesAuthorizer for CedarKubeAuthorizer<S> {
    async fn is_authorized(&self, mut attrs: Attributes) -> Result<Response, AuthorizerError> {
        let action_str = attrs.verb.to_string();
        let kind = match &mut attrs.request_type {
            RequestType::Resource(resource_attrs) => {
                // Lookup the action capabilities for the resource request. An error is returned if the action is not supported.
                let action_capability = self
                    .policies
                    .schema_ref()
                    .action_capabilities(RequestKind::Resource, &action_str);
                // A get is a read of the object of its name, but takes no selectors: Kubernetes has them only for list,
                // watch and deletecollection, and a get with selectors is answered as one without them.
                if action_capability.supports_selectors(resource_attrs) && action_str != "get" {
                    // Populate the resource attributes from the field selectors, if present.
                    crate::reading::default_from_selectors(resource_attrs)?;
                } else {
                    resource_attrs.field_selector = None;
                    resource_attrs.label_selector = None;
                }
                RequestKind::Resource
            }
            RequestType::NonResource(_) => {
                // Lookup the action capabilities for the non-resource request. An error is returned if the action is not supported.
                RequestKind::NonResource
            }
        };

        let actions = self.policies.schema_ref().actions(kind)?;

        // A verb the schema has no action for: no policy can allow it, so NoOpinion, as RBAC answers a verb that
        // no rule names (the authorizers after this one decide, and the API server answers 403).
        if !actions.contains(&action_str) {
            return respond(
                &action_str,
                Verdict::NoOpinion(NoOpinionCause::UnknownAction),
            );
        }

        match attrs.verb {
            // If the action is Any, verify that all actions are unconditionally allowed.
            Verb::Any => {
                // TODO: Check the * action first, then others.
                // Deliberately shadow the action_str variable so it isn't accidentally used.
                // The actions after the first that is not allowed are not checked (an error there does not count).
                let mut verdicts = Vec::new();
                for action_str in actions.iter() {
                    let verdict = self
                        .is_authorized_for_action(&attrs, action_str.as_str(), kind)
                        .await?;
                    let allowed = matches!(verdict, Verdict::Allow(_));
                    verdicts.push((action_str.to_string(), verdict));
                    if !allowed {
                        break;
                    }
                }
                respond("*", Verdict::all_of(verdicts))
            }
            // The rule is in `crate::decision`.
            _ => respond(
                &action_str,
                self.is_authorized_for_action(&attrs, &action_str, kind)
                    .await?,
            ),
        }
    }
}

/// The mismatch of the type that a Versioned<Kind> record declares for a version with the object of the request,
/// if there is one. The object of a resource whose @kind is Pod, in version v1, is a V1Pod; the generated schema
/// types the status subresource core::pods_status as V1PodStatus instead, although the API server sends a whole Pod.
/// A condition on such an object would read the wrong shape.
fn object_type_mismatch(
    attr: &str,
    kind: Option<&str>,
    api_version: &str,
    versions: &ObjectVersions,
) -> Option<String> {
    let kind = kind?;
    let name = versions.attributes.get(api_version)?.as_ref().ok()?;
    let basename = name.rsplit("::").next()?;
    let mut chars = api_version.chars();
    let expected = format!(
        "{}{}{kind}",
        chars.next()?.to_ascii_uppercase(),
        chars.as_str()
    );
    (basename != expected).then(|| {
        format!(
            "the {attr} object is a {kind} ({expected}), but the schema types version {api_version} as {basename}"
        )
    })
}

/// The type mismatch of the object `attr` in any of its declared versions (see object_type_mismatch), the first one.
fn mismatch_in_any_version(
    attr: &str,
    kind: Option<&str>,
    versions: &ObjectVersions,
) -> Option<String> {
    versions
        .attributes
        .keys()
        .filter(|name| !["apiVersion", "kind", "metadata"].contains(&name.as_str()))
        .find_map(|version| object_type_mismatch(attr, kind, version, versions))
}

/// The object of a write, or the stored object, in the version of the request. The authorizer does not see the
/// object: the version and the metadata are unknown.
fn object(
    versions: &ObjectVersions,
    api_version: &str,
    api_group_version: &str,
    kind: Option<&str>,
) -> Result<Attr, AuthorizerError> {
    // TODO: Enforce all these invariants early on, instead of here (late).
    // In that case, we can guard against ever starting to consider a faulty schema and
    // thus failing all authz requests.
    let kind = kind.ok_or_else(|| {
        AuthorizerError::UnexpectedSchemaShape(
            "schema should have kind annotation registered at GVR resource entity".to_string(),
        )
    })?;
    let version = versions.attributes.get(api_version);
    let mut fields = BTreeMap::new();
    if let Some(version) = version {
        let entity_type = version
            .clone()
            .map_err(AuthorizerError::UnexpectedSchemaShape)?;
        fields.insert(api_version.to_string(), Attr::UnknownEntity(entity_type));
    }
    fields.insert(
        "apiVersion".to_string(),
        Attr::String(api_group_version.to_string()),
    );
    fields.insert("kind".to_string(), Attr::String(kind.to_string()));
    // The metadata is shown in every version, declared or not, and the typed version only in a declared one: the
    // version alone never denies. Connect options (PodExecOptions) have no metadata.
    if versions.has_metadata {
        fields.insert(
            "metadata".to_string(),
            Attr::UnknownEntity(ENTITY_OBJECTMETA.to_string()),
        );
    }
    Ok(Attr::Record(fields))
}

/// An object of a write in any version (`*`), the object of the request or the stored one: its kind, an unknown `apiVersion`, the metadata where the versions
/// have it, and each declared version as an attribute that may or may not be there.
fn object_in_any_version(
    versions: &ObjectVersions,
    kind: Option<&str>,
) -> Result<Attr, AuthorizerError> {
    let kind = kind.ok_or_else(|| {
        AuthorizerError::UnexpectedSchemaShape(
            "schema should have kind annotation registered at GVR resource entity".to_string(),
        )
    })?;
    let mut fields = BTreeMap::from([
        ("apiVersion".to_string(), Attr::UnknownString),
        ("kind".to_string(), Attr::String(kind.to_string())),
    ]);
    if versions.has_metadata {
        fields.insert(
            "metadata".to_string(),
            Attr::UnknownEntity(ENTITY_OBJECTMETA.to_string()),
        );
    }
    for (name, entity_type) in &versions.attributes {
        // (`apiVersion` and `kind` are `Err`, no entity types; `metadata` is an entity type, and skipped because it is
        // in the fields already: none of the three is a version)
        if let (false, Ok(entity_type)) = (fields.contains_key(name), entity_type) {
            fields.insert(name.clone(), Attr::MaybeUnknownEntity(entity_type.clone()));
        }
    }
    Ok(Attr::Record(fields))
}

/// The stored object of a read in any version, as [`object_in_any_version`] makes it: the object is served in one
/// of the versions, and a forbid on a typed field of any of them may apply. None when the versions have no metadata:
/// a read is narrowed by the metadata.
fn metadata_only(
    versions: &ObjectVersions,
    kind: Option<&str>,
) -> Result<Option<Attr>, AuthorizerError> {
    if !versions.has_metadata {
        return Ok(None);
    }
    object_in_any_version(versions, kind).map(Some)
}

/// The `apiVersion` of an object of the group: `v1` for the core group, `apps/v1` for the group `apps`.
fn api_group_version(api_group: &str, api_version: &str) -> String {
    if api_group.is_empty() {
        api_version.to_string()
    } else {
        format!("{api_group}/{api_version}")
    }
}

#[cfg(test)]
mod builder_tests {
    //! The request the engine builds, as data, on `demo/e2e.cedarschema`.

    use std::collections::{BTreeMap, HashSet};
    use std::sync::Arc;

    use super::CedarKubeAuthorizer;
    use crate::cedar_adapter::{self, RequestKind, Schema, SchemaFormat};
    use crate::k8s_authorizer::{
        CombinedResource, EmptyWildcardStringSelector, NonResourceAttributes, RequestType,
        ResourceAttributes, StarWildcardStringSelector, UserInfo,
    };
    use crate::partial_input::{Attr, EntityData};
    use crate::selector::{OpenRead, QueryAnswer, SelectorCheck};

    /// The builder tests evaluate nothing.
    struct NoSelectorCheck;

    impl SelectorCheck for NoSelectorCheck {
        async fn all_selected_authorized(
            &self,
            _schema: &Schema,
            _open: OpenRead<'_>,
        ) -> (QueryAnswer, QueryAnswer) {
            unreachable!("the builder tests do not evaluate")
        }
    }

    fn authorizer() -> CedarKubeAuthorizer<NoSelectorCheck> {
        authorizer_on(include_str!("../../../../demo/e2e.cedarschema"))
    }

    fn authorizer_on(schema: &str) -> CedarKubeAuthorizer<NoSelectorCheck> {
        let schema = Schema::parse(schema, SchemaFormat::Cedar).unwrap();
        let policies = cedar_adapter::PolicySet::from_str("", Arc::new(schema)).unwrap();
        CedarKubeAuthorizer::new(policies, NoSelectorCheck)
    }

    fn user(name: &str) -> UserInfo {
        UserInfo {
            name: name.to_string(),
            uid: None,
            groups: HashSet::from(["system:authenticated".to_string()]),
            extra: BTreeMap::new(),
        }
    }

    fn string(s: &str) -> Attr {
        Attr::String(s.to_string())
    }

    fn unknown(entity_type: &str) -> Attr {
        Attr::UnknownEntity(entity_type.to_string())
    }

    fn resource(
        api_group: Option<&str>,
        resource: CombinedResource,
        namespace: Option<&str>,
        name: Option<&str>,
        api_version: Option<&str>,
    ) -> RequestType {
        let star = |v: Option<&str>| {
            v.map_or(StarWildcardStringSelector::Any, |v| {
                StarWildcardStringSelector::Exact(v.to_string())
            })
        };
        let empty = |v: Option<&str>| {
            v.map_or(EmptyWildcardStringSelector::Any, |v| {
                EmptyWildcardStringSelector::Exact(v.to_string())
            })
        };
        RequestType::Resource(ResourceAttributes {
            namespace: empty(namespace),
            resource,
            name: empty(name),
            api_group: star(api_group),
            api_version: star(api_version),
            field_selector: None,
            label_selector: None,
        })
    }

    fn pods() -> CombinedResource {
        CombinedResource::ResourceOnly {
            resource: "pods".to_string(),
        }
    }

    /// The resource entity of `action` on the request, and whether it is namespaced.
    fn build(action: &str, request_type: &RequestType) -> (EntityData, Option<bool>) {
        build_with(authorizer(), action, request_type)
    }

    /// As [`build`], with the generated schema of the kind tests: it has every verb and the group `apps`.
    fn build_generated(action: &str, request_type: &RequestType) -> (EntityData, Option<bool>) {
        let schema = Schema::parse(
            include_str!("../../../../demo/e2e.cedarschema"),
            SchemaFormat::Cedar,
        )
        .unwrap();
        let policies = cedar_adapter::PolicySet::from_str("", Arc::new(schema)).unwrap();
        build_with(
            CedarKubeAuthorizer::new(policies, NoSelectorCheck),
            action,
            request_type,
        )
    }

    fn build_with(
        authorizer: CedarKubeAuthorizer<NoSelectorCheck>,
        action: &str,
        request_type: &RequestType,
    ) -> (EntityData, Option<bool>) {
        let kind = match request_type {
            RequestType::Resource(_) => RequestKind::Resource,
            RequestType::NonResource(_) => RequestKind::NonResource,
        };
        let capability = authorizer
            .policies
            .schema_ref()
            .action_capabilities(kind, action);
        let (resource, namespaced, _, _) = authorizer
            .construct_resource(request_type, &capability, action)
            .unwrap();
        (resource, namespaced)
    }

    fn pod_object() -> Attr {
        Attr::Record(BTreeMap::from([
            ("v1".to_string(), unknown("core::V1Pod")),
            ("apiVersion".to_string(), string("v1")),
            ("kind".to_string(), string("Pod")),
            ("metadata".to_string(), unknown("meta::V1ObjectMeta")),
        ]))
    }

    #[test]
    fn a_user_is_known_by_name_groups_extra_and_uid() {
        let mut user = user("lucas");
        user.uid = Some("u-1".to_string());
        user.extra = BTreeMap::from([("scopes".to_string(), vec!["a".to_string()])]);
        assert_eq!(
            CedarKubeAuthorizer::<NoSelectorCheck>::construct_principal(&user).unwrap(),
            EntityData::new(
                "k8s::User",
                [
                    ("username", string("lucas")),
                    (
                        "groups",
                        Attr::StringSet(["system:authenticated".to_string()].into()),
                    ),
                    (
                        "extra",
                        Attr::StringSetMap(BTreeMap::from([(
                            "scopes".to_string(),
                            vec!["a".to_string()]
                        )]))
                    ),
                    ("uid", string("u-1")),
                ]
            )
        );
    }

    #[test]
    fn service_accounts_nodes_and_the_anonymous_user_are_principals_of_their_own() {
        let principal =
            |name: &str| CedarKubeAuthorizer::<NoSelectorCheck>::construct_principal(&user(name));
        let sa = principal("system:serviceaccount:ns1:builder").unwrap();
        assert_eq!(sa.entity_type, "k8s::ServiceAccount");
        let attrs = sa.attrs.unwrap();
        assert_eq!(attrs["serviceAccountNamespace"], string("ns1"));
        assert_eq!(attrs["serviceAccountName"], string("builder"));
        assert!(!attrs.contains_key("uid"));

        let mut node_user = user("system:node:node-1");
        node_user.groups.insert("system:nodes".to_string());
        let node = CedarKubeAuthorizer::<NoSelectorCheck>::construct_principal(&node_user).unwrap();
        assert_eq!(node.entity_type, "k8s::Node");
        assert_eq!(node.attrs.unwrap()["nodeName"], string("node-1"));

        assert_eq!(
            principal("system:anonymous").unwrap(),
            EntityData::unknown_attrs("k8s::UnauthenticatedUser")
        );
        // as Kubernetes reads them: a malformed service account name, and a node name without the group
        // system:nodes, are plain users
        assert_eq!(
            principal("system:serviceaccount:ns1").unwrap().entity_type,
            "k8s::User"
        );
        assert_eq!(
            principal("system:node:node-1").unwrap().entity_type,
            "k8s::User"
        );
    }

    #[test]
    fn a_create_has_the_object_of_the_write_and_the_namespace_metadata() {
        let (entity, namespaced) = build(
            "create",
            &resource(Some(""), pods(), Some("ns1"), None, Some("v1")),
        );
        assert_eq!(namespaced, Some(true));
        assert_eq!(
            entity,
            EntityData::new(
                "core::pods",
                [
                    ("apiGroup", string("")),
                    ("resourceCombined", string("pods")),
                    ("name", Attr::UnknownString),
                    ("namespace", string("ns1")),
                    ("namespaceMetadata", unknown("meta::V1ObjectMeta")),
                    ("request", pod_object()),
                ]
            )
        );
    }

    /// A get is a read: it has the stored object, as a list has.
    #[test]
    fn a_get_and_a_list_have_the_stored_object() {
        let (get, _) = build(
            "get",
            &resource(Some(""), pods(), Some("ns1"), Some("p1"), Some("v1")),
        );
        assert_eq!(
            get,
            EntityData::new(
                "core::pods",
                [
                    ("apiGroup", string("")),
                    ("resourceCombined", string("pods")),
                    ("name", string("p1")),
                    ("namespace", string("ns1")),
                    ("stored", pod_object()),
                ]
            )
        );
        // Cluster-wide: the namespace is unknown.
        let (list, namespaced) = build("list", &resource(Some(""), pods(), None, None, Some("v1")));
        assert_eq!(namespaced, Some(true));
        let attrs = list.attrs.unwrap();
        assert_eq!(attrs["namespace"], Attr::UnknownString);
        assert_eq!(attrs["stored"], pod_object());
        assert!(!attrs.contains_key("request"));
        assert!(!attrs.contains_key("namespaceMetadata"));
    }

    /// An update and a patch have the object of the write and the stored object; a delete has the stored object
    /// only.
    #[test]
    fn a_write_has_the_objects_its_verb_has() {
        let p1 = resource(Some(""), pods(), Some("ns1"), Some("p1"), Some("v1"));
        for verb in ["update", "patch"] {
            let (entity, namespaced) = build_generated(verb, &p1);
            assert_eq!(namespaced, Some(true), "{verb}");
            let attrs = entity.attrs.unwrap();
            assert_eq!(attrs["request"], pod_object(), "{verb}");
            assert_eq!(attrs["stored"], pod_object(), "{verb}");
        }
        let (entity, _) = build_generated("delete", &p1);
        let attrs = entity.attrs.unwrap();
        assert_eq!(attrs["stored"], pod_object());
        assert!(!attrs.contains_key("request"));
    }

    /// The object of a named group has the `apiVersion` of the group.
    #[test]
    fn an_object_of_a_named_group_has_the_api_version_of_the_group() {
        let deployments = CombinedResource::ResourceOnly {
            resource: "deployments".to_string(),
        };
        let (entity, _) = build_generated(
            "update",
            &resource(
                Some("apps"),
                deployments,
                Some("ns1"),
                Some("d1"),
                Some("v1"),
            ),
        );
        assert_eq!(entity.entity_type, "apps::deployments");
        let deployment = Attr::Record(BTreeMap::from([
            ("v1".to_string(), unknown("apps::V1Deployment")),
            ("apiVersion".to_string(), string("apps/v1")),
            ("kind".to_string(), string("Deployment")),
            ("metadata".to_string(), unknown("meta::V1ObjectMeta")),
        ]));
        let attrs = entity.attrs.unwrap();
        assert_eq!(attrs["request"], deployment);
        assert_eq!(attrs["stored"], deployment);
    }

    /// A version the type does not declare shows `apiVersion`, `kind` and `metadata`, and no typed version: the
    /// version alone never denies.
    #[test]
    fn a_version_the_type_does_not_declare_has_metadata_and_no_typed_object() {
        let (entity, _) = build(
            "create",
            &resource(Some(""), pods(), Some("ns1"), None, Some("v2")),
        );
        assert_eq!(
            entity.attrs.unwrap()["request"],
            Attr::Record(BTreeMap::from([
                ("apiVersion".to_string(), string("v2")),
                ("kind".to_string(), string("Pod")),
                ("metadata".to_string(), unknown("meta::V1ObjectMeta")),
            ]))
        );
    }

    #[test]
    fn a_subresource_has_its_own_type() {
        let status = CombinedResource::ResourceSubresource {
            resource: "nodes".to_string(),
            subresource: "status".to_string(),
        };
        let (entity, _) = build(
            "update",
            &resource(Some(""), status, None, Some("node-1"), Some("v1")),
        );
        assert_eq!(entity.entity_type, "core::nodes_status");
        assert_eq!(
            entity.attrs.unwrap()["resourceCombined"],
            string("nodes/status")
        );
    }

    #[test]
    fn a_resource_the_schema_does_not_know_is_untyped() {
        let foos = CombinedResource::ResourceOnly {
            resource: "foos".to_string(),
        };
        let (entity, namespaced) = build(
            "get",
            &resource(Some("example.com"), foos, None, Some("f1"), Some("v1")),
        );
        assert_eq!(namespaced, None);
        assert_eq!(
            entity,
            EntityData::new(
                "k8s::Resource",
                [
                    ("apiGroup", string("example.com")),
                    ("resourceCombined", string("foos")),
                    ("name", string("f1")),
                    ("namespace", Attr::UnknownString),
                ]
            )
        );
        // Any group: untyped as well.
        let (entity, _) = build("get", &resource(None, pods(), Some("ns1"), None, None));
        assert_eq!(entity.entity_type, "k8s::Resource");
        assert_eq!(entity.attrs.unwrap()["apiGroup"], Attr::UnknownString);
    }

    #[test]
    fn the_api_version_names_the_group_unless_it_is_the_core_group() {
        assert_eq!(super::api_group_version("", "v1"), "v1");
        assert_eq!(super::api_group_version("apps", "v1"), "apps/v1");
    }

    #[test]
    fn a_non_resource_request_has_a_path() {
        let request = |path: StarWildcardStringSelector| {
            RequestType::NonResource(NonResourceAttributes { path })
        };
        let (entity, namespaced) = build(
            "get",
            &request(StarWildcardStringSelector::Exact("/healthz".to_string())),
        );
        assert_eq!(namespaced, None);
        assert_eq!(
            entity,
            EntityData::new(
                "k8s::nonresource::NonResourceURL",
                [("path", string("/healthz"))]
            )
        );
        let (entity, _) = build("get", &request(StarWildcardStringSelector::Any));
        assert_eq!(entity.attrs.unwrap()["path"], Attr::UnknownString);
    }

    /// demo/e2e.cedarschema states what the authorizer builds: for each kind of principal, namespaced and
    /// cluster-scoped, typed and untyped resources, non-resource requests, impersonation and constrained
    /// impersonation, the entities and the request validate against it, with the attributes listed here. A policy
    /// that uses each attribute aligned with the authorizer validates in strict mode.
    #[test]
    fn the_e2e_schema_states_what_the_authorizer_builds() {
        use crate::k8s_authorizer::{
            Attributes, EmptyWildcardStringSelector as Ns, StarWildcardStringSelector as Star, Verb,
        };
        use crate::partial_input::PartialInput;
        use cedar_policy::{PolicySet, Schema, ValidationMode, Validator};

        const SCHEMA: &str = include_str!("../../../../demo/e2e.cedarschema");
        let authorizer = authorizer();
        // The type and the attribute names of the principal and of the resource that the authorizer builds for
        // `attrs` and `action`, once the entities and the request validate against the schema.
        let built_shape = |attrs: &Attributes, action: &str| {
            let kind = match &attrs.request_type {
                RequestType::Resource(_) => RequestKind::Resource,
                RequestType::NonResource(_) => RequestKind::NonResource,
            };
            let schema = authorizer.policies.schema_ref();
            if !schema
                .actions(kind)
                .map_err(|e| e.to_string())?
                .contains(&action.to_string())
            {
                return Err(format!("no action {action}"));
            }
            let capability = schema.action_capabilities(kind, action);
            let principal =
                CedarKubeAuthorizer::<NoSelectorCheck>::construct_principal(&attrs.user)
                    .map_err(|e| e.to_string())?;
            let (resource, _, _, _) = authorizer
                .construct_resource(&attrs.request_type, &capability, action)
                .map_err(|e| e.to_string())?;
            let names = |e: &EntityData| {
                let mut names: Vec<String> =
                    e.attrs.iter().flatten().map(|(k, _)| k.clone()).collect();
                names.sort();
                names
            };
            let shape = (
                principal.entity_type.clone(),
                names(&principal),
                resource.entity_type.clone(),
                names(&resource),
            );
            let input = PartialInput {
                principal,
                action: action.to_string(),
                resource,
            };
            authorizer
                .policies
                .evaluate(&input, kind)
                .map_err(|e| format!("entities or request: {e}"))?;
            Ok::<_, String>(shape)
        };

        let exact = |s: &str| Star::Exact(s.to_string());
        let ns = |s: &str| Ns::Exact(s.to_string());
        let res = |r: &str| CombinedResource::ResourceOnly {
            resource: r.to_string(),
        };
        let sub = |r: &str, s: &str| CombinedResource::ResourceSubresource {
            resource: r.to_string(),
            subresource: s.to_string(),
        };
        // a node carries the group system:nodes, as a real node does (NodeIdentity)
        let principal = |name: &str| {
            let mut u = user(name);
            if name.starts_with("system:node:") {
                u.groups.insert("system:nodes".to_string());
            }
            u
        };
        let resource =
            |name: &str, verb, group: &str, version: Star, r, namespace, rname| Attributes {
                user: principal(name),
                verb,
                request_type: RequestType::Resource(ResourceAttributes {
                    namespace,
                    resource: r,
                    name: rname,
                    api_group: exact(group),
                    api_version: version,
                    field_selector: None,
                    label_selector: None,
                }),
            };
        let user = "alice";
        let sa = "system:serviceaccount:e2e-ns:sa";
        let node = "system:node:node-1";
        let anonymous = "system:anonymous";
        let v1 = || exact("v1");

        let principal_attrs = |extra: &[&'static str]| {
            let mut a = vec!["extra", "groups", "username"];
            a.extend_from_slice(extra);
            a.sort();
            a
        };
        let typed = ["apiGroup", "name", "resourceCombined"];
        let with = |extra: &[&'static str]| {
            let mut a = typed.to_vec();
            a.extend_from_slice(extra);
            a.sort();
            a
        };
        let (u, s, n) = ("k8s::User", "k8s::ServiceAccount", "k8s::Node");
        let auth = |r: &str| format!("io::k8s::authentication::{r}");
        #[rustfmt::skip]
        let cases = vec![
            // a get is a read: it has the stored object of its name
            ("get", resource(user, Verb::Get, "", Star::Any, res("pods"), ns("e2e-ns"), ns("p")),
                (u, principal_attrs(&[]), "core::pods".to_string(), with(&["namespace", "stored"]))),
            ("create", resource(sa, Verb::Create, "", v1(), res("pods"), ns("e2e-ns"), Ns::Any),
                (s, principal_attrs(&["serviceAccountName", "serviceAccountNamespace"]), "core::pods".to_string(),
                 with(&["namespace", "namespaceMetadata", "request"]))),
            ("update", resource(user, Verb::Update, "", v1(), res("secrets"), ns("e2e-ns"), ns("s")),
                (u, principal_attrs(&[]), "core::secrets".to_string(),
                 with(&["namespace", "namespaceMetadata", "request", "stored"]))),
            ("delete", resource(user, Verb::Delete, "", v1(), res("configmaps"), ns("e2e-ns"), ns("c")),
                (u, principal_attrs(&[]), "core::configmaps".to_string(), with(&["namespace", "namespaceMetadata", "stored"]))),
            ("list", resource(user, Verb::List, "", v1(), res("secrets"), Ns::Any, Ns::Any),
                (u, principal_attrs(&[]), "core::secrets".to_string(), with(&["namespace", "stored"]))),
            ("get", resource(node, Verb::Get, "", v1(), res("nodes"), Ns::Any, ns("node-1")),
                (n, principal_attrs(&["nodeName"]), "core::nodes".to_string(), with(&["stored"]))),
            ("update", resource(node, Verb::Update, "", v1(), sub("nodes", "status"), Ns::Any, ns("node-1")),
                (n, principal_attrs(&["nodeName"]), "core::nodes_status".to_string(), with(&["request", "stored"]))),
            ("get", resource(anonymous, Verb::Get, "", v1(), res("namespaces"), Ns::Any, ns("e2e-ns")),
                ("k8s::UnauthenticatedUser", vec![], "core::namespaces".to_string(), with(&["stored"]))),
            ("create", resource(user, Verb::Create, "apps", v1(), res("deployments"), ns("e2e-ns"), Ns::Any),
                (u, principal_attrs(&[]), "apps::deployments".to_string(), with(&["namespace", "namespaceMetadata", "request"]))),
            ("get", resource(user, Verb::Get, "example.com", v1(), res("widgets"), ns("e2e-ns"), ns("w")),
                (u, principal_attrs(&[]), "k8s::Resource".to_string(), with(&["namespace"]))),
            ("*", resource(user, Verb::Any, "", v1(), res("pods"), ns("e2e-ns"), ns("p")),
                (u, principal_attrs(&[]), "core::pods".to_string(), with(&["namespace"]))),
            ("impersonate", resource(user, Verb::Impersonate, "authentication.k8s.io", Star::Any, res("users"), Ns::Any, ns("bob")),
                (u, principal_attrs(&[]), auth("users"), with(&[]))),
            ("impersonate", resource(user, Verb::Impersonate, "authentication.k8s.io", Star::Any, res("groups"), Ns::Any, ns("g")),
                (u, principal_attrs(&[]), auth("groups"), with(&[]))),
            ("impersonate", resource(user, Verb::Impersonate, "authentication.k8s.io", Star::Any, res("uids"), Ns::Any, ns("u")),
                (u, principal_attrs(&[]), auth("uids"), with(&[]))),
            ("impersonate", resource(user, Verb::Impersonate, "authentication.k8s.io", Star::Any, res("serviceaccounts"), ns("e2e-ns"), ns("sa")),
                (u, principal_attrs(&[]), auth("serviceaccounts"), with(&["namespace"]))),
            ("impersonate", resource(user, Verb::Impersonate, "authentication.k8s.io", Star::Any, sub("userextras", "scopes"), Ns::Any, ns("x")),
                (u, principal_attrs(&[]), "k8s::Resource".to_string(), with(&["namespace"]))),
            ("get", Attributes { user: principal(node), verb: Verb::Get,
                request_type: RequestType::NonResource(NonResourceAttributes { path: exact("/healthz") }) },
                (n, principal_attrs(&["nodeName"]), "k8s::nonresource::NonResourceURL".to_string(), vec!["path"])),
        ];
        let mut problems = vec![];
        for (
            i,
            (action, attrs, (principal_type, principal_attrs, resource_type, resource_attrs)),
        ) in cases.iter().enumerate()
        {
            let want = (
                principal_type.to_string(),
                principal_attrs
                    .iter()
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>(),
                resource_type.clone(),
                resource_attrs
                    .iter()
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>(),
            );
            match built_shape(attrs, action) {
                Ok(got) if got == want => {}
                got => problems.push(format!(
                    "case {i} ({action}): expected {want:?}, got {got:?}"
                )),
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));

        // The attributes that a policy can use, typed as the authorizer builds them.
        let policies: PolicySet = r#"
            permit (principal is k8s::ServiceAccount, action == k8s::Action::"create", resource is core::pods)
            when {
                principal.serviceAccountName == "sa" &&
                principal.serviceAccountNamespace == resource.namespace &&
                resource has namespaceMetadata && !resource.namespaceMetadata.deleted &&
                resource.namespaceMetadata has labels && resource.namespaceMetadata.labels.hasTag("a") &&
                resource has request && resource.request has metadata && resource.request.metadata has uid
            };
            permit (principal is k8s::Node, action == k8s::Action::"get", resource is core::nodes)
            when { principal.nodeName == resource.name };
            permit (principal, action == k8s::Action::"get", resource is k8s::Resource)
            when { resource.namespace == "e2e-ns" && resource.apiGroup == "example.com" };
            permit (principal, action == k8s::Action::"impersonate", resource is io::k8s::authentication::serviceaccounts)
            when { resource.namespace == "e2e-ns" && resource.resourceCombined == "serviceaccounts" };
            permit (principal, action == k8s::Action::"impersonate", resource is io::k8s::authentication::userextras)
            when { resource.name == "x" };
        "#
        .parse()
        .unwrap();
        let (schema, _) = Schema::from_cedarschema_str(SCHEMA).unwrap();
        let result = Validator::new(schema).validate(&policies, ValidationMode::Strict);
        let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    /// In version `*`, the object of a write has the metadata as an unknown object, beside each declared version
    /// that may be there.
    #[test]
    fn the_object_of_a_write_in_any_version_has_unknown_metadata() {
        let (entity, _) = build(
            "update",
            &resource(
                Some(""),
                CombinedResource::ResourceOnly {
                    resource: "configmaps".to_string(),
                },
                Some("e2e-ns"),
                Some("x"),
                None,
            ),
        );
        let attrs = entity.attrs.unwrap();
        for object in ["request", "stored"] {
            let Some(Attr::Record(fields)) = attrs.get(object) else {
                panic!("{object}: {:?}", attrs.get(object))
            };
            assert_eq!(
                fields.get("metadata"),
                Some(&unknown("meta::V1ObjectMeta")),
                "{object}"
            );
            assert_eq!(
                fields.get("apiVersion"),
                Some(&Attr::UnknownString),
                "{object}"
            );
        }
    }

    /// A schema whose request object does not refer to a Versioned<Kind> record (written by hand; the generated one
    /// always does): a get, list or delete has no request object and is built as on any schema, and a create is
    /// built without the request object, as for connect options.
    #[test]
    fn a_request_that_is_no_versioned_record_is_read_only_by_an_action_with_a_request() {
        let schema = include_str!("../../../../demo/e2e.cedarschema");
        let from = r#""request"?: VersionedConfigMap,"#;
        assert_eq!(schema.matches(from).count(), 1);
        let authorizer = authorizer_on(&schema.replace(from, r#""request"?: __cedar::String,"#));
        let request_type = resource(
            Some(""),
            CombinedResource::ResourceOnly {
                resource: "configmaps".to_string(),
            },
            Some("e2e-ns"),
            Some("x"),
            Some("v1"),
        );
        for (action, not_built) in [
            ("get", None),
            ("list", None),
            ("delete", None),
            ("create", Some("request")),
        ] {
            let capability = authorizer
                .policies
                .schema_ref()
                .action_capabilities(RequestKind::Resource, action);
            let (entity, _, mismatch, built) = authorizer
                .construct_resource(&request_type, &capability, action)
                .unwrap_or_else(|e| panic!("{action}: {e}"));
            assert_eq!(entity.entity_type, "core::configmaps", "{action}");
            assert!(mismatch.is_empty(), "{action}");
            assert_eq!(built, not_built, "{action}");
        }
    }

    /// The request and stored objects on a hand-made schema, where the generated one has no such case: a Versioned
    /// record without metadata, one whose versions are an entity and a record, and request and stored of different
    /// types.
    #[test]
    fn request_and_stored_follow_their_own_versioned_record() {
        let mut schema = include_str!("../../../../demo/e2e.cedarschema").to_string();
        for (from, to) in [
            // configmaps: request and stored without metadata
            (
                r#""request"?: VersionedConfigMap,"#,
                r#""request"?: VersionedNoMetadata,"#,
            ),
            (
                "\"stored\"?: VersionedConfigMap\n",
                "\"stored\"?: VersionedNoMetadata\n",
            ),
            // secrets: a request whose versions are an entity and a record, and a stored object of another type
            (
                r#""request"?: VersionedSecret,"#,
                r#""request"?: VersionedEntityAndRecord,"#,
            ),
            (
                "\"stored\"?: VersionedSecret\n",
                "\"stored\"?: VersionedOtherKind\n",
            ),
            (
                "  type VersionedSecret = {\n",
                r#"  type VersionedNoMetadata = {
    "apiVersion": __cedar::String,
    "kind": __cedar::String,
    "v1"?: V1ConfigMap
  };

  type VersionedEntityAndRecord = {
    "apiVersion": __cedar::String,
    "kind": __cedar::String,
    "metadata"?: meta::V1ObjectMeta,
    "v1"?: V1Secret,
    "v2"?: { "x": __cedar::String }
  };

  type VersionedOtherKind = {
    "apiVersion": __cedar::String,
    "kind": __cedar::String,
    "metadata"?: meta::V1ObjectMeta,
    "v1"?: V1ConfigMap
  };

  type VersionedSecret = {
"#,
            ),
        ] {
            assert_eq!(schema.matches(from).count(), 1, "{from}");
            schema = schema.replace(from, to);
        }
        let authorizer = authorizer_on(&schema);
        let built = |r: &str| {
            let request_type = resource(
                Some(""),
                CombinedResource::ResourceOnly {
                    resource: r.to_string(),
                },
                Some("e2e-ns"),
                Some("x"),
                Some("v1"),
            );
            let capability = authorizer
                .policies
                .schema_ref()
                .action_capabilities(RequestKind::Resource, "update");
            let (entity, _, mismatch, not_built) = authorizer
                .construct_resource(&request_type, &capability, "update")
                .unwrap();
            let mut attrs: Vec<String> = entity.attrs.unwrap().into_keys().collect();
            attrs.sort();
            let mismatch: Vec<(String, String)> = mismatch
                .into_iter()
                .map(|(prefix, m)| (prefix.to_string(), m))
                .collect();
            (entity.entity_type, attrs, mismatch, not_built.is_some())
        };
        let typed = |extra: &[&str]| {
            let mut a = vec![
                "apiGroup",
                "name",
                "namespace",
                "namespaceMetadata",
                "resourceCombined",
            ];
            a.extend_from_slice(extra);
            a.sort();
            a.into_iter().map(String::from).collect::<Vec<_>>()
        };

        // Without metadata in the Versioned record, request and stored have none, and the types match.
        assert_eq!(
            built("configmaps"),
            (
                "core::configmaps".to_string(),
                typed(&["request", "stored"]),
                vec![],
                false
            )
        );
        // A request whose versions are not all entities is not built (as connect options are not); the stored
        // object is, of its own type, which is not the object of the request.
        assert_eq!(
            built("secrets"),
            (
                "core::secrets".to_string(),
                typed(&["stored"]),
                vec![(
                    "resource.stored".to_string(),
                    "the stored object is a Secret (V1Secret), but the schema types version v1 as V1ConfigMap"
                        .to_string()
                )],
                true
            )
        );
    }
}
