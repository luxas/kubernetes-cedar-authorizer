// A forbid on an exec without a tty: the test of the if reads the connect options.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-body-if-test" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when
{
  resource has request.v1 &&
  (if resource.request.v1.tty.contains(true) then false else true)
};
