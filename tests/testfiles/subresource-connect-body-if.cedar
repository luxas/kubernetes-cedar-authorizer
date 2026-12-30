// The forbid of subresource-connect-body, reading the connect options through an if expression that is resource.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-alice-body-if" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when
{
  (if true then resource else resource) has request &&
  (if true then resource else resource).request has v1 &&
  (if true then resource else resource).request.v1.command.contains("sh")
};
