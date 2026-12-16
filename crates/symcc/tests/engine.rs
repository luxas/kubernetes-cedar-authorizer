//! The engine's table: requests to the Cedar authorizer over `tests/testfiles/simple.cedar`, with the selector
//! check of this crate and cvc5.

mod support;

mod test {
    use kca_core::k8s_authorizer::Decision;

    /// The generated entity ids of a condition, as `<uuid>`.
    fn without_uuids(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find('"') {
            out.push_str(&rest[..=start]);
            rest = &rest[start + 1..];
            let candidate = rest.get(..36).unwrap_or_default();
            if rest[36.min(rest.len())..].starts_with('"')
                && candidate.len() == 36
                && candidate.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            {
                out.push_str("<uuid>");
                rest = &rest[36..];
            }
        }
        out.push_str(rest);
        out
    }

    /// The conditions are compared by effect and text: the ids of the expected policies are those of their own
    /// policy set, and the entity ids are generated per request.
    fn without_ids(decision: Decision) -> Decision {
        match decision {
            Decision::Conditional(conditions) => Decision::Conditional(
                conditions
                    .into_iter()
                    .map(|c| kca_core::k8s_authorizer::SubjectAccessReviewCondition {
                        id: String::new(),
                        condition: without_uuids(&c.condition),
                        ..c
                    })
                    .collect(),
            ),
            other => other,
        }
    }

    #[tokio::test]
    async fn test_is_authorized() {
        kca_symcc::cvc5::require_cvc5();
        use crate::support::attributes::{AttributesBuilder, SelectorBuilder};
        use cedar_policy::PolicySet;
        use cedar_policy_core::extensions::Extensions;
        use cedar_policy_core::validator::json_schema::Fragment;
        use kca_core::cedar_adapter;
        use kca_core::k8s_authorizer::Selector;
        use kca_core::k8s_authorizer::{
            CombinedResource, EmptyWildcardStringSelector, KubernetesAuthorizer, Response,
            StarWildcardStringSelector, Verb,
        };

        use kca_core::cedar_adapter::ConditionFormat;
        use kca_core::cedar_authorizer::CedarKubeAuthorizer;
        use kca_symcc::{solver::LocalSolverFactory, SelectorChecker};
        use std::str::FromStr;
        use std::sync::Arc;

        let policies =
            PolicySet::from_str(include_str!("../../../tests/testfiles/simple.cedar")).unwrap();
        let (schema, _) = Fragment::from_cedarschema_str(
            include_str!("../../../tests/testfiles/simple.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();

        let schema = cedar_adapter::Schema::new(schema).unwrap();
        let policies =
            cedar_adapter::PolicySet::new(policies.as_ref(), Arc::new(schema.clone())).unwrap();

        let authorizer = CedarKubeAuthorizer::new(
            policies,
            SelectorChecker::new(LocalSolverFactory),
            ConditionFormat::Cedar,
        );
        let cedar_conditions = |text: &str| {
            cedar_adapter::residual_policy_set_to_conditions_chain(
                &cedar_adapter::PolicySet::from_str(text, Arc::new(schema.clone())).unwrap(),
            )
            .unwrap()
        };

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
                .build(), Response::conditional(cedar_conditions(r#"permit(
    principal,
    action,
    resource
) when {
(meta::V1ObjectMeta::"f7a2f361-4e45-4f5f-9f73-00a35f8e7162" has "labels") &&
(meta::V1ObjectMeta::"f7a2f361-4e45-4f5f-9f73-00a35f8e7162"["labels"]).hasTag("serviceaccounts-allowed") &&
(meta::V1ObjectMeta::"f7a2f361-4e45-4f5f-9f73-00a35f8e7162"["labels"]).getTag("serviceaccounts-allowed") == "true"
};"#))),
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
                .build(), Response::allow()),
            ("a node cannot get other nodes",
            AttributesBuilder::resource("system:node:node-1", Verb::Get,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Any,
                    CombinedResource::ResourceOnly { resource: "nodes".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Exact("node-2".to_string()))
                .build(), Response::no_opinion()),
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
                .build(), Response::allow()),
            ("node-1 cannot watch all pods cluster-wide",
            AttributesBuilder::resource_and_selectors("system:node:node-1", Verb::Watch,
                    StarWildcardStringSelector::Exact("".to_string()),
                    StarWildcardStringSelector::Exact("v1".to_string()),
                    CombinedResource::ResourceOnly { resource: "pods".to_string() },
                    EmptyWildcardStringSelector::Any,
                    EmptyWildcardStringSelector::Any,
                    None,
                    None)
                    .build(), Response::no_opinion()),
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
                .build(), Response::no_opinion()),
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
                    .build(), Response::conditional(cedar_conditions(r#"permit(
    principal,
    action,
    resource
) when {
  ((context["impersonatedPrincipal"])["username"]) like "oidc:*"
};"#))),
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
                without_ids(expected_resp.decision),
                without_ids(resp.decision),
                "{description}: reason: {}, errors: {:?}",
                resp.reason,
                resp.errors
            );
        }
    }
}
