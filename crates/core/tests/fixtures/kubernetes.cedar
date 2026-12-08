// The eleven policies of the stage 1 spike (spike/src/model.rs). One policy per paragraph; the id is the @id annotation.

@id("owner-label")
permit(principal, action in [k8s::Action::"create", k8s::Action::"update"], resource is core::ConfigMap)
when { resource has request && resource.request has metadata && resource.request.metadata has labels
       && resource.request.metadata.labels has owner
       && resource.request.metadata.labels.owner == principal.name };

@id("sensitive-unchanged")
forbid(principal, action in k8s::Action::"update", resource is core::Pod)
when { resource has stored && resource.stored has spec && resource.stored.spec has nodeName
       && resource has request && resource.request has spec && resource.request.spec has nodeName
       && resource.stored.spec.nodeName != resource.request.spec.nodeName };

@id("name-prefix")
permit(principal, action in k8s::Action::"create", resource is core::ConfigMap)
when { resource has name && resource.name like "safe-*" };

@id("finalizer")
forbid(principal, action in [k8s::Action::"create", k8s::Action::"update"], resource is core::ConfigMap)
when { resource has request && resource.request has metadata && resource.request.metadata has finalizers
       && resource.request.metadata.finalizers.contains("example.com/protected") }
unless { principal.groups.contains("system:masters") };

@id("node-bound")
permit(principal is k8s::Node, action in k8s::Action::"update", resource is core::Pod)
when { resource has stored && resource.stored has spec && resource.stored.spec has nodeName
       && resource.stored.spec.nodeName == principal.nodeName };

@id("delete-owner")
permit(principal, action in k8s::Action::"delete", resource is core::ConfigMap)
when { resource has stored && resource.stored has metadata && resource.stored.metadata has labels
       && resource.stored.metadata.labels has owner
       && resource.stored.metadata.labels.owner == principal.name };

@id("delete-keep")
forbid(principal, action in k8s::Action::"delete", resource is core::ConfigMap)
when { resource has name && resource.name like "keep-*" };

@id("masters-delete")
permit(principal, action in k8s::Action::"delete", resource is core::ConfigMap)
when { principal.groups.contains("system:masters") };

@id("token-audience")
permit(principal, action in k8s::Action::"create", resource is core::ServiceAccountToken)
when { resource has request && resource.request has spec && resource.request.spec has audiences
       && resource.request.spec.audiences.contains("api") };

@id("exec-container")
permit(principal, action in k8s::Action::"create", resource is core::PodExec)
when { resource has request && resource.request has container && resource.request.container == "debug" };

@id("widget-owner")
permit(principal, action in [k8s::Action::"create", k8s::Action::"update"], resource is example::Widget)
when { resource has request && resource.request has metadata && resource.request.metadata has labels
       && resource.request.metadata.labels has owner
       && resource.request.metadata.labels.owner == principal.name };
