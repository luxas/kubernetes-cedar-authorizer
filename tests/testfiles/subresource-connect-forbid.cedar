// A forbid on a connect subresource as its typed entity: alice may do anything, but nobody may connect to pods/exec.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-alice-connect" };

forbid (
  principal,
  action,
  resource is core::pods_exec
);
