// A forbid on an exec without stdin, through a nested if.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-body-nested-if" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when
{
  if
    resource has request.v1
  then
    (if resource.request.v1.stdin.contains(true) then false else true)
  else
    false
};
