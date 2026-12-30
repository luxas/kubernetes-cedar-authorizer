// The API group of a request across all groups ("*"): a condition on it never matches, and a policy
// without one does.

permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource
)
when { principal.username == "explicitwildcardshouldfail" && resource.apiGroup == "*" && resource.resourceCombined == "foo" };

permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource
)
when { principal.username == "omittedconditionok" && resource.resourceCombined == "foo" };
