// Members of the group lucas may do anything in the namespace notinstorage.

permit (
    principal is k8s::User,
    action,
    resource
)
when { principal.groups.contains("lucas") && resource has namespace && resource.namespace == "notinstorage" };
