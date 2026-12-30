use cedar_policy_core::entities::Schema;
use cedar_policy_core::validator::json_schema::{CommonTypeId, NamespaceDefinition};
use cedar_policy_core::validator::{json_schema, RawName, ValidatorSchema};
use cedar_policy_symcc::solver::Solver;
use k8s_openapi::apimachinery::pkg::apis::meta::v1 as metav1;
use kube::core::GroupVersion;
use smol_str::{SmolStr, ToSmolStr};
use std::collections::HashSet;
use std::sync::LazyLock;

use cedar_policy_core::tpe::entities::{PartialEntities, PartialEntity};
use cedar_policy_core::tpe::request::PartialRequest;

use cedar_policy_core::ast::{self, Annotation, AnyId, InternalName, Name, UnreservedId};

use crate::cedar_authorizer::entitybuilder::PartialValue;
use crate::cedar_authorizer::kube_invariants::{self};
use crate::cedar_authorizer::kube_invariants::{ActionCapability, DetailedDecision};
use crate::cedar_authorizer::symcc;
use crate::k8s_authorizer::{
    Attributes, AuthorizerError, EmptyWildcardStringSelector, KubernetesAuthorizer, Reason,
    ResourceAttributes, Response, Verb,
};
use crate::k8s_authorizer::{CombinedResource, RequestType};
use crate::k8s_authorizer::{StarWildcardStringSelector, UserInfo};
use crate::schema::core::{
    K8S_NONRESOURCE_NS, K8S_NS, PRINCIPAL_NODE, PRINCIPAL_SERVICEACCOUNT,
    PRINCIPAL_UNAUTHENTICATEDUSER, PRINCIPAL_USER, RESOURCE_NONRESOURCEURL, RESOURCE_RESOURCE,
};

use super::entitybuilder::{BuiltEntity, EntityBuilder, RecordBuilder, RecordBuilderImpl};
use super::kube_invariants::SchemaError;

static API_GROUP_ANNOTATION: LazyLock<AnyId> = LazyLock::new(|| "apiGroup".parse().unwrap());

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
pub struct CedarKubeAuthorizer<F: symcc::SolverFactory<C>, C: Solver> {
    policies: kube_invariants::PolicySet,
    symcc_evaluator: symcc::SymbolicEvaluator<F, C>,
}

impl<F: symcc::SolverFactory<C>, C: Solver> CedarKubeAuthorizer<F, C> {
    // TODO: Add possibility to dynamically update the schema and policies later as well.
    pub fn new(
        policies: kube_invariants::PolicySet,
        symcc_factory: F,
    ) -> Result<Self, SchemaError> {
        Ok(Self {
            symcc_evaluator: symcc::SymbolicEvaluator::new(policies.schema(), symcc_factory)?,
            policies,
        })
    }

    fn construct_principal(user: &UserInfo) -> Result<BuiltEntity, AuthorizerError> {
        // If the principal is any, it must match any user and use partial evaluation. Disregard any existing attributes.
        if UserInfo::is_any_username(&user.name) {
            return Ok(EntityBuilder::new().build(PRINCIPAL_UNAUTHENTICATEDUSER.name.name()));
        }

        // Build the principal entity without the username attribute; username is added in finish_building_principal.
        let mut entity_builder: EntityBuilder = EntityBuilder::new()
            .with_attr("username", user.name.to_smolstr())
            .with_attr(
                "groups",
                user.groups
                    .iter()
                    .map(|s| s.to_smolstr())
                    .collect::<HashSet<_>>(),
            )
            .with_attr("uid", user.uid.as_ref())
            .with_attr("extra", user.extra.clone());

        let mut principal_type = PRINCIPAL_USER.name.name();

        // As Kubernetes reads a user name: a service account is system:serviceaccount:<namespace>:<name> with both
        // parts non-empty, and a node is system:node:<name> with a non-empty name and the group system:nodes
        // (NodeIdentity, pkg/auth/nodeidentifier). Any other name, including a malformed one with either prefix, is
        // a plain user, which RBAC matches by its string and other policies may still allow.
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
            entity_builder.add_attr("serviceAccountNamespace", sa_namespace);
            entity_builder.add_attr("serviceAccountName", sa_name);

            /*if let Some(node_name) = user.extra.get(SERVICEACCOUNT_NODE_NAME_USERINFO_EXTRA_KEY) {
                entity_builder.add_attr("nodeName", node_name);
            }*/

            principal_type = PRINCIPAL_SERVICEACCOUNT.name.name();
        } else if let Some(nodename) = node_name {
            principal_type = PRINCIPAL_NODE.name.name();
            // TODO: Add some validation here
            entity_builder.add_attr("nodeName", nodename);
        }

        Ok(entity_builder.build(principal_type))
    }

    fn construct_resource(
        &self,
        request_type: &RequestType,
        action_capability: &ActionCapability,
        action_entity_uid: &ast::EntityUID,
    ) -> Result<(BuiltEntity, Option<bool>), AuthorizerError> {
        match request_type {
            RequestType::NonResource(nonresource_attrs) => Ok((
                EntityBuilder::new()
                    .with_attr(
                        "path",
                        match nonresource_attrs.path {
                            StarWildcardStringSelector::Any => PartialValue::Unknown,
                            _ => {
                                PartialValue::Known(nonresource_attrs.path.to_string().to_smolstr())
                            }
                        },
                    )
                    .build(RESOURCE_NONRESOURCEURL.name.name()),
                None,
            )),
            RequestType::Resource(resource_attrs) => {
                let mut resource_builder = EntityBuilder::new()
                    .with_attr(
                        "apiGroup",
                        match resource_attrs.api_group {
                            StarWildcardStringSelector::Any => PartialValue::Unknown,
                            _ => PartialValue::Known(
                                resource_attrs.api_group.to_string().to_smolstr(),
                            ),
                        },
                    )
                    .with_attr(
                        "resourceCombined",
                        match resource_attrs.resource {
                            CombinedResource::Any => PartialValue::Unknown,
                            _ => PartialValue::Known(
                                resource_attrs.resource.to_string().to_smolstr(),
                            ),
                        },
                    )
                    .with_attr(
                        "name",
                        match resource_attrs.name {
                            EmptyWildcardStringSelector::Any => PartialValue::Unknown,
                            _ => PartialValue::Known(resource_attrs.name.to_string().to_smolstr()),
                        },
                    );

                // A subresource has its own entity type in the schema, named resource_subresource
                // (e.g. core::serviceaccounts_token). find_schema_entity_for_api_group_and_resource
                // turns the "/" of "resource/subresource" into "_".
                let typed_resource = match &resource_attrs.resource {
                    CombinedResource::ResourceOnly { resource } => Some(resource.clone()),
                    CombinedResource::ResourceSubresource {
                        resource,
                        subresource,
                    } => Some(format!("{resource}/{subresource}")),
                    _ => None,
                };
                match (&resource_attrs.api_group, &typed_resource) {
                    (StarWildcardStringSelector::Exact(api_group), Some(resource)) => match self
                        .find_schema_entity_for_api_group_and_resource(api_group, resource)
                        // A typed entity the action does not apply to (in the schema, get on pods/log is
                        // connect, not get) is authorized as the untyped k8s::Resource.
                        .filter(|(ns_name, _, id, entity_type)| {
                            self.action_applies_to(action_entity_uid, ns_name, id)
                                && self.versions_are_entities(ns_name, entity_type)
                        }) {
                        Some((
                            resource_type_namespace_name,
                            _,
                            typed_resource_entity_id,
                            resource_type,
                        )) => {
                            let record = entity_to_record(resource_type)?;

                            // Only populate the namespace field if there is such an attribute in the schema.
                            // The namespace is never set for a cluster-scoped resource
                            // If the SAR specifies some exact namespace for a cluster-scoped resource,
                            // the SAR value is ignored. TODO: Check if this is the case also for k8s RBAC.
                            if record.attributes.contains_key("namespace") {
                                resource_builder.add_attr(
                                    "namespace",
                                    match &resource_attrs.namespace {
                                        EmptyWildcardStringSelector::Any => PartialValue::Unknown,
                                        EmptyWildcardStringSelector::Exact(ns_name) => {
                                            PartialValue::Known(ns_name.to_smolstr())
                                        }
                                    },
                                );
                            }

                            match &resource_attrs.api_version {
                                StarWildcardStringSelector::Exact(api_version) => {
                                    let api_group_version: SmolStr =
                                        GroupVersion::gv(api_group, api_version)
                                            .api_version()
                                            .into();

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
                                    if record.attributes.contains_key("namespaceMetadata")
                                        && action_capability
                                            .supports_conditional_decision(resource_attrs)
                                    {
                                        resource_builder
                                            .add_attr::<&str, PartialValue<&metav1::ObjectMeta>>(
                                                "namespaceMetadata",
                                                PartialValue::Unknown,
                                            );
                                    }

                                    match (
                                        record.attributes.contains_key("request"),
                                        action_capability.has_request_object(),
                                    ) {
                                        (true, true) => {
                                            let kind = get_kind_from_record(resource_type)?;
                                            let (versioned_ns_name, versioned_record) = self
                                                .versioned_record(
                                                    resource_type_namespace_name,
                                                    record,
                                                    "request",
                                                )?;
                                            let specific_version_attr = versioned_record
                                                .attributes
                                                .get(api_version.as_str());

                                            resource_builder.add_attr(
                                                "request",
                                                    RecordBuilderImpl::new()
                                                    // TODO: Use partialvalue here and unknown/unset instead of this Option<Unknown> style
                                                    // kind is used here as a reference, before ownership is transferred, thus is vX built before apiVersion and kind fields.
                                                    .with_attr(api_version.as_str(), version_entity(specific_version_attr, &versioned_ns_name)?)
                                                    .with_attr("apiVersion", Some(api_group_version.clone()))
                                                    // TODO: Enforce all these invariants early on, instead of here (late).
                                                    // In that case, we can guard against ever starting to consider a faulty schema and
                                                    // thus failing all authz requests.
                                                    .with_attr("kind", Some(kind))
                                                    // Only expose the metadata field if there a) the apiVersion is an exact match, and b) the given apiVersion exists in the schema.
                                                    .with_attr::<&str, PartialValue<&metav1::ObjectMeta>>("metadata", match specific_version_attr {
                                                        // Connect options (PodExecOptions) have no metadata.
                                                        Some(_) if versioned_record.attributes.contains_key("metadata") => PartialValue::Unknown,
                                                        _ => PartialValue::Unset,
                                                    })
                                                );
                                        }
                                        // For verbs that do not carry request data, make "resource has request" return false.
                                        (true, false) => (),
                                        // If the type does not have a request, ok, don't add anything.
                                        (false, _) => (),
                                    };

                                    match (
                                        record.attributes.contains_key("stored"),
                                        action_capability.has_stored_object(),
                                    ) {
                                        (true, true) => {
                                            let kind = get_kind_from_record(resource_type)?;
                                            let (versioned_ns_name, versioned_record) = self
                                                .versioned_record(
                                                    resource_type_namespace_name,
                                                    record,
                                                    "stored",
                                                )?;
                                            let specific_version_attr = versioned_record
                                                .attributes
                                                .get(api_version.as_str());

                                            resource_builder.add_attr(
                                                "stored",
                                                RecordBuilderImpl::new()
                                                    // kind is used here as a reference, before ownership is transferred, thus is vX built before apiVersion and kind fields.
                                                    .with_attr(api_version.as_str(), version_entity(specific_version_attr, &versioned_ns_name)?)
                                                    .with_attr("apiVersion", Some(api_group_version.clone()))
                                                    .with_attr("kind", Some(kind))
                                                    // Only expose the metadata field if there a) the apiVersion is an exact match, and b) the given apiVersion exists in the schema.
                                                    .with_attr::<&str, PartialValue<&metav1::ObjectMeta>>("metadata", match specific_version_attr {
                                                        // Connect options (PodExecOptions) have no metadata.
                                                        Some(_) if versioned_record.attributes.contains_key("metadata") => PartialValue::Unknown,
                                                        _ => PartialValue::Unset,
                                                    })
                                                );
                                        }
                                        // For verbs that do not have stored data, make "resource has stored" return false.
                                        (true, false) => (),
                                        // If the type does not have a stored object, ok, don't add anything.
                                        (false, _) => (),
                                    }
                                }
                                // If the apiVersion is an any match, resource.stored, resource.request, and resource.namespaceMetadata are nil, but unlike
                                // the untyped case (k8s::Resource), the specific resource entity type is used (e.g. core::pods).
                                StarWildcardStringSelector::Any => (),
                            }

                            Ok((
                                resource_builder.build(
                                    Name::unqualified_name(typed_resource_entity_id)
                                        .qualify_with_name(resource_type_namespace_name.as_ref()),
                                ),
                                Some(record.attributes.contains_key("namespace")),
                            ))
                        }
                        // Untyped k8s::Resource case, due to to the resource requested not being in the schema,
                        // e.g. due to discovery not being up to date, or the requested resource begin "virtual".
                        None => {
                            self.finish_building_untyped_resource(resource_builder, resource_attrs)
                        }
                    },
                    // Untyped k8s::Resource case, due to multiple possible resource type matches.
                    _ => self.finish_building_untyped_resource(resource_builder, resource_attrs),
                }
            }
        }
    }

    fn finish_building_untyped_resource(
        &self,
        resource_builder: EntityBuilder,
        resource_attrs: &ResourceAttributes,
    ) -> Result<(BuiltEntity, Option<bool>), AuthorizerError> {
        Ok((
            resource_builder
                .with_attr(
                    "namespace",
                    match &resource_attrs.namespace {
                        // Here we cannot distinguish between namespace being "any" or "unset". We assume that the namespace is "any",
                        // as we're arbitrarily selecting across a (possibly infinite) set of k8s resource types.
                        // However, in theory all matched resources could be cluster-scoped (imagine apiGroup="foo" and resource="*"),
                        // where all resources in apiGroup="foo" are cluster-scoped. If so, it would be better to make "resource has namespace"
                        // queries return "false", but this we cannot know, we lose a little bit of precision here.
                        // TODO: Create a Cedar issue to discuss whether "foo has bar" should be able to be unknown, which is what we want here.
                        EmptyWildcardStringSelector::Any => PartialValue::Unknown,
                        EmptyWildcardStringSelector::Exact(ns_name) => {
                            PartialValue::Known(ns_name.to_smolstr())
                        }
                    },
                )
                // None here means that we don't know whether the resource is namespace-scoped or cluster-scoped.
                .build(RESOURCE_RESOURCE.name.name()),
            None,
        ))
    }

    /// The record type Versioned<Kind> that the attribute attr ("request" or "stored") of a resource entity
    /// refers to, and the namespace it is in. A subresource can refer to a type in another namespace:
    /// core::serviceaccounts_token has "request"?: io::k8s::authentication::VersionedTokenRequest.
    fn versioned_record<'a>(
        &'a self,
        resource_ns_name: &Option<Name>,
        record: &json_schema::RecordType<RawName>,
        attr: &str,
    ) -> Result<(Option<Name>, &'a json_schema::RecordType<RawName>), AuthorizerError> {
        let err = || {
            AuthorizerError::UnexpectedSchemaShape(format!(
                "attribute {attr} of a resource entity should refer to a common type Versioned<Kind>"
            ))
        };
        let name = referenced_name(
            &record.attributes.get(attr).ok_or_else(err)?.ty,
            resource_ns_name,
        )
        .ok_or_else(err)?;
        let ns_name: Option<Name> = match name.namespace().as_str() {
            "" => None,
            ns => Some(ns.parse().map_err(|_| err())?),
        };
        let basename = UnreservedId::try_from(name.basename().clone()).map_err(|_| err())?;
        let common_type = self
            .policies
            .schema_ref()
            .get_fragment()
            .0
            .get(&ns_name)
            .and_then(|ns| ns.common_types.get(&CommonTypeId::new(basename).ok()?))
            .ok_or_else(err)?;
        Ok((ns_name, type_to_record(&common_type.ty)?))
    }

    /// Whether the schema lets the action apply to the resource entity type ns_name::id.
    fn action_applies_to(
        &self,
        action_entity_uid: &ast::EntityUID,
        ns_name: &Option<Name>,
        id: &UnreservedId,
    ) -> bool {
        let validator_schema: &ValidatorSchema = self.policies.schema_ref().as_ref();
        let ty = ast::EntityType::from(
            Name::unqualified_name(id.clone()).qualify_with_name(ns_name.as_ref()),
        );
        validator_schema
            .get_action_id(action_entity_uid)
            .is_some_and(|a| a.is_applicable_resource_type(&ty))
    }

    /// Whether each version of the request and stored types of a resource entity is an entity type,
    /// so that it can be left unknown. It is not for connect options: "v1"?: V1PodExecOptions is a
    /// record type. Such a resource is authorized as the untyped k8s::Resource.
    fn versions_are_entities(
        &self,
        ns_name: &Option<Name>,
        entity_type: &json_schema::EntityType<RawName>,
    ) -> bool {
        let Ok(record) = entity_to_record(entity_type) else {
            return false;
        };
        ["request", "stored"]
            .into_iter()
            .filter(|attr| record.attributes.contains_key(*attr))
            .all(|attr| {
                let Ok((versioned_ns_name, versioned_record)) =
                    self.versioned_record(ns_name, record, attr)
                else {
                    return false;
                };
                versioned_record
                    .attributes
                    .iter()
                    .filter(|(name, _)| {
                        !["apiVersion", "kind", "metadata"].contains(&name.as_str())
                    })
                    .all(|(_, version)| {
                        referenced_name(&version.ty, &versioned_ns_name).is_some_and(|name| {
                            let ns_name: Option<Name> = name.namespace().parse().ok();
                            UnreservedId::try_from(name.basename().clone()).is_ok_and(|id| {
                                self.policies
                                    .schema_ref()
                                    .get_fragment()
                                    .0
                                    .get(&ns_name)
                                    .is_some_and(|ns| ns.entity_types.contains_key(&id))
                            })
                        })
                    })
            })
    }

    fn find_schema_entity_for_api_group_and_resource<'a>(
        &'a self,
        api_group: &str,
        resource: &str,
    ) -> Option<(
        &'a Option<Name>,
        &'a NamespaceDefinition<RawName>,
        UnreservedId,
        &'a json_schema::EntityType<RawName>,
    )> {
        let (ns_name, ns) =
            self.policies
                .schema_ref()
                .get_fragment()
                .0
                .iter()
                .find(
                    |(_, entity)| match entity.annotations.0.get(&API_GROUP_ANNOTATION) {
                        Some(Some(Annotation { val, .. })) => val.as_str() == api_group,
                        _ => false,
                    },
                )?;

        // TODO: If unwrap is used, at least replace them all with an expect.
        let resource_cedar_compatible_name =
            resource.replace("/", "_").parse::<UnreservedId>().unwrap();
        ns.entity_types
            .get(&resource_cedar_compatible_name)
            .map(|entity_type| (ns_name, ns, resource_cedar_compatible_name, entity_type))
    }

    // INVARIANT: verb is validated to exist in the schema already.
    /// The decision for one action, and for a NoOpinion that is not "no allow policy matched" the reason why.
    async fn is_authorized_for_action(
        &self,
        attrs: &Attributes,
        action: &str,
        cedar_ns_name: &Option<Name>,
    ) -> Result<(DetailedDecision, Option<Reason>), AuthorizerError> {
        let action_capability = self
            .policies
            .schema_ref()
            .get_action_capabilities(cedar_ns_name, action);
        // TODO: Unit-test the construct_principal/resource functions.
        let action_entity_uid: ast::EntityUID = match &attrs.request_type {
            RequestType::Resource(_) => format!(r#"k8s::Action::"{action}""#).parse()?,
            RequestType::NonResource(_) => {
                format!(r#"k8s::nonresource::Action::"{action}""#).parse()?
            }
        };
        let principal_entity = Self::construct_principal(&attrs.user)?;
        let (resource_entity, namespace_scoped) =
            self.construct_resource(&attrs.request_type, &action_capability, &action_entity_uid)?;

        let principal_entity_uid = principal_entity.uid().clone();
        let resource_entity_uid = resource_entity.uid().clone();

        let code_schema =
            cedar_policy_core::validator::CoreSchema::new(self.policies.schema_ref().as_ref());
        let action_entity = PartialEntity {
            uid: action_entity_uid.clone(),
            attrs: None,
            ancestors: Some(
                code_schema
                    .action(&action_entity_uid)
                    .expect("INVARIANT: action existence in the schema is checked in is_authorized")
                    .ancestors()
                    .cloned()
                    .collect(),
            ),
            tags: None,
        };

        let req = PartialRequest::new(
            principal_entity_uid.clone().into(),
            action_entity_uid.clone(),
            resource_entity_uid.clone().into(),
            None, // TODO: Username might be populated here in the future.
            self.policies.schema().as_ref().as_ref(),
        )?;

        let (principal_entities, principal_jsonpaths) = principal_entity.into_parts("principal");
        let (resource_entities, resource_jsonpaths) = resource_entity.into_parts("resource");

        // Note: There must be no duplicate UIDs in the entities, as we do not deduplicate them.
        // As of writing, no such duplicate entities between principal and resource is known.
        let entities = PartialEntities::from_entities(
            principal_entities
                .into_iter()
                .chain(resource_entities.into_iter())
                .chain(std::iter::once((action_entity_uid.clone(), action_entity)))
                .map(|(uid, entity)| {
                    crate::util::debug_entity(&entity);
                    (uid, entity)
                }),
            self.policies.schema().as_ref().as_ref(),
        )?;

        let untyped_resp = self.policies.tpe(&req, &entities)?;

        Ok((
            match untyped_resp.decision()? {
                DetailedDecision::Allow(permitted_policy_ids) => {
                    DetailedDecision::Allow(permitted_policy_ids)
                }
                DetailedDecision::Conditional(condition, unknown_jsonpaths_to_uid) => {
                    // the forbid policies among the conditions, named by a reason that cannot send them
                    let forbids: Vec<ast::PolicyID> = condition
                        .as_ref()
                        .policies()
                        .filter(|p| p.effect() == ast::Effect::Forbid)
                        .map(|p| p.id().clone())
                        .collect();
                    //println!("conditional decision: {condition}");

                    // Conditional Authorization is only supported for resource requests.
                    // Thus, fold any non-resource request residual into NoOpinion.
                    let resource_attrs = match &attrs.request_type {
                        RequestType::Resource(resource_attrs) => resource_attrs,
                        RequestType::NonResource(_) => {
                            return Ok((
                                DetailedDecision::NoOpinion,
                                Some(Reason::conditions_not_supported(
                                    action,
                                    "a non-resource request",
                                    &forbids,
                                )),
                            ))
                        }
                    };

                    // Union all the unknown jsonpaths.
                    let unknown_jsonpaths_to_uid = unknown_jsonpaths_to_uid
                        .into_iter()
                        .chain(principal_jsonpaths)
                        .chain(resource_jsonpaths)
                        .collect();

                    // For conditional authorization to be supported, apiGroup, apiVersion, and resource must be exact matches.
                    // TODO: Should label selector authorization be allowed, even though we don't know the resource type?
                    // https://github.com/upbound/kubernetes-cedar-authorizer/issues/34
                    if action_capability.supports_conditional_decision(resource_attrs) {
                        DetailedDecision::Conditional(condition, unknown_jsonpaths_to_uid)
                    } else if action_capability.supports_selectors(resource_attrs) {
                        let reqenv = cedar_policy::RequestEnv::new(
                            principal_entity_uid.entity_type().clone().into(),
                            action_entity_uid.into(),
                            resource_entity_uid.entity_type().clone().into(),
                        );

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
                            .symcc_evaluator
                            .selector_conditions_are_authorized(
                                attrs,
                                &reqenv,
                                condition,
                                unknown_jsonpaths_to_uid,
                                &resource_attrs.api_version,
                                namespace_scoped.unwrap_or(true),
                            )
                            .await?
                        {
                            // TODO: Fill in these, although we don't know exactly which allow policy fired.
                            // I guess we need an enum of e.g. "All" and "Some"
                            true => {
                                DetailedDecision::Allow(Vec::from([ast::PolicyID::from_string(
                                    "conditional_authorization",
                                )]))
                            }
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
                                    // NoOpinion, as a forbid is: no policy id is known, so none is named
                                    return Ok((
                                        DetailedDecision::NoOpinion,
                                        Some(Reason::selectors_not_authorized(action)),
                                    ));
                                }
                            }
                        }
                    } else {
                        return Ok((
                        DetailedDecision::NoOpinion,
                        Some(Reason::conditions_not_supported(
                            action,
                            "a request without an exact group, version and resource, or selectors",
                            &forbids,
                        )),
                    ));
                    }
                }
                DetailedDecision::Deny(forbidden_policy_ids) => {
                    DetailedDecision::Deny(forbidden_policy_ids)
                }
                DetailedDecision::NoOpinion => DetailedDecision::NoOpinion,
            },
            None,
        ))
    }
}

impl<F: symcc::SolverFactory<C> + Send + Sync, C: Solver + Send + Sync> KubernetesAuthorizer
    for CedarKubeAuthorizer<F, C>
{
    async fn is_authorized(&self, mut attrs: Attributes) -> Result<Response, AuthorizerError> {
        let action_str = attrs.verb.to_string();
        let cedar_ns_name = match &mut attrs.request_type {
            RequestType::Resource(resource_attrs) => {
                // Lookup the action capabilities for the resource request. An error is returned if the action is not supported.
                let action_capability = self
                    .policies
                    .schema_ref()
                    .get_action_capabilities(&K8S_NS, &action_str);
                if action_capability.supports_selectors(resource_attrs) {
                    // Populate the resource attributes from the field selectors, if present.
                    resource_attrs.default_from_selectors()?;
                } else {
                    resource_attrs.field_selector = None;
                    resource_attrs.label_selector = None;
                }
                &K8S_NS
            }
            RequestType::NonResource(_) => {
                // Lookup the action capabilities for the non-resource request. An error is returned if the action is not supported.
                &K8S_NONRESOURCE_NS
            }
        };

        let cedar_ns = self
            .policies
            .schema_ref()
            .get_namespace(cedar_ns_name)
            .ok_or_else(|| {
                AuthorizerError::UnexpectedSchemaShape(format!(
                    "schema should have {cedar_ns_name:?} namespace registered"
                ))
            })?;

        // A verb the schema has no action for: no policy can allow it, so NoOpinion, as RBAC answers a verb that
        // no rule names (the authorizers after this one decide, and the API server answers 403).
        if !cedar_ns.actions.contains_key(action_str.as_str()) {
            return Ok(Response::no_opinion().with_reason(Reason::unknown_verb(&action_str)));
        }

        match attrs.verb {
            // If the action is Any, verify that all actions are unconditionally allowed.
            Verb::Any => {
                let errors = Vec::new();
                let mut allowed_ids = HashSet::new();
                // TODO: Check the * action first, then others.
                // Deliberately shadow the action_str and action_schemadef variables so they aren't accidentally used.
                for (action_str, _) in cedar_ns.actions.iter() {
                    let (resp, reason) = self
                        .is_authorized_for_action(&attrs, action_str.as_str(), cedar_ns_name)
                        .await?;
                    // TODO: Propagate errors?

                    match resp {
                        DetailedDecision::Allow(permitted_policy_ids) => {
                            allowed_ids.extend(permitted_policy_ids.into_iter())
                        }
                        DetailedDecision::Conditional(conditions, _) => {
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
                            return Ok(Response::no_opinion().with_errors(errors).with_reason(
                                reason.unwrap_or_else(|| Reason::no_allow_policy_match(action_str)),
                            ))
                        }
                    }
                }
                let mut allowed_ids: Vec<_> = allowed_ids.into_iter().collect();
                allowed_ids.sort_by_key(|id| id.to_string());
                Ok(Response::allow()
                    .with_errors(errors)
                    .with_reason(Reason::allowed_by_policies("*", &allowed_ids)))
            }
            // Semantics:
            // - If there are any true denies, deny.
            // (- If there are any folded true denies, deny.)
            // We can add this optimization later.
            // - If there are any residual denies (that do not fold to false), conditional
            // TODO: Should we give full context here; i.e. including foldable residual forbid policies?
            // In the beginning, we do not do this, but keep things simple.
            // The permit policies could potentially just be folded into "true", if there is at least one true.
            // - If there are any true allows, allow.
            // - NOTE: Do not fold allows to true, only to false.
            // - If there are any residual allows (that do not fold to false), conditional
            //   At this point, it is known that there are no residual denies.
            // - Otherwise (only false denies and allows, or none), no opinion.
            // TODO: Maybe we want still to fold here too?
            _ => {
                let (resp, reason) = self
                    .is_authorized_for_action(&attrs, &action_str, cedar_ns_name)
                    .await?;
                match resp {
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
                    DetailedDecision::Conditional(
                        conditional_policies,
                        unknown_jsonpaths_to_uid,
                    ) => Ok(Response::conditional(
                        conditional_policies,
                        unknown_jsonpaths_to_uid,
                    )),
                    DetailedDecision::NoOpinion => Ok(Response::no_opinion().with_reason(
                        reason.unwrap_or_else(|| Reason::no_allow_policy_match(&action_str)),
                    )),
                }
            }
        }
    }
}

// TODO: Translate to connect verbs

/// The name a type reference in the schema points to, qualified with the namespace the reference is in.
fn referenced_name(
    ty: &json_schema::Type<RawName>,
    ns_name: &Option<Name>,
) -> Option<InternalName> {
    match ty {
        json_schema::Type::CommonTypeRef { type_name, .. }
        | json_schema::Type::Type {
            ty: json_schema::TypeVariant::EntityOrCommon { type_name },
            ..
        } => Some(type_name.clone().qualify_with_name(ns_name.as_ref())),
        _ => None,
    }
}

/// An unknown entity of the type that a Versioned<Kind> record declares for one version ("v1"?: V1Pod).
fn version_entity(
    version_attr: Option<&json_schema::TypeOfAttribute<RawName>>,
    ns_name: &Option<Name>,
) -> Result<Option<BuiltEntity>, AuthorizerError> {
    version_attr
        .map(|attr| {
            referenced_name(&attr.ty, ns_name)
                .and_then(|name| Name::try_from(name).ok())
                .map(EntityBuilder::build_unknown)
                .ok_or_else(|| {
                    AuthorizerError::UnexpectedSchemaShape(format!(
                        "a version of a Versioned<Kind> type should be an entity type, got {:?}",
                        attr.ty
                    ))
                })
        })
        .transpose()
}

fn entity_to_record(
    entity: &json_schema::EntityType<RawName>,
) -> Result<&json_schema::RecordType<RawName>, AuthorizerError> {
    match &entity.kind {
        json_schema::EntityTypeKind::Standard(standard_type) => {
            type_to_record(&standard_type.shape.0)
        }
        _ => Err(AuthorizerError::UnexpectedSchemaShape(format!(
            "Expected record type, got {entity:?}"
        ))),
    }
}

fn type_to_record(
    ty: &json_schema::Type<RawName>,
) -> Result<&json_schema::RecordType<RawName>, AuthorizerError> {
    match ty {
        json_schema::Type::Type { ty, .. } => match ty {
            json_schema::TypeVariant::Record(record) => Ok(record),
            _ => Err(AuthorizerError::UnexpectedSchemaShape(format!(
                "Expected record type, got {ty:?}"
            ))),
        },
        _ => Err(AuthorizerError::UnexpectedSchemaShape(format!(
            "Expected record type, got {ty:?}"
        ))),
    }
}

fn get_kind_from_record(
    record: &json_schema::EntityType<RawName>,
) -> Result<SmolStr, AuthorizerError> {
    record
        .annotations
        .0
        .get(&"kind".parse().unwrap())
        .into_iter()
        .flatten()
        .map(|a| a.val.clone())
        .next()
        .ok_or_else(|| {
            AuthorizerError::UnexpectedSchemaShape(
                "schema should have kind annotation registered at GVR resource entity".to_string(),
            )
        })
}

mod test {

    #[tokio::test]
    async fn test_is_authorized() {
        crate::cvc5::require_cvc5();
        use crate::cedar_authorizer::kube_invariants;
        use crate::k8s_authorizer::test_utils::AttributesBuilder;
        use crate::k8s_authorizer::Selector;
        use crate::k8s_authorizer::{
            CombinedResource, EmptyWildcardStringSelector, KubernetesAuthorizer, Response,
            StarWildcardStringSelector, Verb,
        };
        use cedar_policy::PolicySet;
        use cedar_policy_core::extensions::Extensions;
        use cedar_policy_core::validator::json_schema::Fragment;

        use crate::cedar_authorizer::symcc::LocalSolverFactory;
        use std::collections::HashMap;
        use std::str::FromStr;
        use std::sync::Arc;

        let policies =
            PolicySet::from_str(include_str!("../../tests/testfiles/simple.cedar")).unwrap();
        let (schema, _) = Fragment::from_cedarschema_str(
            include_str!("../../tests/testfiles/e2e.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();

        let schema = super::kube_invariants::Schema::new(schema).unwrap();
        let policies =
            super::kube_invariants::PolicySet::new(policies.as_ref(), Arc::new(schema.clone()))
                .unwrap();

        let authorizer = super::CedarKubeAuthorizer::new(policies, LocalSolverFactory).unwrap();

        // TODO: Fix validation problem with nonresourceurl and any verb.
        let test_cases = vec![
            ("superadmin can do anything on any verb", 
            AttributesBuilder::resource("superadmin", Verb::Any,
                    StarWildcardStringSelector::Any,
                    StarWildcardStringSelector::Any,
                    CombinedResource::Any,
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any)
                .build(), Response::allow()),
            ("admin can't do anything on any verb, as they are forbidden to get in the supersecret namespace",
            AttributesBuilder::resource("admin", Verb::Any,
                    StarWildcardStringSelector::Any,
                    StarWildcardStringSelector::Any,
                    CombinedResource::Any,
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any)
                .build(), Response::no_opinion()),
            ("admin can't do anything on the get verb, as they are forbidden to get in the supersecret namespace",
            AttributesBuilder::resource("admin", Verb::Get,
                    StarWildcardStringSelector::Any,
                    StarWildcardStringSelector::Any,
                    CombinedResource::Any,
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any)
                .build(), Response::no_opinion()),
            ("serviceaccount can create pods in its own namespace, if the namespace has the label",
            AttributesBuilder::resource("system:serviceaccount:foo:bar", Verb::Create,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Exact("foo".to_string()),
                    EmptyWildcardStringSelector::Any)
                .build(), Response::conditional(kube_invariants::PolicySet::from_str(r#"permit(
    principal,
    action,
    resource
) when {
(meta::V1ObjectMeta::"1551f6ea-c773-40d7-a904-bbae5233e07e" has "labels") &&
(meta::V1ObjectMeta::"1551f6ea-c773-40d7-a904-bbae5233e07e"["labels"]).hasTag("serviceaccounts-allowed") &&
(meta::V1ObjectMeta::"1551f6ea-c773-40d7-a904-bbae5233e07e"["labels"]).getTag("serviceaccounts-allowed") == "true"
};"#, Arc::new(schema.clone())).unwrap(), HashMap::from([
    ("resource.name".to_string(), r#"meta::UnknownString::"b7b65842-3d3a-48a8-8239-0f48010c1867""#.parse().unwrap()),
    ("resource.namespaceMetadata".to_string(), r#"meta::V1ObjectMeta::"1551f6ea-c773-40d7-a904-bbae5233e07e""#.parse().unwrap()),
    ("resource.request.v1".to_string(), r#"core::V1Pod::"2a3bdde0-4231-4c53-8c8b-125a01700f3b""#.parse().unwrap()),
    ("resource.request.metadata".to_string(), r#"meta::V1ObjectMeta::"4fe2bf1b-1c95-45db-8022-f4956b099cf6""#.parse().unwrap()),
]))),
            ("serviceaccount cannot create pods in another namespace",
            AttributesBuilder::resource("system:serviceaccount:foo:bar", Verb::Create,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Exact("notmatchingfoo".to_string()),
                    EmptyWildcardStringSelector::Any)
                .build(), Response::no_opinion()),
            ("serviceaccount cannot create pods in the supersecret namespace",
            AttributesBuilder::resource("system:serviceaccount:supersecret:bar", Verb::Create,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Exact("supersecret".to_string()),
                    EmptyWildcardStringSelector::Any)
                .build(), Response::no_opinion()),
            ("anonymous user can get openapi v2",
            AttributesBuilder::nonresource("system:anonymous", Verb::Get,
                StarWildcardStringSelector::Exact("/openapi/v2".to_string()))
                .build(), Response::allow()),
            ("anonymous user can get openapi v3",
            AttributesBuilder::nonresource("system:anonymous", Verb::Get,
                StarWildcardStringSelector::Exact("/openapi/v3/apps.json".to_string()))
                .build(), Response::allow()),
            ("anonymous user cannot get other paths",
            AttributesBuilder::nonresource("system:anonymous", Verb::Get,
                StarWildcardStringSelector::Exact("/metrics".to_string()))
                .build(), Response::no_opinion()),
            ("anonymous user cannot get any path",
            AttributesBuilder::nonresource("system:anonymous", Verb::Get,
                StarWildcardStringSelector::Any)
                .build(), Response::no_opinion()),
            ("a node can only get its own node object",
            AttributesBuilder::resource("system:node:node-1", Verb::Get,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "nodes".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("node-1".to_string()))
                .with_group("system:nodes").build(), Response::allow()),
            ("a node cannot get other nodes",
            AttributesBuilder::resource("system:node:node-1", Verb::Get,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "nodes".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("node-2".to_string()))
                .with_group("system:nodes").build(), Response::no_opinion()),
            ("node-1 can watch its own pods cluster-wide, except in the supersecret namespace",
            AttributesBuilder::resource_and_selectors("system:node:node-1", Verb::Watch,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    None,
                    Some(vec![
                        Selector::in_values("spec.nodeName", vec!["node-1".to_string()]),
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                .with_group("system:nodes").build(), Response::allow()),
            ("node-1 cannot watch all pods cluster-wide",
            AttributesBuilder::resource_and_selectors("system:node:node-1", Verb::Watch,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    None,
                    None)
                    .with_group("system:nodes").build(), Response::no_opinion()),
            ("node-1 cannot watch pods cluster-wide when spec.nodeName is either node-1 or node-2",
            AttributesBuilder::resource_and_selectors("system:node:node-1", Verb::Watch,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    None,
                    Some(vec![
                        Selector::in_values("spec.nodeName", vec!["node-1".to_string(), "node-2".to_string()]),
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                .with_group("system:nodes").build(), Response::no_opinion()),
            ("lucas can get pods in the notinstorage namespace",
            AttributesBuilder::resource("lucas", Verb::Get,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Exact("notinstorage".to_string()),
                    EmptyWildcardStringSelector::Any)
                    .with_group("lucas")
                .build(), Response::allow()),
            ("lucas should not be able to get pods in all namespaces (no opinion expected, NOT conditional)",
            AttributesBuilder::resource("lucas", Verb::Get,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::Any,
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any)
                    .with_group("lucas")
                .build(), Response::no_opinion()),
            ("user should not be able to get resource foo across all API groups when resource.apiGroup='*'",
            AttributesBuilder::resource("explicitwildcardshouldfail", Verb::Get,
                    StarWildcardStringSelector::Any,
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "foo".to_string() },
                    // Note: There is one forbid policy which disallows access to the supersecret namespace, so hence this operates on a dedicated namespace, and not any.
                    EmptyWildcardStringSelector::Exact("foo".to_string()),
                    EmptyWildcardStringSelector::Any)
                .build(), Response::no_opinion()),
            ("user should be able to get resource foo across all API groups when resource.apiGroup is omitted",
            AttributesBuilder::resource("omittedconditionok", Verb::Get,
                    StarWildcardStringSelector::Any,
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "foo".to_string() },
                    // Note: There is one forbid policy which disallows access to the supersecret namespace, so hence this operates on a dedicated namespace, and not any.
                    EmptyWildcardStringSelector::Exact("foo".to_string()),
                    EmptyWildcardStringSelector::Any)
                .build(), Response::allow()),
            ("singleitemwatch can watch pod bar in the foo namespace",
            AttributesBuilder::resource_and_selectors("singleitemwatch", Verb::Watch,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    None,
                    Some(vec![
                        Selector::in_values("metadata.namespace", vec!["foo".to_string()]),
                        Selector::in_values("metadata.name", vec!["bar".to_string()]),
                    ])
                )
                .build(), Response::allow()),
                ("singleitemwatch cannot get pod bar in the foo namespace, as the authorization was only for the watch verb",
                AttributesBuilder::resource_and_selectors("singleitemwatch", Verb::Get,
                        StarWildcardStringSelector::Exact("".to_string()),
                        StarWildcardStringSelector::Any,
                        CombinedResource::ResourceOnly { resource: "pods".to_string() },
                        EmptyWildcardStringSelector::Any,
                        EmptyWildcardStringSelector::Any,
                        None,
                        Some(vec![
                            Selector::in_values("metadata.namespace", vec!["foo".to_string()]),
                            Selector::in_values("metadata.name", vec!["bar".to_string()]),
                        ])
                    )
                    .build(), Response::no_opinion()),
            ("contour cannot list secrets cluster-wide with only a NotIn on the clearance level: NotIn also selects the secrets without that label",
            AttributesBuilder::resource_and_selectors("system:serviceaccount:foo:contour", Verb::List,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "secrets".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    Some(vec![
                        Selector::in_values("allowed-ingress", vec!["contour".to_string(), "*".to_string()]),
                        Selector::not_in_values("clearancelevel", vec!["supersecret".to_string(), "confidential".to_string()]),
                    ]),
                    Some(vec![
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                    .build(), Response::no_opinion()),
            ("contour can list secrets cluster-wide (except the supersecret namespace), if the secret has the correct labels and a clearance level",
            AttributesBuilder::resource_and_selectors("system:serviceaccount:foo:contour", Verb::List,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "secrets".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    Some(vec![
                        Selector::in_values("allowed-ingress", vec!["contour".to_string(), "*".to_string()]),
                        Selector::exists("clearancelevel"),
                        Selector::not_in_values("clearancelevel", vec!["supersecret".to_string(), "confidential".to_string()]),
                    ]),
                    Some(vec![
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                    .build(), Response::allow()),
            ("contour cannot list istio's secrets cluster-wide, if the secret has the correct labels",
            AttributesBuilder::resource_and_selectors("system:serviceaccount:foo:contour", Verb::List,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "secrets".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    Some(vec![
                        Selector::in_values("allowed-ingress", vec!["contour".to_string(), "*".to_string(), "istio".to_string()]),
                        Selector::not_in_values("clearancelevel", vec!["supersecret".to_string(), "confidential".to_string()]),
                    ]),
                    Some(vec![
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                    .build(), Response::no_opinion()),
            ("contour cannot list secrets cluster-wide, if confidential secrets could match the label selector",
            AttributesBuilder::resource_and_selectors("system:serviceaccount:foo:contour", Verb::List,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "secrets".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    Some(vec![
                        Selector::in_values("allowed-ingress", vec!["contour".to_string(), "*".to_string()]),
                        Selector::not_in_values("clearancelevel", vec!["supersecret".to_string()]),
                    ]),
                    Some(vec![
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                    .build(), Response::no_opinion()),
            ("contour cannot list secrets cluster-wide, if confidential or supersecret secrets could match the label selector (whole clearancelevel label selector omitted)",
            AttributesBuilder::resource_and_selectors("system:serviceaccount:foo:contour", Verb::List,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "secrets".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    Some(vec![
                        Selector::in_values("allowed-ingress", vec!["contour".to_string(), "*".to_string()]),
                    ]),
                    Some(vec![
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                    .build(), Response::no_opinion()),
            ("oidc:foo can watch public secrets cluster-wide, except in the supersecret namespace",
            AttributesBuilder::resource_and_selectors("oidc:foo", Verb::Watch,
                    StarWildcardStringSelector::Exact("".to_string()),
                    // TODO: In the future, this _could_ work with any apiVersion, as there is no schema-specific field selector.
                    // However, this is not yet implemented, as it means that the resource.stored.{apiVersion, and vX} fields
                    // would need to be unknown (and thus we would need to rewrite resource.stored.apiVersion to UnknownString).
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "secrets".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    Some(vec![
                        Selector::exists("public-access"),
                    ]),
                    Some(vec![
                        Selector::not_in_values("metadata.namespace", vec!["supersecret".to_string()]),
                    ]))
                    .build(), Response::allow()),
            ("oidc-front-proxy group members can impersonate users with the oidc: prefix",
            AttributesBuilder::resource("anything", Verb::Impersonate,
                    StarWildcardStringSelector::Exact("authentication.k8s.io".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "users".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("oidc:user-1".to_string()))
                    .with_group("oidc-front-proxy")
                    .build(), Response::allow()),
            ("oidc-front-proxy group members cannot impersonate users without the oidc: prefix",
            AttributesBuilder::resource("anything", Verb::Impersonate,
                    StarWildcardStringSelector::Exact("authentication.k8s.io".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "users".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("user-1".to_string()))
                    .with_group("oidc-front-proxy")
                    .build(), Response::no_opinion()),
            ("oidc-front-proxy group members cannot impersonate groups with the oidc: prefix, as it is not known whether the user also has the oidc: prefix",
            AttributesBuilder::resource("anything", Verb::Impersonate,
                    StarWildcardStringSelector::Exact("authentication.k8s.io".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "groups".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("oidc:group-1".to_string()))
                    .with_group("oidc-front-proxy")
                    .build(), Response::no_opinion()),
            ("oidc-front-proxy group members can constrained impersonate users with the oidc: prefix",
            AttributesBuilder::resource("anything", Verb::ConstrainedImpersonate,
                    StarWildcardStringSelector::Exact("authentication.k8s.io".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "users".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("oidc:user-1".to_string()))
                    .with_group("oidc-front-proxy")
                    .build(), Response::allow()),
            ("oidc-front-proxy group members cannot constrained impersonate users without the oidc: prefix",
            AttributesBuilder::resource("anything", Verb::ConstrainedImpersonate,
                    StarWildcardStringSelector::Exact("authentication.k8s.io".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "users".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("user-1".to_string()))
                    .with_group("oidc-front-proxy")
                    .build(), Response::no_opinion()),
            ("oidc-front-proxy group members can constrained impersonate groups with the oidc: prefix, when the impersonated user also has the oidc: prefix",
            AttributesBuilder::resource("anything", Verb::ConstrainedImpersonate,
                    StarWildcardStringSelector::Exact("authentication.k8s.io".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "groups".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("oidc:group-1".to_string()))
                    .with_group("oidc-front-proxy")
                    .build(), Response::conditional(kube_invariants::PolicySet::from_str(r#"permit(
    principal,
    action,
    resource
) when {
  ((context["impersonatedPrincipal"])["username"]) like "oidc:*"
};"#, Arc::new(schema.clone())).unwrap(), HashMap::new())),
        ];

        for (description, attrs, expected_resp) in test_cases {
            println!("{description}");
            let resp = authorizer.is_authorized_response(attrs).await;
            // An error (for example a solver failure) is turned into NoOpinion by the conversion; it must not pass.
            assert!(
                resp.errors.is_empty(),
                "got errors: {:?} (decision {})",
                resp.errors,
                resp.decision
            );
            assert_eq!(
                expected_resp.decision, resp.decision,
                "got {} with reason: {}, errors: {:?}",
                resp.decision, resp.reason, resp.errors
            );
        }
    }

    /// The principal and resource entities and the request that the authorizer builds for `attrs` and `action`,
    /// validated against the schema as in `is_authorized_for_action`. Returns the type and the attribute names of
    /// the principal and of the resource.
    #[cfg(test)]
    fn built_shape<
        F: crate::cedar_authorizer::symcc::SolverFactory<C>,
        C: cedar_policy_symcc::solver::Solver,
    >(
        authorizer: &super::CedarKubeAuthorizer<F, C>,
        attrs: &crate::k8s_authorizer::Attributes,
        action: &str,
    ) -> Result<(String, Vec<String>, String, Vec<String>), String> {
        use crate::k8s_authorizer::RequestType;
        use crate::schema::core::{K8S_NONRESOURCE_NS, K8S_NS};
        use cedar_policy_core::ast;
        use cedar_policy_core::entities::Schema as _;
        use cedar_policy_core::tpe::entities::{PartialEntities, PartialEntity};
        use cedar_policy_core::tpe::request::PartialRequest;

        let (ns, action_uid) = match &attrs.request_type {
            RequestType::Resource(_) => (&*K8S_NS, format!(r#"k8s::Action::"{action}""#)),
            RequestType::NonResource(_) => (
                &*K8S_NONRESOURCE_NS,
                format!(r#"k8s::nonresource::Action::"{action}""#),
            ),
        };
        let schema = authorizer.policies.schema_ref();
        if !schema
            .get_namespace(ns)
            .is_some_and(|n| n.actions.contains_key(action))
        {
            return Err(format!("no action {action}"));
        }
        let capability = schema.get_action_capabilities(ns, action);
        let principal = super::CedarKubeAuthorizer::<F, C>::construct_principal(&attrs.user)
            .map_err(|e| e.to_string())?;
        let action_uid: ast::EntityUID = action_uid.parse().unwrap();
        let (resource, _) = authorizer
            .construct_resource(&attrs.request_type, &capability, &action_uid)
            .map_err(|e| e.to_string())?;
        let core_schema = cedar_policy_core::validator::CoreSchema::new(schema.as_ref());
        let action_entity = PartialEntity {
            uid: action_uid.clone(),
            attrs: None,
            ancestors: Some(
                core_schema
                    .action(&action_uid)
                    .unwrap()
                    .ancestors()
                    .cloned()
                    .collect(),
            ),
            tags: None,
        };
        let (principal_uid, resource_uid) = (principal.uid().clone(), resource.uid().clone());
        PartialRequest::new(
            principal_uid.clone().into(),
            action_uid.clone(),
            resource_uid.clone().into(),
            None,
            schema.as_ref(),
        )
        .map_err(|e| format!("request: {e}"))?;
        let (principal_entities, _) = principal.into_parts("principal");
        let (resource_entities, _) = resource.into_parts("resource");
        let names = |entities: &std::collections::HashMap<ast::EntityUID, PartialEntity>,
                     uid: &ast::EntityUID| {
            let mut names: Vec<String> = entities[uid]
                .attrs
                .iter()
                .flatten()
                .map(|(k, _)| k.to_string())
                .collect();
            names.sort();
            names
        };
        let shape = (
            principal_uid.entity_type().to_string(),
            names(&principal_entities, &principal_uid),
            resource_uid.entity_type().to_string(),
            names(&resource_entities, &resource_uid),
        );
        PartialEntities::from_entities(
            principal_entities
                .into_iter()
                .chain(resource_entities)
                .chain(std::iter::once((action_uid, action_entity))),
            schema.as_ref(),
        )
        .map_err(|e| format!("entities: {e}"))?;
        Ok(shape)
    }

    /// demo/e2e.cedarschema states what the authorizer builds: for each kind of principal, namespaced and
    /// cluster-scoped, typed and untyped resources, non-resource requests, impersonation and constrained
    /// impersonation, the entities and the request validate against it, with the attributes listed here. A policy
    /// that uses each attribute aligned with the authorizer validates in strict mode.
    #[test]
    fn the_e2e_schema_states_what_the_authorizer_builds() {
        use crate::k8s_authorizer::test_utils::AttributesBuilder;
        use crate::k8s_authorizer::{
            CombinedResource, EmptyWildcardStringSelector as Ns,
            StarWildcardStringSelector as Star, Verb,
        };
        use cedar_policy::{PolicySet, Schema, ValidationMode, Validator};
        use cedar_policy_core::extensions::Extensions;
        use cedar_policy_core::validator::json_schema::Fragment;
        use std::sync::Arc;

        const SCHEMA: &str = include_str!("../../demo/e2e.cedarschema");
        let (fragment, _) =
            Fragment::from_cedarschema_str(SCHEMA, Extensions::all_available()).unwrap();
        let schema = super::kube_invariants::Schema::new(fragment).unwrap();
        let policies =
            super::kube_invariants::PolicySet::new(PolicySet::new().as_ref(), Arc::new(schema))
                .unwrap();
        let authorizer = super::CedarKubeAuthorizer::new(
            policies,
            crate::cedar_authorizer::symcc::LocalSolverFactory,
        )
        .unwrap();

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
        let resource = |user: &str, verb, group: &str, version: Star, r, namespace, name| {
            let a =
                AttributesBuilder::resource(user, verb, exact(group), version, r, namespace, name);
            if user.starts_with("system:node:") {
                a.with_group("system:nodes")
            } else {
                a
            }
            .build()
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
            ("get", resource(user, Verb::Get, "", Star::Any, res("pods"), ns("e2e-ns"), ns("p")),
                (u, principal_attrs(&[]), "core::pods".to_string(), with(&["namespace"]))),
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
                (n, principal_attrs(&["nodeName"]), "core::nodes".to_string(), with(&[]))),
            ("update", resource(node, Verb::Update, "", v1(), sub("nodes", "status"), Ns::Any, ns("node-1")),
                (n, principal_attrs(&["nodeName"]), "core::nodes_status".to_string(), with(&["request", "stored"]))),
            ("get", resource(anonymous, Verb::Get, "", v1(), res("namespaces"), Ns::Any, ns("e2e-ns")),
                ("k8s::UnauthenticatedUser", vec![], "core::namespaces".to_string(), with(&[]))),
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
            ("constrainedimpersonate", resource(user, Verb::ConstrainedImpersonate, "authentication.k8s.io", Star::Any, res("users"), Ns::Any, ns("bob")),
                (u, principal_attrs(&[]), auth("users"), with(&[]))),
            ("constrainedimpersonate", resource(user, Verb::ConstrainedImpersonate, "authentication.k8s.io", Star::Any, res("nodes"), Ns::Any, ns("node-1")),
                (u, principal_attrs(&[]), auth("nodes"), with(&[]))),
            ("constrainedimpersonate", resource(sa, Verb::ConstrainedImpersonate, "authentication.k8s.io", Star::Any, res("serviceaccounts"), ns("e2e-ns"), ns("sa")),
                (s, principal_attrs(&["serviceAccountName", "serviceAccountNamespace"]), auth("serviceaccounts"), with(&["namespace"]))),
            ("get", AttributesBuilder::nonresource(node, Verb::Get, exact("/healthz")).with_group("system:nodes").build(),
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
            match built_shape(&authorizer, attrs, action) {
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
            permit (principal, action == k8s::Action::"constrainedimpersonate", resource is io::k8s::authentication::nodes)
            when { context.impersonatedPrincipal.username like "system:node:*" && resource.name == "node-1" };
        "#
        .parse()
        .unwrap();
        let (schema, _) = Schema::from_cedarschema_str(SCHEMA).unwrap();
        let result = Validator::new(schema).validate(&policies, ValidationMode::Strict);
        let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}
