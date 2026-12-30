// A condition on the name: singleitemwatch may watch the pod bar in the namespace foo.
permit (
  principal is k8s::User,
  action == k8s::Action::"watch",
  resource
)
when
{
  principal.username == "singleitemwatch" &&
  resource has namespace &&
  resource.namespace == "foo" &&
  resource.name == "bar"
};
