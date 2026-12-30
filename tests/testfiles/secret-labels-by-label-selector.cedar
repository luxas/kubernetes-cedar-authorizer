// Conditions on the labels of stored secrets, which a label selector states: ingress controllers
// (contour, istio) and oidc: users may list or watch the secrets that the labels allow.
// (resource has namespace && resource.namespace.name == "supersecret") ||
forbid (
  principal,
  action in
    [k8s::Action::"*"], // Testing that the entity hierarchy is correctly propagated to TPE
  resource
)
when { resource has namespace && resource.namespace == "supersecret" }
unless { principal has username && principal.username == "superadmin" };

// Allow contour and istio ingress controllers to list and watch secrets, but only if:
// - The secret allows either all ingresses (through the "*" label value) or the specific ingress controller (through the ingress controller's service account name)
// - The secret's clearance level is not supersecret or confidential
permit (
  principal is k8s::ServiceAccount,
  action in [k8s::Action::"list", k8s::Action::"watch"],
  resource is
    core::secrets // TODO: Should label selector authorization be allowed, even though we don't know the resource type?
)
when
{
  ["contour", "istio"].contains(principal.serviceAccountName) &&
  resource has stored.metadata.labels &&
  resource.stored.metadata.labels.hasTag("allowed-ingress") &&
  (resource.stored.metadata.labels.getTag("allowed-ingress") == "*" ||
   resource.stored
     .metadata
     .labels
     .getTag
     (
       "allowed-ingress"
     ) == principal.serviceAccountName) &&
  // Clearance labelselector must be present
  // TODO: This is most likely wrong, as this does not authorize label NotExists, which should be authorized.
  resource.stored
    .metadata
    .labels
    .hasTag
    (
      "clearancelevel"
    )
}
unless
{
  // Clearance level must not be supersecret or confidential
  resource.stored.metadata.labels.getTag("clearancelevel") == "supersecret" ||
  resource.stored.metadata.labels.getTag("clearancelevel") == "confidential"
};

permit (
  principal is k8s::User,
  action == k8s::Action::"watch",
  resource is core::secrets
)
when
{
  principal.username like "oidc:*" &&
  resource has stored.metadata.labels &&
  resource.stored.metadata.labels.hasTag("public-access")
};
