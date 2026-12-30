// The principal type of a user name, as Kubernetes reads it: a node needs the prefix system:node:, a name and the
// group system:nodes, and a service account is system:serviceaccount:<namespace>:<name>. Any other name is a
// user, which a policy on the user name may still allow.
permit (
  principal is k8s::Node,
  action == k8s::Action::"get",
  resource
)
when { resource.apiGroup == "" && resource.resourceCombined == "configmaps" };

permit (
  principal is k8s::ServiceAccount,
  action == k8s::Action::"get",
  resource
)
when { resource.apiGroup == "" && resource.resourceCombined == "configmaps" };

permit (
  principal is k8s::User,
  action == k8s::Action::"get",
  resource
)
when
{
  resource.apiGroup == "" &&
  resource.resourceCombined == "configmaps" &&
  (principal.username like "system:node:*" ||
   principal.username like "system:serviceaccount:*")
};
