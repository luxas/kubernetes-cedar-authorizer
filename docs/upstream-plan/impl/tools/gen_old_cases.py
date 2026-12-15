"""One-off generator of e2e/cases/old/*.json (the JSON is hand-maintained afterwards)."""
import json, sys, os
out = sys.argv[1]

def cm(name, labels=None, data=None):
    m = {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": name}}
    if labels: m["metadata"]["labels"] = labels
    if data: m["data"] = data
    return m

def secret(name, typ):
    return {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": name}, "type": typ, "stringData": {"username": "u", "password": "p"}}

def step(verb, resource, expect, **kw):
    s = {"verb": verb, "resource": resource, "expect": expect}
    s.update(kw)
    return s

def adm(verb, resource, **kw):
    s = {"verb": verb, "resource": resource}
    s.update(kw)
    return s

def rbac(case_id, user, verbs, resources):
    name = "rbac-" + case_id
    role = {"apiVersion": "rbac.authorization.k8s.io/v1", "kind": "Role", "metadata": {"name": name},
            "rules": [{"apiGroups": [""], "resources": resources, "verbs": verbs}]}
    binding = {"apiVersion": "rbac.authorization.k8s.io/v1", "kind": "RoleBinding", "metadata": {"name": name},
               "roleRef": {"apiGroup": "rbac.authorization.k8s.io", "kind": "Role", "name": name},
               "subjects": [{"apiGroup": "rbac.authorization.k8s.io", "kind": "User", "name": user}]}
    base = {"group": "rbac.authorization.k8s.io", "version": "v1", "verb": "create"}
    cleanup = [dict(base, verb="delete", resource="rolebindings", name=name), dict(base, verb="delete", resource="roles", name=name)]
    return ([dict(base, resource="roles", body=role), dict(base, resource="rolebindings", body=binding)], cleanup)

def case(cid, title, steps, **kw):
    c = {"id": cid, "title": title, "steps": steps}
    c.update(kw)
    return c

demo = [
  case("demo-secret-basic-auth-create-allowed", "README: alice creates a basic-auth secret (conditional policy)",
       [step("create", "secrets", "allowed", body=secret("s-basic", "kubernetes.io/basic-auth"))], user="alice",
       cleanup=[adm("delete", "secrets", name="s-basic")]),
  case("demo-secret-opaque-create-forbidden", "README: alice cannot create a generic secret",
       [step("create", "secrets", "forbidden", body=secret("s-opaque", "Opaque"))], user="alice"),
  case("demo-secret-other-user-forbidden", "bob cannot create a basic-auth secret: the policy names alice",
       [step("create", "secrets", "forbidden", body=secret("s-bob", "kubernetes.io/basic-auth"))], user="bob"),
  case("demo-secret-delete-forbidden", "alice cannot delete a secret: no policy",
       [step("delete", "secrets", "forbidden", name="s-del")], user="alice",
       setup=[adm("create", "secrets", body=secret("s-del", "kubernetes.io/basic-auth"))],
       cleanup=[adm("delete", "secrets", name="s-del")]),
  case("demo-secret-list-unconstrained-forbidden", "README: alice cannot list secrets without a selector",
       [step("list", "secrets", "forbidden")], user="alice"),
  case("demo-secret-list-field-selector-allowed", "README: alice lists secrets with the field selector type=basic-auth",
       [step("list", "secrets", "allowed", field_selector="type=kubernetes.io/basic-auth")], user="alice"),
  case("demo-secret-list-other-field-selector-forbidden", "alice cannot list secrets with another type",
       [step("list", "secrets", "forbidden", field_selector="type=Opaque")], user="alice"),
  case("demo-secret-watch-field-selector-allowed", "alice watches secrets with the field selector type=basic-auth",
       [step("watch", "secrets", "allowed", field_selector="type=kubernetes.io/basic-auth")], user="alice"),
  case("demo-secret-watch-unconstrained-forbidden", "alice cannot watch secrets without a selector",
       [step("watch", "secrets", "forbidden")], user="alice"),
  case("demo-configmap-owner-label-create-allowed", "alice creates a configmap labelled owner=e2e-alice",
       [step("create", "configmaps", "allowed", body=cm("cm-own", {"owner": "e2e-alice"}))], user="alice",
       cleanup=[adm("delete", "configmaps", name="cm-own")]),
  case("demo-configmap-other-owner-create-forbidden", "alice cannot create a configmap labelled owner=bob",
       [step("create", "configmaps", "forbidden", body=cm("cm-bobs", {"owner": "bob"}))], user="alice"),
  case("demo-configmap-no-label-create-forbidden", "alice cannot create a configmap without the owner label",
       [step("create", "configmaps", "forbidden", body=cm("cm-nolabel"))], user="alice"),
  case("demo-configmap-list-label-selector-allowed", "alice lists configmaps with the label selector owner=e2e-alice",
       [step("list", "configmaps", "allowed", label_selector="owner=e2e-alice")], user="alice"),
  case("demo-configmap-list-unconstrained-forbidden", "alice cannot list configmaps without a selector",
       [step("list", "configmaps", "forbidden")], user="alice"),
  case("demo-configmap-list-other-label-selector-forbidden", "alice cannot list configmaps with the label selector owner=bob",
       [step("list", "configmaps", "forbidden", label_selector="owner=bob")], user="alice"),
]
HASKEY = ("the old translation emits has(map['key']) for hasTag, which is not valid CEL "
          "(\"invalid argument to has() macro\", checked with a ValidatingAdmissionPolicy), so the API server never allows it")
for c in demo:
    if c["id"] == "demo-configmap-owner-label-create-allowed":
        c["status"] = "pending"; c["reason"] = HASKEY

rb_s, rb_c = rbac("fc", "e2e-ci-granted", ["get"], ["configmaps"])
rb2_s, rb2_c = rbac("fc2", "e2e-denied", ["get"], ["configmaps"])
rbac_cases = [
  case("rbac-group-get-configmap-allowed", "a member of cm-readers can get a configmap",
       [step("get", "configmaps", "allowed", name="cm-a")], user="reader", groups=["cm-readers"],
       setup=[adm("create", "configmaps", body=cm("cm-a"))], cleanup=[adm("delete", "configmaps", name="cm-a")]),
  case("rbac-group-get-secret-forbidden", "a member of cm-readers cannot get a secret",
       [step("get", "secrets", "forbidden", name="s-r")], user="reader2", groups=["cm-readers"],
       setup=[adm("create", "secrets", body=secret("s-r", "Opaque"))], cleanup=[adm("delete", "secrets", name="s-r")]),
  case("rbac-non-member-get-forbidden", "a user outside cm-readers cannot get a configmap",
       [step("get", "configmaps", "forbidden", name="cm-b")], user="stranger",
       setup=[adm("create", "configmaps", body=cm("cm-b"))], cleanup=[adm("delete", "configmaps", name="cm-b")]),
  case("rbac-group-list-allowed", "a member of cm-readers can list configmaps",
       [step("list", "configmaps", "allowed")], user="reader3", groups=["cm-readers"]),
  case("rbac-group-create-forbidden", "a member of cm-readers cannot create a configmap",
       [step("create", "configmaps", "forbidden", body=cm("cm-c"))], user="reader4", groups=["cm-readers"]),
  case("rbac-prefix-user-get-allowed", "prefix matching: e2e-ci-bot can get a configmap",
       [step("get", "configmaps", "allowed", name="cm-d")], user="ci-bot",
       setup=[adm("create", "configmaps", body=cm("cm-d"))], cleanup=[adm("delete", "configmaps", name="cm-d")]),
  case("rbac-prefix-other-user-get-forbidden", "prefix matching: e2e-dev-bot cannot get a configmap",
       [step("get", "configmaps", "forbidden", name="cm-e")], user="dev-bot",
       setup=[adm("create", "configmaps", body=cm("cm-e"))], cleanup=[adm("delete", "configmaps", name="cm-e")]),
  case("rbac-subresource-token-create-allowed", "subresource: the token requester can create a service account token",
       [step("create", "serviceaccounts", "allowed", name="e2e-sa", subresource="token",
             body={"apiVersion": "authentication.k8s.io/v1", "kind": "TokenRequest", "spec": {"audiences": ["e2e"]}})],
       user="token-requester",
       setup=[adm("create", "serviceaccounts", body={"apiVersion": "v1", "kind": "ServiceAccount", "metadata": {"name": "e2e-sa"}})],
       cleanup=[adm("delete", "serviceaccounts", name="e2e-sa")]),
  case("rbac-subresource-other-user-forbidden", "subresource: another user cannot create a service account token",
       [step("create", "serviceaccounts", "forbidden", name="e2e-sa2", subresource="token",
             body={"apiVersion": "authentication.k8s.io/v1", "kind": "TokenRequest", "spec": {"audiences": ["e2e"]}})],
       user="token-requester2",
       setup=[adm("create", "serviceaccounts", body={"apiVersion": "v1", "kind": "ServiceAccount", "metadata": {"name": "e2e-sa2"}})],
       cleanup=[adm("delete", "serviceaccounts", name="e2e-sa2")]),
  case("rbac-forbid-beats-rbac-grant", "a forbid denies although an RBAC role grants the same get",
       [step("get", "configmaps", "forbidden", name="cm-f")], user="denied",
       setup=rb2_s + [adm("create", "configmaps", body=cm("cm-f"))],
       cleanup=[adm("delete", "configmaps", name="cm-f")] + rb2_c),
  case("rbac-rbac-grant-alone-allows", "control for the forbid case: the same RBAC grant for another user allows the get",
       [step("get", "configmaps", "allowed", name="cm-g")], user="ci-granted",
       setup=rb_s + [adm("create", "configmaps", body=cm("cm-g"))],
       cleanup=[adm("delete", "configmaps", name="cm-g")] + rb_c),
  case("rbac-delete-group-allowed", "a member of cm-deleters can delete a configmap",
       [step("delete", "configmaps", "allowed", name="cm-h")], user="deleter", groups=["cm-deleters"],
       setup=[adm("create", "configmaps", body=cm("cm-h"))], cleanup=[adm("delete", "configmaps", name="cm-h")]),
  case("rbac-delete-non-member-forbidden", "a user outside cm-deleters cannot delete a configmap",
       [step("delete", "configmaps", "forbidden", name="cm-i")], user="deleter2",
       setup=[adm("create", "configmaps", body=cm("cm-i"))], cleanup=[adm("delete", "configmaps", name="cm-i")]),
]
cond = [
  case("cond-create-opaque-allowed", "create allowed when the secret has type Opaque",
       [step("create", "secrets", "allowed", body=secret("cs-1", "Opaque"))], user="w1", groups=["writers"],
       cleanup=[adm("delete", "secrets", name="cs-1")]),
  case("cond-create-basic-auth-forbidden", "create forbidden when the secret has another type",
       [step("create", "secrets", "forbidden", body=secret("cs-2", "kubernetes.io/basic-auth"))], user="w2", groups=["writers"]),
  case("cond-create-not-writer-forbidden", "create forbidden for a user outside the writers group",
       [step("create", "secrets", "forbidden", body=secret("cs-3", "Opaque"))], user="nw"),
  case("cond-update-stored-opaque-allowed", "update allowed when the stored secret has type Opaque",
       [step("update", "secrets", "allowed", name="cs-4", body=secret("cs-4", "Opaque"))], user="w4", groups=["writers"],
       setup=[adm("create", "secrets", body=secret("cs-4", "Opaque"))], cleanup=[adm("delete", "secrets", name="cs-4")]),
  case("cond-update-stored-basic-auth-forbidden", "update forbidden when the stored secret has another type",
       [step("update", "secrets", "forbidden", name="cs-5", body=secret("cs-5", "kubernetes.io/basic-auth"))], user="w5", groups=["writers"],
       setup=[adm("create", "secrets", body=secret("cs-5", "kubernetes.io/basic-auth"))], cleanup=[adm("delete", "secrets", name="cs-5")]),
  case("cond-delete-stored-opaque-allowed", "delete allowed when the stored secret is not of type basic-auth",
       [step("delete", "secrets", "allowed", name="cs-6")], user="w6", groups=["writers"],
       setup=[adm("create", "secrets", body=secret("cs-6", "Opaque"))], cleanup=[adm("delete", "secrets", name="cs-6")]),
  case("cond-delete-stored-basic-auth-forbidden", "delete forbidden when the stored secret is of type basic-auth",
       [step("delete", "secrets", "forbidden", name="cs-7")], user="w7", groups=["writers"],
       setup=[adm("create", "secrets", body=secret("cs-7", "kubernetes.io/basic-auth"))], cleanup=[adm("delete", "secrets", name="cs-7")]),
  case("cond-forbid-request-body", "a forbid on the request body (data key danger) denies a create the permit allows",
       [step("create", "configmaps", "forbidden", body=cm("cs-8", data={"danger": "1"}))], user="w8", groups=["writers"],
       status="pending", reason=HASKEY + "; with such a forbid loaded the old core answers HTTP 500 to every create"),
  case("cond-create-data-key-allowed", "create allowed when data has the key team equal to the user name",
       [step("create", "configmaps", "allowed", body=cm("cs-9", data={"team": "e2e-w9"}))], user="w9", groups=["writers"],
       status="pending", reason=HASKEY),
]
PENDING = {
  "rbac-subresource-token-create-allowed": "a policy on core::serviceaccounts_token does not match a request on serviceaccounts/token in the old core (\"no allow policy matched action create\"), and a policy on resource.resourceCombined fails validation with the generated schema (HTTP 500)",
  "rbac-subresource-other-user-forbidden": "vacuous without rbac-subresource-token-create-allowed: it would pass with no policy at all",
  "rbac-forbid-beats-rbac-grant": "the old core answers NoOpinion, not Deny, for a forbid (the reason says \"denied by policies\" but status.denied is unset), so the RBAC grant still allows the request; the old table expects no_opinion for the same reason",
}
for c in rbac_cases:
    if c["id"] in PENDING:
        c["status"] = "pending"; c["reason"] = PENDING[c["id"]]
for name, cases in (("demo", demo), ("rbac", rbac_cases), ("conditional", cond)):
    with open(os.path.join(out, name + ".json"), "w") as f:
        json.dump({"policy_set": name, "cases": cases}, f, indent=1)
        f.write("\n")
print(len(demo), len(rbac_cases), len(cond), len(demo) + len(rbac_cases) + len(cond))
