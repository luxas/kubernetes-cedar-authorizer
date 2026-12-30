// Non-resource requests: anyone may get the paths /openapi/*.

permit (
    principal,
    action == k8s::nonresource::Action::"get",
    resource
)
when { resource.path like "/openapi/*" };

// This is expected to not have any effect, as it wrongly puts a condition for the path being "*", which even though it's
// string representation is that in the SAR, requires an absence of condition to be allowed here.
permit (
    principal is k8s::UnauthenticatedUser,
    action == k8s::nonresource::Action::"get",
    resource
)
when { resource.path == "*" };
