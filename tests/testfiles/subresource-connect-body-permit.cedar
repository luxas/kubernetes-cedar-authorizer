// Permits that read the connect options of pods/exec: they too would never see them.
permit (
  principal is k8s::User,
  action,
  resource is core::pods_exec
)
when { principal.username == "e2e-body-permit-not" && !(resource has request) };

permit (
  principal is k8s::User,
  action,
  resource is core::pods_exec
)
when
{
  principal.username == "e2e-body-permit-if" &&
  (if resource has request then false else true)
};
