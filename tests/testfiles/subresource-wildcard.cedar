// The resource "*" with a subresource (resourceCombined "*/status") stands for every resource: a condition on
// resourceCombined cannot be decided for it.
permit (
  principal is k8s::User,
  action == k8s::Action::"update",
  resource
)
when
{
  principal.username == "e2e-status-all" &&
  resource.resourceCombined != "secrets/status"
};
