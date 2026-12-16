// The policies the server loads in tests/authorize_cases.rs, for tests/data/table.cedarschema. Each case there
// is answered from these policies, or is marked ignored or vacuous. Non-resource paths and constrained
// impersonation have no policy: this authorizer answers those requests NoOpinion.

// admin and superadmin can do anything
@id("admins")
permit (principal is k8s::User, action, resource)
when { ["admin", "superadmin"].contains(principal.username) };

// nothing in the supersecret namespace, except for superadmin
@id("supersecret")
forbid (principal, action in [k8s::Action::"*"], resource)
when { resource has namespace && resource.namespace == "supersecret" }
unless { principal.username == "superadmin" };

// a service account can create pods in its own namespace, if the pod carries the label
// serviceaccounts-allowed=true
@id("serviceaccount-pods")
permit (principal is k8s::ServiceAccount, action == k8s::Action::"create", resource is core::Pod)
when {
  resource has namespace && resource.namespace == principal.serviceAccountNamespace &&
  resource has request && resource.request has v1 && resource.request.v1 has metadata &&
  resource.request.v1.metadata has labels && resource.request.v1.metadata.labels has "serviceaccounts-allowed" &&
  resource.request.v1.metadata.labels["serviceaccounts-allowed"] == "true"
};

// a node can read its own node object
@id("node-own-node")
permit (principal is k8s::Node, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::Node)
when { resource has name && resource.name == principal.nodeName };

// lucas can do anything in the notinstorage namespace
@id("lucas")
permit (principal is k8s::User, action, resource)
when { principal.groups.contains("lucas") && resource has namespace && resource.namespace == "notinstorage" };

// singleitemwatch can watch pod bar in the foo namespace
@id("singleitemwatch")
permit (principal is k8s::User, action == k8s::Action::"watch", resource is core::Pod)
when { principal.username == "singleitemwatch" && resource has namespace && resource.namespace == "foo" && resource has name && resource.name == "bar" };

// a node can watch the pods scheduled to it
@id("node-pods")
permit (principal is k8s::Node, action == k8s::Action::"watch", resource is core::Pod)
when {
  resource has stored && resource.stored has v1 && resource.stored.v1 has spec && resource.stored.v1.spec has nodeName &&
  resource.stored.v1.spec.nodeName == principal.nodeName
};

// the contour and istio ingress controllers can list and watch the secrets that allow all ingresses
// (allowed-ingress=*) or this one, and that carry a clearancelevel label other than supersecret and confidential
@id("ingress-secrets")
permit (principal is k8s::ServiceAccount, action in [k8s::Action::"list", k8s::Action::"watch"], resource is core::Secret)
when {
  ["contour", "istio"].contains(principal.serviceAccountName) &&
  resource has stored && resource.stored has v1 && resource.stored.v1 has metadata &&
  resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has "allowed-ingress" &&
  (resource.stored.v1.metadata.labels["allowed-ingress"] == "*" ||
   resource.stored.v1.metadata.labels["allowed-ingress"] == principal.serviceAccountName) &&
  resource.stored.v1.metadata.labels has clearancelevel
} unless {
  resource.stored.v1.metadata.labels.clearancelevel == "supersecret" ||
  resource.stored.v1.metadata.labels.clearancelevel == "confidential"
};

// oidc users can watch secrets
@id("oidc-secrets")
permit (principal is k8s::User, action == k8s::Action::"watch", resource is core::Secret)
when { principal.username like "oidc:*" };

// oidc-front-proxy group members can impersonate users with the oidc: prefix
@id("oidc-front-proxy-users")
permit (principal is k8s::User, action == k8s::Action::"impersonate", resource is authentication::ImpersonatedUser)
when { principal.groups.contains("oidc-front-proxy") && resource has name && resource.name like "oidc:*" };
