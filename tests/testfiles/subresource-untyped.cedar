// Subresources that the policies name by resourceCombined: create pods/status (create does not apply to
// core::pods_status), get pods/foo (not in the schema), and connect pods/exec (the typed core::pods_exec).
// create pods/status: create does not apply to core::pods_status (the schema has it for get, patch and update), so the
// request is authorized as an untyped resource. The forbid at the end keeps the permit from allowing it if the
// request were typed (a policy cannot name the untyped type: `is k8s::Resource` is refused at start-up).
permit (
  principal is k8s::User,
  action in [k8s::Action::"create", k8s::Action::"get"],
  resource
)
when
{
  principal.username == "e2e-create-user" &&
  resource.apiGroup == "" &&
  ["pods/status", "pods/foo"].contains(resource.resourceCombined) &&
  resource has namespace &&
  resource.namespace == "e2e-ns" &&
  resource has name &&
  resource.name == "p"
};

// connect pods/exec: the typed core::pods_exec, without a request object, as its versions are record types (the
// exec options); this unscoped policy matches it by resourceCombined.
permit (
  principal is k8s::User,
  action == k8s::Action::"connect",
  resource
)
when
{
  principal.username == "e2e-exec-user" &&
  resource.apiGroup == "" &&
  resource.resourceCombined == "pods/exec" &&
  resource has namespace &&
  resource.namespace == "e2e-ns" &&
  resource has name &&
  resource.name == "p"
};

// The forbid on the typed type: it applies only if create pods/status were typed.
forbid (
  principal is k8s::User,
  action,
  resource is core::pods_status
)
when { principal.username == "e2e-create-user" };
