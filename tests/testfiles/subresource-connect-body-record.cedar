// The forbid of subresource-connect-body, reading the connect options through a record that holds resource.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-alice-body-record" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when
{
  { r: resource }.r has request &&
  { r: resource }.r.request has v1 &&
  { r: resource }.r.request.v1.command.contains("sh")
};
