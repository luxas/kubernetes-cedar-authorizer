// Other connect types: a negated if test under an and on pods/attach, and one that reads only stored on
// nodes/proxy.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-body-attach-proxy" };

forbid (
  principal is k8s::User,
  action,
  resource is core::pods_attach
)
when
{
  principal.username == "e2e-body-attach-proxy" &&
  (if !(resource has request) then false else true)
};

forbid (
  principal,
  action,
  resource is core::nodes_proxy
)
when { if !(resource has stored) then false else true };
