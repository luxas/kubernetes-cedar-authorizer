// The read cases (reads.yaml), on the generated schema of the local cluster. Every policy names the user of its case, so the cases do not
// interact.

// cedar-read-subset-holds
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-subset-holds" && resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("tier") && resource.stored.metadata.labels.getTag("tier") == "a" };

// cedar-read-forbid-overlap
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-forbid-overlap" };
forbid(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-forbid-overlap" && resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("restricted") && resource.stored.metadata.labels.getTag("restricted") == "yes" };

// cedar-read-no-opinion-falls-through-to-rbac
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-no-opinion-falls-through-to-rbac" && resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("tier") && resource.stored.metadata.labels.getTag("tier") == "a" };

// cedar-read-deny-beats-rbac
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-deny-beats-rbac" };
forbid(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-deny-beats-rbac" && resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("restricted") && resource.stored.metadata.labels.getTag("restricted") == "yes" };

// cedar-read-all-namespaces-is-unknown-not-absent
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-all-namespaces-is-unknown-not-absent" };
forbid(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-all-namespaces-is-unknown-not-absent" && resource has namespace && resource.namespace == k8s::Namespace::"kube-system" };

// cedar-read-name-from-the-field-selector
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-name-from-the-field-selector" && resource has name && resource.name == "web" };

// cedar-read-get-is-decided-without-selectors
permit(principal is k8s::User, action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"], resource is core::configmaps)
when { principal.username == "e2e-cedar-read-get-is-decided-without-selectors" };
forbid(principal is k8s::User, action == k8s::Action::"get", resource is core::configmaps)
when { principal.username == "e2e-cedar-read-get-is-decided-without-selectors" && resource has name && resource.name == "locked" };
