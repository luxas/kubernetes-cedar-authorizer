// Constrained impersonation of a node: the service account node-agent-foo may impersonate the node it
// runs on, only to get pods.
// node-agent foo ServiceAccount can impersonate the node it is scheduled on, but only to get pods (e.g. not Secrets)
permit (
  principal is k8s::ServiceAccount,
  action == k8s::Action::"constrainedimpersonate",
  resource is io::k8s::authentication::nodes
)
when
{
  principal.serviceAccountName == "node-agent-foo" &&
  principal.serviceAccountNamespace == "node-agent-foo-ns" &&
  principal.extra.hasTag("authentication.kubernetes.io/node-name") &&
  principal.extra
    .getTag
    (
      "authentication.kubernetes.io/node-name"
    ) == [resource.name] &&
  context.impersonatedAction == "get" &&
  context.impersonatedResource.apiGroup == "" &&
  context.impersonatedResource.resourceCombined == "pods"
};
// CEL Condition: request.verb == "get" && request.resource.apiGroup == "" && request.resource.resource == "pods"
