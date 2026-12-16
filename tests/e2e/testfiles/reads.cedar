// The read cases (cases/old/reads.yaml). Every policy names the user of its case, so the cases do not
// interact.

// cedar-read-subset-holds
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-subset-holds" && resource has stored.v1.metadata.labels.tier && resource.stored.v1.metadata.labels.tier == "a" };

// cedar-read-forbid-overlap
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-forbid-overlap" };
forbid(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-forbid-overlap" && resource has stored.v1.metadata.labels.restricted && resource.stored.v1.metadata.labels.restricted == "yes" };

// cedar-read-no-opinion-falls-through-to-rbac
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-no-opinion-falls-through-to-rbac" && resource has stored.v1.metadata.labels.tier && resource.stored.v1.metadata.labels.tier == "a" };

// cedar-read-deny-beats-rbac
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-deny-beats-rbac" };
forbid(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-deny-beats-rbac" && resource has stored.v1.metadata.labels.restricted && resource.stored.v1.metadata.labels.restricted == "yes" };

// cedar-read-all-namespaces-is-unknown-not-absent
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-all-namespaces-is-unknown-not-absent" };
forbid(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-all-namespaces-is-unknown-not-absent" && resource has namespace && resource.namespace == "kube-system" };

// cedar-read-name-from-the-field-selector
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-name-from-the-field-selector" && resource has name && resource.name == "web" };

// cedar-read-get-is-decided-without-selectors
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-get-is-decided-without-selectors" };
forbid(principal is k8s::User, action == k8s::Action::"get", resource is core::ConfigMap)
when { principal.username == "e2e-cedar-read-get-is-decided-without-selectors" && resource has name && resource.name == "locked" };
