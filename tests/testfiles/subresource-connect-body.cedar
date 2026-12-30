// A forbid on the connect options of pods/exec: the authorizer does not build them yet, so a policy that reads them
// gives NoOpinion instead of a forbid that never fires.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-alice-body" };

forbid (
  principal,
  action,
  resource is core::pods_exec
)
when
{
  resource has request &&
  resource.request has v1 &&
  resource.request.v1.command.contains("sh")
};
