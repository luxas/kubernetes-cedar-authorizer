"""Helpers shared by the case generators. A case is plain data; these only build the dicts."""

CM = dict(resource="configmaps")


def cm(name, labels=None, data=None):
    m = {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": name}}
    if labels:
        m["metadata"]["labels"] = labels
    if data:
        m["data"] = data
    return m


def create(name, outcome, labels=None, data=None, inactive=None, acr=None, msg=None, title=None, **kw):
    s = {"verb": "create", **CM, "body": cm(name, labels, data), "expect": {"outcome": outcome}}
    if title:
        s["title"] = title
    if msg:
        s["expect"]["message_contains"] = msg
    if inactive:
        s["expect_inactive"] = {"outcome": inactive}
    if acr is not None:
        s["acr_reviews"] = acr
    s.update(kw)
    return s


def admin_create(name, labels=None, data=None):
    return {"verb": "create", **CM, "body": cm(name, labels, data)}


def requirement(key, operator, *values):
    return {"key": key, "operator": operator, **({"values": list(values)} if values else {})}


def sar(verb, decision, inactive=None, members=None, handled="conditional", resource="configmaps", name=None, group="", version="v1", subresource=None,
        labels=None, fields=None):
    attrs = {"verb": verb, "version": version, "resource": resource, "group": group}
    if labels:
        attrs["labelSelector"] = {"requirements": labels}
    if fields:
        attrs["fieldSelector"] = {"requirements": fields}
    if name:
        attrs["name"] = name
    if subresource:
        attrs["subresource"] = subresource
    exp = {"decision": decision}
    if members:
        exp["members"] = members
    s = {"type": "sar", "attrs": attrs, "handled": handled, "expect": exp}
    if inactive:
        s["expect_inactive"] = {"decision": inactive}
    return s


def rbac(case_id, user, verbs, resources, group="", cluster=False):
    """Admin setup steps that grant the user the verbs on the resources (namespaced Role or ClusterRole)."""
    rules = [{"apiGroups": [group], "resources": resources, "verbs": verbs}]
    kind = "ClusterRole" if cluster else "Role"
    role = {"apiVersion": "rbac.authorization.k8s.io/v1", "kind": kind, "metadata": {"name": "rbac-" + case_id}, "rules": rules}
    binding = {"apiVersion": "rbac.authorization.k8s.io/v1", "kind": kind + "Binding", "metadata": {"name": "rbac-" + case_id},
               "roleRef": {"apiGroup": "rbac.authorization.k8s.io", "kind": kind, "name": "rbac-" + case_id},
               "subjects": [{"apiGroup": "rbac.authorization.k8s.io", "kind": "User", "name": user}]}
    base = dict(group="rbac.authorization.k8s.io", version="v1", verb="create", **({"cluster_scoped": True} if cluster else {}))
    steps = [dict(base, resource=kind.lower() + "s", body=role), dict(base, resource=kind.lower() + "bindings", body=binding)]
    return steps


def case(cid, title, source, standin, steps, setup=None, cleanup=None, status="run", **kw):
    c = {"id": cid, "title": title, "source": source, "status": status}
    if standin is not None:
        c["standin"] = standin
    if setup:
        c["setup"] = setup
    c["steps"] = steps
    if cleanup:
        c["cleanup"] = cleanup
    c.update(kw)
    return c


def cmap(allow=None, deny=None, noop=None):
    d = {"type": "ConditionsMap"}
    if deny:
        d["deny"] = deny
    if noop:
        d["noOpinion"] = noop
    if allow:
        d["allow"] = allow
    return d


def user(cid):
    return "e2e-" + cid


