// A policy that reads the body of another type (configmaps) does not touch a connect on pods/exec.
permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-alice-body-other" };

forbid (
  principal,
  action,
  resource is core::configmaps
)
when
{
  resource has request &&
  resource.request has v1 &&
  resource.request.v1 has data
};
