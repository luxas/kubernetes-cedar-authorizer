// Conditions on the keys of configmap.data, with a forbid: a writer may create a configmap whose data
// has the key team equal to the user name, or the key danger unless it is "1".
// Create a configmap when its data has the key team equal to the user name.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when
{
  principal.groups.contains("writers") &&
  resource has request.v1.data &&
  resource.request.v1.data.hasTag("team") &&
  resource.request.v1.data.getTag("team") == principal.username
};

// Create a configmap whose data has the key danger, and then forbid it below.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when
{
  principal.groups.contains("writers") &&
  resource has request.v1.data &&
  resource.request.v1.data.hasTag("danger")
};

forbid (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when
{
  resource has request.v1.data &&
  resource.request.v1.data.hasTag("danger") &&
  resource.request.v1.data.getTag("danger") == "1"
};

// A permit that does not read the object, beside the forbid above: the answer is conditional on the forbid, with
// the permit written as true.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when { principal.username == "e2e-w11" };
