// A node may get its own node object.

permit (
    principal is k8s::Node,
    action in [k8s::Action::"get", k8s::Action::"list", k8s::Action::"watch"],
    resource
)
when { resource.apiGroup == "" && resource.resourceCombined == "nodes" && resource.name == principal.nodeName };
