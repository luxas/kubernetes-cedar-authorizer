// A forbid on an exec without a tty, written with ! around the body read.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-body-not" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when { resource has request.v1 && !(resource.request.v1.tty.contains(true)) };
