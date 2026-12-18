use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::cedar_adapter::{
    self, ActionCapability, ConditionFormat, DetailedDecision, ObjectVersions, RequestKind,
    ResourceType,
};
use crate::decision::PolicyId;
use crate::k8s_authorizer::{
    AdmissionRequest, Attributes, AuthorizerError, ConditionsAwareDecision,
    EmptyWildcardStringSelector, FailureDecision, KubernetesAuthorizer, Reason, ResourceAttributes,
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
use crate::selector::{OpenRead, Selection, SelectorCheck};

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

// TODO: Disallow usage of "is k8s::Resource", such that we do not need to do authorization requests separately for "untyped" and "typed" variants?
//   If we make it such that (given you restrict the verb to some resource verb) you MUST keep the policy open to all typed variants, then
//   we probably have an easier time analyzing as well who has access to some given resource, and we don't need rewrites from untyped -> typed worlds.
pub struct CedarKubeAuthorizer<S: SelectorCheck> {
    policies: cedar_adapter::PolicySet,
    selector_check: S,
    condition_format: ConditionFormat,
}

impl<S: SelectorCheck> CedarKubeAuthorizer<S> {
    // TODO: Add possibility to dynamically update the schema and policies later as well.
    /// `selector_check` decides the reads that are authorized by their selectors; `condition_format` is the
    /// language of the conditions of a conditional answer.
    pub fn new(
        policies: cedar_adapter::PolicySet,
        selector_check: S,
        condition_format: ConditionFormat,
    ) -> Self {
        Self {
            policies,
            selector_check,
            condition_format,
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

        if let Some(sa_nsname_str) = user.name.strip_prefix("system:serviceaccount:") {
            let parts: Vec<&str> = sa_nsname_str.split(':').collect();
            if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
                return Err(AuthorizerError::InvalidPrincipal(
                    user.name.clone(),
                    "expected format: 'system:serviceaccount:<namespace>:<name>'".to_string(),
                ));
            }

            principal.set(
                "serviceAccountNamespace",
                Attr::String(parts[0].to_string()),
            );
            principal.set("serviceAccountName", Attr::String(parts[1].to_string()));

            /*if let Some(node_name) = user.extra.get(SERVICEACCOUNT_NODE_NAME_USERINFO_EXTRA_KEY) {
                entity_builder.add_attr("nodeName", node_name);
            }*/

            principal.entity_type = PRINCIPAL_SERVICEACCOUNT.to_string();
        } else if let Some(nodename) = user.name.strip_prefix("system:node:") {
            if nodename.is_empty() {
                return Err(AuthorizerError::InvalidPrincipal(
                    user.name.clone(),
                    "expected format: 'system:node:<name>'".to_string(),
                ));
            }
            principal.entity_type = PRINCIPAL_NODE.to_string();
            // TODO: Add some validation here
            principal.set("nodeName", Attr::String(nodename.to_string()));
        }

        Ok(principal)
    }

    /// The resource entity, and whether the resource is namespaced (none: not known).
    fn construct_resource(
        &self,
        request_type: &RequestType,
        action_capability: &ActionCapability,
        action: &str,
    ) -> Result<(EntityData, Option<bool>), AuthorizerError> {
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
                    Attr::string_or_unknown(match resource_attrs.resource {
                        CombinedResource::Any => None,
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
            return Ok((resource, None));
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
                    resource.set(
                        "request",
                        object(request, api_version, &api_group_version, kind.as_deref())?,
                    );
                }
                // For verbs that do not have stored data, make "resource has stored" return false. If the type does
                // not have a stored object, ok, don't add anything.
                if let (Some(stored), true) = (&stored, action_capability.has_stored_object()) {
                    resource.set(
                        "stored",
                        object(stored, api_version, &api_group_version, kind.as_deref())?,
                    );
                }
            }
            // If the apiVersion is an any match, resource.namespaceMetadata and the stored object of a read are nil,
            // but unlike the untyped case (k8s::Resource), the specific resource entity type is used (e.g.
            // core::pods). The objects of a write are in one of the versions, which one is not known: each declared
            // version may be there, so a forbid on the object of the write or on the stored object stays open.
            StarWildcardStringSelector::Any => {
                if let (Some(request), true) = (&request, action_capability.has_request_object()) {
                    resource.set("request", object_in_any_version(request, kind.as_deref())?);
                }
                if let (Some(stored), true) = (&stored, action_capability.writes_a_stored_object())
                {
                    resource.set("stored", object_in_any_version(stored, kind.as_deref())?);
                }
            }
        }

        Ok((resource, Some(has_namespace)))
    }

    // INVARIANT: verb is validated to exist in the schema already.
    async fn is_authorized_for_action(
        &self,
        attrs: &Attributes,
        action: &str,
        kind: RequestKind,
    ) -> Result<DetailedDecision, AuthorizerError> {
        let action_capability = self.policies.schema_ref().action_capabilities(kind, action);
        let principal = Self::construct_principal(&attrs.user)?;
        let (resource, namespace_scoped) =
            self.construct_resource(&attrs.request_type, &action_capability, action)?;

        let input = PartialInput {
            principal,
            action: action.to_string(),
            resource,
        };
        Ok(match self.policies.evaluate(&input, kind)? {
            DetailedDecision::Allow(permitted_policy_ids) => {
                DetailedDecision::Allow(permitted_policy_ids)
            }
            DetailedDecision::Conditional(residuals) => {
                //println!("conditional decision: {residuals}");

                // Conditional Authorization is only supported for resource requests.
                // Thus, fold any non-resource request residual into NoOpinion.
                let resource_attrs = match &attrs.request_type {
                    RequestType::Resource(resource_attrs) => resource_attrs,
                    RequestType::NonResource(_) => return Ok(DetailedDecision::NoOpinion),
                };

                // For conditional authorization to be supported, apiGroup, apiVersion, and resource must be exact matches.
                // TODO: Should label selector authorization be allowed, even though we don't know the resource type?
                // https://github.com/upbound/kubernetes-cedar-authorizer/issues/34
                if action_capability.supports_conditional_decision(resource_attrs) {
                    // The namespace entity of the request is read by its path: a conditions review fills it from
                    // the looked-up Namespace, and the API server has it as `namespaceObject`.
                    let residuals = residuals.with_the_namespace_by_its_path()?;
                    if residuals.read_an_unknown_entity() {
                        // The conditions would read another entity of which only the id is known.
                        DetailedDecision::NoOpinion
                    } else {
                        DetailedDecision::Conditional(Box::new(residuals))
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

                    match self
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
                                },
                            },
                        )
                        .await?
                    {
                        // TODO: Fill in these, although we don't know exactly which allow policy fired.
                        // I guess we need an enum of e.g. "All" and "Some"
                        true => DetailedDecision::Allow(vec![PolicyId::from(
                            "conditional_authorization",
                        )]),
                        // TODO: Fill in these, although we don't know exactly which deny policy fired; or if it was due to no matching allow rules.
                        // We would need to split SymCC execution into two parts through the following equalities:
                        // objectSelected(o) => isAuthorized(o)
                        // objectSelected(o) => (!(deny1 || deny2 || ...) && (allow1 || allow2 || ...))
                        // !objectSelected(o) || (!(deny1 || deny2 || ...) && (allow1 || allow2 || ...))
                        // (!objectSelected(o) || !(deny1 || deny2 || ...)) && (!objectSelected(o) || (allow1 || allow2 || ...))
                        // (objectSelected(o) => !(deny1 || deny2 || ...)) && (objectSelected(o) => (allow1 || allow2 || ...))
                        false => {
                            // Returning the conditional response is sound to do as long as the Cedar authorizer only can return NoOpinion responses
                            // (as a conditional response is basically a NoOpinion with some extra data). However, some care might need to be taken
                            // on the Kubernetes side to be able to include the conditions in the SAR reason.
                            // If Cedar can start returning "actual" Deny responses in the future, then this would need to be changed.
                            // Most likely, we'd make it valid to return a Deny response with conditions (that are added to the SAR reason).
                            // In that case, there would need to be three SymCC executions, by splitting isAuthorized(o) into three (not two as above) parts:
                            // objectSelected(o) => isAuthorized(o)
                            // objectSelected(o) => (
                            //   !(deny_shortcircuit1 || deny_shortcircuit2 || ...) &&
                            //   !(deny_noopinion1 || deny_noopinion2 || ...) &&
                            //   (allow1 || allow2 || ...)
                            // )
                            // (objectSelected(o) => !(deny_shortcircuit1 || deny_shortcircuit2 || ...)) &&
                            // (objectSelected(o) => !(deny_noopinion1 || deny_noopinion2 || ...)) &&
                            // (objectSelected(o) => (allow1 || allow2 || ...))
                            //
                            // If the first SymCC execution is false => Deny with reason "At least one of deny1_shortcircuit, ..., or denyN_shortcircuit denied the request with short-circuiting"
                            // If the second SymCC execution is false => NoOpinion with reason "At least one of deny1_noopinion, ..., or denyN_noopinion denied the request"
                            // If the third SymCC execution is false => NoOpinion with reason "no allow policy matched the request"
                            // If the third SymCC execution is true => Allow with reason "At least one of allow1, ..., or allowN allowed the request"
                            // One needs to do some performance benchmarking to see how costly this added precision is.
                            //
                            // TODO: Add an end to end test for this.
                            /*if let Some((condition, unknown_jsonpaths_to_uid)) = conditional_response_contents_if_not_authorized {
                                DetailedDecision::Conditional(condition, unknown_jsonpaths_to_uid)
                            } else*/
                            {
                                DetailedDecision::Deny(vec![PolicyId::from(
                                    "conditional_authorization",
                                )])
                            }
                        }
                    }
                } else {
                    DetailedDecision::NoOpinion
                }
            }
            DetailedDecision::Deny(forbidden_policy_ids) => {
                DetailedDecision::Deny(forbidden_policy_ids)
            }
            DetailedDecision::NoOpinion => DetailedDecision::NoOpinion,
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
    /// The Namespace of the write is looked up once, in `namespaces`, when the resource type declares
    /// `namespaceMetadata`, or when a condition reads the namespace entity (`resource.namespace.name` on the generated
    /// schema). A failed lookup is the failure decision of the whole map: leaving the attribute absent would make a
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
        let input = match self
            .concrete_input(admission, reads_the_namespace, namespaces)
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
    /// the namespace entity, so the Namespace is looked up.
    async fn concrete_input(
        &self,
        admission: &AdmissionRequest,
        reads_the_namespace: bool,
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
        let (mut resource_data, _) = self.construct_resource(&request_type, &capability, verb)?;
        let attrs = resource_data.attrs.get_or_insert_with(BTreeMap::new);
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
                if action_capability.supports_selectors(resource_attrs) {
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

        if !actions.contains(&action_str) {
            return Err(AuthorizerError::UnsupportedVerb(action_str));
        }

        match attrs.verb {
            // If the action is Any, verify that all actions are unconditionally allowed.
            Verb::Any => {
                let errors = Vec::new();
                let mut allowed_ids = HashSet::new();
                // TODO: Check the * action first, then others.
                // Deliberately shadow the action_str and action_schemadef variables so they aren't accidentally used.
                for action_str in actions.iter() {
                    let resp = self
                        .is_authorized_for_action(&attrs, action_str.as_str(), kind)
                        .await?;
                    // TODO: Propagate errors?

                    match resp {
                        DetailedDecision::Allow(permitted_policy_ids) => {
                            allowed_ids.extend(permitted_policy_ids.into_iter())
                        }
                        DetailedDecision::Conditional(conditions) => {
                            return Ok(Response::no_opinion().with_errors(errors).with_reason(
                                Reason::not_unconditionally_allowed(action_str, &conditions),
                            ))
                        }
                        DetailedDecision::Deny(forbidden_policy_ids) => {
                            return Ok(Response::no_opinion().with_errors(errors).with_reason(
                                Reason::no_allow_or_forbid_matched(
                                    action_str,
                                    &forbidden_policy_ids,
                                ),
                            ))
                        }
                        // TODO: Add as reason that a specific action is not unconditionally allowed.
                        DetailedDecision::NoOpinion => {
                            return Ok(Response::no_opinion()
                                .with_errors(errors)
                                .with_reason(Reason::no_allow_policy_match(action_str)))
                        }
                    }
                }
                // TODO: Add all policies that allowed the action as reason?
                Ok(Response::allow().with_errors(errors))
            }
            // The rule is in `crate::decision`.
            _ => {
                match self
                    .is_authorized_for_action(&attrs, &action_str, kind)
                    .await?
                {
                    // TODO: Propagate errors
                    DetailedDecision::Allow(permitted_policy_ids) => Ok(Response::allow()
                        .with_reason(Reason::allowed_by_policies(
                            &action_str,
                            &permitted_policy_ids,
                        ))),
                    DetailedDecision::Deny(forbidden_policy_ids) => Ok(Response::no_opinion()
                        .with_reason(Reason::no_allow_or_forbid_matched(
                            &action_str,
                            &forbidden_policy_ids,
                        ))),
                    DetailedDecision::Conditional(residuals) => Ok(Response::conditional(
                        residuals.conditions(self.condition_format)?,
                    )),
                    DetailedDecision::NoOpinion => Ok(Response::no_opinion()
                        .with_reason(Reason::no_allow_policy_match(&action_str))),
                }
            }
        }
    }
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
    //! The request the engine builds, as data, on `tests/testfiles/simple.cedarschema`.

    use std::collections::{BTreeMap, HashSet};
    use std::sync::Arc;

    use super::CedarKubeAuthorizer;
    use crate::cedar_adapter::{self, ConditionFormat, RequestKind, Schema, SchemaFormat};
    use crate::k8s_authorizer::{
        AuthorizerError, CombinedResource, EmptyWildcardStringSelector, NonResourceAttributes,
        RequestType, ResourceAttributes, StarWildcardStringSelector, UserInfo,
    };
    use crate::partial_input::{Attr, EntityData};
    use crate::selector::{OpenRead, SelectorCheck};

    /// The builder tests evaluate nothing.
    struct NoSelectorCheck;

    impl SelectorCheck for NoSelectorCheck {
        async fn all_selected_authorized(
            &self,
            _schema: &Schema,
            _open: OpenRead<'_>,
        ) -> Result<bool, AuthorizerError> {
            unreachable!("the builder tests do not evaluate")
        }
    }

    fn authorizer() -> CedarKubeAuthorizer<NoSelectorCheck> {
        let schema = Schema::parse(
            include_str!("../../../../tests/testfiles/simple.cedarschema"),
            SchemaFormat::Cedar,
        )
        .unwrap();
        let policies = cedar_adapter::PolicySet::from_str("", Arc::new(schema)).unwrap();
        CedarKubeAuthorizer::new(policies, NoSelectorCheck, ConditionFormat::Cedar)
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
            include_str!("../../../../localdev/mount/e2e.cedarschema"),
            SchemaFormat::Cedar,
        )
        .unwrap();
        let policies = cedar_adapter::PolicySet::from_str("", Arc::new(schema)).unwrap();
        build_with(
            CedarKubeAuthorizer::new(policies, NoSelectorCheck, ConditionFormat::Cedar),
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
        authorizer
            .construct_resource(request_type, &capability, action)
            .unwrap()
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

        let node = principal("system:node:node-1").unwrap();
        assert_eq!(node.entity_type, "k8s::Node");
        assert_eq!(node.attrs.unwrap()["nodeName"], string("node-1"));

        assert_eq!(
            principal("system:anonymous").unwrap(),
            EntityData::unknown_attrs("k8s::UnauthenticatedUser")
        );
        assert!(matches!(
            principal("system:serviceaccount:ns1"),
            Err(AuthorizerError::InvalidPrincipal(_, _))
        ));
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

    #[test]
    fn a_get_has_no_object_and_a_list_has_the_stored_object() {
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
            resource: "pods".to_string(),
            subresource: "status".to_string(),
        };
        let (entity, _) = build(
            "create",
            &resource(Some(""), status, Some("ns1"), Some("p1"), Some("v1")),
        );
        assert_eq!(entity.entity_type, "core::pods_status");
        assert_eq!(
            entity.attrs.unwrap()["resourceCombined"],
            string("pods/status")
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
}
