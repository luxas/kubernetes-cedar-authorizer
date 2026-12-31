// The test of the if compares a body read with false.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-body-eq-false" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when { if (resource has request) == false then false else true };
