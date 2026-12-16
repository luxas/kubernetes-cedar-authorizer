// The eleven policies of the shape corpus (tests/data/shapes.json). One policy per paragraph; the id is the @id annotation.

@id("owner-label")
permit(principal, action in [k8s::Action::"create", k8s::Action::"update"], resource is core::configmaps)
when { resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has labels
       && resource.request.v1.metadata.labels has owner
       && resource.request.v1.metadata.labels.owner == principal.username };

@id("sensitive-unchanged")
forbid(principal, action in k8s::Action::"update", resource is core::pods)
when { resource has stored && resource.stored has v1 && resource.stored.v1 has spec && resource.stored.v1.spec has nodeName
       && resource has request && resource.request has v1 && resource.request.v1 has spec && resource.request.v1.spec has nodeName
       && resource.stored.v1.spec.nodeName != resource.request.v1.spec.nodeName };

@id("name-prefix")
permit(principal, action in k8s::Action::"create", resource is core::configmaps)
when { resource has name && resource.name like "safe-*" };

@id("finalizer")
forbid(principal, action in [k8s::Action::"create", k8s::Action::"update"], resource is core::configmaps)
when { resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has finalizers
       && resource.request.v1.metadata.finalizers.contains("example.com/protected") }
unless { principal.groups.contains("system:masters") };

@id("node-bound")
permit(principal is k8s::Node, action in k8s::Action::"update", resource is core::pods)
when { resource has stored && resource.stored has v1 && resource.stored.v1 has spec && resource.stored.v1.spec has nodeName
       && resource.stored.v1.spec.nodeName == principal.nodeName };

@id("delete-owner")
permit(principal, action in k8s::Action::"delete", resource is core::configmaps)
when { resource has stored && resource.stored has v1 && resource.stored.v1 has metadata && resource.stored.v1.metadata has labels
       && resource.stored.v1.metadata.labels has owner
       && resource.stored.v1.metadata.labels.owner == principal.username };

@id("delete-keep")
forbid(principal, action in k8s::Action::"delete", resource is core::configmaps)
when { resource has name && resource.name like "keep-*" };

@id("masters-delete")
permit(principal, action in k8s::Action::"delete", resource is core::configmaps)
when { principal.groups.contains("system:masters") };

@id("token-audience")
permit(principal, action in k8s::Action::"create", resource is core::serviceaccounts_token)
when { resource has request && resource.request has v1 && resource.request.v1 has spec && resource.request.v1.spec has audiences
       && resource.request.v1.spec.audiences.contains("api") };

@id("exec-container")
permit(principal, action in k8s::Action::"create", resource is core::pods_exec)
when { resource has request && resource.request has v1 && resource.request.v1 has container && resource.request.v1.container == "debug" };

@id("widget-owner")
permit(principal, action in [k8s::Action::"create", k8s::Action::"update"], resource is com::example::widgets)
when { resource has request && resource.request has v1beta1 && resource.request.v1beta1 has metadata && resource.request.v1beta1.metadata has labels
       && resource.request.v1beta1.metadata.labels has owner
       && resource.request.v1beta1.metadata.labels.owner == principal.username };
