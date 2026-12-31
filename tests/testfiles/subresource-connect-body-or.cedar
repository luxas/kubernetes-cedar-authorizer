// A forbid whose body read sits in one arm of an ||.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-body-or" };

forbid (
  principal is k8s::User,
  action,
  resource is core::pods_exec
)
when
{
  (resource has request.v1 && resource.request.v1.tty.contains(true)) ||
  principal.username == "nobody"
};
