//! The attributes of a request, read from a SubjectAccessReview.

use super::attributes::{
    Attributes, NonResourceAttributes, RequestType, ResourceAttributes, StarWildcardStringSelector,
    UserInfo, Verb,
};
use super::err::ParseError;
use super::selectors::Selector;
use k8s_apiserver_authz::SubjectAccessReview;

impl Attributes {
    pub fn from_subject_access_review(value: &SubjectAccessReview) -> Result<Self, ParseError> {
        Self::try_from(value.clone())
    }
}

impl TryFrom<SubjectAccessReview> for Attributes {
    type Error = ParseError;
    fn try_from(value: SubjectAccessReview) -> Result<Self, Self::Error> {
        let spec = value.spec;
        let user = UserInfo {
            name: spec.user.ok_or_else(|| {
                ParseError::InvalidUsername("".to_string(), "cannot be empty".to_string())
            })?,
            uid: spec.uid,
            groups: spec.groups.unwrap_or_default().into_iter().collect(),
            extra: spec.extra.unwrap_or_default().into_iter().collect(),
        };
        match (spec.resource_attributes, spec.non_resource_attributes) {
            (Some(resource_attrs), None) => {
                let verb: Verb = resource_attrs.verb.unwrap_or_default().parse()?;

                Ok(Attributes {
                    user,
                    verb: verb.clone(),
                    request_type: RequestType::Resource(ResourceAttributes {
                        namespace: resource_attrs.namespace.unwrap_or_default().parse()?,
                        // The subresource is a separate field of the SubjectAccessReview; CombinedResource
                        // parses "resource/subresource".
                        resource: match resource_attrs.subresource.unwrap_or_default().as_str() {
                            "" => resource_attrs.resource.unwrap_or_default().parse()?,
                            subresource => format!(
                                "{}/{subresource}",
                                resource_attrs.resource.unwrap_or_default()
                            )
                            .parse()?,
                        },
                        name: resource_attrs.name.unwrap_or_default().parse()?,
                        api_group: resource_attrs.group.unwrap_or_default().parse()?,
                        api_version: match resource_attrs.version.unwrap_or_default().parse()? {
                            StarWildcardStringSelector::Exact(s) => match s.as_str() {
                                "" => StarWildcardStringSelector::Any, // Fold apiVersion="" into apiVersion="*"
                                _ => StarWildcardStringSelector::Exact(s),
                            },
                            StarWildcardStringSelector::Any => StarWildcardStringSelector::Any,
                        },
                        field_selector: match resource_attrs.field_selector {
                            Some(selector_params) => {
                                match (selector_params.raw_selector, selector_params.requirements) {
                                    (Some(_), _) => {
                                        return Err(ParseError::InvalidFieldSelectorRequirement(
                                            "raw_selector is not supported".to_string(),
                                        ))
                                    }
                                    (None, Some(reqs)) => Some(
                                        reqs.into_iter()
                                            .map(|req| req.try_into())
                                            .collect::<Result<Vec<Selector>, ParseError>>()?,
                                    ),
                                    (None, None) => None,
                                }
                            }
                            None => None,
                        },
                        label_selector: match resource_attrs.label_selector {
                            Some(selector_params) => {
                                match (selector_params.raw_selector, selector_params.requirements) {
                                    (Some(_), _) => {
                                        return Err(ParseError::InvalidLabelSelectorRequirement(
                                            "raw_selector is not supported".to_string(),
                                        ))
                                    }
                                    (None, Some(reqs)) => Some(
                                        reqs.into_iter()
                                            .map(|req| req.try_into())
                                            .collect::<Result<Vec<Selector>, ParseError>>()?,
                                    ),
                                    (None, None) => None,
                                }
                            }
                            None => None,
                        },
                    }),
                })
            }
            (None, Some(nonresource_attrs)) => Ok(Attributes {
                user,
                verb: nonresource_attrs.verb.unwrap_or_default().parse()?,
                request_type: RequestType::NonResource(NonResourceAttributes {
                    // If the path is not specified, we assume it means "any path".
                    path: nonresource_attrs
                        .path
                        .map(|p| p.parse())
                        .transpose()?
                        .unwrap_or(StarWildcardStringSelector::Any),
                }),
            }),
            (Some(_), Some(_)) => Err(ParseError::InvalidSubjectAccessReview(
                "resource and non-resource attributes are mutually exclusive".to_string(),
            )),
            (None, None) => Err(ParseError::InvalidSubjectAccessReview(
                "no resource or non-resource attributes".to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::authorization::v1::{
        NonResourceAttributes as ReviewNonResourceAttributes,
        ResourceAttributes as ReviewResourceAttributes, SubjectAccessReviewSpec,
    };

    fn review(resource_attributes: ReviewResourceAttributes) -> SubjectAccessReview {
        SubjectAccessReview {
            authorization_options: None,
            metadata: Default::default(),
            spec: SubjectAccessReviewSpec {
                user: Some("alice".into()),
                resource_attributes: Some(resource_attributes),
                ..Default::default()
            },
            status: None,
        }
    }

    fn resource_of(attributes: &Attributes) -> &ResourceAttributes {
        match &attributes.request_type {
            RequestType::Resource(resource) => resource,
            RequestType::NonResource(_) => panic!("expected a resource request"),
        }
    }

    #[test]
    fn the_subresource_is_part_of_the_resource() {
        let attributes =
            Attributes::from_subject_access_review(&review(ReviewResourceAttributes {
                verb: Some("update".into()),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                subresource: Some("status".into()),
                ..Default::default()
            }))
            .unwrap();
        assert_eq!(resource_of(&attributes).resource.to_string(), "pods/status");

        let attributes =
            Attributes::from_subject_access_review(&review(ReviewResourceAttributes {
                verb: Some("update".into()),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                ..Default::default()
            }))
            .unwrap();
        assert_eq!(resource_of(&attributes).resource.to_string(), "pods");
    }

    #[test]
    fn an_empty_version_is_any_version() {
        for version in [None, Some(String::new()), Some("*".to_string())] {
            let attributes =
                Attributes::from_subject_access_review(&review(ReviewResourceAttributes {
                    verb: Some("get".into()),
                    version,
                    resource: Some("pods".into()),
                    ..Default::default()
                }))
                .unwrap();
            assert!(!resource_of(&attributes).api_version.is_exact());
        }
    }

    #[test]
    fn a_review_needs_a_user_and_exactly_one_kind_of_attributes() {
        let mut both = review(ReviewResourceAttributes::default());
        both.spec.non_resource_attributes = Some(ReviewNonResourceAttributes::default());
        assert!(matches!(
            Attributes::from_subject_access_review(&both),
            Err(ParseError::InvalidSubjectAccessReview(_))
        ));

        let mut neither = review(ReviewResourceAttributes::default());
        neither.spec.resource_attributes = None;
        assert!(matches!(
            Attributes::from_subject_access_review(&neither),
            Err(ParseError::InvalidSubjectAccessReview(_))
        ));

        let mut no_user = review(ReviewResourceAttributes::default());
        no_user.spec.user = None;
        assert!(matches!(
            Attributes::from_subject_access_review(&no_user),
            Err(ParseError::InvalidUsername(..))
        ));
    }

    fn list_pods() -> ReviewResourceAttributes {
        ReviewResourceAttributes {
            verb: Some("list".into()),
            version: Some("v1".into()),
            resource: Some("pods".into()),
            ..Default::default()
        }
    }

    #[test]
    fn the_uid_and_the_extra_of_the_user_are_read() {
        let mut review = review(list_pods());
        review.spec.uid = Some("u-1".into());
        review.spec.extra =
            Some([("scopes".to_string(), vec!["a".to_string(), "b".to_string()])].into());
        let attributes = Attributes::from_subject_access_review(&review).unwrap();
        assert_eq!(attributes.user.uid.as_deref(), Some("u-1"));
        assert_eq!(
            attributes.user.extra.get("scopes"),
            Some(&vec!["a".to_string(), "b".to_string()])
        );
    }

    #[test]
    fn a_raw_selector_is_refused() {
        let mut attributes = list_pods();
        attributes.label_selector = Some(
            k8s_openapi::api::authorization::v1::LabelSelectorAttributes {
                raw_selector: Some("app=a".into()),
                requirements: None,
            },
        );
        assert!(matches!(
            Attributes::from_subject_access_review(&review(attributes)),
            Err(ParseError::InvalidLabelSelectorRequirement(_))
        ));
        let mut attributes = list_pods();
        attributes.field_selector = Some(
            k8s_openapi::api::authorization::v1::FieldSelectorAttributes {
                raw_selector: Some("metadata.name=a".into()),
                requirements: None,
            },
        );
        assert!(matches!(
            Attributes::from_subject_access_review(&review(attributes)),
            Err(ParseError::InvalidFieldSelectorRequirement(_))
        ));
    }

    /// A non-resource review without a path is for any path; one with a path is for that path.
    #[test]
    fn a_non_resource_review_without_a_path_is_for_any_path() {
        let path_of = |path: Option<&str>| {
            let mut r = review(ReviewResourceAttributes::default());
            r.spec.resource_attributes = None;
            r.spec.non_resource_attributes = Some(ReviewNonResourceAttributes {
                verb: Some("get".into()),
                path: path.map(String::from),
            });
            match Attributes::from_subject_access_review(&r)
                .unwrap()
                .request_type
            {
                RequestType::NonResource(attributes) => attributes.path,
                RequestType::Resource(_) => panic!("expected a non-resource request"),
            }
        };
        assert!(matches!(path_of(None), StarWildcardStringSelector::Any));
        assert!(matches!(
            path_of(Some("/healthz")),
            StarWildcardStringSelector::Exact(p) if p == "/healthz"
        ));
    }

    /// A verb has at most 64 characters.
    #[test]
    fn a_verb_longer_than_64_characters_is_refused() {
        let with_verb = |verb: String| {
            Attributes::from_subject_access_review(&review(ReviewResourceAttributes {
                verb: Some(verb),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                ..Default::default()
            }))
        };
        assert!(with_verb("a".repeat(64)).is_ok());
        assert!(matches!(
            with_verb("a".repeat(65)),
            Err(ParseError::InvalidVerb(..))
        ));
    }
}
