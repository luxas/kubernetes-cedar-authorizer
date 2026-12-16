//! The engine's own reading of the attributes of a request, where it goes past what Kubernetes does.

use crate::request::{
    CombinedResource, EmptyWildcardStringSelector, ParseError, ResourceAttributes,
    StarWildcardStringSelector,
};

/// A request for one API group and one resource (with or without a subresource) is typed: the engine reads it
/// with the schema of that resource. Any other request is decided on the untyped resource.
pub(crate) fn is_typed_resource(resource: &ResourceAttributes) -> bool {
    matches!(
        (&resource.api_group, &resource.resource),
        (
            StarWildcardStringSelector::Exact(_),
            CombinedResource::ResourceOnly { .. } | CombinedResource::ResourceSubresource { .. }
        )
    )
}

// TODO: Should we validate to only allow only field selectors for specific verbs?
// TODO: The more generic solution here is to allow multiple values for a field selector,
// get a residual, and use the SAT/SMT/symbolic compiler method to make sure that all possible values
// are authorized.
pub(crate) fn default_from_selectors(resource: &mut ResourceAttributes) -> Result<(), ParseError> {
    if let Some(field_selectors) = &resource.field_selector {
        for field_selector in field_selectors {
            match field_selector.key.as_str() {
                // Populate the name field from the field selector, if present, like Kubernetes does.
                "metadata.name" => {
                    match (&resource.name, field_selector.exact_match()) {
                        // Fold the field selector value into the spec requirement, just like Kubernetes RequestInfo code does.
                        (EmptyWildcardStringSelector::Any, Some(fieldselector_name)) => {
                            resource.name = EmptyWildcardStringSelector::Exact(fieldselector_name);
                        }
                        // No requirements, nothing to do.
                        (EmptyWildcardStringSelector::Any, None) => (),
                        // If name is specified both in the SAR spec and in the field selector, they must match.
                        (
                            EmptyWildcardStringSelector::Exact(spec_name),
                            Some(fieldselector_name),
                        ) => {
                            if spec_name.as_str() != fieldselector_name {
                                return Err(ParseError::InvalidFieldSelectorRequirement(format!("if metadata.name is specified both on the SubjectAccessReview spec ({spec_name}) and in the field selector ({fieldselector_name}), they must match")));
                            }
                        }
                        // This is the usual case, name is specified in the SAR spec, but no field selector is present.
                        (EmptyWildcardStringSelector::Exact(_), None) => (),
                    }
                }
                // Populate the namespace field from the field selector in the similar manner, however, UNLIKE Kubernetes.
                // We here choose to be consistent with the way we populate the name field, and not Kubernetes.
                "metadata.namespace" => {
                    match (&resource.namespace, field_selector.exact_match()) {
                        // Fold the field selector value into the spec requirement.
                        (EmptyWildcardStringSelector::Any, Some(fieldselector_namespace)) => {
                            resource.namespace =
                                EmptyWildcardStringSelector::Exact(fieldselector_namespace);
                        }
                        // No requirements, nothing to do.
                        (EmptyWildcardStringSelector::Any, None) => (),
                        // If namespace is specified both in the SAR spec and in the field selector, they must match.
                        (
                            EmptyWildcardStringSelector::Exact(spec_namespace),
                            Some(fieldselector_namespace),
                        ) => {
                            if spec_namespace.as_str() != fieldselector_namespace {
                                return Err(ParseError::InvalidFieldSelectorRequirement(format!("if metadata.namespace is specified both on the SubjectAccessReview spec ({spec_namespace}) and in the field selector ({fieldselector_namespace}), they must match")));
                            }
                        }
                        // This is the usual case, namespace is specified in the SAR spec, but no field selector is present.
                        (EmptyWildcardStringSelector::Exact(_), None) => (),
                    }
                }
                _ => (),
            }
        }
    }
    Ok(())
}

/// The anonymous user is read as any user.
// TODO: Also check for system:unauthenticated group?
pub(crate) fn is_any_username(username: &str) -> bool {
    username == "system:anonymous"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{Attributes, RequestType};
    use k8s_apiserver_authz::SubjectAccessReview;

    fn list_pods(extra: serde_json::Value) -> ResourceAttributes {
        let mut resource_attributes =
            serde_json::json!({"verb": "list", "version": "v1", "resource": "pods"});
        resource_attributes
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let review: SubjectAccessReview = serde_json::from_value(serde_json::json!({
            "apiVersion": "authorization.k8s.io/v1",
            "kind": "SubjectAccessReview",
            "spec": {"user": "alice", "resourceAttributes": resource_attributes},
        }))
        .unwrap();
        match Attributes::from_subject_access_review(&review)
            .unwrap()
            .request_type
        {
            RequestType::Resource(resource) => resource,
            RequestType::NonResource(_) => unreachable!(),
        }
    }

    fn field(key: &str, value: &str) -> serde_json::Value {
        serde_json::json!({"fieldSelector": {"requirements": [{"key": key, "operator": "In", "values": [value]}]}})
    }

    #[test]
    fn a_name_and_a_namespace_in_the_field_selector_fold_into_the_request() {
        for (key, value) in [("metadata.name", "p1"), ("metadata.namespace", "ns1")] {
            let mut resource = list_pods(field(key, value));
            default_from_selectors(&mut resource).unwrap();
            let folded = match key {
                "metadata.name" => resource.name.to_string(),
                _ => resource.namespace.to_string(),
            };
            assert_eq!(folded, value, "{key}");
        }
        // A name in the spec and another one in the field selector are refused.
        let mut extra = field("metadata.name", "p1");
        extra["name"] = "p2".into();
        let mut resource = list_pods(extra);
        assert!(matches!(
            default_from_selectors(&mut resource),
            Err(ParseError::InvalidFieldSelectorRequirement(_))
        ));
    }

    #[test]
    fn one_group_and_one_resource_is_typed() {
        assert!(is_typed_resource(&list_pods(serde_json::json!({}))));
        assert!(is_typed_resource(&list_pods(
            serde_json::json!({"subresource": "log"})
        )));
        assert!(!is_typed_resource(&list_pods(
            serde_json::json!({"group": "*"})
        )));
        assert!(!is_typed_resource(&list_pods(
            serde_json::json!({"resource": "*"})
        )));
    }

    #[test]
    fn the_anonymous_user_is_any_user() {
        assert!(is_any_username("system:anonymous"));
        assert!(!is_any_username("alice"));
    }
}
