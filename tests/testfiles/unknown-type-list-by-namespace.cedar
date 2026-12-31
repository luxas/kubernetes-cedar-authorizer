// A type that the schema does not know (widgets.example.com) has an unknown scope. A selector on
// metadata.namespace is then read as a selector of namespaced objects: the policy allows a list of the
// widgets in the namespace a, and a list that also selects the namespace b is not allowed.
permit (
  principal is k8s::User,
  action == k8s::Action::"list",
  resource
)
when
{
  principal.username == "e2e-widget-lister" &&
  resource has namespace &&
  resource.namespace == "a"
};
