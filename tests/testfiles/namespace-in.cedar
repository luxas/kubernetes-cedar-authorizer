// `resource.namespace in` another namespace, on the generated schema, where the namespace is the entity
// k8s::Namespace. A Kubernetes namespace is in no other entity, and the schema gives k8s::Namespace no parent types,
// so `in` is true for the namespace itself and false for any other: it is decided, not left as a condition.
// e2e-namespace-in may create configmaps in a namespace that is in the namespace other.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when
{
  principal.username == "e2e-namespace-in" &&
  resource has namespace &&
  resource.namespace in k8s::Namespace::"other"
};

// e2e-namespace-in-forbidden may create configmaps in every namespace that is not in kube-system.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when { principal.username == "e2e-namespace-in-forbidden" };

forbid (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when
{
  principal.username == "e2e-namespace-in-forbidden" &&
  resource has namespace &&
  resource.namespace in k8s::Namespace::"kube-system"
};
